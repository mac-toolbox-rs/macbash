#!/bin/bash
# prepare.sh: builds what brush needs besides its own source, in target/: the SDK's C library
# (target/lib) and a copy of Rust's standard library that can start programs (target/std).
set -e
. "$(dirname "$0")/env.sh"
cd "$ROOT"; mkdir -p target
rm -rf target/sdk target/picolibc target/lib target/std; mkdir target/sdk target/picolibc
git -C "$SDK" archive "$SDK_REF" | tar x -C target/sdk
git -C "$PICOLIBC" archive "$PICOLIBC_REF" | tar x -C target/picolibc
export LLVM_SRC=$LLVM PICOLIBC_SRC=${PICOLIBC_SRC:-$ROOT/target/picolibc}
(cd target/sdk && sh runtime/build.sh "$ROOT/target/lib" && sh runtime/build-libc.sh "$ROOT/target/lib") > target/lib.log 2>&1 ||
  { tail -20 target/lib.log; exit 1; }
cp "$UNWIND/libunwind.a" target/lib/ppc/
mkdir -p target/std; git -C "$RUST" archive "$RUST_REF" library Cargo.toml Cargo.lock | tar x -C target/std
rsync -a --exclude .git --exclude target "$RUST/library/backtrace" target/std/library/      # a submodule
perl -pi -e 's#^libc = \{ path = .*#libc = { path = "'"$ROOT"'/vendor/libc-std" }#' target/std/library/Cargo.toml
# cargo does not look for changes in the sources of std: without this, it goes on with what it compiled before.
find target -maxdepth 6 -type d -path "*/release/.fingerprint/*" \( -name "std-*" -o -name "core-*" -o -name "alloc-*" -o -name "std_detect-*" \) \
  -prune -exec rm -rf {} + 2>/dev/null || true
echo "prepared: target/lib, target/std"
