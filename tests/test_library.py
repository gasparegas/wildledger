import io
import tempfile
import unittest
import zipfile
from pathlib import Path

from tests.helpers import make_database
from wildledger import export
from wildledger.app import mana_from
from wildledger.cards import Card, CardDatabase, name_key, parse_cost
from wildledger.library import (Library, load_collection, new_copies, previous_path,
                                save_collection)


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


class PlanTest(unittest.TestCase):
    def test_shared_cards_are_crafted_once_and_cheapest_deck_goes_first(self):
        cards = {i: Card(i, name, "AAA", str(i), rarity) for i, name, rarity in
                 [(1, "Shared", "rare"), (2, "Cheap", "common"), (3, "Dear", "mythic")]}
        library = Library(cards, {})
        plan = library.plan([("big", {"shared": 2, "dear": 1}), ("small", {"shared": 2, "cheap": 4}),
                             ("never", {"dear": 4})], {"common": 4, "rare": 2, "mythic": 1})
        self.assertEqual(plan["combined"]["wildcards"], {"mythic": 4, "rare": 2, "common": 4})
        self.assertEqual(plan["users"]["shared"], ["big", "small"])
        self.assertEqual([{k: step[k] for k in ("name", "wildcards")} for step in plan["order"]], [{"name": "small", "wildcards": {"rare": 2, "common": 4}},
                                         {"name": "big", "wildcards": {"mythic": 1}}])
        self.assertEqual(plan["unreachable"], ["never"])
        self.assertEqual(plan["left"], {"common": 0, "rare": 0, "mythic": 0})


class BestSetTest(unittest.TestCase):
    def test_two_decks_sharing_cards_beat_one_cheaper_deck(self):
        cards = {i: Card(i, name, "AAA", str(i), "rare") for i, name in [(1, "Solo"), (2, "Shared")]}
        plan = Library(cards, {}).plan(
            [("a", {"solo": 2}), ("b", {"shared": 3}), ("c", {"shared": 3})], {"rare": 3})
        self.assertEqual([step["name"] for step in plan["order"]], ["b", "c"])
        self.assertEqual(plan["unreachable"], ["a"])


class RobustnessTest(unittest.TestCase):
    def test_damaged_collection_is_set_aside(self):
        for text in ("{", "{}", '{"cards": 3}'):
            path = Path(tempfile.mkdtemp()) / "collection.json"
            path.write_text(text, encoding="utf-8")
            self.assertEqual(load_collection(path), ({}, 0), text)
            self.assertFalse(path.exists())

    def test_only_a_playset_is_worth_crafting(self):
        cards = {1: Card(1, "Bolt", "AAA", "1", "common"), 2: Card(2, "Rats", "AAA", "2", "common")}
        library = Library(cards, {1: 1}, frozenset({"rats"}))
        self.assertEqual(library.missing({"bolt": 40, "rats": 9})["wildcards"], {"common": 12})


class AdviceTest(unittest.TestCase):
    cards = {1: Card(1, "Bolt", "AAA", "1", "common"), 2: Card(2, "Titan", "AAA", "2", "mythic")}

    def test_plan_lists_what_to_craft_or_the_closest_deck(self):
        library = Library(self.cards, {})
        plan = library.plan([("burn", {"bolt": 4})], {"common": 4})
        self.assertEqual([(c["key"], c["need"]) for c in plan["order"][0]["cards"]], [("bolt", 4)])
        self.assertIsNone(plan["closest"])
        plan = library.plan([("big", {"titan": 4}), ("small", {"titan": 1})], {"common": 4})
        self.assertEqual(plan["closest"], {"name": "small", "short": {"mythic": 1}})

    def test_compare_keeps_the_sideboard_apart(self):
        library = Library(self.cards, {1: 2})
        first = [library.parse_decklist(p)[0] for p in library.split_zones("Deck\n4 Bolt\n\nSideboard\n2 Titan")]
        second = [library.parse_decklist(p)[0] for p in library.split_zones("4 Bolt\n1 Titan")]
        result = library.compare(first, second)
        self.assertEqual(result["main"]["shared"], 4)
        self.assertEqual([(r["key"], r["a"], r["b"]) for r in result["main"]["rows"]], [("titan", 0, 1)])
        self.assertEqual([(r["key"], r["a"], r["b"]) for r in result["side"]["rows"]], [("titan", 2, 0)])


