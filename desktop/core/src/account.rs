//! Decks, wildcards and currencies from Player.log.
use indexmap::IndexMap;
use serde_json::{Deserializer, Value};
use std::path::Path;

pub const LOG_NAMES: [&str; 2] = ["Player.log", "Player-prev.log"];
const WILDCARDS: [(&str, &str); 4] = [
    ("common", "WildCardCommons"), ("uncommon", "WildCardUnCommons"),
    ("rare", "WildCardRares"), ("mythic", "WildCardMythics"),
];

#[derive(Debug, Clone)]
pub struct Deck {
    pub id: String,
    pub name: String,
    pub format: String,
    pub played: String,
    /// Zone name -> card id -> copies, in the order the log lists them.
    pub zones: IndexMap<String, IndexMap<u32, i64>>,
}

#[derive(Debug, Clone, Default)]
pub struct Account {
    pub found: bool,
    pub wildcards: IndexMap<&'static str, i64>,
    pub gold: i64,
    pub gems: i64,
    pub decks: Vec<Deck>,
    pub packs: IndexMap<String, i64>,
}

/// A text file that may hold stray bytes.
pub fn read_lossy(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// The newest line holding the player's inventory and decks.
fn last_login(folder: &Path) -> Value {
    for name in LOG_NAMES {
        let Some(text) = read_lossy(&folder.join(name)) else { continue };
        for line in text.lines().rev() {
            if !line.contains("\"DecksInternal\"") {
                continue;
            }
            let Some(start) = line.find('{') else { continue };
            if let Some(Ok(value)) = Deserializer::from_str(&line[start..]).into_iter::<Value>().next() {
                return value;
            }
        }
    }
    Value::Null
}

fn string(value: &Value) -> String {
    value.as_str().unwrap_or("").to_string()
}

pub fn read_account(folder: &Path) -> Account {
    let data = last_login(folder);
    let inventory = &data["InventoryInfo"];
    let mut decks = Vec::new();
    for summary in data["DeckSummaries"].as_array().into_iter().flatten() {
        let id = string(&summary["DeckIdInternal"]);
        let name = string(&summary["Name"]);
        // Built-in decks have a localisation key as their name and can hold
        // cards the player does not own.
        let Some(contents) = data["DecksInternal"][&id].as_object() else { continue };
        if name.starts_with("?=?") {
            continue;
        }
        let attribute = |wanted: &str| {
            summary["Attributes"].as_array().into_iter().flatten()
                .filter(|a| a["name"] == wanted)
                .map(|a| string(&a["value"]))
                .last()
                .unwrap_or_default()
        };
        let mut zones = IndexMap::new();
        for (zone, entries) in contents {
            let Some(entries) = entries.as_array() else { continue };
            let mut counts = IndexMap::new();
            for entry in entries {
                if let Some(card) = entry["cardId"].as_u64() {
                    *counts.entry(card as u32).or_insert(0) += entry["quantity"].as_i64().unwrap_or(0);
                }
            }
            if !counts.is_empty() {
                zones.insert(zone.clone(), counts);
            }
        }
        if !zones.is_empty() {
            decks.push(Deck {
                format: attribute("Format"),
                played: attribute("LastPlayed").trim_matches('"').to_string(),
                id,
                name,
                zones,
            });
        }
    }
    Account {
        found: data.as_object().is_some_and(|o| !o.is_empty()),
        wildcards: WILDCARDS.iter().map(|(r, key)| (*r, inventory[*key].as_i64().unwrap_or(0))).collect(),
        gold: inventory["Gold"].as_i64().unwrap_or(0),
        gems: inventory["Gems"].as_i64().unwrap_or(0),
        decks,
        packs: inventory["Boosters"].as_array().into_iter().flatten()
            .filter_map(|b| {
                let code = b["SetCode"].as_str().filter(|c| !c.is_empty())?;
                let count = b["Count"].as_i64().filter(|n| *n != 0)?;
                Some((code.to_string(), count))
            })
            .collect(),
    }
}
