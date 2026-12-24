#!/bin/bash
# build.sh: builds brush with the utilities to out/brush.bin (MacBinary), and the disk's starter.
set -e
. "$(dirname "$0")/env.sh"
[ -d "$ROOT/target/lib/ppc" ] && [ -d "$ROOT/target/std" ] || "$ROOT/tools/prepare.sh"
mkdir -p "$ROOT/out"
cd "$ROOT/brush"
"$ROOT/tools/cargo-mac.sh" build -p brush-shell --no-default-features --features minimal,experimental-bundled-coreutils
cp "$ROOT/target/cargo/powerpc-apple-macos9/release/brush" "$ROOT/out/brush.bin"
python3 "$SDK/tools/macapp.py" --cpu ppc --lib "$ROOT/target/lib" --background-only --name starter \
  -o "$ROOT/out/starter.bin" "$ROOT/tools/starter.c" > /dev/null
ls -l "$ROOT/out"
