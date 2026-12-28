//! What you own, what a deck still needs, how complete each set is.
use crate::cards::{name_key, rarity_rank, Card};
use indexmap::IndexMap;
use regex::Regex;
use serde_json::{json, Value};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

const PLAYSET: i64 = 4;
const MOST_COPIES: i64 = 999;
const BASICS: [&str; 6] = ["plains", "island", "swamp", "mountain", "forest", "wastes"];
// Section titles as Arena and deck sites write them, in Arena's languages.
const SIDE_HEADERS: [&str; 7] = ["sideboard", "riserva", "réserve", "reserva", "banquillo", "サイドボード", "사이드보드"];
const MAIN_HEADERS: [&str; 20] = ["deck", "mazzo", "commander", "comandante", "companion", "compagno",
    "commandant", "compagnon", "kommandeur", "gefährte", "mazo", "compañero",
    "baralho", "companheiro", "デッキ", "統率者", "相棒", "덱", "커맨더", "단짝"];
// Arena starts an exported list with "About" and "Name <deck name>".
const ABOUT_HEADERS: [&str; 8] = ["about", "informazioni", "à propos", "über", "acerca de", "sobre", "詳細", "정보"];

// count, name, then optional "(SET) 12", "[SET]" and foil marks
static DECK_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r"^\s*([0-9]+)x?\s+(.+?)(?:\s+(?:\([A-Za-z0-9_-]+\)(?:\s+[^\s*]+)?|\[[A-Za-z0-9_-]+\]))?(?:\s+\*\w+\*)*\s*$").unwrap());
static NAME_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(name|nome|nom|nombre|名前|이름)\s").unwrap());

/// Card id -> copies.
pub type Counts = IndexMap<u32, i64>;
/// Name key -> copies.
pub type Wanted = IndexMap<String, i64>;
/// Rarity -> copies.
type Cost = HashMap<&'static str, i64>;

pub fn previous_path(path: &Path) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("{stem}-previous.json"))
}

pub fn save_collection(path: &Path, counts: &Counts) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // Keep the last *different* collection, to show what is new.
    let (old, _) = load_collection(path);
    if !old.is_empty() && old != *counts {
        std::fs::copy(path, previous_path(path))?;
    }
    let updated = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let cards: serde_json::Map<String, Value> = counts.iter().map(|(i, q)| (i.to_string(), json!(q))).collect();
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, json!({"updated": updated, "cards": cards}).to_string())?;
    std::fs::rename(temporary, path)
}

fn parse_collection(bytes: &[u8]) -> Option<(Counts, i64)> {
    let body: Value = serde_json::from_slice(bytes).ok()?;
    let mut counts = Counts::new();
    for (id, qty) in body["cards"].as_object()? {
        counts.insert(id.parse().ok()?, qty.as_i64()?);
    }
    Some((counts, body["updated"].as_i64().unwrap_or(0)))
}

/// A damaged file is set aside: a new scan can always replace it.
pub fn load_collection(path: &Path) -> (Counts, i64) {
    let Ok(bytes) = std::fs::read(path) else { return Default::default() };
    parse_collection(&bytes).unwrap_or_else(|| {
        let mut aside = path.as_os_str().to_owned();
        aside.push(".damaged");
        let _ = std::fs::rename(path, aside);
        Default::default()
    })
}

/// Drop the shadow copies of old rebalanced cards.
///
/// For an "A-" record that is not a card of its own, Arena's memory repeats
/// the quantity of the original, which would count those cards twice.
pub fn real_copies(cards: &IndexMap<u32, Card>, counts: &Counts) -> Counts {
    counts.iter()
        .filter(|(i, _)| !cards.get(*i).is_some_and(|c| c.name.starts_with("A-") && !c.primary))
        .map(|(i, q)| (*i, *q))
        .collect()
}

/// Card id -> copies gained. Empty on the first scan.
pub fn new_copies(current: &Counts, previous: &Counts) -> Counts {
    if previous.is_empty() {
        return Counts::new();
    }
    current.iter()
        .map(|(i, q)| (*i, q - previous.get(i).copied().unwrap_or(0)))
        .filter(|(_, gained)| *gained > 0)
        .collect()
}

#[derive(Debug, Clone)]
pub struct Short {
    pub key: String,
    pub id: Option<u32>,
    pub need: i64,
    pub have: i64,
    pub rarity: &'static str,
}

#[derive(Debug, Default)]
pub struct Missing {
    pub cards: Vec<Short>,
    pub wildcards: IndexMap<&'static str, i64>,
}

pub struct Step {
    pub name: String,
    pub wildcards: IndexMap<&'static str, i64>,
    pub cards: Vec<Short>,
}

