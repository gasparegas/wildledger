"""Card data, read from the SQLite database Arena ships with."""
import re
import sqlite3
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path

LANGS = {"en": "enUS", "it": "itIT", "fr": "frFR", "de": "deDE",
         "es": "esES", "pt": "ptBR", "ja": "jaJP", "ko": "koKR"}
RARITIES = {1: "basic", 2: "common", 3: "uncommon", 4: "rare", 5: "mythic"}
RARITY_ORDER = {name: rank for rank, name in RARITIES.items()}
COLORS = {"1": "W", "2": "U", "3": "B", "4": "R", "5": "G"}
TYPES = {"1": "artifact", "2": "creature", "3": "enchantment", "4": "instant",
         "5": "land", "8": "planeswalker", "10": "sorcery", "14": "battle"}


@dataclass(frozen=True)
class Card:
    id: int
    name: str
    set: str
    number: str
    rarity: str
    colors: tuple = ()
    types: tuple = ()
    cost: str = ""
    cmc: int = 0
    primary: bool = True
    power: str = ""
    toughness: str = ""
    abilities: tuple = ()  # text ids of the rules text, in order
    type_texts: tuple = ()  # text ids of the type and subtype
    faces: tuple = ()  # ids of the other faces
    title_id: int = 0
    digital_set: str = ""  # set an Arena-only printing was released with


@lru_cache(maxsize=65536)
def name_key(name: str) -> str:
    """Match a card across printings: front face, without the rebalanced mark."""
    front = name.split(" //")[0].strip()
    return (front[2:] if front.startswith("A-") else front).casefold()


def clean(text: str) -> str:
    """Readable rules text: {oT} becomes {T}, markup and engine notes go."""
    if not text or text.startswith("#"):
        return ""
    text = re.sub(r"<[^>]+>", "", text)
    return re.sub(r"\{((?:o[^o{}]+)+)\}",
                  lambda m: "".join("{%s}" % s.strip("()") for s in m.group(1).split("o") if s), text)


def parse_cost(text: str) -> tuple:
    """Arena writes {1}{W}{B} as 'o1oWoB'."""
    symbols = [s.strip("()") for s in (text or "").split("o") if s]
    cmc = sum(int(s) if s.isdigit() else 0 if s == "X" else 1 for s in symbols)
    return "".join("{%s}" % s for s in symbols), cmc


class CardDatabase:
    def __init__(self, path: Path):
        self.path = Path(path)
        self.cards = self._load()
        self._names = {}

    def _connect(self):
        return sqlite3.connect(self.path.resolve().as_uri() + "?mode=ro", uri=True)

    def _load(self) -> dict:
        english = self.names("en", cache=False)
        con = self._connect()
        try:
            rows = con.execute(
                "SELECT GrpId, TitleId, ExpansionCode, CollectorNumber, Rarity, "
                "Colors, Types, OldSchoolManaText, IsPrimaryCard, Power, Toughness, "
                "AbilityIds, TypeTextId, SubtypeTextId, LinkedFaceGrpIds, DigitalReleaseSet "
                "FROM Cards WHERE IsToken = 0").fetchall()
        finally:
            con.close()
        cards = {}
        for (grp, title, code, number, rarity, colors, types, mana, primary, power,
             toughness, abilities, type_text, subtype_text, faces, digital) in rows:
            name = english.get(title)
            if not name:
                continue
            cost, cmc = parse_cost(mana)
            cards[grp] = Card(
                grp, name, code or "", number or "", RARITIES.get(rarity, ""),
                tuple(COLORS[c] for c in (colors or "").split(",") if c in COLORS),
                tuple(TYPES[t] for t in (types or "").split(",") if t in TYPES),
                cost, cmc, bool(primary), power or "", toughness or "",
                tuple(int(a.split(":")[1]) for a in (abilities or "").split(",") if ":" in a),
                (type_text or 0, subtype_text or 0),
                tuple(int(f) for f in str(faces or "").split(",") if f.isdigit()),
                title, digital or "")
        return cards

    def names(self, lang: str, cache: bool = True) -> dict:
        """TitleId -> card name in the given language."""
        if cache and lang in self._names:
            return self._names[lang]
        con = self._connect()
        try:
            # Lowest "Formatted" variant last, so that it wins.
            rows = con.execute(
                f"SELECT LocId, Loc FROM Localizations_{LANGS[lang]} "
                "WHERE LocId IN (SELECT TitleId FROM Cards) ORDER BY Formatted DESC")
            names = {loc_id: re.sub(r"<[^>]+>", "", text) for loc_id, text in rows}
        finally:
            con.close()
        if cache:
            self._names[lang] = names
        return names

    def texts(self, ids, lang: str) -> dict:
        """Text id -> cleaned text in the given language."""
        ids = [i for i in set(ids) if i]
        con = self._connect()
        try:
            rows = con.execute(
                f"SELECT LocId, Loc FROM Localizations_{LANGS[lang]} WHERE LocId IN "
                f"({','.join('?' * len(ids))}) ORDER BY Formatted DESC", ids).fetchall()
        finally:
            con.close()
        return {loc_id: clean(text) for loc_id, text in rows}

    def all_rules(self, lang: str) -> dict:
        """GrpId -> the whole rules text, for searching."""
        texts = self.texts([i for c in self.cards.values() for i in c.abilities], lang)
        return {c.id: "\n".join(filter(None, (texts.get(i) for i in c.abilities)))
                for c in self.cards.values()}

    def terms(self, lang: str) -> dict:
        """Official names of colours and card types, as Arena writes them."""
        con = self._connect()
        try:
            rows = con.execute(
                f"SELECT e.Type, e.Value, l.Loc FROM Enums e JOIN Localizations_{LANGS[lang]} l "
                "ON l.LocId = e.LocId WHERE e.Type IN ('CardColor', 'CardType') "
                "ORDER BY l.Formatted DESC").fetchall()
        finally:
            con.close()
        found = {(kind, str(value)): re.sub(r"<[^>]+>", "", text) for kind, value, text in rows}
        return {"colors": {letter: found.get(("CardColor", n), letter)
                           for n, letter in [("0", "C"), *COLORS.items()]},
                "types": {name: found.get(("CardType", n), name) for n, name in TYPES.items()}}

    def localized(self, lang: str) -> dict:
        """GrpId -> card name in the given language."""
        names = self.names(lang)
        con = self._connect()
        try:
            rows = con.execute("SELECT GrpId, TitleId FROM Cards").fetchall()
        finally:
            con.close()
        return {grp: names[title] for grp, title in rows if title in names}
