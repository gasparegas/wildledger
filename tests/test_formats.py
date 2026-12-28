import json
import tempfile
import unittest
from pathlib import Path

from tests.helpers import make_database
from wildledger.cards import Card, CardDatabase
from wildledger.formats import copy_limits, legal_names, read_formats

LINE = json.dumps({"Formats": [
    {"name": "Standard", "legalSets": ["BBB"], "bannedTitleIds": []},
    {"name": "Historic", "legalSets": ["AAA"], "bannedTitleIds": [1]},
    {"name": "Explorer", "legalSets": [], "bannedTitleIds": [], "allowedTitleIds": [3]},
    {"name": "Timeless", "legalSets": ["AAA"], "individualCardQuotas": {"2": {"max": 1}}},
]})


class FormatsTest(unittest.TestCase):
    def test_reads_log_then_falls_back_to_the_cached_copy(self):
        folder = Path(tempfile.mkdtemp())
        (folder / "Player.log").write_text("noise\n" + LINE + "\n", encoding="utf-8")
        cache = folder / "data" / "formats.json"
        found = read_formats(folder, cache)
        self.assertEqual(sorted(found), ["historic", "pioneer", "standard", "timeless"])
        (folder / "Player.log").write_text("a new session without formats\n", encoding="utf-8")
        self.assertEqual(read_formats(folder, cache), found)
        self.assertEqual(read_formats(folder, folder / "none.json"), {})

        legal = legal_names(CardDatabase(make_database()).cards, found)
        # A reprint in a legal set makes the card legal; a ban removes every printing.
        self.assertEqual(legal["standard"], {"ajani's pridemate"})
        self.assertNotIn("exquisite blood", legal["historic"])
        self.assertIn("swamp", legal["historic"])
        self.assertEqual(legal["pioneer"], {"swamp"})
        limits = copy_limits(CardDatabase(make_database()).cards, found)
        self.assertEqual(limits["timeless"], {"ajani's pridemate": 1})

    def test_half_cards_and_rebalanced_titles(self):
        cards = {1: Card(1, "Demonic Tutor", "AAA", "1", "rare", title_id=10),
                 2: Card(2, "Demonic Tutor", "BBB", "1a", "rare", primary=False, title_id=10),
                 3: Card(3, "Galvanic Discharge", "AAA", "2", "rare", title_id=11),
                 4: Card(4, "A-Galvanic Discharge", "AAA", "A-2", "rare", title_id=12)}
        rules = {"legalSets": ["BBB"], "bannedTitleIds": [], "allowedTitleIds": []}
        self.assertEqual(legal_names(cards, {"standard": rules})["standard"], set())
        historic = {"legalSets": ["AAA"], "bannedTitleIds": [11], "allowedTitleIds": []}
        self.assertIn("galvanic discharge", legal_names(cards, {"historic": historic})["historic"])
        self.assertNotIn("galvanic discharge",
                         legal_names(cards, {"standard": historic})["standard"])


if __name__ == "__main__":
    unittest.main()
