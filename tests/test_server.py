import json
import tempfile
import threading
import unittest
import urllib.error
import urllib.request
from pathlib import Path

from tests.helpers import make_database
from wildledger.app import App
from wildledger.cards import CardDatabase
from wildledger.library import save_collection
from wildledger.server import make_server


def log_line():
    def summary(deck_id, name):
        return {"DeckIdInternal": deck_id, "Name": name,
                "Attributes": [{"name": "Format", "value": "Historic"}]}

    return json.dumps({
        "InventoryInfo": {"WildCardRares": 2, "Gold": 10},
        "DeckSummaries": [summary("a", "Mine"), summary("b", "?=?Loc/Decks/Precon")],
        "DecksInternal": {"a": {"MainDeck": [{"cardId": 101, "quantity": 4}]},
                          "b": {"MainDeck": [{"cardId": 102, "quantity": 4}]}}})


class ServerTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        folder = Path(tempfile.mkdtemp())
        (folder / "Player.log").write_text("noise\n" + log_line() + "\n", encoding="utf-8")
        save_collection(folder / "collection.json", {101: 1})
        app = App(CardDatabase(make_database(folder)), folder, folder)
        cls.server = make_server(app, 0)
        threading.Thread(target=cls.server.serve_forever, daemon=True).start()
        cls.base = f"http://127.0.0.1:{cls.server.server_address[1]}"

    @classmethod
    def tearDownClass(cls):
        cls.server.shutdown()
        cls.server.server_close()

    def get(self, path, data=None, headers=None):
        request = urllib.request.Request(self.base + path, data, headers or {})
        with urllib.request.urlopen(request) as response:
            return response.read()

    def test_decks_skip_builtin_ones_and_count_wildcards(self):
        decks = json.loads(self.get("/api/decks?lang=it"))
        self.assertEqual([d["name"] for d in decks], ["Mine"])
        self.assertEqual(decks[0]["missing"]["wildcards"], {"rare": 3})
        self.assertEqual(decks[0]["cards"][0]["name"], "Sangue Squisito")

    def test_analyze_and_export(self):
        body = json.dumps({"text": "4 Exquisite Blood"}).encode()
        result = json.loads(self.get("/api/analyze", body, {"Content-Type": "application/json"}))
        self.assertEqual(result["missing"]["wildcards"], {"rare": 3})
        self.assertIn("Sangue Squisito", self.get("/export/csv?lang=it").decode("utf-8-sig"))

    def test_cards_and_lists_carry_format_legality(self):
        line = json.dumps({"Formats": [{"name": "Historic", "legalSets": ["AAA"], "bannedTitleIds": [1]}]})
        logs = Path(tempfile.mkdtemp())
        (logs / "Player.log").write_text(line + "\n", encoding="utf-8")
        app = App(CardDatabase(make_database()), logs, Path(tempfile.mkdtemp()))
        self.assertEqual(app.card(102, "en")["formats"], ["historic"])
        self.assertEqual(app.card(101, "en")["formats"], [])
        answer = app.analyze("2 Exquisite Blood\n1 Ajani's Pridemate", "it")
        self.assertEqual(answer["illegal"], {"historic": ["Sangue Squisito"]})

    def test_card_detail(self):
        card = json.loads(self.get("/api/card/101?lang=it"))
        self.assertEqual((card["name"], card["owned"], card["cheapest"]), ("Sangue Squisito", 1, "rare"))
        self.assertEqual(card["faces"][0]["type_line"], "Incantesimo")

    def test_rejects_foreign_host_and_form_posts(self):
        for path, data, headers in (("/api/summary", None, {"Host": "evil.example"}),
                                    ("/api/analyze", b"{}", {"Content-Type": "text/plain"})):
            with self.assertRaises(urllib.error.HTTPError):
                self.get(path, data, headers)


if __name__ == "__main__":
    unittest.main()
