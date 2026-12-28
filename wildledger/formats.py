"""Which cards each constructed format allows, as Arena last told the game client."""
import json
from pathlib import Path

from .arena_log import LOG_NAMES
from .cards import name_key

# Our id -> Arena's internal name (Pioneer is still called Explorer there).
FORMATS = {"standard": "Standard", "pioneer": "Explorer",
           "historic": "Historic", "timeless": "Timeless"}


def _from_log(folder: Path) -> dict:
    for name in LOG_NAMES:
        path = folder / name
        if not path.exists():
            continue
        with path.open(encoding="utf-8", errors="replace") as lines:
            found = {}
            for line in lines:
                if not line.startswith("{") or '"Formats"' not in line[:40]:
                    continue
                try:
                    by_name = {f["name"]: f for f in json.loads(line)["Formats"]}
                    found = {key: {field: by_name[arena].get(field, []) for field in
                                   ("legalSets", "bannedTitleIds", "allowedTitleIds")}
                             for key, arena in FORMATS.items() if arena in by_name}
                except (ValueError, KeyError, TypeError):
                    continue
        if found:
            return found
    return {}


def read_formats(folder: Path, cache: Path) -> dict:
    """The log only holds formats after a login, so keep the last copy seen."""
    found = _from_log(folder)
    if found:
        cache.parent.mkdir(parents=True, exist_ok=True)
        cache.write_text(json.dumps(found), encoding="utf-8")
        return found
    try:
        return json.loads(cache.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}


def legal_names(cards: dict, formats: dict) -> dict:
    """Format id -> name keys of the cards it allows. Any legal printing counts."""
    result = {}
    for key, rules in formats.items():
        sets = set(rules["legalSets"])
        banned = set(rules["bannedTitleIds"])
        allowed = set(rules["allowedTitleIds"])
        forbidden = {name_key(c.name) for c in cards.values() if c.title_id in banned}
        result[key] = {name_key(c.name) for c in cards.values()
                       if c.set in sets or c.digital_set in sets or c.title_id in allowed} - forbidden
    return result
