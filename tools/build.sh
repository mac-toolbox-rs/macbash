#!/bin/bash
# build.sh: builds brush with the utilities to out/bash.bin (MacBinary), the SSH server to
# out/sshd.bin and out/sftp-server.bin, the client to out/ssh.bin, and
# the disks' starter and installers.
set -e
. "$(dirname "$0")/env.sh"
[ -d "$ROOT/target/lib/ppc" ] && [ -d "$ROOT/target/std" ] || "$ROOT/tools/prepare.sh"
mkdir -p "$ROOT/out"
cd "$ROOT/brush"
"$ROOT/tools/cargo-mac.sh" build -p brush-shell --no-default-features --features minimal,vt,experimental-bundled-coreutils
cp "$ROOT/target/cargo/powerpc-apple-macos9/release/brush" "$ROOT/out/bash.bin"
cp "$ROOT/target/cargo/powerpc-apple-macos9/release/utils" "$ROOT/out/utils.bin"
cd "$ROOT/sshd"
OPT=3 "$ROOT/tools/cargo-mac.sh" build --target-dir "$ROOT/target/cargo-sshd"
for p in sshd sftp-server ssh; do cp "$ROOT/target/cargo-sshd/powerpc-apple-macos9/release/$p" "$ROOT/out/$p.bin"; done
python3 "$ROOT/target/sdk/tools/macapp.py" --cpu ppc --lib "$ROOT/target/lib" --name Terminal --creator bTrm --size 2048 --min-size 1536 \
  -o "$ROOT/out/terminal.bin" "$ROOT/terminal/terminal.c" -- -Wall -Wextra > /dev/null
python3 "$ROOT/target/sdk/tools/macapp.py" --cpu ppc --lib "$ROOT/target/lib" --background-only --name starter \
  -o "$ROOT/out/starter.bin" "$ROOT/tools/starter.c" > /dev/null
python3 "$ROOT/target/sdk/tools/macapp.py" --cpu ppc --lib "$ROOT/target/lib" --console window --name Install \
  -o "$ROOT/out/installer.bin" "$ROOT/tools/installer.c" > /dev/null
python3 "$ROOT/target/sdk/tools/macapp.py" --cpu ppc --lib "$ROOT/target/lib" --console window --name Install \
  -o "$ROOT/out/cargo-installer.bin" "$ROOT/tools/cargo-installer.c" > /dev/null
"$ROOT/tools/build-fetch.py"
ls -l "$ROOT/out"
