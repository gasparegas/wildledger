import sqlite3
import tempfile
from pathlib import Path

# GrpId, TitleId, set, number, rarity, colors, types, mana, primary
CARDS = [
    (101, 1, "AAA", "1", 4, "3", "3", "o4oB", 1),
    (102, 2, "AAA", "2", 2, "1", "2", "o1oW", 1),
    (103, 3, "AAA", "3", 1, "", "5", "", 1),
    (201, 2, "BBB", "7", 3, "1", "2", "o1oW", 1),
    (104, 4, "AAA", "4", 5, "3,1", "2", "oXoBoW", 1),
]
NAMES = {1: ("Exquisite Blood", "Sangue Squisito"), 2: ("Ajani's Pridemate", "Compagno di Ajani"),
         3: ("Swamp", "Palude"), 4: ("A-Test Angel // Back", "Angelo di Prova")}


TEXTS = {5: ("Whenever an opponent loses life, you gain that much life.",
             "Ogni volta che un avversario perde punti vita, guadagni altrettanti punti vita."),
         6: ("Enchantment", "Incantesimo"), 7: ("{oT}: Add {oW}.", "{oT}: Aggiungi {oW}."),
         20: ("Black", "Nero")}


def make_database(folder=None) -> Path:
    path = Path(folder or tempfile.mkdtemp()) / "Raw_CardDatabase_test.mtga"
    con = sqlite3.connect(path)
    con.execute("CREATE TABLE Cards (GrpId, TitleId, ExpansionCode, CollectorNumber, Rarity, "
                "Colors, Types, OldSchoolManaText, IsPrimaryCard, Power, Toughness, AbilityIds, "
                "TypeTextId, SubtypeTextId, LinkedFaceGrpIds, IsToken DEFAULT 0, DigitalReleaseSet DEFAULT '')")
    extra = {101: ("", "", "9:5", 6, 0, ""), 102: ("2", "2", "8:7", 6, 0, "")}
    con.executemany("INSERT INTO Cards VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,0,'')",
                    [row + extra.get(row[0], ("", "", "", 0, 0, "")) for row in CARDS])
    con.execute("CREATE TABLE Enums (Type, Value, LocId)")
    con.executemany("INSERT INTO Enums VALUES (?,?,?)",
                    [("CardColor", 3, 20), ("CardType", 3, 6)])
    for code, column in (("enUS", 0), ("itIT", 1)):
        con.execute(f"CREATE TABLE Localizations_{code} (LocId, Formatted, Loc)")
        con.executemany(f"INSERT INTO Localizations_{code} VALUES (?,1,?)",
                        [(i, names[column]) for i, names in NAMES.items()])
        con.executemany(f"INSERT INTO Localizations_{code} VALUES (?,1,?)",
                        [(i, names[column]) for i, names in TEXTS.items()])
    con.commit()
    con.close()
    return path
