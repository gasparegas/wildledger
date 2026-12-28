"""Write what the engine answers for a small invented account.

The desktop app's tests compare themselves against these files.
Run: python3 tests/golden.py
"""
import io
import json
import shutil
import sqlite3
import sys
import zipfile
from pathlib import Path

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))

from tests import helpers  # noqa: E402
from wildledger.app import App  # noqa: E402
from wildledger.cards import CardDatabase  # noqa: E402

GOLDEN = ROOT / "desktop/core/tests/golden"
FIXTURE, EXPECTED = GOLDEN / "fixture", GOLDEN / "expected"

helpers.CARDS += [
    (105, 31, "BBB", "8", 2, "4", "2", "o1oR", 1),       # any number of copies
    (106, 32, "BBB", "9", 4, "5", "2", "o2oGoG", 1),     # banned
    (107, 33, "BBB", "10", 5, "2", "4", "oUoU", 1),      # restricted to one
    (108, 34, "AAA", "4a", 3, "3,1", "10", "o(W/B)", 1),
    (109, 4, "BBB", "11", 5, "3,1", "2", "oXoBoW", 0),  # shadow record of an A- card
    (110, 35, "AAA", "12", 1, "", "5", "", 1),           # second basic
]
helpers.NAMES.update({31: ("Rat Colony", "Colonia di Ratti"), 32: ("Banned Beast", "Bestia Bandita"),
                      33: ("Lone Spell", "Magia Solitaria"), 34: ("=Odd, \"Name\"; //Test", "Nome strano"),
                      35: ("Plains", "Pianura")})
helpers.TEXTS.update({41: ("A deck can have any number of cards named Rat Colony.",
                          "Un mazzo può avere un numero qualsiasi di Colonie di Ratti."),
                      42: ("Creature", "Creatura"), 43: ("Rat", "Ratto")})

RULES = {"name": "", "legalSets": [], "bannedTitleIds": [], "allowedTitleIds": [],
         "individualCardQuotas": {}}
FORMATS = [
    {**RULES, "name": "Standard", "legalSets": ["AAA"]},
    {**RULES, "name": "Explorer", "legalSets": ["AAA", "BBB"], "bannedTitleIds": [32]},
    {**RULES, "name": "Historic", "legalSets": ["AAA", "BBB"], "individualCardQuotas": {"33": {"max": 1}}},
    {**RULES, "name": "Timeless", "legalSets": ["AAA"], "allowedTitleIds": [32]},
]


def deck(name, deck_id, zones, played="", fmt="Historic"):
    summary = {"DeckIdInternal": deck_id, "Name": name, "Attributes": [
        {"name": "Format", "value": fmt}, {"name": "LastPlayed", "value": f'"{played}"'}]}
    contents = {zone: [{"cardId": i, "quantity": q} for i, q in cards.items()]
                for zone, cards in zones.items()}
    return summary, deck_id, contents


DECKS = [
    deck("Loop", "a", {"MainDeck": {101: 4, 102: 4, 103: 20}, "Sideboard": {107: 2}}, "2026-12-01"),
    deck("Rats", "b", {"MainDeck": {105: 12, 106: 4, 110: 8}}, "2026-12-20"),
    deck("Angels", "c", {"MainDeck": {104: 4, 108: 2, 101: 2, 999: 1}, "CommandZone": {104: 1}}),
    deck("?=?Loc/Decks/Precon", "d", {"MainDeck": {101: 4}}),
]


def account_line(wildcards):
    names = ("WildCardCommons", "WildCardUnCommons", "WildCardRares", "WildCardMythics")
    return "[Unity] " + json.dumps({
        "InventoryInfo": {**dict(zip(names, wildcards)), "Gold": 1200, "Gems": 300,
                          "Boosters": [{"SetCode": "AAA", "Count": 3}, {"SetCode": "BBB", "Count": 0}]},
        "DeckSummaries": [d[0] for d in DECKS],
        "DecksInternal": {d[1]: d[2] for d in DECKS},
    })


