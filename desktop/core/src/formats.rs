//! Which cards each constructed format allows, as Arena last told the game client.
use crate::account::{read_lossy, LOG_NAMES};
use crate::cards::{name_key, Card};
use indexmap::IndexMap;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Our id -> Arena's internal name (Pioneer is still called Explorer there).
const FORMATS: [(&str, &str); 4] = [
    ("standard", "Standard"), ("pioneer", "Explorer"),
    ("historic", "Historic"), ("timeless", "Timeless"),
];
const LISTS: [&str; 3] = ["legalSets", "bannedTitleIds", "allowedTitleIds"];

fn formats_line(line: &str) -> Option<Map<String, Value>> {
    let data: Value = serde_json::from_str(line).ok()?;
    let mut by_name = HashMap::new();
    for format in data["Formats"].as_array()? {
        by_name.insert(format["name"].as_str()?.to_string(), format.clone());
    }
    Some(FORMATS.iter().filter_map(|(key, arena)| {
        let found = by_name.get(*arena)?;
        let rules: Map<String, Value> = LISTS.iter().chain(&["individualCardQuotas"])
            .map(|field| (field.to_string(), found.get(*field).cloned().unwrap_or_else(|| json!([]))))
            .collect();
        Some((key.to_string(), Value::Object(rules)))
    }).collect())
}

fn from_log(folder: &Path) -> Map<String, Value> {
    for name in LOG_NAMES {
        let Some(text) = read_lossy(&folder.join(name)) else { continue };
        let found = text.lines()
            .filter(|l| l.starts_with('{') && l.chars().take(40).collect::<String>().contains("\"Formats\""))
            .filter_map(formats_line)
            .last()
            .unwrap_or_default();
        if !found.is_empty() {
            return found;
        }
    }
    Map::new()
}

/// The log only holds formats after a login, so keep the last copy seen.
pub fn read_formats(folder: &Path, cache: &Path) -> Map<String, Value> {
    let found = from_log(folder);
    if !found.is_empty() {
        // A cache that cannot be written only means less to show next time.
        if let Some(parent) = cache.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(cache, Value::Object(found.clone()).to_string());
        return found;
    }
    let saved: Option<Value> = std::fs::read_to_string(cache).ok().and_then(|t| serde_json::from_str(&t).ok());
    match saved {
        Some(Value::Object(saved)) if saved.values().all(|r| LISTS.iter().all(|f| r[*f].is_array())) => saved,
        _ => Map::new(),
    }
}

fn numbers(value: &Value) -> HashSet<i64> {
    value.as_array().into_iter().flatten().filter_map(Value::as_i64).collect()
}

/// Format id -> name keys of the cards it allows.
///
/// A card is in if any printing is in a legal set under a title that is not
/// banned: Arena bans titles, not card names.
pub fn legal_names(cards: &IndexMap<u32, Card>, formats: &Map<String, Value>) -> IndexMap<String, HashSet<String>> {
    formats.iter().map(|(key, rules)| {
        let sets: HashSet<&str> = rules["legalSets"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let banned = numbers(&rules["bannedTitleIds"]);
        let allowed = numbers(&rules["allowedTitleIds"]);
        let paper_only = key == "standard" || key == "pioneer";
        let names = cards.values()
            // Half-card records (split cards, prepared spells) are not cards of their own.
            .filter(|c| c.primary && !banned.contains(&c.title_id))
            .filter(|c| !(paper_only && c.name.starts_with("A-")))
            .filter(|c| sets.contains(c.set.as_str()) || sets.contains(c.digital_set.as_str())
                        || allowed.contains(&c.title_id))
            .map(|c| name_key(&c.name))
            .collect();
        (key.clone(), names)
    }).collect()
}

/// Format id -> {name key: most copies}, for restricted cards.
pub fn copy_limits(cards: &IndexMap<u32, Card>, formats: &Map<String, Value>) -> HashMap<String, HashMap<String, i64>> {
    formats.iter().map(|(key, rules)| {
        let limits: HashMap<i64, i64> = rules["individualCardQuotas"].as_object().into_iter().flatten()
            .filter_map(|(title, quota)| Some((title.parse().ok()?, quota["max"].as_i64().unwrap_or(4))))
            .collect();
        let named = cards.values()
            .filter_map(|c| limits.get(&c.title_id).map(|max| (name_key(&c.name), *max)))
            .collect();
        (key.clone(), named)
    }).collect()
}
