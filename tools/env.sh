# Sourced by the other scripts: where the sibling projects are.
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
PROJECTS=${CLASSIC_MAC_PROJECTS:-$(dirname "$ROOT")}
LLVM=$PROJECTS/clang-retro-llvm
SDK=$PROJECTS/clang-retro-mac-sdk
SDK_REF=${SDK_REF:-brush-build}            # the branch of the SDK that the C library is built from
RUST=$PROJECTS/rust-lang-rust
STD_PATCH=$PROJECTS/toolchain-macos9/test-programs/self-host/command/std-command.patch
TARGET_SPEC=$PROJECTS/toolchain-macos9/test-programs/rust-std/targets/powerpc-apple-macos9.json
UNWIND=$PROJECTS/toolchain-macos9/test-programs/rust-std/clib/gc/ppc
PEF_LD=${PEF_LD:-$ROOT/host/pef-ld}
export CLANG=$LLVM/build/bin/clang
