//! The data behind every page, gathered from the database, the log and the scan.
//! `call` takes the same paths and bodies the Python server answers.
use crate::account::{read_account, Account, LOG_NAMES};
use crate::cards::{name_key, Card, CardDatabase, LANGS};
use crate::formats::{copy_limits, legal_names, read_formats};
use crate::library::{load_collection, new_copies, previous_path, real_copies, save_collection, Counts, Library, Missing, Short, Wanted};
use crate::{export, refs, Error};
use indexmap::IndexMap;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Instant, SystemTime};

const BASIC_TYPES: [(&str, char); 5] =
    [("plains", 'W'), ("island", 'U'), ("swamp", 'B'), ("mountain", 'R'), ("forest", 'G')];
const WUBRG: &str = "WUBRG";

/// Colours a land can produce or fetch, from its English name, types and text.
fn mana_from(name: &str, rules: &str, type_line: &str) -> HashSet<char> {
    let words = format!("{name} {type_line}").to_lowercase();
    let mut found: HashSet<char> = BASIC_TYPES.iter()
        .filter(|(basic, _)| words.split_whitespace().any(|w| w == *basic))
        .map(|(_, c)| *c)
        .collect();
    for line in rules.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(at) = lower.find("add ") {
            let after = &line[at + 4..];
            if ["any color", "any one color", "chosen color", "any type"].iter().any(|p| after.contains(p)) {
                found.extend(WUBRG.chars());
            } else {
                found.extend(WUBRG.chars().filter(|c| after.contains(&format!("{{{c}}}"))));
            }
        }
        if let Some((_, after)) = line.split_once("Search your library for") {
            let after = after.split(" card").next().unwrap_or("").to_lowercase();
            found.extend(BASIC_TYPES.iter().filter(|(basic, _)| after.contains(basic)).map(|(_, c)| *c));
            if after.trim().ends_with("basic land") {
                found.extend(WUBRG.chars());
            }
        }
    }
    found
}

fn wubrg(colors: &HashSet<char>) -> String {
    WUBRG.chars().filter(|c| colors.contains(c)).collect()
}

/// Loaded once per language; shared so that other data can be read meanwhile.
type Texts = Arc<HashMap<u32, String>>;

#[derive(Default)]
struct Legality {
    rules: Map<String, Value>,
    legal: IndexMap<String, HashSet<String>>,
    limits: HashMap<String, HashMap<String, i64>>,
    checked: Option<Instant>,
}

pub struct Engine {
    db: CardDatabase,
    logs: PathBuf,
    data: PathBuf,
    local: HashMap<String, Texts>,
    rules: HashMap<String, Texts>,
    account: Option<(Vec<Option<(SystemTime, u64)>>, Arc<Account>)>,
    legality: Arc<Legality>,
    unlimited: Option<Arc<HashSet<String>>>,
    type_lines: Option<Arc<HashMap<i64, String>>>,
}

impl Engine {
    pub fn new(db: CardDatabase, logs: PathBuf, data: PathBuf) -> Self {
        Engine {
            db, logs, data,
            local: HashMap::new(), rules: HashMap::new(), account: None,
            legality: Arc::default(), unlimited: None, type_lines: None,
        }
    }

    fn localized(&mut self, lang: &str) -> Result<Texts, Error> {
        if let Some(found) = self.local.get(lang) {
            return Ok(found.clone());
        }
        let names = Arc::new(self.db.localized(lang)?);
        self.local.insert(lang.to_string(), names.clone());
        Ok(names)
    }

    fn rules(&mut self, lang: &str) -> Result<Texts, Error> {
        if let Some(found) = self.rules.get(lang) {
            return Ok(found.clone());
        }
        let rules = Arc::new(self.db.all_rules(lang)?);
        self.rules.insert(lang.to_string(), rules.clone());
        Ok(rules)
    }

