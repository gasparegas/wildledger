# Privacy

This describes what the code in this repository does. Wildledger has no server,
no account and no usage statistics.

## What it reads

- Arena's log files and card database on your computer.
- The memory of the running Arena process, only when you update the collection,
  to count the cards you own.

## What it keeps

| Where (macOS) | What |
|---|---|
| `~/Library/Application Support/Wildledger` | your collection, the previous reading, format rules, saved lists, plan choices and a few app settings |
| `~/Library/Caches/io.github.gasparegas.wildledger` and `~/Library/WebKit/io.github.gasparegas.wildledger` | files kept by the system web view, such as settings and cached images |
| `/Library/PrivilegedHelperTools` | the optional reader, and the number of the user allowed to use it |

On Windows the data folder is `%APPDATA%\Wildledger` (not tried).

During a reading, a temporary file readable only by you holds the card
identifiers to look for. It is removed afterwards.

Exports and pictures are saved only where you choose.

## What goes on the network

Requests go to Scryfall, and to GitHub once each time the app opens:

- `api.scryfall.com`: the list of set names and card image lookups.
- `cards.scryfall.io`: card images.
- `api.github.com`: the desktop app asks whether a newer version was released.
  Nothing about you or your collection is sent, and it downloads nothing by itself.

As with any website, Scryfall sees your IP address, and the images requested show
which cards you are looking at. See Scryfall's own privacy policy. Your
collection file is not sent. The reader program opens no connections.

## Removing your data

See "Uninstall" in the [README](README.md#uninstall).