def write_fixture():
    shutil.rmtree(GOLDEN, ignore_errors=True)
    for folder in (FIXTURE / "logs", FIXTURE / "data", EXPECTED):
        folder.mkdir(parents=True)
    database = helpers.make_database(FIXTURE)
    con = sqlite3.connect(database)
    con.execute("UPDATE Cards SET AbilityIds = '1:41', TypeTextId = 42, SubtypeTextId = 43, "
                "Power = '2', Toughness = '1' WHERE GrpId = 105")
    con.execute("UPDATE Cards SET LinkedFaceGrpIds = '105' WHERE GrpId = 104")
    # Arena ships every language; the other six repeat the English text here.
    for code in ("frFR", "deDE", "esES", "ptBR", "jaJP", "koKR"):
        con.execute(f"CREATE TABLE Localizations_{code} AS SELECT * FROM Localizations_enUS")
    con.commit()
    con.close()
    (FIXTURE / "logs/Player.log").write_text(
        account_line([2, 1, 3, 0]) + "\n" + json.dumps({"Formats": FORMATS}) + "\n", encoding="utf-8")
    for name, cards in (("collection", {101: 2, 201: 1, 102: 1, 103: 9, 104: 4, 105: 6, 106: 1, 109: 4}),
                        ("collection-previous", {101: 1, 102: 1})):
        (FIXTURE / f"data/{name}.json").write_text(
            json.dumps({"updated": 0, "cards": {str(k): v for k, v in cards.items()}}), encoding="utf-8")
    return database


LIST_A = "Deck\n4 Exquisite Blood (AAA) 1\n4 Compagno di Ajani\n2x Test Angel\n20 Swamp\nnot a card\n\nSideboard\n2 Lone Spell [BBB]\n"
LIST_B = "About\nName My list\n\nDeck\n2 Sangue Squisito\n30 Rat Colony\n5 Banned Beast\n2 Lone Spell *F*\n"


def cases():
    found = []

    def add(name, path, body=None, langs=("it", "en")):
        found.extend({"name": f"{name}-{lang}", "path": path, "lang": lang, "body": body} for lang in langs)

    for name in ("summary", "cards", "terms", "decks", "sets"):
        add(name, f"/api/{name}")
    for card_id in (101, 104, 105):
        add(f"card-{card_id}", f"/api/card/{card_id}")
    add("set", "/api/set/AAA")
    add("analyze-a", "/api/analyze", {"text": LIST_A})
    add("analyze-b", "/api/analyze", {"text": LIST_B})
    add("compare", "/api/compare", {"a": LIST_A, "b": LIST_B})
    add("plan-some", "/api/plan", {"lists": [{"name": "A", "text": LIST_A}, {"name": "B", "text": LIST_B}]})
    add("plan-all", "/api/plan", {"lists": [{"name": "Small", "text": "2 Exquisite Blood\n"}, 7]})
    add("plan-none", "/api/plan", {"lists": [{"name": "Huge", "text": "4 =Odd, \"Name\"; //Test\n4 Banned Beast\n4 Test Angel\n"}]})
    add("plan-empty", "/api/plan", {"lists": []})
    for kind in ("csv", "xlsx", "json", "txt"):
        add(f"export-{kind}", f"/export/{kind}")
    return found


def answer(app, case):
    path, lang, body = case["path"], case["lang"], case["body"]
    if path.startswith("/export/"):
        kind = path.rsplit("/", 1)[1]
        name, _, data = app.export(kind, lang)
        if kind == "xlsx":
            with zipfile.ZipFile(io.BytesIO(data)) as archive:
                return {"name": name, "parts": {n: archive.read(n).decode() for n in archive.namelist()}}
        return {"name": name, "text": data.decode("utf-8")}
    if path.startswith("/api/card/"):
        return app.card(int(path[10:]), lang)
    if path.startswith("/api/set/"):
        return app.set_cards(path[9:], lang)
    if path == "/api/analyze":
        return app.analyze(body["text"], lang)
    if path == "/api/compare":
        return app.compare(body["a"], body["b"], lang)
    if path == "/api/plan":
        return app.plan(body["lists"], lang)
    if path == "/api/sets":
        return app.sets()
    if path == "/api/summary":
        summary = app.summary()
        del summary["updated"], summary["scan_command"]
        return summary
    if path == "/api/terms":
        return app.terms(lang)
    if path == "/api/decks":
        return app.decks(lang)
    return app.collection(lang)


def main():
    database = write_fixture()
    app = App(CardDatabase(database), FIXTURE / "logs", FIXTURE / "data")
    every = cases()
    for case in every:
        text = json.dumps(answer(app, case), ensure_ascii=False, indent=1)
        (EXPECTED / f"{case['name']}.json").write_text(text + "\n", encoding="utf-8")
    (FIXTURE / "data/formats.json").unlink(missing_ok=True)
    (FIXTURE / "cases.json").write_text(json.dumps(every, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(f"{len(every)} cases")


if __name__ == "__main__":
    main()
