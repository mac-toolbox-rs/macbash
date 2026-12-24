#!/bin/bash
# cargo-mac.sh COMMAND ARGS...: cargo for Mac OS 9 (PowerPC), in the current workspace.
. "$(dirname "$0")/env.sh"
export RUSTC=$RUST/build/host/stage1/bin/rustc RUSTC_BOOTSTRAP=1
export __CARGO_TESTS_ONLY_SRC_ROOT=$ROOT/target/std/library
export MAC_CLANG=$CLANG MAC_SDK=$ROOT/target/sdk CARGO_TARGET_DIR=$ROOT/target/cargo
# Small: Mac OS reads a program whole each time it starts.
export RUSTFLAGS="-C linker=$ROOT/tools/link.sh -C code-model=large -C panic=unwind"
export CARGO_PROFILE_RELEASE_PANIC=unwind CARGO_PROFILE_RELEASE_LTO=${LTO:-fat}
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=${CGU:-1} CARGO_PROFILE_RELEASE_OPT_LEVEL=${OPT:-s}
command=$1; shift
exec cargo $command --profile release -Zbuild-std=std,panic_unwind \
  -Zbuild-std-features=compiler-builtins-mem,panic-unwind -Zjson-target-spec --target "$TARGET_SPEC" "$@"
