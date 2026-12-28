"""Decks, wildcards and currencies from Player.log."""
import json
from pathlib import Path

LOG_NAMES = ("Player.log", "Player-prev.log")
WILDCARDS = {"common": "WildCardCommons", "uncommon": "WildCardUnCommons",
             "rare": "WildCardRares", "mythic": "WildCardMythics"}


def _last_login(folder: Path) -> dict:
    """The newest line holding the player's inventory and decks."""
    for name in LOG_NAMES:
        path = folder / name
        if not path.exists():
            continue
        for line in reversed(path.read_text(encoding="utf-8", errors="replace").splitlines()):
            if '"DecksInternal"' not in line or "{" not in line:
                continue
            try:
                return json.JSONDecoder().raw_decode(line[line.index("{"):])[0]
            except ValueError:
                continue
    return {}


def read_account(folder: Path) -> dict:
    data = _last_login(folder)
    inventory = data.get("InventoryInfo", {})
    contents = data.get("DecksInternal", {})
    decks = []
    for summary in data.get("DeckSummaries", []):
        deck_id, name = summary.get("DeckIdInternal"), summary.get("Name", "")
        # Built-in decks have a localisation key as their name and can hold
        # cards the player does not own.
        if name.startswith("?=?") or deck_id not in contents:
            continue
        attributes = {a.get("name"): a.get("value", "") for a in summary.get("Attributes", [])}
        zones = {}
        for zone, entries in contents[deck_id].items():
            if not isinstance(entries, list):
                continue
            counts = {}
            for entry in entries:
                if isinstance(entry, dict) and "cardId" in entry:
                    counts[entry["cardId"]] = counts.get(entry["cardId"], 0) + entry.get("quantity", 0)
            if counts:
                zones[zone] = counts
        if zones:
            decks.append({"id": deck_id, "name": name,
                          "format": attributes.get("Format", ""),
                          "played": attributes.get("LastPlayed", "").strip('"'),
                          "zones": zones})
    return {
        "found": bool(data),
        "wildcards": {rarity: inventory.get(key, 0) for rarity, key in WILDCARDS.items()},
        "gold": inventory.get("Gold", 0),
        "gems": inventory.get("Gems", 0),
        "decks": decks,
        "packs": {b["SetCode"]: b.get("Count", 0) for b in inventory.get("Boosters", [])
                  if b.get("SetCode") and b.get("Count")},
    }