class SetCardsTest(unittest.TestCase):
    def test_rarest_first_in_collector_order_without_basics(self):
        cards = {1: Card(1, "A", "AAA", "10", "common"), 2: Card(2, "B", "AAA", "9", "common"),
                 3: Card(3, "C", "AAA", "20", "mythic"), 4: Card(4, "Swamp", "AAA", "1", "basic"),
                 5: Card(5, "D", "BBB", "1", "common")}
        self.assertEqual([c.id for c in Library(cards, {}).set_cards("AAA")], [3, 2, 1])


class ShadowCopyTest(unittest.TestCase):
    def test_old_rebalanced_records_are_not_counted_twice(self):
        cards = {1: Card(1, "Cloister Gargoyle", "AFR", "7", "uncommon"),
                 2: Card(2, "A-Cloister Gargoyle", "AFR", "7", "uncommon", primary=False)}
        library = Library(cards, {1: 4, 2: 4})
        self.assertEqual(library.owned["cloister gargoyle"], 4)
        self.assertEqual(library.counts, {1: 4})


class PastedListTest(unittest.TestCase):
    def test_arena_header_marks_and_huge_counts(self):
        library = Library(CardDatabase(make_database()).cards, {})
        wanted, unknown = library.parse_decklist(
            "About\nName My deck\n\nDeck\n4 Ajani\u2019s Pridemate *F*\n4x Swamp [AAA]\n" + "9" * 5000 + " Exquisite Blood")
        self.assertEqual(unknown, [])
        self.assertEqual(wanted, {"ajani's pridemate": 4, "swamp": 4, "exquisite blood": 999})


class ManaTest(unittest.TestCase):
    def test_colors_a_land_produces(self):
        self.assertEqual(mana_from("Swamp", ""), "B")
        self.assertEqual(mana_from("Triome", "{T}: Add {B}.\n{T}: Add {G} or {W}."), "WBG")
        self.assertEqual(mana_from("Plaza", "{T}: Add one mana of any color."), "WUBRG")
        self.assertEqual(mana_from("Snow-Covered Swamp", "", "Basic Snow Land Swamp"), "B")
        self.assertEqual(mana_from("Mesa", "Search your library for a Mountain or Plains card."), "WR")
        self.assertEqual(mana_from("Passage", "Search your library for a basic land card."), "WUBRG")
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


class HistoryTest(unittest.TestCase):
    def test_new_copies_since_the_last_different_scan(self):
        path = Path(tempfile.mkdtemp()) / "collection.json"
        save_collection(path, {101: 1})
        save_collection(path, {101: 3, 102: 1})
        save_collection(path, {101: 3, 102: 1})  # nothing changed: keep the older one
        previous, _ = load_collection(previous_path(path))
        self.assertEqual(new_copies(load_collection(path)[0], previous), {101: 2, 102: 1})
        self.assertEqual(new_copies({101: 1}, {}), {})


class ExportTest(unittest.TestCase):
    def test_formats(self):
        table = [[4, "=cmd", "Exquisite Blood", "AAA", "1", "rare"]]
        self.assertIn("'=cmd", export.to_csv(table, "it").decode("utf-8-sig"))
        self.assertEqual(export.to_arena_text(table), b"4 Exquisite Blood (AAA) 1\n")
        with zipfile.ZipFile(io.BytesIO(export.to_xlsx(table, "it"))) as z:
            self.assertIn("Exquisite Blood", z.read("xl/worksheets/sheet1.xml").decode())


if __name__ == "__main__":
    unittest.main()