    /// What the log says, parsed again only when the log changes.
    fn account(&mut self) -> Arc<Account> {
        let stamp: Vec<_> = LOG_NAMES.iter()
            .map(|n| std::fs::metadata(self.logs.join(n)).ok().and_then(|m| Some((m.modified().ok()?, m.len()))))
            .collect();
        if let Some((seen, account)) = &self.account {
            if *seen == stamp {
                return account.clone();
            }
        }
        let account = Arc::new(read_account(&self.logs));
        self.account = Some((stamp, account.clone()));
        account
    }

    /// Arena writes to its log all the time, so look for new format rules at
    /// most once a minute and rebuild only if they differ.
    fn legality(&mut self) -> Arc<Legality> {
        if self.legality.checked.is_some_and(|at| at.elapsed().as_secs() < 60) {
            return self.legality.clone();
        }
        let rules = read_formats(&self.logs, &self.data.join("formats.json"));
        let changed = rules != self.legality.rules || self.legality.checked.is_none();
        let (legal, limits) = if changed {
            (legal_names(&self.db.cards, &rules), copy_limits(&self.db.cards, &rules))
        } else {
            (self.legality.legal.clone(), self.legality.limits.clone())
        };
        self.legality = Arc::new(Legality { rules, legal, limits, checked: Some(Instant::now()) });
        self.legality.clone()
    }

    /// Cards whose own rules allow more than four copies.
    fn unlimited(&mut self) -> Result<Arc<HashSet<String>>, Error> {
        if let Some(found) = &self.unlimited {
            return Ok(found.clone());
        }
        let english = self.rules("en")?;
        let found: HashSet<String> = self.db.cards.values()
            .filter(|c| english.get(&c.id).is_some_and(|t| t.to_lowercase().contains("a deck can have")))
            .map(|c| name_key(&c.name))
            .collect();
        let found = Arc::new(found);
        self.unlimited = Some(found.clone());
        Ok(found)
    }

    fn type_lines(&mut self) -> Result<Arc<HashMap<i64, String>>, Error> {
        if let Some(found) = &self.type_lines {
            return Ok(found.clone());
        }
        let ids = self.db.cards.values().flat_map(|c| c.type_texts);
        let found = Arc::new(self.db.texts(ids, "en")?);
        self.type_lines = Some(found.clone());
        Ok(found)
    }

    fn collection_file(&self) -> PathBuf {
        self.data.join("collection.json")
    }

    fn counts(&self) -> (Counts, i64) {
        load_collection(&self.collection_file())
    }

    fn gained(&self, counts: &Counts) -> Counts {
        let (previous, _) = load_collection(&previous_path(&self.collection_file()));
        let mut gained = new_copies(counts, &real_copies(&self.db.cards, &previous));
        // Basic lands are unlimited, so more of them is not news.
        gained.retain(|i, _| self.db.cards.get(i).is_some_and(|c| c.rarity != "basic"));
        gained
    }

    pub fn call(&mut self, path: &str, lang: &str, body: Option<&Value>) -> Result<Value, Error> {
        let lang = if LANGS.iter().any(|(l, _)| *l == lang) { lang } else { "en" };
        let text = |key: &str| body.and_then(|b| b[key].as_str()).unwrap_or("").to_string();
        match path {
            "/api/summary" => Ok(self.summary()?),
            "/api/cards" => self.collection(lang),
            "/api/terms" => {
                let (colors, types) = self.db.terms(lang)?;
                let object = |pairs: Vec<(String, String)>| -> Map<String, Value> {
                    pairs.into_iter().map(|(k, v)| (k, v.into())).collect()
                };
                Ok(json!({"colors": object(colors), "types": object(types)}))
            }
            "/api/decks" => self.decks(lang),
            "/api/sets" => {
                let unlimited = self.unlimited()?;
                let (counts, _) = self.counts();
                Ok(Library::new(&self.db.cards, &counts, &unlimited).set_completion().into())
            }
            "/api/analyze" | "/api/compare" | "/api/plan" => {
                let body = body.filter(|b| b.is_object()).ok_or(Error::BadRequest)?;
                match path {
                    "/api/analyze" => self.analyze(&text("text"), lang),
                    "/api/compare" => self.compare([text("a"), text("b")], lang),
                    _ => self.plan(body["lists"].as_array().ok_or(Error::BadRequest)?, lang),
                }
            }
            _ => {
                if let Some(id) = path.strip_prefix("/api/card/") {
                    let id = id.parse().ok().filter(|i| self.db.cards.contains_key(i)).ok_or(Error::NotFound)?;
                    self.card(id, lang)
                } else if let Some(code) = path.strip_prefix("/api/set/") {
                    self.set_cards(code, lang)
                } else {
                    Err(Error::NotFound)
                }
            }
        }
    }

