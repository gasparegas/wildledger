"""The data behind every page, gathered from the database, the log and the scan."""
import os
import shlex
from collections import Counter
import sys
import time
from pathlib import Path

from . import arena_log, export, paths
from .cards import LANGS, CardDatabase, name_key
from .formats import copy_limits, legal_names, read_formats
from .library import PLAYSET, Library, load_collection, new_copies, previous_path, real_copies

PROJECT = Path(__file__).resolve().parent.parent


def scan_command() -> str:
    if sys.platform == "win32":
        # Two lines work in both cmd and PowerShell; "&&" and ";" each fail in one.
        return f'cd "{PROJECT}"\npy -3 -B -m wildledger scan'
    # sudo drops the environment, so custom folders have to be named again.
    kept = "".join(f"{name}={shlex.quote(os.environ[name])} "
                   for name in ("ARENA_DIR", "WILDLEDGER_HOME") if os.environ.get(name))
    return f"cd {shlex.quote(str(PROJECT))} && sudo {kept}python3 -B -m wildledger scan"


BASIC_TYPES = {"plains": "W", "island": "U", "swamp": "B", "mountain": "R", "forest": "G"}


def mana_from(name: str, rules: str, type_line: str = "") -> str:
    """Colours a land can produce or fetch, from its English name, types and text."""
    words = f"{name} {type_line}".casefold().split()
    found = {color for basic, color in BASIC_TYPES.items() if basic in words}
    for line in rules.splitlines():
        if "add " in line.casefold():
            after = line[line.casefold().index("add ") + 4:]
            any_color = any(p in after for p in ("any color", "any one color", "chosen color", "any type"))
            found.update("WUBRG" if any_color else (c for c in "WUBRG" if "{%s}" % c in after))
        if "Search your library for" in line:
            after = line.split("Search your library for", 1)[1].split(" card", 1)[0].casefold()
            found.update(c for basic, c in BASIC_TYPES.items() if basic in after)
            if after.strip().endswith("basic land"):
                found.update("WUBRG")
    return "".join(c for c in "WUBRG" if c in found)


