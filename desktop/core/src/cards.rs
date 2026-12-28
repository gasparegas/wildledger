//! Card data, read from the SQLite database Arena ships with.
use crate::Error;
use indexmap::IndexMap;
use regex::{Captures, Regex};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags, Row};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub const LANGS: [(&str, &str); 8] = [
    ("en", "enUS"), ("it", "itIT"), ("fr", "frFR"), ("de", "deDE"),
    ("es", "esES"), ("pt", "ptBR"), ("ja", "jaJP"), ("ko", "koKR"),
];
const RARITIES: [&str; 6] = ["", "basic", "common", "uncommon", "rare", "mythic"];
pub const COLORS: [(&str, &str); 5] = [("1", "W"), ("2", "U"), ("3", "B"), ("4", "R"), ("5", "G")];
const TYPES: [(&str, &str); 8] = [
    ("1", "artifact"), ("2", "creature"), ("3", "enchantment"), ("4", "instant"),
    ("5", "land"), ("8", "planeswalker"), ("10", "sorcery"), ("14", "battle"),
];

/// 1 for basic up to 5 for mythic.
pub fn rarity_rank(rarity: &str) -> Option<i64> {
    RARITIES.iter().position(|r| *r == rarity && !r.is_empty()).map(|i| i as i64)
}

#[derive(Debug, Clone, Default)]
pub struct Card {
    pub id: u32,
    pub name: String,
    pub set: String,
    pub number: String,
    pub rarity: &'static str,
    pub colors: Vec<&'static str>,
    pub types: Vec<&'static str>,
    pub cost: String,
    pub cmc: u32,
    pub primary: bool,
    pub power: String,
    pub toughness: String,
    pub abilities: Vec<i64>,
    pub type_texts: [i64; 2],
    pub faces: Vec<u32>,
    pub title_id: i64,
    pub digital_set: String,
}

/// Match a card across printings: front face, without the rebalanced mark.
pub fn name_key(name: &str) -> String {
    let front = name.split(" //").next().unwrap_or("").trim();
    front.strip_prefix("A-").unwrap_or(front).to_lowercase()
}

static TAGS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").unwrap());
static SYMBOLS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{((?:o[^o{}]+)+)\}").unwrap());

fn parens(symbol: &str) -> &str {
    symbol.trim_matches(|c| c == '(' || c == ')')
}

/// Readable rules text: {oT} becomes {T}, markup and engine notes go.
pub fn clean(text: &str) -> String {
    if text.is_empty() || text.starts_with('#') {
        return String::new();
    }
    let text = TAGS.replace_all(text, "");
    SYMBOLS
        .replace_all(&text, |m: &Captures| {
            m[1].split('o').filter(|s| !s.is_empty()).map(|s| format!("{{{}}}", parens(s))).collect::<String>()
        })
        .into_owned()
}

/// Arena writes {1}{W}{B} as 'o1oWoB'.
pub fn parse_cost(text: &str) -> (String, u32) {
    let symbols: Vec<&str> = text.split('o').filter(|s| !s.is_empty()).map(parens).collect();
    let cmc = symbols
        .iter()
        .map(|s| match s.parse::<u32>() {
            Ok(n) => n,
            Err(_) => u32::from(*s != "X"),
        })
        .sum();
    (symbols.iter().map(|s| format!("{{{s}}}")).collect(), cmc)
}

/// The database has untyped columns: read any value as text or number.
fn text(row: &Row, i: usize) -> String {
    match row.get_ref(i) {
        Ok(ValueRef::Integer(n)) => n.to_string(),
        Ok(ValueRef::Real(n)) => n.to_string(),
        Ok(ValueRef::Text(t)) => String::from_utf8_lossy(t).into_owned(),
        _ => String::new(),
    }
}

fn number(row: &Row, i: usize) -> i64 {
    text(row, i).parse().unwrap_or(0)
}

