import os
import random
import struct
import unittest

from wildledger import finder
from wildledger.cards import Card


def fake_cards(n=3000):
    return {i: Card(i, f"card {i}", "AAA", str(i), "common") for i in range(70000, 70000 + n)}


class FakeMemory:
    def __init__(self, *regions):
        self.blocks = {}
        address = 0x1000
        for block in regions:
            self.blocks[address] = block
            address += len(block) + 0x10000

    def regions(self):
        return [(a, len(b)) for a, b in self.blocks.items()]

    def read(self, address, length):
        return self.blocks[address][:length]


def dictionary(counts):
    """Layout of a .NET Dictionary<int,int>: hash, next, key, value."""
    return b"".join(struct.pack("<iiii", k, -1, k, v) for k, v in counts.items())


class FinderTest(unittest.TestCase):
    def test_finds_the_collection_and_not_a_deck_copy(self):
        random.seed(1)
        cards = fake_cards()
        deck = {i: 4 for i in random.sample(sorted(cards), 300)}
        collection = dict(deck)
        for i in random.sample(sorted(set(cards) - set(deck)), 1200):
            collection[i] = random.randint(1, 4)
        items = list(collection.items())
        random.shuffle(items)
        memory = FakeMemory(dictionary(deck), os.urandom(100_000),
                            bytes(4096) + dictionary(dict(items)) + bytes(4096))
        decks = [{"zones": {"MainDeck": deck}}]
        table, matched, total = finder.find_collection(memory, decks, cards, progress=lambda _: None)
        self.assertEqual(table, collection)
        self.assertEqual((matched, total), (300, 300))

    def test_internal_links_are_not_read_as_quantities(self):
        random.seed(2)
        cards = fake_cards(14000)
        collection = {i: random.randint(1, 4) for i in random.sample(sorted(cards), 12000)}
        # "next" holds another entry's index, often a small number.
        data = b"".join(struct.pack("<iiii", k, random.randrange(-1, len(collection)), k, v)
                        for k, v in collection.items())
        decks = [{"zones": {"MainDeck": {i: collection[i] for i in list(collection)[:300]}}}]
        deck_fours = {i: 4 for i, q in collection.items() if q == 4}
        decks.append({"zones": {"MainDeck": dict(list(deck_fours.items())[:40])}})
        memory = FakeMemory(bytes(4096) + data + bytes(4096))
        table, _, _ = finder.find_collection(memory, decks, cards, progress=lambda _: None)
        self.assertEqual(table, collection)

    def test_returns_nothing_when_absent(self):
        cards = fake_cards()
        decks = [{"zones": {"MainDeck": {i: 4 for i in list(cards)[:20]}}}]
        memory = FakeMemory(os.urandom(50_000))
        self.assertIsNone(finder.find_collection(memory, decks, cards, progress=lambda _: None))


if __name__ == "__main__":
    unittest.main()
