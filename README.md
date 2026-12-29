# Wildledger

[Italiano](README.it.md)

A free, open-source **MTG Arena collection exporter and tracker**. See every card
you own, export your collection to Excel, CSV, JSON or a deck-list text, find
what a deck is missing and how far along each set is, on your own computer.

> **Read this first.** To get your full collection, Wildledger reads the memory
> of the running game. It only reads, but the
> [Wizards of the Coast Terms of Use](https://company.wizards.com/en/legal/terms)
> do not allow unauthorised software that reads the game. Your account could be
> suspended or closed. Using Wildledger is your choice and your risk.

![Collection page](docs/screenshots/collection.jpg)

![Deck page: mana curve, legality and missing cards](docs/screenshots/deck.jpg)

*Screenshots show an invented demo collection. Card images © Wizards of the Coast, served by Scryfall.*

## What you can do

- Browse your cards with images, filters and a search such as
  `t:creature o:draw r:rare c:wu mv<=2 q<4`.
- Check your decks: mana curve, colour sources, opening-hand odds, a sample
  hand, legality, and the wildcards you still need. Paste a list to check it, or
  compare two lists.
- Plan wildcards across several decks at once.
- Follow set completion and see which unopened packs hold the most cards you miss.
- See what you gained since the previous reading.
- Export to Excel, CSV, JSON or deck-list text, or save a picture of your totals.
- Use it in English, Italian, French, German, Spanish, Portuguese, Japanese or
  Korean.

## Status

| | |
|---|---|
| macOS, Apple silicon | Early version. Tried on very few machines. |
| macOS, Intel | Not built or tried. |
| Windows 11 | Early version. Tried on one PC: reading the collection worked. |

## Download

**[Download the latest version](https://github.com/gasparegas/wildledger/releases/latest)**: a `.dmg` for Macs with
Apple silicon and a `setup.exe` for Windows 11. On a Mac, drag Wildledger to
Applications, then read [the unknown developer warning](#the-unknown-developer-warning).
The Windows installer is not signed, so Windows may warn you about it.

## Build and install on macOS

You need [Rust](https://rustup.rs) and Apple's command line tools
(`xcode-select --install`).

```bash
git clone https://github.com/gasparegas/wildledger.git
cd wildledger
cargo install tauri-cli
desktop/package.sh
```

The disk image is written to `desktop/target/release/bundle/dmg`. Open it and
drag Wildledger to Applications.

### The unknown developer warning

Wildledger is not signed with an Apple Developer ID and not notarised, so Apple
has not checked it. macOS may block a copy that was downloaded or received from
someone else. Only go on if you trust where it came from. Apple
[describes the steps](https://support.apple.com/guide/mac-help/mh40616/mac):

1. Open the app once and dismiss the warning.
2. Choose Apple menu > **System Settings** > **Privacy & Security**, and scroll
   to **Security**.
3. Click **Open Anyway**. The button is there for about an hour after step 1.
4. Enter your login password.

If macOS says the app is **damaged** instead, these steps do not apply. Do not
force it open; please report it.

## Build and install on Windows

You need [Rust](https://rustup.rs), the Visual Studio Build Tools with
*Desktop development with C++*, [Git for Windows](https://git-scm.com/download/win)
and [Python](https://www.python.org/downloads/). In Git Bash:

```bash
git clone https://github.com/gasparegas/wildledger.git
cd wildledger
cargo install tauri-cli
desktop/package.sh
```

The installer is written to `desktop/target/release/bundle/nsis`. It is not
signed, so Windows may warn you about it. Reading the collection asks for no
password, and did not need administrator rights on the PC it was tried on.

## First use

1. In Arena, turn on *Options → Account → Detailed Logs (Plugin Support)* and
   restart the game.
2. You need at least one deck you built yourself, with a few different cards in
   four copies. Wildledger uses them to recognise your collection. Accounts with
   only starter or Brawl decks cannot be read yet.
3. Leave Arena open and press **Update collection**. It can take a few minutes.

Press it again after opening packs.

## Why it asks for your password on macOS

Your full collection exists only in the memory of the running game, and macOS
lets only an administrator read another program. macOS shows its own password
window; Wildledger does not see or store the password. Only a small separate
program, `wildledger-scan`, gets the raised rights. It reads, prints the card
counts and exits. It opens no network connection.

### "Don't ask me again" (optional)

Ticking it installs a copy of that small program which keeps its rights:

| File in `/Library/PrivilegedHelperTools` | What it is |
|---|---|
| `io.github.gasparegas.wildledger-scan` | the reader, owned by root, set-uid |
| `io.github.gasparegas.wildledger-scan.uid` | the number of the one user allowed to use it |

It only looks for that user's Arena process. Be aware that **any program you run
can use it to read your collection**, and it stays on the Mac if you delete the
app. After an app update you are asked for the password once more.

To remove it, use **Remove the reader** in the app before deleting the app. If
the app is already gone, run this in Terminal:

```bash
sudo rm -f /Library/PrivilegedHelperTools/io.github.gasparegas.wildledger-scan \
  /Library/PrivilegedHelperTools/io.github.gasparegas.wildledger-scan.uid
```

## Uninstall

On macOS, remove the reader as above, move Wildledger to the Bin, then delete these folders
in your Library if you want your data gone too:

- `~/Library/Application Support/Wildledger`
- `~/Library/Caches/io.github.gasparegas.wildledger`
- `~/Library/WebKit/io.github.gasparegas.wildledger`

On Windows, uninstall Wildledger from *Settings > Apps*, then delete
`%APPDATA%\Wildledger` and `%LOCALAPPDATA%\io.github.gasparegas.wildledger`.

## Privacy

No account, no upload of your collection, no usage statistics. The app's internet
requests go to [Scryfall](https://scryfall.com), for set names and card images,
so Scryfall sees your IP address and which cards you view, and once at start to
GitHub, to see whether a newer version is out. Details in [PRIVACY.md](PRIVACY.md). The code is here for you to check.

## The older Python version

The first version of Wildledger runs in your browser, needs Python 3.9 or newer
and uses no third-party packages. Open Arena, then in the `wildledger` folder:

| | macOS | Windows |
|---|---|---|
| Read your collection | `Update collection.command` | `Update collection.bat` |
| Open the app | `Wildledger.command` | `Wildledger.bat` |

`python3 -m wildledger --demo` shows an invented collection without reading the
game. From a terminal: `sudo python3 -B -m wildledger scan` (Windows:
`py -3 -m wildledger scan`), then `python3 -m wildledger`. If Arena is not in the
standard, Steam or Epic folders, set `ARENA_DIR` to the `MTGA` folder (on macOS
after `sudo`). The Python collection reader has not been tried on a real Windows
installation.

## More

[Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) ·
[Security](SECURITY.md) · [Roadmap](docs/roadmap.md)

## Credits and legal

The code is under the [MIT licence](LICENSE). The macOS memory-reading technique
follows
[MTGA-collection-exporter](https://github.com/NthPhantom10/MTGA-collection-exporter)
(see [NOTICE](NOTICE)).

Wildledger is unofficial Fan Content permitted under the Fan Content Policy. Not
approved/endorsed by Wizards. Portions of the materials used are property of
Wizards of the Coast. ©Wizards of the Coast LLC.

The [Fan Content Policy](https://company.wizards.com/en/legal/fancontentpolicy)
covers the use of Wizards' material in free fan projects. It does not give
permission to read the game.
