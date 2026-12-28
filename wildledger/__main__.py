"""python -m wildledger         open the app
python -m wildledger scan    read your collection from Arena (sudo on macOS)
"""
import argparse
import errno
import os
import sqlite3
import sys
import webbrowser

from . import APP_NAME, arena_log, finder, memory, paths
from .app import App
from .cards import CardDatabase
from .demo import make_demo
from .library import load_collection, new_copies, real_copies, save_collection
from .server import make_server


def drop_root() -> None:
    """Become the person who ran sudo again, so a planted link cannot make
    root overwrite a system file and your data does not end up owned by root."""
    uid, gid = os.environ.get("SUDO_UID"), os.environ.get("SUDO_GID")
    if uid and gid and os.geteuid() == 0:
        os.setgroups([])
        os.setgid(int(gid))
        os.setuid(int(uid))


def scan() -> int:
    cards = CardDatabase(paths.card_database()).cards
    decks = arena_log.read_account(paths.log_dir())["decks"]
    if not decks:
        print("No decks of yours were found in Arena's log. Check two things:\n"
              "  1. In Arena: Options > Account > Detailed Logs is on, then restart Arena.\n"
              "  2. You have built at least one deck of your own (starter decks do not count).")
        return 1
    arena = memory.open_arena()
    print("Reading Arena's memory, this can take a few minutes...", flush=True)
    found = finder.find_collection(arena, decks, cards, progress=lambda m: print(m, flush=True))
    drop_root()  # reading needed sudo; writing your files must not
    if not found:
        print("Collection not found. Open the Decks screen in Arena and try again.")
        return 1
    counts, matched, total = found
    target = paths.data_dir() / "collection.json"
    before = real_copies(cards, load_collection(target)[0])
    counts = real_copies(cards, counts)
    save_collection(target, counts)
    print(f"Done: {len(counts)} different cards, {sum(counts.values())} copies "
          f"({matched}/{total} cards from your decks recognised).")
    if before:
        gained = sum(q for i, q in new_copies(counts, before).items() if cards[i].rarity != "basic")
        print(f"New since last time: {gained} copies.")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(prog="wildledger", description=APP_NAME)
    parser.add_argument("command", nargs="?", default="open", choices=["open", "scan"])
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--no-browser", action="store_true")
    parser.add_argument("--demo", action="store_true",
                        help="show an invented collection instead of yours")
    args = parser.parse_args()
    try:
        if args.command == "scan":
            return scan()
        app = App()
        if args.demo:
            app = App(app.db, *make_demo(app.db.cards, paths.log_dir()))
        server = make_server(app, args.port)
    except sqlite3.Error:
        print("Arena's card database could not be read. Open Arena, let it finish "
              "updating, then try again.")
        return 1
    except (FileNotFoundError, PermissionError, memory.ProcessNotFound, ValueError, OSError) as error:
        if getattr(error, "errno", None) == errno.EADDRINUSE or getattr(error, "winerror", None) == 10048:
            print(f"Port {args.port} is in use: Wildledger is probably open already at "
                  f"http://127.0.0.1:{args.port}\nTo open a second copy, add --port 8766.")
            return 1
        print(error)
        return 1
    url = f"http://127.0.0.1:{server.server_address[1]}"
    print(f"{APP_NAME} is running at {url}  (Ctrl+C to stop)")
    if not args.no_browser:
        webbrowser.open(url)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    return 0


if __name__ == "__main__":
    sys.exit(main())