pub struct Plan {
    pub closest: Option<(String, IndexMap<&'static str, i64>)>,
    pub combined: Missing,
    pub users: HashMap<String, Vec<String>>,
    pub order: Vec<Step>,
    pub unreachable: Vec<String>,
    pub left: IndexMap<&'static str, i64>,
}

const DEAREST_FIRST: [&str; 5] = ["unknown", "mythic", "rare", "uncommon", "common"];

fn price(cost: &Cost) -> [i64; 5] {
    DEAREST_FIRST.map(|r| cost.get(r).copied().unwrap_or(0))
}

fn rank_or(rarity: &str, fallback: i64) -> i64 {
    rarity_rank(rarity).unwrap_or(fallback)
}

pub struct Library<'a> {
    pub cards: &'a IndexMap<u32, Card>,
    pub unlimited: &'a HashSet<String>,
    pub counts: Counts,
    pub owned: IndexMap<String, i64>,
    pub printings: HashMap<String, Vec<&'a Card>>,
}

impl<'a> Library<'a> {
    pub fn new(cards: &'a IndexMap<u32, Card>, counts: &Counts, unlimited: &'a HashSet<String>) -> Self {
        let counts = real_copies(cards, counts);
        let mut owned = IndexMap::new();
        for (id, qty) in &counts {
            if let Some(card) = cards.get(id) {
                *owned.entry(name_key(&card.name)).or_insert(0) += qty;
            }
        }
        let mut printings: HashMap<String, Vec<&Card>> = HashMap::new();
        for card in cards.values() {
            printings.entry(name_key(&card.name)).or_default().push(card);
        }
        Library { cards, unlimited, counts, owned, printings }
    }

    pub fn have(&self, key: &str) -> i64 {
        self.owned.get(key).copied().unwrap_or(0)
    }

