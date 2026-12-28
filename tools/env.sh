# Sourced by the other scripts: where the compilers and the sources of the libraries are.
#
# host/tools has them when tools/fetch-tools.sh has downloaded them: a release of github.com/mac-toolbox-rs/toolchain and the
# sources that it names. Without that folder, they are the sibling projects of this one, which their developers have built.
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
PROJECTS=${CLASSIC_MAC_PROJECTS:-$(dirname "$ROOT")}
FETCHED=${FETCHED-$ROOT/host/tools}
TARGET_SPEC=$ROOT/tools/powerpc-apple-macos9.json
if [ -n "$FETCHED" ] && [ -d "$FETCHED" ]; then
  LLVM=$FETCHED/llvm; SDK=$FETCHED/sdk; PICOLIBC=$FETCHED/picolibc; RUST=$FETCHED/rust
  LLVM_BIN=$FETCHED/clang/bin; MAC_RUSTC=$FETCHED/rustc/bin/rustc; MAC_CARGO=$FETCHED/rustc/bin/cargo
  UNWIND=$FETCHED/rustc/lib/rustlib/powerpc-apple-macos9/lib/self-contained
  PEF_LD=${PEF_LD:-$LLVM_BIN/pef-ld}; SDK_REF=HEAD; PICOLIBC_REF=HEAD; RUST_REF=HEAD
else
  LLVM=$PROJECTS/clang-retro-llvm; SDK=$PROJECTS/clang-retro-mac-sdk; PICOLIBC=$PROJECTS/clang-retro-picolibc; RUST=$PROJECTS/rust-lang-rust
  LLVM_BIN=${LLVM_BIN:-$LLVM/build/bin}; MAC_RUSTC=$RUST/build/host/stage1/bin/rustc; MAC_CARGO=cargo
  UNWIND=$PROJECTS/toolchain-macos9/test-programs/rust-std/clib/gc/ppc
  PEF_LD=${PEF_LD:-$ROOT/host/pef-ld}
  SDK_REF=${SDK_REF:-fork/main}              # what the C library is built from
  PICOLIBC_REF=${PICOLIBC_REF:-fork/main}    # the same for its portable half
  RUST_REF=${RUST_REF:-fork/main}            # the same for Rust's standard library
fi
export CLANG=$LLVM_BIN/clang LLVM_BIN PEF_LD