    fn summary(&mut self) -> Result<Value, Error> {
        let unlimited = self.unlimited()?;
        let account = self.account();
        let (counts, updated) = self.counts();
        let library = Library::new(&self.db.cards, &counts, &unlimited);
        Ok(json!({
            "updated": updated,
            "unique": library.owned.len(),
            "total": library.owned.values().sum::<i64>(),
            "log_found": account.found,
            "new": self.gained(&library.counts).values().sum::<i64>(),
            "since": load_collection(&previous_path(&self.collection_file())).1,
            "wildcards": account.wildcards,
            "gold": account.gold,
            "packs": account.packs,
            "gems": account.gems,
            "languages": LANGS.map(|(l, _)| l),
        }))
    }

    fn describe(&self, card: &Card, names: &HashMap<u32, String>) -> Map<String, Value> {
        let value = json!({
            "id": card.id, "name": names.get(&card.id).unwrap_or(&card.name), "english": card.name,
            "set": card.set, "number": card.number, "rarity": card.rarity, "colors": card.colors,
            "types": card.types, "cost": card.cost, "cmc": card.cmc,
        });
        match value {
            Value::Object(map) => map,
            _ => unreachable!(),
        }
    }

    fn formats_of(&self, card: &Card, legality: &Legality) -> Vec<String> {
        let key = name_key(&card.name);
        legality.legal.iter().filter(|(_, names)| names.contains(&key)).map(|(f, _)| f.clone()).collect()
    }

    fn card(&mut self, id: u32, lang: &str) -> Result<Value, Error> {
        let unlimited = self.unlimited()?;
        let names = self.localized(lang)?;
        let legality = self.legality();
        let (counts, _) = self.counts();
        let library = Library::new(&self.db.cards, &counts, &unlimited);
        let card = &self.db.cards[&id];
        let mut faces = Vec::new();
        for face in [id].iter().chain(&card.faces).filter_map(|i| self.db.cards.get(i)) {
            let ids = face.type_texts.iter().chain(&face.abilities).copied();
            let texts = self.db.texts(ids, lang)?;
            let found = |i: &i64| texts.get(i).filter(|t| !t.is_empty()).cloned();
            faces.push(json!({
                "name": names.get(&face.id).unwrap_or(&face.name),
                "type_line": face.type_texts.iter().filter_map(found).collect::<Vec<_>>().join(" — "),
                "rules": face.abilities.iter().filter_map(found).collect::<Vec<_>>(),
                "power": face.power, "toughness": face.toughness, "cost": face.cost,
            }));
        }
        let key = name_key(&card.name);
        let mut printings: Vec<(i64, &Card)> = library.printings.get(&key).into_iter().flatten()
            .filter(|c| c.primary)
            .map(|c| (library.counts.get(&c.id).copied().unwrap_or(0), *c))
            .collect();
        printings.sort_by(|a, b| (b.0, &a.1.set).cmp(&(a.0, &b.1.set)));
        let mut out = self.describe(card, &names);
        out.insert("faces".into(), faces.into());
        out.insert("formats".into(), self.formats_of(card, &legality).into());
        out.insert("owned".into(), library.have(&key).into());
        out.insert("cheapest".into(), library.cheapest(&key).map_or("", |c| c.rarity).into());
        out.insert("printings".into(), printings.iter().map(|(count, c)| json!({
            "id": c.id, "set": c.set, "number": c.number, "rarity": c.rarity, "count": count,
        })).collect::<Vec<_>>().into());
        Ok(out.into())
    }

