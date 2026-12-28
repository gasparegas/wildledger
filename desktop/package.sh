#!/bin/sh
# Build the macOS app and disk image.  Needs: Rust and `cargo install tauri-cli`.
set -e
cd "$(dirname "$0")"
triple=$(rustc -vV | sed -n 's/^host: //p')
cargo build --release -p wildledger-scan
mkdir -p app/binaries
cp target/release/wildledger-scan "app/binaries/wildledger-scan-$triple"
cd app && cargo tauri build "$@"
