# Sourced by the other scripts: where the sibling projects are.
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
PROJECTS=${CLASSIC_MAC_PROJECTS:-$(dirname "$ROOT")}
LLVM=$PROJECTS/clang-retro-llvm
SDK=$PROJECTS/clang-retro-mac-sdk
# long-name-vm: fork/main with two branches that it does not have yet: long-name-guard (names that Mac OS can not keep are
# refused) and vm-file-calls (mac-sdk pull request 24: no freeze with virtual memory on). Back to fork/main then.
SDK_REF=${SDK_REF:-long-name-vm}           # what the C library is built from
PICOLIBC_REF=${PICOLIBC_REF:-fork/main}    # the same for its portable half, clang-retro-picolibc
RUST=$PROJECTS/rust-lang-rust
RUST_REF=${RUST_REF:-fork/main}            # the same for Rust's standard library
TARGET_SPEC=$PROJECTS/toolchain-macos9/test-programs/rust-std/targets/powerpc-apple-macos9.json
UNWIND=$PROJECTS/toolchain-macos9/test-programs/rust-std/clib/gc/ppc
PEF_LD=${PEF_LD:-$ROOT/host/pef-ld}
export CLANG=$LLVM/build/bin/clang
