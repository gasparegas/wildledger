"""Where Arena keeps its files and where Wildledger keeps yours."""
import os
import sys
from pathlib import Path


def user_home() -> Path:
    # Under sudo, use the home of the person who ran the command, not root's.
    name = os.environ.get("SUDO_USER")
    return Path(os.path.expanduser(f"~{name}")) if name else Path.home()


def data_dir() -> Path:
    if os.environ.get("WILDLEDGER_HOME"):
        return Path(os.environ["WILDLEDGER_HOME"])
    if sys.platform == "win32":
        return Path(os.environ.get("APPDATA", user_home())) / "Wildledger"
    if sys.platform == "darwin":
        return user_home() / "Library/Application Support/Wildledger"
    return user_home() / ".local/share/wildledger"


def log_dir() -> Path:
    if sys.platform == "win32":
        return user_home() / "AppData/LocalLow/Wizards Of The Coast/MTGA"
    return user_home() / "Library/Logs/Wizards Of The Coast/MTGA"


def install_dirs() -> list:
    if os.environ.get("ARENA_DIR"):
        return [Path(os.environ["ARENA_DIR"])]
    if sys.platform == "win32":
        bases = [os.environ.get("ProgramFiles", r"C:\Program Files"),
                 os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")]
        tails = ["Wizards of the Coast/MTGA", "Steam/steamapps/common/MTGA",
                 "Epic Games/MagicTheGathering"]
        return [Path(b) / t for b in bases for t in tails]
    home = user_home()
    return [home / "Library/Application Support/Steam/steamapps/common/MTGA",
            home / "Library/Application Support/com.wizards.mtga",
            Path("/Users/Shared/Epic Games/MagicTheGathering")]


def card_database() -> Path:
    for root in install_dirs():
        for sub in ("MTGA_Data/Downloads/Raw", "Downloads/Raw"):
            found = list((root / sub).glob("Raw_CardDatabase_*.mtga"))
            if found:
                return max(found, key=lambda p: p.stat().st_mtime)
    raise FileNotFoundError(
        "Arena's card database was not found. Set ARENA_DIR to the MTGA folder.")
