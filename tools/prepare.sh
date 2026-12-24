#!/bin/bash
# prepare.sh: builds what brush needs besides its own source, in target/: the SDK's C library
# (target/lib) and a copy of Rust's standard library that can start programs (target/std).
set -e
. "$(dirname "$0")/env.sh"
cd "$ROOT"; mkdir -p target
rm -rf target/sdk target/lib target/std; mkdir target/sdk
git -C "$SDK" archive "$SDK_REF" | tar x -C target/sdk
export LLVM_SRC=$LLVM PICOLIBC_SRC=$PROJECTS/clang-retro-picolibc
(cd target/sdk && sh runtime/build.sh "$ROOT/target/lib" && sh runtime/build-libc.sh "$ROOT/target/lib") > target/lib.log 2>&1 ||
  { tail -20 target/lib.log; exit 1; }
# The patch is not needed once the branch macos9-command is merged.
mkdir -p target/std; rsync -aL --exclude target "$RUST/library" target/std/
rsync -a "$RUST/Cargo.toml" "$RUST/Cargo.lock" target/std/ 2>/dev/null || true
[ -f target/std/library/std/src/sys/process/unix/macosclassic.rs ] || patch -s -p1 -d target/std < "$STD_PATCH"
# fs::copy reads 256 KB at a time: a call for 8 KB takes a Mac almost as long as one for 64 KB.
python3 "$ROOT/tools/std-copy.py" target/std/library/std/src/sys/fs/unix.rs
perl -pi -e 's#^libc = \{ path = .*#libc = { path = "'"$ROOT"'/vendor/libc-std" }#' target/std/library/Cargo.toml
# cargo does not look for changes in the sources of std: without this, it goes on with the one that it compiled before.
find target -maxdepth 6 -type d -path "*/release/.fingerprint/std-*" -prune -exec rm -rf {} + 2>/dev/null || true
echo "prepared: target/lib, target/std"