class App:
    def __init__(self, database: CardDatabase = None, logs: Path = None, data: Path = None):
        self.db = database or CardDatabase(paths.card_database())
        self.logs = logs or paths.log_dir()
        self.data = data or paths.data_dir()
        self._local = {}
        self._rules = {}

    def localized(self, lang: str) -> dict:
        if lang not in self._local:
            self._local[lang] = self.db.localized(lang)
        return self._local[lang]

    def rules(self, lang: str) -> dict:
        if lang not in self._rules:
            self._rules[lang] = self.db.all_rules(lang)
        return self._rules[lang]

    def card(self, card_id: int, lang: str) -> dict:
        """Everything about one card, including its other faces and printings."""
        library, _ = self._library()
        card = self.db.cards[card_id]
        faces = []
        for face_id in (card_id, *card.faces):
            face = self.db.cards.get(face_id)
            if not face:
                continue
            texts = self.db.texts([*face.type_texts, *face.abilities], lang)
            faces.append({"name": self.localized(lang).get(face.id, face.name),
                          "type_line": " — ".join(filter(None, (texts.get(i) for i in face.type_texts))),
                          "rules": [texts[i] for i in face.abilities if texts.get(i)],
                          "power": face.power, "toughness": face.toughness, "cost": face.cost})
        printings = [{"id": c.id, "set": c.set, "number": c.number, "rarity": c.rarity,
                      "count": library.counts.get(c.id, 0)}
                     for c in library.printings.get(name_key(card.name), []) if c.primary]
        cheapest = library.cheapest(name_key(card.name))
        return {**self._describe(card_id, lang), "faces": faces, "formats": self._formats_of(card_id, self.legality()),
                "owned": library.owned[name_key(card.name)],
                "cheapest": cheapest.rarity if cheapest else "",
                "printings": sorted(printings, key=lambda p: (-p["count"], p["set"]))}

    def _log_stamp(self) -> tuple:
        stamp = []
        for name in arena_log.LOG_NAMES:
            path = self.logs / name
            stat = path.stat() if path.exists() else None
            stamp.append((stat.st_mtime_ns, stat.st_size) if stat else None)
        return tuple(stamp)

    def account(self) -> dict:
        """What the log says, parsed again only when the log changes."""
        stamp = self._log_stamp()
        if getattr(self, "_account_stamp", None) != stamp:
            self._account, self._account_stamp = arena_log.read_account(self.logs), stamp
        return self._account

    def legality(self) -> dict:
        """Format id -> legal name keys.

        Arena writes to its log all the time, so look for new format rules at
        most once a minute and rebuild only if they differ.
        """
        now = time.monotonic()
        if getattr(self, "_legal_until", 0) < now:
            rules = read_formats(self.logs, self.data / "formats.json")
            if getattr(self, "_format_rules", None) != rules:
                self._legal = legal_names(self.db.cards, rules)
                self._limits = copy_limits(self.db.cards, rules)
                self._format_rules = rules
            self._legal_until = now + 60
        return self._legal

    def _formats_of(self, card_id: int, legal: dict) -> list:
        key = name_key(self.db.cards[card_id].name)
        return [f for f, names in legal.items() if key in names]

    def type_line(self, card) -> str:
        """English types of a card, loaded once for every card."""
        if getattr(self, "_type_lines", None) is None:
            self._type_lines = self.db.texts(
                [t for c in self.db.cards.values() for t in c.type_texts], "en")
        return " ".join(self._type_lines.get(t, "") for t in card.type_texts)

    def _deck_legality(self, wanted: dict, library: Library, lang: str) -> dict:
        """Format id -> names of the cards that keep this list out of it."""
        result = {}
        for fmt, names in self.legality().items():
            out = []
            for key in wanted:
                card = library.cheapest(key)
                limit = self._limits[fmt].get(key)
                if limit is None and key not in library.unlimited and card and card.rarity != "basic":
                    limit = PLAYSET
                if card and key not in names:
                    out.append(self._describe(card.id, lang)["name"])
                elif card and limit and wanted[key] > limit:
                    out.append(f"{self._describe(card.id, lang)['name']} (max {limit})")
            result[fmt] = sorted(out)
        return result

    def unlimited(self) -> frozenset:
        """Cards whose own rules allow more than four copies."""
        if getattr(self, "_unlimited", None) is None:
            english = self.rules("en")
            self._unlimited = frozenset(
                name_key(c.name) for i, c in self.db.cards.items()
                if "a deck can have" in english.get(i, "").casefold())
        return self._unlimited

    def _library(self):
        counts, updated = load_collection(self.data / "collection.json")
        return Library(self.db.cards, counts, self.unlimited()), updated

    def _gained(self, counts: dict) -> dict:
        previous, _ = load_collection(previous_path(self.data / "collection.json"))
        gained = new_copies(counts, real_copies(self.db.cards, previous))
        # Basic lands are unlimited, so more of them is not news.
        return {i: q for i, q in gained.items() if self.db.cards[i].rarity != "basic"}

    def _describe(self, card_id: int, lang: str) -> dict:
        card = self.db.cards[card_id]
        return {"id": card.id, "name": self.localized(lang).get(card.id, card.name),
                "english": card.name, "set": card.set, "number": card.number,
                "rarity": card.rarity, "colors": card.colors, "types": card.types,
                "cost": card.cost, "cmc": card.cmc}

    def _with_names(self, missing: dict, lang: str) -> dict:
        for row in missing["cards"]:
            card = self._describe(row["id"], lang) if row["id"] else {}
            row.update(name=card.get("name", row["key"]), english=card.get("english", row["key"]),
                       set=card.get("set", ""), number=card.get("number", ""))
        return missing

    def summary(self) -> dict:
        library, updated = self._library()
        account = self.account()
        return {"updated": updated, "unique": len(library.owned),
                "total": sum(library.owned.values()), "log_found": account["found"],
                "new": sum(self._gained(library.counts).values()),
                "since": load_collection(previous_path(self.data / "collection.json"))[1],
                "wildcards": account["wildcards"], "gold": account["gold"], "packs": account["packs"],
                "gems": account["gems"], "scan_command": scan_command(),
                "languages": list(LANGS)}

    def collection(self, lang: str) -> list:
        library, _ = self._library()
        rules = self.rules(lang)
        english = self.rules("en") if lang != "en" else {}  # players also search in English
        gained = self._gained(library.counts)
        legal = self.legality()
        return [{**self._describe(i, lang), "count": qty,
                 "owned": library.owned[name_key(self.db.cards[i].name)], "text": rules.get(i, ""), "text_en": english.get(i, ""),
                 "new": gained.get(i, 0), "formats": self._formats_of(i, legal)}
                for i, qty in library.counts.items() if i in self.db.cards]

    def decks(self, lang: str) -> list:
        library, _ = self._library()
        result = []
        for deck in self.account()["decks"]:
            main = deck["zones"].get("MainDeck", {})
            wanted = library.wanted_from_zones(deck["zones"])
            illegal = self._deck_legality(wanted, library, lang)
            missing = self._with_names(library.missing(wanted), lang)
            colors = sorted({c for i in main if i in self.db.cards
                             for c in self.db.cards[i].colors}, key="WUBRG".index)
            english = self.rules("en")
            cards = []
            for i, q in main.items():
                if i not in self.db.cards:
                    continue
                card = self.db.cards[i]
                faces = [self.db.cards[f] for f in card.faces if f in self.db.cards]
                land_face = "land" not in card.types and any("land" in f.types for f in faces)
                lands = [c for c in [card, *faces] if "land" in c.types]
                makes = "".join(mana_from(c.name, english.get(c.id, ""), self.type_line(c))
                                for c in lands)
                cards.append({**self._describe(i, lang), "count": q, "land_face": land_face,
                              "produces": "".join(c for c in "WUBRG" if c in makes),
                              "owned": library.owned[name_key(card.name)]})
            result.append({"id": deck["id"], "name": deck["name"], "format": deck["format"], "played": deck["played"],
                           "size": sum(main.values()), "colors": colors, "missing": missing, "illegal": illegal,
                           "list": self._as_text(deck["zones"]),
                           "cards": sorted(cards, key=lambda c: ("land" in c["types"], c["cmc"], c["name"]))})
        return sorted(result, key=lambda d: d["played"], reverse=True)

    def _as_text(self, zones: dict) -> str:
        """The deck in Arena's import format, with every zone."""
        blocks = []
        for zone, header in (("CommandZone", "Commander"), ("Companions", "Companion"),
                             ("MainDeck", "Deck"), ("Sideboard", "Sideboard")):
            lines = [f"{qty} {card.name.split(' //')[0]} ({card.set}) {card.number}"
                     for i, qty in zones.get(zone, {}).items() if (card := self.db.cards.get(i))]
            if lines:
                blocks.append("\n".join([header, *lines]))
        return "\n\n".join(blocks) + "\n"

    def _parse(self, library: Library, text: str, lang: str) -> tuple:
        # A list may be written in another language than the interface.
        tables = [self.localized(lang)]
        wanted, unknown = library.parse_decklist(text, *tables)
        for other in LANGS:
            if not unknown:
                break
            if other not in ("en", lang):
                tables.append(self.localized(other))
                wanted, unknown = library.parse_decklist(text, *tables)
        return wanted, unknown

    def plan(self, lists: list, lang: str) -> dict:
        """lists: [{name, text}] decks to build together."""
        library, _ = self._library()
        targets, unknown = [], []
        for item in lists[:60]:
            if isinstance(item, dict):
                name = str(item.get("name", ""))[:80]
                wanted, lost = self._parse(library, str(item.get("text", "")), lang)
                targets.append((name, wanted))
                unknown += [f"{name}: {line}" for line in lost]
        wildcards = self.account()["wildcards"]
        result = library.plan(targets, wildcards)
        result["combined"] = self._with_names(result["combined"], lang)
        for row in result["combined"]["cards"]:
            row["decks"] = result["users"].get(row["key"], [])
        # A card that several decks use is the safest one to craft.
        result["combined"]["cards"].sort(key=lambda row: -len(row["decks"]))
        for step in result["order"]:
            self._with_names(step, lang)
        del result["users"]
        result["unknown"] = unknown[:20]
        return result

    def analyze(self, text: str, lang: str) -> dict:
        library, _ = self._library()
        wanted, unknown = self._parse(library, text, lang)
        return {"total": sum(wanted.values()), "unknown": unknown,
                "illegal": self._deck_legality(wanted, library, lang),
                "missing": self._with_names(library.missing(wanted), lang)}

    def compare(self, first: str, second: str, lang: str) -> dict:
        library, _ = self._library()
        lists, unknown = [], []
        for text in (first, second):
            zones = []
            for part in library.split_zones(text):
                wanted, lost = self._parse(library, part, lang)
                zones.append(wanted)
                unknown += lost
            lists.append(zones)
        result = library.compare(*lists)
        for zone in result.values():
            for row in zone["rows"]:
                row["name"] = self._describe(row["id"], lang)["name"] if row["id"] else row["key"]
        result["unknown"] = unknown[:20]
        result["wildcards"] = [library.missing(dict(Counter(main) + Counter(side)))["wildcards"]
                               for main, side in lists]
        return result

    def terms(self, lang: str) -> dict:
        return self.db.terms(lang)

    def set_cards(self, code: str, lang: str) -> list:
        """"owned" counts every printing: that is what a deck can use."""
        library, _ = self._library()
        return [{**self._describe(c.id, lang), "owned": library.owned[name_key(c.name)]}
                for c in library.set_cards(code)]

    def sets(self) -> list:
        library, _ = self._library()
        return library.set_completion()

    def export(self, kind: str, lang: str) -> tuple:
        """Returns (file name, content type, bytes)."""
        library, _ = self._library()
        table = export.rows(self.db.cards, library.counts, self.localized(lang))
        makers = {
            "csv": ("text/csv", lambda: export.to_csv(table, lang)),
            "xlsx": ("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                     lambda: export.to_xlsx(table, lang)),
            "json": ("application/json", lambda: export.to_json(table)),
            "txt": ("text/plain; charset=utf-8", lambda: export.to_arena_text(table)),
        }
        content_type, make = makers[kind]
        return f"collection.{kind}", content_type, make()
