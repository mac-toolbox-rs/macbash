#!/bin/bash
# build-installer.sh: builds the program Install MacBash, out/installer.bin, with its icon.
set -e
. "$(dirname "$0")/env.sh"
python3 "$ROOT/target/sdk/tools/macapp.py" --cpu ppc --lib "$ROOT/target/lib" --name "Install MacBash" --creator bIns --size 4096 --min-size 2048 \
  -o "$ROOT/out/installer.bin" "$ROOT/installer/installer.c" -- -Wall -Wextra
"$ROOT/tools/icon.py" "$ROOT/out/installer.bin" bIns