fn listed(value: &str, table: &[(&str, &'static str)]) -> Vec<&'static str> {
    value.split(',').filter_map(|v| table.iter().find(|(k, _)| *k == v).map(|(_, n)| *n)).collect()
}

fn table_of(lang: &str) -> &'static str {
    LANGS.iter().find(|(l, _)| *l == lang).map_or("enUS", |(_, t)| t)
}

pub struct CardDatabase {
    path: PathBuf,
    pub cards: IndexMap<u32, Card>,
    names: HashMap<String, HashMap<i64, String>>,
}

impl CardDatabase {
    pub fn open(path: &Path) -> Result<Self, Error> {
        if !path.is_file() {
            return Err(Error::NotFound);
        }
        let mut db = CardDatabase { path: path.to_path_buf(), cards: IndexMap::new(), names: HashMap::new() };
        let english = db.read_names("en")?;
        let con = db.connect()?;
        let mut statement = con.prepare(
            "SELECT GrpId, TitleId, ExpansionCode, CollectorNumber, Rarity, Colors, Types, \
             OldSchoolManaText, IsPrimaryCard, Power, Toughness, AbilityIds, TypeTextId, \
             SubtypeTextId, LinkedFaceGrpIds, DigitalReleaseSet FROM Cards WHERE IsToken = 0",
        )?;
        let mut rows = statement.query([])?;
        let mut cards = IndexMap::new();
        while let Some(row) = rows.next()? {
            let id = number(row, 0) as u32;
            let title_id = number(row, 1);
            let Some(name) = english.get(&title_id).filter(|n| !n.is_empty()) else { continue };
            let (cost, cmc) = parse_cost(&text(row, 7));
            cards.insert(id, Card {
                id,
                name: name.clone(),
                set: text(row, 2),
                number: text(row, 3),
                rarity: RARITIES.get(number(row, 4) as usize).copied().unwrap_or(""),
                colors: listed(&text(row, 5), &COLORS),
                types: listed(&text(row, 6), &TYPES),
                cost,
                cmc,
                primary: number(row, 8) != 0,
                power: text(row, 9),
                toughness: text(row, 10),
                abilities: text(row, 11).split(',')
                    .filter_map(|a| a.split(':').nth(1).and_then(|n| n.parse().ok()))
                    .collect(),
                type_texts: [number(row, 12), number(row, 13)],
                faces: text(row, 14).split(',').filter_map(|f| f.parse().ok()).collect(),
                title_id,
                digital_set: text(row, 15),
            });
        }
        drop(rows);
        drop(statement);
        db.cards = cards;
        Ok(db)
    }

    fn connect(&self) -> Result<Connection, Error> {
        Ok(Connection::open_with_flags(&self.path, OpenFlags::SQLITE_OPEN_READ_ONLY)?)
    }

    fn read_names(&self, lang: &str) -> Result<HashMap<i64, String>, Error> {
        let con = self.connect()?;
        // Lowest "Formatted" variant last, so that it wins.
        let mut statement = con.prepare(&format!(
            "SELECT LocId, Loc FROM Localizations_{} WHERE LocId IN (SELECT TitleId FROM Cards) \
             ORDER BY Formatted DESC",
            table_of(lang)
        ))?;
        let mut rows = statement.query([])?;
        let mut names = HashMap::new();
        while let Some(row) = rows.next()? {
            names.insert(number(row, 0), TAGS.replace_all(&text(row, 1), "").into_owned());
        }
        Ok(names)
    }

    /// TitleId -> card name in the given language.
    pub fn names(&mut self, lang: &str) -> Result<&HashMap<i64, String>, Error> {
        if !self.names.contains_key(lang) {
            let names = self.read_names(lang)?;
            self.names.insert(lang.to_string(), names);
        }
        Ok(&self.names[lang])
    }

    /// Text id -> cleaned text in the given language.
    pub fn texts(&self, ids: impl IntoIterator<Item = i64>, lang: &str) -> Result<HashMap<i64, String>, Error> {
        let ids: HashSet<i64> = ids.into_iter().filter(|i| *i != 0).collect();
        // Numbers only, so they can be written into the query.
        let wanted = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        let con = self.connect()?;
        let mut statement = con.prepare(&format!(
            "SELECT LocId, Loc FROM Localizations_{} WHERE LocId IN ({wanted}) ORDER BY Formatted DESC",
            table_of(lang)
        ))?;
        let mut rows = statement.query([])?;
        let mut texts = HashMap::new();
        while let Some(row) = rows.next()? {
            texts.insert(number(row, 0), clean(&text(row, 1)));
        }
        Ok(texts)
    }

    /// GrpId -> the whole rules text, for searching.
    pub fn all_rules(&self, lang: &str) -> Result<HashMap<u32, String>, Error> {
        let texts = self.texts(self.cards.values().flat_map(|c| c.abilities.iter().copied()), lang)?;
        Ok(self.cards.values().map(|c| {
            let lines: Vec<&str> = c.abilities.iter()
                .filter_map(|i| texts.get(i).map(String::as_str))
                .filter(|t| !t.is_empty())
                .collect();
            (c.id, lines.join("\n"))
        }).collect())
    }

    /// Official names of colours and card types, as (code, name) pairs.
    #[allow(clippy::type_complexity)]
    pub fn terms(&self, lang: &str) -> Result<(Vec<(String, String)>, Vec<(String, String)>), Error> {
        let con = self.connect()?;
        let mut statement = con.prepare(&format!(
            "SELECT e.Type, e.Value, l.Loc FROM Enums e JOIN Localizations_{} l ON l.LocId = e.LocId \
             WHERE e.Type IN ('CardColor', 'CardType') ORDER BY l.Formatted DESC",
            table_of(lang)
        ))?;
        let mut rows = statement.query([])?;
        let mut found = HashMap::new();
        while let Some(row) = rows.next()? {
            found.insert((text(row, 0), text(row, 1)), TAGS.replace_all(&text(row, 2), "").into_owned());
        }
        let named = |kind: &str, value: &str, fallback: &str| {
            found.get(&(kind.to_string(), value.to_string())).cloned().unwrap_or_else(|| fallback.to_string())
        };
        let colors = [("0", "C")].iter().chain(COLORS.iter())
            .map(|(n, letter)| (letter.to_string(), named("CardColor", n, letter)))
            .collect();
        let types = TYPES.iter().map(|(n, name)| (name.to_string(), named("CardType", n, name))).collect();
        Ok((colors, types))
    }

    /// GrpId -> card name in the given language, tokens included.
    pub fn localized(&mut self, lang: &str) -> Result<HashMap<u32, String>, Error> {
        self.names(lang)?;
        let names = &self.names[lang];
        let con = self.connect()?;
        let mut statement = con.prepare("SELECT GrpId, TitleId FROM Cards")?;
        let mut rows = statement.query([])?;
        let mut out = HashMap::new();
        while let Some(row) = rows.next()? {
            if let Some(name) = names.get(&number(row, 1)) {
                out.insert(number(row, 0) as u32, name.clone());
            }
        }
        Ok(out)
    }
}
