"""What you own, what a deck still needs, how complete each set is."""
import json
import re
import time
from collections import Counter
from itertools import combinations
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
    """A damaged file is set aside: a new scan can always replace it."""
    if not path.exists():
        return {}, 0
    try:
        body = json.loads(path.read_text(encoding="utf-8"))
        return {int(k): int(v) for k, v in body["cards"].items()}, int(body.get("updated", 0))
    except (ValueError, KeyError, TypeError, AttributeError):
        path.replace(path.with_name(path.name + ".damaged"))
        return {}, 0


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
    def __init__(self, cards: dict, counts: dict, unlimited: frozenset = frozenset()):
        self.unlimited = unlimited  # name keys a deck may hold in any number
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
            if key not in self.unlimited:
                qty = min(qty, PLAYSET)  # more copies than a deck can hold are not worth crafting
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

    def _most_buildable(self, targets: list, wildcards: dict) -> set:
        """The largest set of decks the wildcards can pay for together.

        Every combination is tried for a handful of decks; beyond that the
        decks are added one at a time, cheapest first.
        """
        def price(indexes):
            combined = Counter()
            for i in indexes:
                combined |= Counter(targets[i][1])
            cost = self.missing(dict(combined))["wildcards"]
            if any(n > wildcards.get(rarity, 0) for rarity, n in cost.items()):
                return None
            return tuple(cost.get(r, 0) for r in ("mythic", "rare", "uncommon", "common"))

        everyone = range(len(targets))
        if len(targets) <= 12:
            for size in range(len(targets), 0, -1):
                options = [(cost, group) for group in combinations(everyone, size)
                           if (cost := price(group)) is not None]
                if options:
                    return set(min(options)[1])
            return set()
        chosen = []
        while True:
            options = [(cost, i) for i in everyone if i not in chosen
                       if (cost := price([*chosen, i])) is not None]
            if not options:
                return set(chosen)
            chosen.append(min(options)[1])

    def _closest(self, targets: list, wildcards: dict):
        """The deck that needs the fewest wildcards you do not have, rarest first."""
        options = []
        for index, (name, wanted) in enumerate(targets):
            cost = self.missing(wanted)["wildcards"]
            short = {r: n - wildcards.get(r, 0) for r, n in cost.items() if n > wildcards.get(r, 0)}
            if short:
                order = tuple(short.get(r, 0) for r in ("unknown", "mythic", "rare", "uncommon", "common"))
                options.append((order, index, name, short))
        if not options:
            return None
        _, _, name, short = min(options)
        return {"name": name, "short": short}

    def plan(self, targets: list, wildcards: dict) -> dict:
        """targets: [(name, wanted)]. A crafted card serves every deck that uses it.

        "order" completes one deck at a time, always the cheapest one the
        remaining wildcards can pay for; "unreachable" are the others.
        """
        combined, users = Counter(), {}
        for name, wanted in targets:
            for key, qty in wanted.items():
                combined[key] = max(combined[key], qty)
            for card in self.missing(wanted)["cards"]:
                users.setdefault(card["key"], []).append(name)

        chosen = self._most_buildable(targets, wildcards)
        have, left = Counter(self.owned), Counter(wildcards)
        order, waiting = [], [targets[i] for i in chosen]
        while waiting:
            options = []
            for index, (name, wanted) in enumerate(waiting):
                cost, crafted = Counter(), {}
                for card in self.missing(wanted)["cards"]:
                    target = self.owned[card["key"]] + card["need"]
                    extra = target - have[card["key"]]
                    if extra > 0:
                        cost[card["rarity"]] += extra
                        crafted[card["key"]] = target
                missing = {c["key"]: c for c in self.missing(wanted)["cards"]}
                cards = [{**missing[key], "need": target - have[key]} for key, target in crafted.items()]
                if all(n <= left[rarity] for rarity, n in cost.items()):
                    # Spare the rarest wildcards first.
                    price = tuple(cost[r] for r in ("unknown", "mythic", "rare", "uncommon", "common"))
                    options.append((price, index, cost, crafted, cards))
            if not options:
                break
            _, index, cost, crafted, cards = min(options, key=lambda o: o[:2])
            order.append({"name": waiting.pop(index)[0], "wildcards": dict(+cost), "cards": cards})
            left -= cost
            for key, qty in crafted.items():
                have[key] = qty
        total = self.missing(dict(combined))
        return {"closest": None if order else self._closest(targets, wildcards),
                "combined": total, "users": users, "order": order,
                "unreachable": [name for i, (name, _) in enumerate(targets) if i not in chosen],
                "left": {rarity: left[rarity] for rarity in wildcards}}

    def wanted_from_zones(self, zones: dict) -> dict:
        wanted = Counter()
        for counts in zones.values():
            for card_id, qty in counts.items():
                card = self.cards.get(int(card_id))
                if card:
                    wanted[name_key(card.name)] += qty
        return dict(wanted)

    @staticmethod
    def split_zones(text: str) -> tuple:
        """The text of a list as (everything else, sideboard)."""
        main, side = [], []
        target = main
        for line in text.splitlines():
            bare = line.strip().casefold().rstrip(":")
            if bare in SIDE_HEADERS:
                target = side
                continue
            if bare in MAIN_HEADERS:
                target = main
            target.append(line)
        return "\n".join(main), "\n".join(side)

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

    def compare(self, first: tuple, second: tuple) -> dict:
        """first, second: (main, side) wanted dicts. Rows are the cards that differ."""
        zones = {}
        for zone, a, b in zip(("main", "side"), first, second):
            rows = []
            for key in sorted(set(a) | set(b)):
                if a.get(key, 0) != b.get(key, 0):
                    card = self.cheapest(key)
                    rows.append({"key": key, "id": card.id if card else None, "a": a.get(key, 0),
                                 "b": b.get(key, 0), "have": self.owned[key]})
            zones[zone] = {"rows": rows, "shared": sum((Counter(a) & Counter(b)).values())}
        return zones

    def set_cards(self, code: str) -> list:
        """The cards of one set, rarest first, in collector order."""
        def number(card):
            digits = re.match(r"\d+", card.number or "")
            return (int(digits.group()) if digits else MOST_COPIES * 100, card.number or "")
        cards = [c for c in self.cards.values()
                 if c.set == code and c.primary and c.rarity not in ("", "basic")]
        return sorted(cards, key=lambda c: (-RARITY_ORDER[c.rarity], number(c)))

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
