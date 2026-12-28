import io
import tempfile
import unittest
import zipfile
from pathlib import Path

from tests.helpers import make_database
from wildledger import export
from wildledger.app import mana_from
from wildledger.cards import CardDatabase, name_key, parse_cost
from wildledger.library import Library, load_collection, save_collection


class CardsTest(unittest.TestCase):
    def test_cost_and_name_key(self):
        self.assertEqual(parse_cost("o4oB"), ("{4}{B}", 5))
        self.assertEqual(parse_cost("oXoBoW"), ("{X}{B}{W}", 2))
        self.assertEqual(name_key("A-Test Angel // Back"), "test angel")

    def test_database(self):
        db = CardDatabase(make_database())
        self.assertEqual(db.cards[101].colors, ("B",))
        self.assertEqual(db.localized("it")[101], "Sangue Squisito")


class TextTest(unittest.TestCase):
    def test_rules_and_official_terms(self):
        db = CardDatabase(make_database())
        self.assertIn("perde punti vita", db.all_rules("it")[101])
        self.assertEqual(db.all_rules("en")[102], "{T}: Add {W}.")
        terms = db.terms("it")
        self.assertEqual((terms["colors"]["B"], terms["types"]["enchantment"]), ("Nero", "Incantesimo"))


class ManaTest(unittest.TestCase):
    def test_colors_a_land_produces(self):
        self.assertEqual(mana_from("Swamp", ""), "B")
        self.assertEqual(mana_from("Triome", "{T}: Add {B}.\n{T}: Add {G} or {W}."), "WBG")
        self.assertEqual(mana_from("Plaza", "{T}: Add one mana of any color."), "WUBRG")
        self.assertEqual(mana_from("Spell", "Destroy target {B} permanent."), "")


class LibraryTest(unittest.TestCase):
    def setUp(self):
        self.db = CardDatabase(make_database())
        self.lib = Library(self.db.cards, {101: 1, 102: 1, 201: 2})

    def test_copies_add_up_across_printings(self):
        self.assertEqual(self.lib.owned["ajani's pridemate"], 3)

    def test_missing_uses_cheapest_printing_and_ignores_basics(self):
        result = self.lib.missing({"exquisite blood": 4, "ajani's pridemate": 4, "swamp": 20})
        self.assertEqual(result["wildcards"], {"rare": 3, "common": 1})

    def test_decklist_in_two_languages(self):
        text = "Deck\n4 Exquisite Blood (AAA) 1\n2x Compagno di Ajani\n\nSideboard\n1 Nope"
        wanted, unknown = self.lib.parse_decklist(text, self.db.localized("it"))
        self.assertEqual(wanted, {"exquisite blood": 4, "ajani's pridemate": 2})
        self.assertEqual(unknown, ["1 Nope"])

    def test_set_completion(self):
        sets = {s["set"]: s for s in self.lib.set_completion()}
        self.assertEqual((sets["AAA"]["have"], sets["AAA"]["total"]), (2, 12))
        self.assertEqual(sets["BBB"]["rarities"]["uncommon"], [2, 4])

    def test_collection_round_trip(self):
        path = Path(tempfile.mkdtemp()) / "sub" / "collection.json"
        save_collection(path, {101: 4})
        counts, updated = load_collection(path)
        self.assertEqual(counts, {101: 4})
        self.assertGreater(updated, 0)


class ExportTest(unittest.TestCase):
    def test_formats(self):
        table = [[4, "=cmd", "Exquisite Blood", "AAA", "1", "rare"]]
        self.assertIn("'=cmd", export.to_csv(table, "it").decode("utf-8-sig"))
        self.assertEqual(export.to_arena_text(table), b"4 Exquisite Blood (AAA) 1\n")
        with zipfile.ZipFile(io.BytesIO(export.to_xlsx(table, "it"))) as z:
            self.assertIn("Exquisite Blood", z.read("xl/worksheets/sheet1.xml").decode())


if __name__ == "__main__":
    unittest.main()
