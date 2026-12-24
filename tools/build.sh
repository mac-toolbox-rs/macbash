#!/bin/bash
# build.sh: builds brush with the utilities to out/brush.bin (MacBinary), the SSH server to
# out/sshd.bin and out/sftp-server.bin, and
# the disks' starter and installer.
set -e
. "$(dirname "$0")/env.sh"
[ -d "$ROOT/target/lib/ppc" ] && [ -d "$ROOT/target/std" ] || "$ROOT/tools/prepare.sh"
mkdir -p "$ROOT/out"
cd "$ROOT/brush"
"$ROOT/tools/cargo-mac.sh" build -p brush-shell --no-default-features --features minimal,vt,experimental-bundled-coreutils
cp "$ROOT/target/cargo/powerpc-apple-macos9/release/brush" "$ROOT/out/brush.bin"
cd "$ROOT/sshd"
OPT=3 "$ROOT/tools/cargo-mac.sh" build --target-dir "$ROOT/target/cargo-sshd"
for p in sshd sftp-server; do cp "$ROOT/target/cargo-sshd/powerpc-apple-macos9/release/$p" "$ROOT/out/$p.bin"; done
python3 "$SDK/tools/macapp.py" --cpu ppc --lib "$ROOT/target/lib" --background-only --name starter \
  -o "$ROOT/out/starter.bin" "$ROOT/tools/starter.c" > /dev/null
python3 "$SDK/tools/macapp.py" --cpu ppc --lib "$ROOT/target/lib" --console window --name Install \
  -o "$ROOT/out/installer.bin" "$ROOT/tools/installer.c" > /dev/null
ls -l "$ROOT/out"