    /// The printing that costs the lowest wildcard.
    pub fn cheapest(&self, key: &str) -> Option<&'a Card> {
        // A split card's halves are records too; only the whole card is primary.
        self.printings.get(key)?.iter().copied()
            .filter(|c| !c.rarity.is_empty())
            .min_by_key(|c| (!c.primary, rank_or(c.rarity, 9), Reverse(c.id)))
    }

    pub fn missing(&self, wanted: &Wanted) -> Missing {
        let mut out = Missing::default();
        for (key, &qty) in wanted {
            if BASICS.contains(&key.as_str()) {
                continue;
            }
            // More copies than a deck can hold are not worth crafting.
            let qty = if self.unlimited.contains(key) { qty } else { qty.min(PLAYSET) };
            let have = self.have(key);
            let short = qty - have.min(qty);
            if short == 0 {
                continue;
            }
            let card = self.cheapest(key);
            let rarity = card.map_or("unknown", |c| c.rarity);
            if rarity == "basic" {
                continue;
            }
            *out.wildcards.entry(rarity).or_insert(0) += short;
            out.cards.push(Short { key: key.clone(), id: card.map(|c| c.id), need: short, have, rarity });
        }
        out.cards.sort_by(|a, b| (Reverse(rank_or(a.rarity, 9)), &a.key).cmp(&(Reverse(rank_or(b.rarity, 9)), &b.key)));
        out
    }

    /// The largest set of decks the wildcards can pay for together.
    ///
    /// Every combination is tried for a handful of decks; beyond that the
    /// decks are added one at a time, cheapest first.
    fn most_buildable(&self, targets: &[(String, Wanted)], wildcards: &IndexMap<&'static str, i64>) -> Vec<usize> {
        let cost_of = |group: &[usize]| -> Option<[i64; 4]> {
            let mut combined = Wanted::new();
            for &i in group {
                for (key, &qty) in &targets[i].1 {
                    let entry = combined.entry(key.clone()).or_insert(0);
                    *entry = (*entry).max(qty);
                }
            }
            let cost = self.missing(&combined).wildcards;
            if cost.iter().any(|(r, n)| *n > wildcards.get(r).copied().unwrap_or(0)) {
                return None;
            }
            Some(["mythic", "rare", "uncommon", "common"].map(|r| cost.get(r).copied().unwrap_or(0)))
        };
        let n = targets.len();
        if n <= 12 {
            for size in (1..=n).rev() {
                let mut best: Option<([i64; 4], Vec<usize>)> = None;
                for mask in 0u32..(1 << n) {
                    if mask.count_ones() as usize != size {
                        continue;
                    }
                    let group: Vec<usize> = (0..n).filter(|i| mask & (1 << i) != 0).collect();
                    if let Some(cost) = cost_of(&group) {
                        if best.as_ref().is_none_or(|b| (cost, &group) < (b.0, &b.1)) {
                            best = Some((cost, group));
                        }
                    }
                }
                if let Some((_, group)) = best {
                    return group;
                }
            }
            return Vec::new();
        }
        let mut chosen: Vec<usize> = Vec::new();
        loop {
            let next = (0..n)
                .filter(|i| !chosen.contains(i))
                .filter_map(|i| {
                    let group: Vec<usize> = chosen.iter().copied().chain([i]).collect();
                    cost_of(&group).map(|c| (c, i))
                })
                .min();
            match next {
                Some((_, i)) => chosen.push(i),
                None => return chosen,
            }
        }
    }

    /// The deck that needs the fewest wildcards you do not have, rarest first.
    fn closest(&self, targets: &[(String, Wanted)], wildcards: &IndexMap<&'static str, i64>)
               -> Option<(String, IndexMap<&'static str, i64>)> {
        targets.iter().enumerate().filter_map(|(index, (name, wanted))| {
            let short: IndexMap<&'static str, i64> = self.missing(wanted).wildcards.into_iter()
                .map(|(r, n)| (r, n - wildcards.get(r).copied().unwrap_or(0)))
                .filter(|(_, n)| *n > 0)
                .collect();
            let order = DEAREST_FIRST.map(|r| short.get(r).copied().unwrap_or(0));
            (!short.is_empty()).then(|| (order, index, name, short))
        })
        .min_by_key(|o| (o.0, o.1))
        .map(|(_, _, name, short)| (name.clone(), short))
    }

    /// A crafted card serves every deck that uses it. "order" completes one
    /// deck at a time, always the cheapest one the remaining wildcards can pay
    /// for; "unreachable" are the others.
    pub fn plan(&self, targets: &[(String, Wanted)], wildcards: &IndexMap<&'static str, i64>) -> Plan {
        let mut combined = Wanted::new();
        let mut users: HashMap<String, Vec<String>> = HashMap::new();
        for (name, wanted) in targets {
            for (key, &qty) in wanted {
                let entry = combined.entry(key.clone()).or_insert(0);
                *entry = (*entry).max(qty);
            }
            for card in self.missing(wanted).cards {
                users.entry(card.key).or_default().push(name.clone());
            }
        }
        let chosen = self.most_buildable(targets, wildcards);
        let mut have: HashMap<String, i64> = self.owned.iter().map(|(k, v)| (k.clone(), *v)).collect();
        let mut left: Cost = wildcards.iter().map(|(r, n)| (*r, *n)).collect();
        let mut waiting: Vec<usize> = chosen.clone();
        let mut order = Vec::new();
        while !waiting.is_empty() {
            let mut best: Option<([i64; 5], usize, Cost, Vec<Short>)> = None;
            for (position, &i) in waiting.iter().enumerate() {
                let mut cost = Cost::new();
                let mut cards = Vec::new();
                for card in self.missing(&targets[i].1).cards {
                    let target = self.have(&card.key) + card.need;
                    let now = have.get(&card.key).copied().unwrap_or(0);
                    if target > now {
                        *cost.entry(card.rarity).or_insert(0) += target - now;
                        cards.push(Short { need: target - now, ..card });
                    }
                }
                if cost.iter().all(|(r, n)| *n <= left.get(r).copied().unwrap_or(0)) {
                    // Spare the rarest wildcards first.
                    let p = price(&cost);
                    if best.as_ref().is_none_or(|b| p < b.0) {
                        best = Some((p, position, cost, cards));
                    }
                }
            }
            let Some((_, position, cost, cards)) = best else { break };
            for (rarity, n) in &cost {
                *left.entry(rarity).or_insert(0) -= n;
            }
            for card in &cards {
                *have.entry(card.key.clone()).or_insert(0) += card.need;
            }
            order.push(Step {
                name: targets[waiting.remove(position)].0.clone(),
                wildcards: cost.into_iter().filter(|(_, n)| *n > 0).collect(),
                cards,
            });
        }
        Plan {
            closest: if order.is_empty() { self.closest(targets, wildcards) } else { None },
            combined: self.missing(&combined),
            users,
            order,
            unreachable: targets.iter().enumerate()
                .filter(|(i, _)| !chosen.contains(i))
                .map(|(_, (name, _))| name.clone())
                .collect(),
            left: wildcards.keys().map(|r| (*r, left.get(r).copied().unwrap_or(0).max(0))).collect(),
        }
    }

    pub fn wanted_from_zones(&self, zones: &IndexMap<String, Counts>) -> Wanted {
        let mut wanted = Wanted::new();
        for counts in zones.values() {
            for (id, qty) in counts {
                if let Some(card) = self.cards.get(id) {
                    *wanted.entry(name_key(&card.name)).or_insert(0) += qty;
                }
            }
        }
        wanted
    }

    /// The text of a list as (everything else, sideboard).
    pub fn split_zones(text: &str) -> (String, String) {
        let (mut main, mut side) = (Vec::new(), Vec::new());
        let mut aside = false;
        for line in text.lines() {
            let bare = line.trim().to_lowercase();
            let bare = bare.trim_end_matches(':');
            if SIDE_HEADERS.contains(&bare) {
                aside = true;
                continue;
            }
            if MAIN_HEADERS.contains(&bare) {
                aside = false;
            }
            if aside { side.push(line) } else { main.push(line) }
        }
        (main.join("\n"), side.join("\n"))
    }

    /// Read an Arena-style list. Returns (wanted, lines not understood).
    pub fn parse_decklist(&self, text: &str, localized: &[&HashMap<u32, String>]) -> (Wanted, Vec<String>) {
        let mut by_local = HashMap::new();
        for names in localized {
            // In card order, so that a name shared by two cards resolves the same way every time.
            for (id, card) in self.cards {
                if let Some(local) = names.get(id) {
                    by_local.insert(name_key(local), name_key(&card.name));
                }
            }
        }
        let (mut wanted, mut unknown, mut about) = (Wanted::new(), Vec::new(), false);
        for line in text.replace('\u{2019}', "'").lines() {
            let lowered = line.trim().to_lowercase();
            let bare = lowered.trim_end_matches(':');
            if ABOUT_HEADERS.contains(&bare) {
                about = true;
                continue;
            }
            let header = SIDE_HEADERS.contains(&bare) || MAIN_HEADERS.contains(&bare);
            if header {
                about = false;
            }
            if bare.is_empty() || header || (about && NAME_LINE.is_match(bare)) {
                continue;
            }
            let found = DECK_LINE.captures(line);
            let mut key = found.as_ref().map_or(String::new(), |m| name_key(&m[2]));
            if !self.printings.contains_key(&key) && !BASICS.contains(&key.as_str()) {
                key = by_local.get(&key).cloned().unwrap_or_default();
            }
            match found {
                Some(m) if !key.is_empty() => {
                    let digits: String = m[1].trim_start_matches('0').chars().take(6).collect();
                    let entry = wanted.entry(key).or_insert(0);
                    *entry = (*entry + digits.parse::<i64>().unwrap_or(0)).min(MOST_COPIES);
                }
                _ => unknown.push(line.trim().to_string()),
            }
        }
        (wanted, unknown)
    }

    /// The cards of one set, rarest first, in collector order.
    pub fn set_cards(&self, code: &str) -> Vec<&'a Card> {
        let number = |card: &Card| {
            let digits: String = card.number.chars().take_while(char::is_ascii_digit).collect();
            (digits.parse().unwrap_or(MOST_COPIES * 100), card.number.clone())
        };
        let mut cards: Vec<&Card> = self.cards.values()
            .filter(|c| c.set == code && c.primary && c.rarity != "" && c.rarity != "basic")
            .collect();
        cards.sort_by_cached_key(|c| (Reverse(rank_or(c.rarity, 0)), number(c)));
        cards
    }

    pub fn set_completion(&self) -> Vec<Value> {
        let mut sets: IndexMap<&str, IndexMap<&str, (i64, i64, u32)>> = IndexMap::new();
        for card in self.cards.values() {
            if !card.primary || card.rarity.is_empty() || card.rarity == "basic" || card.set.is_empty() {
                continue;
            }
            let row = sets.entry(&card.set).or_default().entry(card.rarity).or_insert((0, 0, 0));
            row.0 += self.counts.get(&card.id).copied().unwrap_or(0).min(PLAYSET);
            row.1 += PLAYSET;
            row.2 = row.2.max(card.id);
        }
        let mut result: Vec<(f64, u32, Value)> = sets.iter().map(|(code, rows)| {
            let have: i64 = rows.values().map(|r| r.0).sum();
            let total: i64 = rows.values().map(|r| r.1).sum();
            let newest = rows.values().map(|r| r.2).max().unwrap_or(0);
            let rarities: serde_json::Map<String, Value> =
                rows.iter().map(|(k, r)| (k.to_string(), json!([r.0, r.1]))).collect();
            (have as f64 / total as f64, newest,
             json!({"set": code, "have": have, "total": total, "newest": newest, "rarities": rarities}))
        }).collect();
        // Sets you have started come first, the most complete on top.
        result.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)));
        result.into_iter().map(|r| r.2).collect()
    }
}