    fn collection(&mut self, lang: &str) -> Result<Value, Error> {
        let unlimited = self.unlimited()?;
        let names = self.localized(lang)?;
        let rules = self.rules(lang)?;
        // Players also search in English.
        let english = if lang == "en" { Texts::default() } else { self.rules("en")? };
        let legality = self.legality();
        let (counts, _) = self.counts();
        let library = Library::new(&self.db.cards, &counts, &unlimited);
        let gained = self.gained(&library.counts);
        let empty = String::new();
        Ok(library.counts.iter().filter_map(|(id, qty)| {
            let card = self.db.cards.get(id)?;
            let mut out = self.describe(card, &names);
            out.insert("count".into(), (*qty).into());
            out.insert("owned".into(), library.have(&name_key(&card.name)).into());
            out.insert("text".into(), rules.get(id).unwrap_or(&empty).as_str().into());
            out.insert("text_en".into(), english.get(id).unwrap_or(&empty).as_str().into());
            out.insert("new".into(), gained.get(id).copied().unwrap_or(0).into());
            out.insert("formats".into(), self.formats_of(card, &legality).into());
            Some(Value::from(out))
        }).collect::<Vec<_>>().into())
    }

    /// Format id -> names of the cards that keep this list out of it.
    fn deck_legality(&self, wanted: &Wanted, library: &Library, names: &HashMap<u32, String>, legality: &Legality) -> Value {
        let result: Map<String, Value> = legality.legal.iter().map(|(format, allowed)| {
            let mut out = Vec::new();
            for (key, qty) in wanted {
                let Some(card) = library.cheapest(key) else { continue };
                let limit = legality.limits.get(format).and_then(|l| l.get(key)).copied()
                    .or_else(|| (!library.unlimited.contains(key) && card.rarity != "basic").then_some(4));
                let name = names.get(&card.id).unwrap_or(&card.name);
                if !allowed.contains(key) {
                    out.push(name.clone());
                } else if let Some(limit) = limit.filter(|l| *l != 0 && *qty > *l) {
                    out.push(format!("{name} (max {limit})"));
                }
            }
            out.sort();
            (format.clone(), out.into())
        }).collect();
        result.into()
    }

    fn short_row(&self, short: &Short, names: &HashMap<u32, String>) -> Map<String, Value> {
        let card = short.id.and_then(|i| self.db.cards.get(&i));
        let value = json!({
            "key": short.key, "id": short.id, "need": short.need, "have": short.have, "rarity": short.rarity,
            "name": card.map_or(&short.key, |c| names.get(&c.id).unwrap_or(&c.name)),
            "english": card.map_or(&short.key, |c| &c.name),
            "set": card.map_or("", |c| &c.set),
            "number": card.map_or("", |c| &c.number),
        });
        match value {
            Value::Object(map) => map,
            _ => unreachable!(),
        }
    }

    fn missing_value(&self, missing: &Missing, names: &HashMap<u32, String>) -> Value {
        let cards: Vec<Value> = missing.cards.iter().map(|c| self.short_row(c, names).into()).collect();
        json!({"cards": cards, "wildcards": missing.wildcards})
    }

