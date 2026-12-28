"""Locate the collection inside Arena's memory.

The collection is a table of (card id, copies). Cards that appear in the
player's own decks are used to recognise it, so nothing has to be typed.
"""
import struct
from collections import Counter

from .memory import MAX_REGION

PATTERNS = 16
STRIDES = (4, 3, 2)  # 32-bit words from one entry to the next
MIN_SIZE = 200


def reference_cards(decks: list, cards: dict) -> dict:
    """Card id -> (most copies in one deck, number of decks using it)."""
    result = {}
    for deck in decks:
        in_deck = Counter()
        for counts in deck["zones"].values():
            in_deck.update(counts)
        for card_id, qty in in_deck.items():
            card = cards.get(card_id)
            if card and card.rarity != "basic" and qty > 0:
                most, used = result.get(card_id, (0, 0))
                result[card_id] = (max(most, min(qty, 4)), used + 1)
    return result


def search_ids(refs: dict, cards: dict) -> list:
    """Four-ofs are owned exactly four times; prefer the common, widely used ones."""
    cheap = {"common": 0, "uncommon": 1}
    ids = [i for i, (most, _) in refs.items() if most == 4]
    return sorted(ids, key=lambda i: (-refs[i][1], cheap.get(cards[i].rarity, 2), -i))[:PATTERNS]


def clusters(hits: list, gap: int = 16 * 1024) -> list:
    """Group neighbouring hits: (distinct cards, start, end), densest first."""
    groups = []
    for address, card_id in sorted(hits):
        if groups and address - groups[-1][2] <= gap:
            groups[-1][0].add(card_id)
            groups[-1][2] = address
        else:
            groups.append([{card_id}, address, address])
    return sorted(((len(ids), a, b) for ids, a, b in groups), reverse=True)


def tables(data: bytes, known: set, max_gap: int = 64):
    """Every run of (known card id, 1..400) pairs in a block of memory."""
    words = memoryview(data)[:len(data) // 4 * 4].cast("I").tolist()
    for stride in STRIDES:
        for offset in range(stride):
            run, misses = {}, 0
            for i in range(offset, len(words) - 1, stride):
                card_id, qty = words[i], words[i + 1]
                if card_id in known and 0 < qty <= 400:
                    run.setdefault(card_id, qty)
                    misses = 0
                    continue
                misses += 1
                if misses > max_gap and run:
                    if len(run) >= MIN_SIZE:
                        yield run
                    run = {}
            if len(run) >= MIN_SIZE:
                yield run


def coverage(table: dict, refs: dict) -> int:
    return sum(1 for card_id, (most, _) in refs.items() if table.get(card_id, 0) >= most)


def find_collection(memory, decks: list, cards: dict, progress=print, margin: int = 256 * 1024):
    """Returns (counts, matched, reference size), or None if nothing is convincing."""
    refs = reference_cards(decks, cards)
    needles = [(i, struct.pack("<II", i, 4)) for i in search_ids(refs, cards)]
    if len(needles) < 3:
        raise ValueError("Your decks do not contain enough four-ofs to recognise the collection.")
    known = set(cards)
    best, rank, done, shown = {}, (0, 0, 0), 0, 0
    for base, size in memory.regions():
        if size > MAX_REGION:
            continue
        data = memory.read(base, size)
        done += size
        if done - shown >= 256 * 1024 * 1024:
            shown = done
            progress(f"  read {done // (1024 * 1024)} MB...")
        if sum(needle in data for _, needle in needles) < 3:
            continue
        hits = []
        for card_id, needle in needles:
            at = data.find(needle)
            while at != -1:
                hits.append((at, card_id))
                at = data.find(needle, at + 1)
        for distinct, start, end in clusters(hits)[:5]:
            if distinct < 3:
                break
            window = data[max(0, start - margin) & ~3:end + margin]
            for table in tables(window, known):
                # Arena keeps at most four copies of nearly every card.
                over = sum(q > 4 for q in table.values())
                if over > 0.02 * len(table):
                    continue
                # Fewest impossible counts wins a tie: a wrong stride reads the
                # table's internal links as quantities.
                candidate = (coverage(table, refs), len(table), -over)
                if candidate > rank:
                    best, rank = table, candidate
        # A list of just the deck cards also matches; the collection is far bigger.
        if rank[0] >= 0.8 * len(refs) and len(best) >= 2 * len(refs):
            break
    if rank[0] < max(3, 0.3 * len(refs)):
        return None
    return best, rank[0], len(refs)
