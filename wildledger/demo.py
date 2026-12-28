"""A made-up collection, to try the app without scanning (and for screenshots)."""
import json
import random
import tempfile
from pathlib import Path

from .arena_log import LOG_NAMES
from .library import save_collection

# Sets the demo player "opened", with the share of each they own.
SETS = {"FDN": 0.7, "DSK": 0.45, "BLB": 0.35, "FIN": 0.2}
COPIES = {"common": (1, 2, 3, 4, 4, 4), "uncommon": (1, 1, 2, 3, 4),
          "rare": (1, 1, 1, 2), "mythic": (1,)}


def make_demo(cards: dict, real_logs: Path) -> tuple:
    """Returns (logs folder, data folder) holding only invented data."""
    folder = Path(tempfile.mkdtemp(prefix="wildledger-demo-"))
    logs, data = folder / "logs", folder / "data"
    logs.mkdir()
    pick = random.Random(7)
    pool = sorted((c for c in cards.values() if c.primary and c.set in SETS and c.rarity in COPIES),
                  key=lambda c: c.id)
    counts = {c.id: pick.choice(COPIES[c.rarity]) for c in pool if pick.random() < SETS[c.set]}
    save_collection(data / "collection.json", counts)

    deck = [c for c in pool if c.id in counts and c.colors == ("G",)][:9]
    main = [{"cardId": c.id, "quantity": 4} for c in deck]
    forest = next((c for c in cards.values() if c.name == "Forest" and c.set in SETS), None)
    if forest:
        main.append({"cardId": forest.id, "quantity": 24})
    account = {
        "InventoryInfo": {"WildCardCommons": 12, "WildCardUnCommons": 9, "WildCardRares": 4,
                          "WildCardMythics": 2, "Gold": 3200, "Gems": 450,
                          "Boosters": [{"SetCode": "DSK", "Count": 3}, {"SetCode": "BLB", "Count": 2}]},
        "DeckSummaries": [{"DeckIdInternal": "demo", "Name": "Demo: mono green", "Attributes": []}],
        "DecksInternal": {"demo": {"MainDeck": main}},
    }
    lines = [json.dumps(account)]
    # Format rules are game data, not personal data: reuse the real ones if present.
    for name in LOG_NAMES:
        if (real_logs / name).exists():
            with (real_logs / name).open(encoding="utf-8", errors="replace") as log:
                found = [line.strip() for line in log if line.startswith("{") and '"Formats"' in line[:40]]
            if found:
                lines.append(found[-1])
                break
    (logs / "Player.log").write_text("\n".join(lines) + "\n", encoding="utf-8")
    return logs, data
