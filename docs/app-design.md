# Wildledger as a desktop app

## Intent
Anyone who plays Arena should be able to use Wildledger: download it, double-click,
press one button to update the collection. No terminal, no Python.

## Goals
- A real app for macOS and Windows, small and fast.
- Same pages, languages and features as today.
- The system's own password window when permission is needed, with a plain
  sentence saying why. Wildledger never sees or stores the password.

## Non-goals
Overlay, match history, accounts, cloud sync, automatic updates (first version).

## Anti-goals
- Hiding that the app asks for administrator rights, or keeping them without
  being asked to (see "The installed reader").
- Running the whole app as administrator.
- Sending collection data anywhere.

## Approaches considered
| Approach | Gain | Cost |
|---|---|---|
| Tauri, engine rewritten in Rust (chosen) | Small native app, one codebase, reuses the web pages | Rewrite about 1,500 lines of Python |
| Package the Python program | Little work | Larger download, antivirus false positives on Windows |
| Electron | Familiar | Very large, still needs the engine packaged |

## Parts
- `core` (Rust library): card database, log reader, ownership, wildcard plan,
  formats, exports, set completion.
- `scan` (small program): finds Arena by itself, reads the collection, prints the
  result, exits. The only part that ever has raised rights.
- `app` (Tauri): the current pages. The one `api()` function calls Rust commands
  instead of a local web server, so no port is opened.

## Reading the collection
1. The app writes the list of known card ids and the cards from your decks to a
   private temporary file.
2. It starts `scan` with that file. On macOS through the system administrator
   prompt. On Windows without elevation, which should be enough for a program you
   started yourself (not verified); ask through UAC only if access is refused.
3. `scan` prints the counts. It writes no files and opens no connections.
4. The app, running as you, checks the result and saves it.

Risk to accept: without a paid signing certificate, the `scan` program inside the
app can be replaced by other software running as you, and would then receive
administrator rights at the next update. Today's `sudo` command has the same
weakness.

## The installed reader (macOS, optional)
Ticking "Don't ask me again" copies `scan` to
`/Library/PrivilegedHelperTools`, owned by root and set-uid, after one password
window. It then
- serves only the person who installed it, and takes its request on standard
  input, never a file path;
- looks only for that person's own Arena process;
- checks that the process it holds is that person's Arena, then reads it with
  the same rights the password route has, and ends;
- is replaced (one more password) when the app's copy differs;
- is removed by a button in the app;
- is used only while it is intact (owned by root, set-uid, same program,
  installed for this person); otherwise the password window is used.

What it does not protect against: any program run by that person can use it to
read their own collection, and a replaced app could install something else.
Deleting the app leaves the reader behind until it is removed from the app.
Installed from a copy marked as downloaded, the reader keeps macOS's quarantine
mark and still runs: tried once, on one Mac, after allowing the app.

The app explains why the password is needed, and what stays on the Mac, before
asking.

## Data
Same folder and `collection.json` as the Python version, so your collection
carries over. Saved lists and plan choices live in the browser today; the app
keeps them in a file in that folder. Lists saved in the browser are not moved
over automatically.

## Network
Scryfall only, for card images and set names, as today.

## First start
A screen that says, in the player's language: this is unofficial, Wizards' terms
do not allow software that reads the game, using it is your choice. Then three
steps: turn on Detailed Logs, open Arena, press Update collection.

## Staying honest during the rewrite
The Python version stays until the app matches it. Both run the same test data
and must produce the same results.

## Distribution
Unsigned builds: macOS and Windows will warn about an unknown developer on first
start, and the download page explains how to open it. The Windows build needs a
Windows machine; free automated builds require a public repository, which is a
separate decision.

## Stages
1. Prove that reading works through the macOS password window.
2. `core` in Rust, matching the Python results.
3. The app window with the current pages.
4. `scan` and the Update button.
5. macOS download.
6. Windows build and a real test on Windows.