    fn decks(&mut self, lang: &str) -> Result<Value, Error> {
        let unlimited = self.unlimited()?;
        let names = self.localized(lang)?;
        let english = self.rules("en")?;
        let type_lines = self.type_lines()?;
        let legality = self.legality();
        let account = self.account();
        let (counts, _) = self.counts();
        let library = Library::new(&self.db.cards, &counts, &unlimited);
        let cards = &self.db.cards;
        let mut result: Vec<(&str, Value)> = Vec::new();
        for deck in &account.decks {
            let main = deck.zones.get("MainDeck").cloned().unwrap_or_default();
            let wanted = library.wanted_from_zones(&deck.zones);
            let colors: HashSet<char> = main.keys().filter_map(|i| cards.get(i))
                .flat_map(|c| c.colors.iter().filter_map(|s| s.chars().next()))
                .collect();
            let mut rows: Vec<((bool, u32, String), Value)> = Vec::new();
            for (id, qty) in &main {
                let Some(card) = cards.get(id) else { continue };
                let faces: Vec<&Card> = card.faces.iter().filter_map(|f| cards.get(f)).collect();
                let is_land = |c: &Card| c.types.contains(&"land");
                let mut makes = HashSet::new();
                for land in [card].into_iter().chain(faces.iter().copied()).filter(|c| is_land(c)) {
                    let type_line = land.type_texts.iter()
                        .map(|t| type_lines.get(t).map_or("", String::as_str))
                        .collect::<Vec<_>>().join(" ");
                    makes.extend(mana_from(&land.name, english.get(&land.id).map_or("", String::as_str), &type_line));
                }
                let mut row = self.describe(card, &names);
                row.insert("count".into(), (*qty).into());
                row.insert("land_face".into(), (!is_land(card) && faces.iter().any(|f| is_land(f))).into());
                row.insert("produces".into(), wubrg(&makes).into());
                row.insert("owned".into(), library.have(&name_key(&card.name)).into());
                let name = names.get(id).unwrap_or(&card.name).clone();
                rows.push(((is_land(card), card.cmc, name), row.into()));
            }
            rows.sort_by(|a, b| a.0.cmp(&b.0));
            result.push((&deck.played, json!({
                "id": deck.id, "name": deck.name, "format": deck.format, "played": deck.played,
                "size": main.values().sum::<i64>(),
                "colors": WUBRG.chars().filter(|c| colors.contains(c)).map(String::from).collect::<Vec<_>>(),
                "missing": self.missing_value(&library.missing(&wanted), &names),
                "illegal": self.deck_legality(&wanted, &library, &names, &legality),
                "list": self.as_text(&deck.zones),
                "cards": rows.into_iter().map(|r| r.1).collect::<Vec<_>>(),
            })));
        }
        result.sort_by(|a, b| b.0.cmp(a.0));
        Ok(result.into_iter().map(|r| r.1).collect::<Vec<_>>().into())
    }

    /// The deck in Arena's import format, with every zone.
    fn as_text(&self, zones: &IndexMap<String, Counts>) -> String {
        let mut blocks = Vec::new();
        for (zone, header) in [("CommandZone", "Commander"), ("Companions", "Companion"),
                               ("MainDeck", "Deck"), ("Sideboard", "Sideboard")] {
            let lines: Vec<String> = zones.get(zone).into_iter().flatten()
                .filter_map(|(i, qty)| self.db.cards.get(i).map(|c| {
                    format!("{qty} {} ({}) {}", c.name.split(" //").next().unwrap_or(""), c.set, c.number)
                }))
                .collect();
            if !lines.is_empty() {
                blocks.push(format!("{header}\n{}", lines.join("\n")));
            }
        }
        blocks.join("\n\n") + "\n"
    }

    /// A list may be written in another language than the interface.
    fn parse(&mut self, library: &Library, text: &str, lang: &str) -> Result<(Wanted, Vec<String>), Error> {
        let mut tables = vec![self.localized(lang)?];
        let mut others = LANGS.iter().map(|(l, _)| *l).filter(|l| *l != "en" && *l != lang);
        loop {
            let borrowed: Vec<&HashMap<u32, String>> = tables.iter().map(|t| t.as_ref()).collect();
            let (wanted, unknown) = library.parse_decklist(text, &borrowed);
            match others.next() {
                Some(other) if !unknown.is_empty() => tables.push(self.localized(other)?),
                _ => return Ok((wanted, unknown)),
            }
        }
    }

