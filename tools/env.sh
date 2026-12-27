# Sourced by the other scripts: where the sibling projects are.
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
PROJECTS=${CLASSIC_MAC_PROJECTS:-$(dirname "$ROOT")}
LLVM=$PROJECTS/clang-retro-llvm
SDK=$PROJECTS/clang-retro-mac-sdk
# unix-user: fork/main, and the user's name from /etc/passwd. Back to fork/main when that is merged.
SDK_REF=${SDK_REF:-unix-user}              # what the C library is built from: main on GitHub, as fetched last
PICOLIBC_REF=${PICOLIBC_REF:-fork/main}    # the same for its portable half, clang-retro-picolibc
RUST=$PROJECTS/rust-lang-rust
RUST_REF=${RUST_REF:-fork/main}            # the same for Rust's standard library
TARGET_SPEC=$PROJECTS/toolchain-macos9/test-programs/rust-std/targets/powerpc-apple-macos9.json
UNWIND=$PROJECTS/toolchain-macos9/test-programs/rust-std/clib/gc/ppc
PEF_LD=${PEF_LD:-$ROOT/host/pef-ld}
export CLANG=$LLVM/build/bin/clang
