"""The data behind every page, gathered from the database, the log and the scan."""
import shlex
import sys
from pathlib import Path

from . import arena_log, export, paths
from .cards import LANGS, CardDatabase, name_key
from .library import Library, load_collection

PROJECT = Path(__file__).resolve().parent.parent


def scan_command() -> str:
    if sys.platform == "win32":
        return f'cd "{PROJECT}"; python -m wildledger scan'
    return f"cd {shlex.quote(str(PROJECT))} && sudo python3 -m wildledger scan"


BASIC_TYPES = {"plains": "W", "island": "U", "swamp": "B", "mountain": "R", "forest": "G"}


def mana_from(name: str, rules: str) -> str:
    """Colours a land can produce, read from its English rules text."""
    found = {BASIC_TYPES[name.casefold()]} if name.casefold() in BASIC_TYPES else set()
    for line in rules.splitlines():
        if "Add " in line:
            after = line.split("Add ", 1)[1]
            found.update("WUBRG" if "any color" in after or "any one color" in after
                         else (c for c in "WUBRG" if "{%s}" % c in after))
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
        return {**self._describe(card_id, lang), "faces": faces,
                "owned": library.owned[name_key(card.name)],
                "cheapest": cheapest.rarity if cheapest else "",
                "printings": sorted(printings, key=lambda p: (-p["count"], p["set"]))}

    def _library(self):
        counts, updated = load_collection(self.data / "collection.json")
        return Library(self.db.cards, counts), updated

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
        account = arena_log.read_account(self.logs)
        return {"updated": updated, "unique": len(library.owned),
                "total": sum(library.owned.values()), "log_found": account["found"],
                "wildcards": account["wildcards"], "gold": account["gold"],
                "gems": account["gems"], "scan_command": scan_command(),
                "languages": list(LANGS)}

    def collection(self, lang: str) -> list:
        library, _ = self._library()
        rules = self.rules(lang)
        return [{**self._describe(i, lang), "count": qty, "text": rules.get(i, "")}
                for i, qty in library.counts.items() if i in self.db.cards]

    def decks(self, lang: str) -> list:
        library, _ = self._library()
        result = []
        for deck in arena_log.read_account(self.logs)["decks"]:
            main = deck["zones"].get("MainDeck", {})
            missing = self._with_names(library.missing(library.wanted_from_zones(deck["zones"])), lang)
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
                makes = "".join(mana_from(c.name, english.get(c.id, ""))
                                for c in [card, *faces] if "land" in c.types)
                cards.append({**self._describe(i, lang), "count": q, "land_face": land_face,
                              "produces": "".join(c for c in "WUBRG" if c in makes),
                              "owned": library.owned[name_key(card.name)]})
            result.append({"name": deck["name"], "format": deck["format"], "played": deck["played"],
                           "size": sum(main.values()), "colors": colors, "missing": missing,
                           "cards": sorted(cards, key=lambda c: ("land" in c["types"], c["cmc"], c["name"]))})
        return sorted(result, key=lambda d: d["played"], reverse=True)

    def analyze(self, text: str, lang: str) -> dict:
        library, _ = self._library()
        local = {} if lang == "en" else self.localized(lang)
        wanted, unknown = library.parse_decklist(text, local)
        return {"total": sum(wanted.values()), "unknown": unknown,
                "missing": self._with_names(library.missing(wanted), lang)}

    def terms(self, lang: str) -> dict:
        return self.db.terms(lang)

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
