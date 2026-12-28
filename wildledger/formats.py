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
                                   ("legalSets", "bannedTitleIds", "allowedTitleIds",
                                    "individualCardQuotas")}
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
        saved = json.loads(cache.read_text(encoding="utf-8"))
        if all(isinstance(rules["legalSets"], list) and isinstance(rules["bannedTitleIds"], list)
               and isinstance(rules["allowedTitleIds"], list) for rules in saved.values()):
            return saved
    except (OSError, ValueError, KeyError, TypeError, AttributeError):
        pass
    return {}


def legal_names(cards: dict, formats: dict) -> dict:
    """Format id -> name keys of the cards it allows.

    A card is in if any printing is in a legal set under a title that is not
    banned: Arena bans titles, not card names.
    """
    result = {}
    for key, rules in formats.items():
        sets = set(rules["legalSets"])
        banned = set(rules["bannedTitleIds"])
        allowed = set(rules["allowedTitleIds"])
        paper_only = key in ("standard", "pioneer")
        result[key] = {
            name_key(c.name) for c in cards.values()
            # Half-card records (split cards, prepared spells) are not cards of their own.
            if c.primary and c.title_id not in banned
            and not (paper_only and c.name.startswith("A-"))
            and (c.set in sets or c.digital_set in sets or c.title_id in allowed)}
    return result


def copy_limits(cards: dict, formats: dict) -> dict:
    """Format id -> {name key: most copies}, for restricted cards."""
    result = {}
    for key, rules in formats.items():
        limits = {int(title): quota.get("max", 4)
                  for title, quota in (rules.get("individualCardQuotas") or {}).items()}
        result[key] = {name_key(c.name): limits[c.title_id]
                       for c in cards.values() if c.title_id in limits}
    return result
