#!/bin/sh
# Double-click to read your collection. Keep Arena open.
# macOS asks for your password: only an administrator may read another program.
cd "$(dirname "$0")" && sudo python3 -B -m wildledger scan
printf '\nPress Return to close.'; read -r _
