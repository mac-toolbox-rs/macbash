#!/bin/bash
# cargo-disk.sh FOLDER [make-disk.py's options]: a disk with cargo, rustc and pef-ld for the Mac beside brush.
# They come from host/mac/ (README.md says what is there).
root=$(cd "$(dirname "$0")/.." && pwd); m=$root/host/mac; folder=$1; shift
exec python3 "$root/tools/make-disk.py" "$folder" --size 900 --rc "$root/tests/cargorc" \
  --put $m/cargo.bin=bin/cargo --put $m/rustc.bin=bin/rustc --put $m/pef-ld.bin=bin/pef-ld \
  --put $m/sysroot=rust/sysroot --put $m/maclib=rust/maclib --put $m/config.toml=.cargo/config.toml "$@"
