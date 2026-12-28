"""What you own, what a deck still needs, how complete each set is."""
import json
import re
import time
from collections import Counter
from pathlib import Path

from .cards import RARITY_ORDER, name_key

PLAYSET = 4
BASICS = {"plains", "island", "swamp", "mountain", "forest", "wastes"}
# count, name, then optional "(SET) 12", "[SET]" and foil marks
DECK_LINE = re.compile(
    r"^\s*(\d+)x?\s+(.+?)(?:\s+(?:\([A-Za-z0-9_-]+\)(?:\s+[^\s*]+)?|\[[A-Za-z0-9_-]+\]))?(?:\s+\*\w+\*)*\s*$")
MOST_COPIES = 999
# Section titles as Arena and deck sites write them, in Arena's languages.
SIDE_HEADERS = {"sideboard", "riserva", "réserve", "reserva", "banquillo", "サイドボード", "사이드보드"}
MAIN_HEADERS = {"deck", "mazzo", "commander", "comandante", "companion", "compagno",
                "commandant", "compagnon", "kommandeur", "gefährte", "mazo", "compañero",
                "baralho", "companheiro", "デッキ", "統率者", "相棒", "덱", "커맨더", "단짝"}
# Arena starts an exported list with "About" and "Name <deck name>".
ABOUT_HEADERS = {"about", "informazioni", "à propos", "über", "acerca de", "sobre", "詳細", "정보"}
NAME_LINE = re.compile(r"^(name|nome|nom|nombre|名前|이름)\s", re.IGNORECASE)


def previous_path(path: Path) -> Path:
    return path.with_name(path.stem + "-previous.json")


def save_collection(path: Path, counts: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    # Keep the last *different* collection, to show what is new.
    old, _ = load_collection(path)
    if old and old != counts:
        previous_path(path).write_bytes(path.read_bytes())
    body = {"updated": int(time.time()), "cards": {str(k): v for k, v in counts.items()}}
    temporary = path.with_suffix(".tmp")
    temporary.write_text(json.dumps(body), encoding="utf-8")
    temporary.replace(path)


def load_collection(path: Path) -> tuple:
    if not path.exists():
        return {}, 0
    body = json.loads(path.read_text(encoding="utf-8"))
    return {int(k): v for k, v in body["cards"].items()}, body.get("updated", 0)


def real_copies(cards: dict, counts: dict) -> dict:
    """Drop the shadow copies of old rebalanced cards.

    For an "A-" record that is not a card of its own, Arena's memory repeats
    the quantity of the original, which would count those cards twice.
    """
    return {i: q for i, q in counts.items()
            if not (i in cards and cards[i].name.startswith("A-") and not cards[i].primary)}


def new_copies(current: dict, previous: dict) -> dict:
    """Card id -> copies gained. Empty on the first scan."""
    if not previous:
        return {}
    return {i: q - previous.get(i, 0) for i, q in current.items() if q > previous.get(i, 0)}


class Library:
    def __init__(self, cards: dict, counts: dict):
        counts = real_copies(cards, counts)
        self.cards = cards
        self.counts = counts
        self.owned = Counter()
        for card_id, qty in counts.items():
            if card_id in cards:
                self.owned[name_key(cards[card_id].name)] += qty
        self.printings = {}
        for card in cards.values():
            self.printings.setdefault(name_key(card.name), []).append(card)

    def cheapest(self, key: str):
        """The printing that costs the lowest wildcard."""
        options = [c for c in self.printings.get(key, []) if c.rarity]
        # A split card's halves are records too; only the whole card is primary.
        return min(options, key=lambda c: (not c.primary, RARITY_ORDER[c.rarity], -c.id)) if options else None

    def missing(self, wanted: dict) -> dict:
        """wanted: name key -> copies. Returns the cards short and wildcard totals."""
        cards, wildcards = [], Counter()
        for key, qty in wanted.items():
            if key in BASICS:
                continue
            short = qty - min(self.owned[key], qty)
            if not short:
                continue
            card = self.cheapest(key)
            rarity = card.rarity if card else "unknown"
            if rarity == "basic":
                continue
            wildcards[rarity] += short
            cards.append({"key": key, "id": card.id if card else None,
                          "need": short, "have": self.owned[key], "rarity": rarity})
        cards.sort(key=lambda c: (-RARITY_ORDER.get(c["rarity"], 9), c["key"]))
        return {"cards": cards, "wildcards": dict(wildcards)}

    def wanted_from_zones(self, zones: dict) -> dict:
        wanted = Counter()
        for counts in zones.values():
            for card_id, qty in counts.items():
                card = self.cards.get(int(card_id))
                if card:
                    wanted[name_key(card.name)] += qty
        return dict(wanted)

    def parse_decklist(self, text: str, *localized: dict) -> tuple:
        """Read an Arena-style list. Returns (wanted, lines not understood)."""
        by_local = {name_key(n): name_key(self.cards[i].name)
                    for names in localized for i, n in (names or {}).items() if i in self.cards}
        wanted, unknown, about = Counter(), [], False
        for line in text.replace("\u2019", "'").splitlines():
            bare = line.strip().casefold().rstrip(":")
            if bare in ABOUT_HEADERS:
                about = True
                continue
            if bare in SIDE_HEADERS or bare in MAIN_HEADERS:
                about = False
            if not bare or bare in SIDE_HEADERS or bare in MAIN_HEADERS or (about and NAME_LINE.match(bare)):
                continue
            match = DECK_LINE.match(line)
            key = name_key(match.group(2)) if match else ""
            if key not in self.printings and key not in BASICS:
                key = by_local.get(key, "")
            if not key:
                unknown.append(line.strip())
                continue
            digits = match.group(1).lstrip("0")[:6] or "0"
            wanted[key] = min(wanted[key] + int(digits), MOST_COPIES)
        return dict(wanted), unknown

    def set_completion(self) -> list:
        sets = {}
        for card in self.cards.values():
            if not card.primary or card.rarity in ("", "basic") or not card.set:
                continue
            row = sets.setdefault(card.set, {}).setdefault(card.rarity, [0, 0, 0])
            row[0] += min(self.counts.get(card.id, 0), PLAYSET)
            row[1] += PLAYSET
            row[2] = max(row[2], card.id)
        result = []
        for code, rows in sets.items():
            have = sum(r[0] for r in rows.values())
            total = sum(r[1] for r in rows.values())
            result.append({"set": code, "have": have, "total": total,
                           "newest": max(r[2] for r in rows.values()),
                           "rarities": {k: r[:2] for k, r in rows.items()}})
        # Sets you have started come first, the most complete on top.
        return sorted(result, key=lambda s: (-s["have"] / s["total"], -s["newest"]))
