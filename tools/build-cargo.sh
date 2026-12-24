#!/bin/bash
# build-cargo.sh: builds the cargo that runs in Mac OS 9 to host/mac/cargo.bin, over our C library: it asks the terminal
# for its width, and shows its progress. The sources are in host/cargo-src (not in git): cargo 0.101.0 and the crates that
# the self-hosting work patched (rust-classic-mac-toolchain, branch self-host-patches, self-host/cargo).
set -e
. "$(dirname "$0")/env.sh"
export LIBSQLITE3_FLAGS='-DSQLITE_DEFAULT_UNIX_VFS="unix-dotfile"'
export CC_powerpc_apple_macos9=$CLANG AR_powerpc_apple_macos9=$LLVM/build/bin/llvm-ar
export CFLAGS_powerpc_apple_macos9="-Xclang -mcmodel=large -ffunction-sections -fno-strict-aliasing -Wno-incompatible-pointer-types -isystem $ROOT/target/lib/include"
export EXTRA_OBJECT=$ROOT/target/cargo-gap.o
"$CLANG" --target=powerpc-apple-macos9 -O2 -isystem "$ROOT/target/lib/include" -c "$ROOT/tools/cargo-gap.c" -o "$EXTRA_OBJECT"
cd "$ROOT/host/cargo-src/cargo/cargo-0.101.0"
LTO=off CGU=16 OPT=3 "$ROOT/tools/cargo-mac.sh" build --bin cargo --target-dir "$ROOT/target/cargo-cargo"
cp "$ROOT/target/cargo-cargo/powerpc-apple-macos9/release/cargo" "$ROOT/host/mac/cargo-new.bin"
mv "$ROOT/host/mac/cargo-new.bin" "$ROOT/host/mac/cargo.bin"