    // The library borrows the cards while `parse` loads names, so it gets its own copy.
    fn own_cards(&self) -> IndexMap<u32, Card> {
        self.db.cards.clone()
    }

    fn analyze(&mut self, text: &str, lang: &str) -> Result<Value, Error> {
        let unlimited = self.unlimited()?;
        let names = self.localized(lang)?;
        let legality = self.legality();
        let cards = self.own_cards();
        let library = Library::new(&cards, &self.counts().0, &unlimited);
        let (wanted, unknown) = self.parse(&library, text, lang)?;
        Ok(json!({
            "total": wanted.values().sum::<i64>(),
            "unknown": unknown,
            "illegal": self.deck_legality(&wanted, &library, &names, &legality),
            "missing": self.missing_value(&library.missing(&wanted), &names),
        }))
    }

    fn compare(&mut self, lists: [String; 2], lang: &str) -> Result<Value, Error> {
        let unlimited = self.unlimited()?;
        let names = self.localized(lang)?;
        let cards = self.own_cards();
        let library = Library::new(&cards, &self.counts().0, &unlimited);
        let mut read = Vec::new();
        let mut unknown = Vec::new();
        for text in &lists {
            let (main, side) = Library::split_zones(text);
            let (main, lost_main) = self.parse(&library, &main, lang)?;
            let (side, lost_side) = self.parse(&library, &side, lang)?;
            unknown.extend(lost_main.into_iter().chain(lost_side));
            read.push([main, side]);
        }
        let mut out = Map::new();
        for (zone, name) in ["main", "side"].into_iter().enumerate() {
            let (a, b) = (&read[0][zone], &read[1][zone]);
            let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
            keys.sort();
            keys.dedup();
            let count = |w: &Wanted, k: &str| w.get(k).copied().unwrap_or(0);
            let rows: Vec<Value> = keys.iter().filter(|k| count(a, k) != count(b, k)).map(|key| {
                let card = library.cheapest(key);
                json!({
                    "key": key, "id": card.map(|c| c.id), "a": count(a, key), "b": count(b, key),
                    "have": library.have(key),
                    "name": card.map_or(key.as_str(), |c| names.get(&c.id).unwrap_or(&c.name)),
                })
            }).collect();
            let shared: i64 = a.iter().map(|(k, n)| (*n).min(count(b, k)).max(0)).sum();
            out.insert(name.into(), json!({"rows": rows, "shared": shared}));
        }
        unknown.truncate(20);
        out.insert("unknown".into(), unknown.into());
        let wildcards: Vec<Value> = read.into_iter().map(|[mut main, side]| {
            for (key, qty) in side {
                *main.entry(key).or_insert(0) += qty;
            }
            json!(library.missing(&main).wildcards)
        }).collect();
        out.insert("wildcards".into(), wildcards.into());
        Ok(out.into())
    }

