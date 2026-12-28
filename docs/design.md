# Wildledger (working name): design

A free program that runs on your own computer and shows your MTG Arena
collection: what you own, what your decks are missing and how complete each set
is, with export to spreadsheet and deck-builder formats.

## Goals
- Full collection with one command, no typing of card names.
- Card names in every language Arena ships.
- Pages: collection, decks (with wildcard cost), sets, export.
- macOS and Windows. No third-party Python packages.

## Non-goals
Overlay, match tracking, draft assistant, accounts, uploading data anywhere.

## Approaches considered
1. Website: cannot read the game, so users would have to import files by hand.
2. Local server with the interface in the browser (chosen): one codebase for
   both systems, no build step, small enough to audit.
3. Native or Electron app: nicer to install, much more work and weight.

## How it works
- Card data comes from Arena's local SQLite database.
- Decks and wildcards come from `Player.log` (no special permissions).
- The collection is read from Arena's memory, read-only, by
  `python -m wildledger scan`. Reference cards are taken from your own decks.
- The server listens on 127.0.0.1 only. Card images are loaded from Scryfall.

## Constraints
- Reading game memory is against Wizards' Terms of Use; the README must say so.
- Fan Content Policy: free, marked unofficial, no Wizards trademarks in the name.

## Later
Deck suggestions from your collection, packaged downloads, history of changes.
