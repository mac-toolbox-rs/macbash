#!/bin/bash
# cargo-disk.sh FOLDER [make-disk.py's options]: a disk with cargo, rustc and pef-ld for the Mac beside bash.
# They come from host/mac/ (README.md says what is there).
root=$(cd "$(dirname "$0")/.." && pwd); folder=$1; shift
exec python3 "$root/tools/make-disk.py" "$folder" --size 900 --rust "$@"
