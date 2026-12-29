#!/bin/sh
# Build the macOS app and disk image.  Needs: Rust and `cargo install tauri-cli`.
set -e
cd "$(dirname "$0")"
triple=$(rustc -vV | sed -n 's/^host: //p')
# Keep the builder's home folder out of the programs: panic messages carry paths.
export RUSTFLAGS="--remap-path-prefix=$HOME=/build ${RUSTFLAGS:-}"
cargo build --release -p wildledger-scan
mkdir -p app/binaries
case "$triple" in *windows*) suffix=.exe ;; *) suffix= ;; esac
program="app/binaries/wildledger-scan-$triple$suffix"
cp "target/release/wildledger-scan$suffix" "$program"
# Sign before the app is built: it carries the hash of exactly these bytes.
[ "$(uname)" != Darwin ] || codesign --force --sign - --identifier wildledger-scan "$program"
# On Windows "python3" is often only a shortcut to the Store, which runs nothing.
python=python3
"$python" -c '' >/dev/null 2>&1 || python=python
"$python" licenses.py
if [ "$(uname)" != Darwin ]; then
    cd app && exec cargo tauri build --bundles nsis "$@"
fi
(cd app && cargo tauri build "$@")
# Signing is done here, not by Tauri: it would sign the reader again and change it.
# Signing the app alone seals the reader as it is.
bundle=target/release/bundle/macos/Wildledger.app
codesign --force --sign - "$bundle"
codesign --verify --deep --strict "$bundle"
cmp "$bundle/Contents/MacOS/wildledger-scan" "$program"
if grep -rqaF "$HOME" "$bundle"; then echo "the bundle still names your home folder" >&2; exit 1; fi

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
image="target/release/bundle/dmg/Wildledger_${version}_${triple%%-*}.dmg"
staging=$(mktemp -d)
cp -R "$bundle" "$staging/"
ln -s /Applications "$staging/Applications"
mkdir -p "$(dirname "$image")"
hdiutil create -quiet -ov -format UDZO -volname Wildledger -srcfolder "$staging" "$image"
rm -rf "$staging"
echo "$image"
