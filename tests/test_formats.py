import json
import tempfile
import unittest
from pathlib import Path

from tests.helpers import make_database
from wildledger.cards import CardDatabase
from wildledger.formats import legal_names, read_formats

LINE = json.dumps({"Formats": [
    {"name": "Standard", "legalSets": ["BBB"], "bannedTitleIds": []},
    {"name": "Historic", "legalSets": ["AAA"], "bannedTitleIds": [1]},
    {"name": "Explorer", "legalSets": [], "bannedTitleIds": [], "allowedTitleIds": [3]},
]})


class FormatsTest(unittest.TestCase):
    def test_reads_log_then_falls_back_to_the_cached_copy(self):
        folder = Path(tempfile.mkdtemp())
        (folder / "Player.log").write_text("noise\n" + LINE + "\n", encoding="utf-8")
        cache = folder / "data" / "formats.json"
        found = read_formats(folder, cache)
        self.assertEqual(sorted(found), ["historic", "pioneer", "standard"])
        (folder / "Player.log").write_text("a new session without formats\n", encoding="utf-8")
        self.assertEqual(read_formats(folder, cache), found)
        self.assertEqual(read_formats(folder, folder / "none.json"), {})

        legal = legal_names(CardDatabase(make_database()).cards, found)
        # A reprint in a legal set makes the card legal; a ban removes every printing.
        self.assertEqual(legal["standard"], {"ajani's pridemate"})
        self.assertNotIn("exquisite blood", legal["historic"])
        self.assertIn("swamp", legal["historic"])
        self.assertEqual(legal["pioneer"], {"swamp"})


if __name__ == "__main__":
    unittest.main()
