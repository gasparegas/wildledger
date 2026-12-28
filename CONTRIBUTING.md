# Contributing

Bug reports are welcome, especially from Windows and Intel Macs. Say which system
and version you use and what you saw. Do not attach your log or collection files
without checking what is in them.

## Layout

| Path | Contents |
|---|---|
| `wildledger/` | the Python version, and the pages in `web/` shared with the app |
| `desktop/core` | the engine in Rust |
| `desktop/scan` | the memory reader |
| `desktop/app` | the Tauri app |
| `tests/` | Python and JavaScript tests |

## Tests

```bash
python3 -m unittest
node tests/test_search.js
node tests/test_desktop.js
node tests/test_update.js
cargo test --manifest-path desktop/Cargo.toml
```

The app's tests need `desktop/package.sh` to have run once.

The Rust engine must answer exactly as the Python one. After changing what the
Python engine answers, run `python3 tests/golden.py` and then the Rust tests.

## Rules

- No new features that play for you, overlay the game or write to it.
- Keep what the documentation says true: if a change affects the network, stored
  files or raised rights, update `PRIVACY.md` and `SECURITY.md`.
- Test data must be invented.
- Contributions are under the MIT licence.