    /// lists: [{name, text}] decks to build together.
    fn plan(&mut self, lists: &[Value], lang: &str) -> Result<Value, Error> {
        let unlimited = self.unlimited()?;
        let names = self.localized(lang)?;
        let cards = self.own_cards();
        let library = Library::new(&cards, &self.counts().0, &unlimited);
        let (mut targets, mut unknown) = (Vec::new(), Vec::new());
        for item in lists.iter().take(60).filter(|i| i.is_object()) {
            let name: String = item["name"].as_str().unwrap_or("").chars().take(80).collect();
            let (wanted, lost) = self.parse(&library, item["text"].as_str().unwrap_or(""), lang)?;
            unknown.extend(lost.iter().map(|line| format!("{name}: {line}")));
            targets.push((name, wanted));
        }
        let plan = library.plan(&targets, &self.account().wildcards);
        let mut combined: Vec<Value> = plan.combined.cards.iter().map(|c| {
            let mut row = self.short_row(c, &names);
            row.insert("decks".into(), plan.users.get(&c.key).cloned().unwrap_or_default().into());
            row.into()
        }).collect();
        // A card that several decks use is the safest one to craft.
        combined.sort_by_key(|row| std::cmp::Reverse(row["decks"].as_array().map_or(0, Vec::len)));
        unknown.truncate(20);
        Ok(json!({
            "closest": plan.closest.map(|(name, short)| json!({"name": name, "short": short})),
            "combined": {"cards": combined, "wildcards": plan.combined.wildcards},
            "order": plan.order.iter().map(|step| json!({
                "name": step.name,
                "wildcards": step.wildcards,
                "cards": step.cards.iter().map(|c| Value::from(self.short_row(c, &names))).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "unreachable": plan.unreachable,
            "left": plan.left,
            "unknown": unknown,
        }))
    }

    fn set_cards(&mut self, code: &str, lang: &str) -> Result<Value, Error> {
        let unlimited = self.unlimited()?;
        let names = self.localized(lang)?;
        let (counts, _) = self.counts();
        let library = Library::new(&self.db.cards, &counts, &unlimited);
        // "owned" counts every printing: that is what a deck can use.
        Ok(library.set_cards(code).into_iter().map(|c| {
            let mut row = self.describe(c, &names);
            row.insert("owned".into(), library.have(&name_key(&c.name)).into());
            Value::from(row)
        }).collect::<Vec<_>>().into())
    }

    /// What the scan program needs to recognise the collection, or None when
    /// your decks do not have enough four-ofs.
    pub fn scan_input(&mut self) -> Option<Value> {
        let account = self.account();
        let references = refs::reference_cards(&account.decks, &self.db.cards);
        let search = refs::search_ids(&references, &self.db.cards);
        if search.len() < 3 {
            return None;
        }
        let known: Vec<u32> = self.db.cards.keys().copied().collect();
        let references: Map<String, Value> =
            references.iter().map(|(id, (most, used))| (id.to_string(), json!([most, used]))).collect();
        Some(json!({"known": known, "search": search, "refs": references}))
    }

    /// Keep what a scan found. Returns {cards, copies, new}; new is null on the first scan.
    pub fn save_scan(&mut self, found: &Counts) -> Result<Value, Error> {
        let (before, _) = self.counts();
        let before = real_copies(&self.db.cards, &before);
        let counts = real_copies(&self.db.cards, found);
        save_collection(&self.collection_file(), &counts)?;
        let new = (!before.is_empty()).then(|| {
            new_copies(&counts, &before).iter()
                .filter(|(id, _)| self.db.cards.get(*id).is_some_and(|c| c.rarity != "basic"))
                .map(|(_, qty)| qty)
                .sum::<i64>()
        });
        Ok(json!({"cards": counts.len(), "copies": counts.values().sum::<i64>(), "new": new}))
    }

    /// Returns (file name, bytes).
    pub fn export(&mut self, kind: &str, lang: &str) -> Result<(String, Vec<u8>), Error> {
        if !["csv", "xlsx", "json", "txt"].contains(&kind) {
            return Err(Error::NotFound);
        }
        let unlimited = self.unlimited()?;
        let names = self.localized(lang)?;
        let (counts, _) = self.counts();
        let library = Library::new(&self.db.cards, &counts, &unlimited);
        let table = export::rows(&self.db.cards, &library.counts, &names);
        let bytes = match kind {
            "csv" => export::to_csv(&table, lang),
            "xlsx" => export::to_xlsx(&table, lang)?,
            "json" => export::to_json(&table),
            _ => export::to_arena_text(&table),
        };
        Ok((format!("collection.{kind}"), bytes))
    }
}
