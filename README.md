# Wildledger

Your MTG Arena collection, on your own computer: browse every card you own,
see what a deck is missing, track sets and export to Excel.

No account, no upload, no third-party Python packages.

> **Read this first.** To get your full collection, Wildledger reads the memory
> of the running game. It never writes to it, but Wizards' Terms of Use do not
> allow unauthorised software that reads the game. Using it is your choice and
> your risk, including the risk to your account.

![Collection page](docs/screenshots/collection.jpg)

![Deck page: mana curve, legality and missing cards](docs/screenshots/deck.jpg)

*Screenshots show the invented demo collection. Card images © Wizards of the Coast, served by Scryfall.*

## What you get

- **Collection**: every card you own, with images, filters and an advanced
  search (`t:creature o:draw r:rare c:wu mv<=2 q<4`). Open a card for its full
  text, printings and the wildcards needed to complete four copies.
- **Decks**: mana curve, colour sources, opening-hand odds, a sample hand, and
  "paste a list" to see what you are missing.
- **Formats**: which cards and lists are legal in Standard, Pioneer, Historic
  and Timeless, using the set and ban data Arena itself received.
- **Saved lists**: ranked by the wildcards you still need.
- **Plan**: pick several decks and see the wildcards they need together and
  which ones you can finish right now.
- **Share**: a picture of your collection totals, made on your computer.
- **Sets**: how much of each set you own, and which unopened packs still hold
  the most cards you are missing.
- **Since last time**: the cards you gained between two readings.
- **Export**: Excel (`.xlsx`), CSV, JSON and deck-builder text.
- **Guide**: wildcards, rarity, the Vault and formats in plain words.
- Interface, card names and card text in English, Italian, French, German,
  Spanish, Portuguese, Japanese and Korean.
- Open any set and see the cards you are still missing.
- Which cards to craft first, and a side-by-side comparison of two lists,
  sideboard included.
- A one-line answer on every deck: what to craft, and whether your wildcards cover it.
- Move between cards with the arrow keys, press / to search; the page tells
  you when a new scan is ready.
- Usable with a keyboard and a screen reader; nothing is shown by colour alone.

See [the roadmap](docs/roadmap.md) for what comes next.

## Requirements

Python 3.9 or newer, and MTG Arena installed. In Arena turn on
*Options → Account → Detailed Logs (Plugin Support)* and restart the game.

## Use it

```bash
git clone https://github.com/gasparegas/wildledger.git
```

Open Arena, then in the `wildledger` folder:

| | macOS | Windows |
|---|---|---|
| Read your collection | double-click `Update collection.command` | double-click `Update collection.bat` |
| Open the app | double-click `Wildledger.command` | double-click `Wildledger.bat` |

Want a look first? `python3 -m wildledger --demo` shows an invented
collection and needs no password.

From a terminal: `sudo python3 -B -m wildledger scan` (Windows:
`py -3 -m wildledger scan`), then `python3 -m wildledger`. macOS asks for your
password during the scan because only an administrator may read another program.

The collection is recognised using the cards in your own decks, so you never
type a card name. It takes a few minutes. Run `scan` again after opening packs.
This needs at least one deck you built yourself, with a few different cards in
four copies; accounts with only starter or Brawl decks cannot be read yet.

Arena is looked for in the standard, Steam (any library) and Epic folders. If
yours is elsewhere, set `ARENA_DIR` to the `MTGA` folder, after `sudo` on macOS:
`sudo ARENA_DIR=/path/to/MTGA python3 -B -m wildledger scan`.

## Desktop app (in progress)

The same pages in a window of their own, with an **Update collection** button
instead of a terminal. There is no download yet: build it with
[Rust](https://rustup.rs) installed.

```bash
cargo install tauri-cli
desktop/package.sh
```

The disk image ends up in `desktop/target/release/bundle/dmg`. It is not signed,
so on first opening macOS stops it: allow it under *System Settings → Privacy &
Security → Open Anyway*. Reading the collection through the app's password
window has not been tried on a real game yet. Windows: not built yet.

## Status

Early version. The collection reader has been used on macOS. **The Windows
reader has not been tried on a real installation yet**: reports are welcome.

## Privacy

The server listens only on your computer. Your browser makes the only outside
requests, to [Scryfall](https://scryfall.com): the list of set names and the card
images, so Scryfall can tell which cards you look at.
Your data is stored in `~/Library/Application Support/Wildledger` (macOS) or
`%APPDATA%\Wildledger` (Windows).

## Development

```bash
python3 -m unittest
node tests/test_search.js
cargo test --manifest-path desktop/Cargo.toml
```

The Rust engine must answer exactly as the Python one. After changing what the
Python engine answers, run `python3 tests/golden.py` and then the Rust tests.
The app's tests need `desktop/package.sh` to have run once.

## Credits and legal

The memory-reading technique follows
[MTGA-collection-exporter](https://github.com/NthPhantom10/MTGA-collection-exporter)
(see `NOTICE`). Code is under the MIT licence.

Wildledger is unofficial Fan Content permitted under the Fan Content Policy.
Not approved/endorsed by Wizards. Portions of the materials used are property
of Wizards of the Coast. ©Wizards of the Coast LLC.
