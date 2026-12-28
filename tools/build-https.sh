#!/bin/bash
# build-https.sh: builds the libraries with which git and curl speak https (ports/https) to target/https: include/ and libhttps.txt, which
# has the names of the libraries, in the order in which the linker wants them.
set -e
. "$(dirname "$0")/env.sh"
T=$ROOT/target/cargo-https; R=$T/powerpc-apple-macos9/release; to=$ROOT/target/https
export CFLAGS_powerpc_apple_macos9="-Xclang -mcmodel=large -ffunction-sections -fno-strict-aliasing -Wno-incompatible-pointer-types -isystem $ROOT/target/lib/include"
cd "$ROOT/ports/https"
LTO=off CGU=16 OPT=3 "$ROOT/tools/cargo-mac.sh" build --locked --target-dir "$T"
one() { ls -td $1 | head -1; }
mkdir -p "$to/include"
cp -R "$(one "$R/build/curl-sys-*/out/include/curl")" "$to/include/"; cp "$(dirname "$(one "$R/build/libz-sys-*/out/include/zlib.h")")"/z*.h "$to/include/"
cp "$(one "$R/build/curl-sys-*/out/build/libcurl.a")" "$(one "$R/build/libnghttp2-sys-*/out/i/lib/libnghttp2.a")" "$(one "$R/build/libz-sys-*/out/lib/libz.a")" "$to/"
cp "$(one "$R/deps/librustls_ffi-*.a")" "$to/librustls_ffi.a"
echo "$to/libcurl.a $to/libnghttp2.a $to/librustls_ffi.a $to/libz.a" > "$to/libhttps.txt"
