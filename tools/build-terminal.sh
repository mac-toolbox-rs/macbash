#!/bin/bash
# build-terminal.sh: builds Terminal, out/terminal.bin, with its icon.
set -e
. "$(dirname "$0")/env.sh"
python3 "$ROOT/target/sdk/tools/macapp.py" --cpu ppc --lib "$ROOT/target/lib" --name Terminal --creator bTrm --size 5120 --min-size 2048 \
  -o "$ROOT/out/terminal.bin" "$ROOT/terminal/terminal.c" -- -Wall -Wextra
"$ROOT/tools/icon.py" "$ROOT/out/terminal.bin" bTrm
