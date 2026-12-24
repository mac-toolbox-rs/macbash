#!/bin/bash
# rcheck.sh CMD args… : cargo CMD on the compiler for Mac OS 9
S=$SELFHOST; P=$PROJECTS; cd $S/rsrc
export RUSTC=$P/rust-lang-rust/build/host/stage1/bin/rustc RUSTC_BOOTSTRAP=1 CARGO_TARGET_DIR=$WORK/rtarget-fast
export CFG_RELEASE=1.102.0-dev CFG_RELEASE_CHANNEL=dev CFG_VERSION="1.102.0-dev" CFG_COMPILER_HOST_TRIPLE=powerpc-apple-macos9 CFG_RELEASE_NUM=1.102.0
export RUSTC_INSTALL_BINDIR=bin REAL_LIBRARY_PATH_VAR=DYLD_LIBRARY_PATH RUSTC_STAGE=2 DOC_RUST_LANG_ORG_CHANNEL=https://doc.rust-lang.org/nightly CFG_DEFAULT_CODEGEN_BACKEND=llvm
export CARGO_TARGET_POWERPC_APPLE_MACOS9_LINKER=$WORK/rlink-new.sh
export CARGO_TARGET_POWERPC_APPLE_MACOS9_RUSTFLAGS="-C code-model=large -C target-cpu=7450 -C panic=unwind -L native=$SELFHOST/clib-cmd/gc/ppc -L native=$S/sdklib/ppc"
export CARGO_PROFILE_RELEASE_PANIC=unwind CARGO_PROFILE_RELEASE_OPT_LEVEL=3 CARGO_PROFILE_RELEASE_DEBUG=0
export LLVM_CONFIG=$WORK/llvm-config-fast LLVM_USE_LIBCXX=1
export CC_powerpc_apple_macos9=$P/clang-retro-llvm/build/bin/clang AR_powerpc_apple_macos9=$P/clang-retro-llvm/build/bin/llvm-ar
export CFLAGS_powerpc_apple_macos9="-Xclang -mcmodel=large -mcpu=7450 -ffunction-sections -fdata-sections -D_GNU_SOURCE -D_POSIX_TIMERS=1 -DLLVM_CLASSIC_MACOS=1 -isystem $S/sdklib/include"
export CXX_powerpc_apple_macos9=$S/hostfix/bin/clang++ CXXFLAGS_powerpc_apple_macos9="-Xclang -mcmodel=large -mcpu=7450 -ffunction-sections -fdata-sections -D_GNU_SOURCE -D_POSIX_TIMERS=1 -DLLVM_CLASSIC_MACOS=1 -isystem $S/sdklib/include/c++/v1/powerpc-apple-macos9 -isystem $S/sdklib/include/c++/v1 -isystem $S/sdklib/include"
export __CARGO_TESTS_ONLY_SRC_ROOT=$SELFHOST/wt/rust-cmd/library
c=$1; shift
exec $P/rust-lang-rust/build/host/stage0/bin/cargo $c --target powerpc-apple-macos9 -Zbuild-std=std,panic_unwind -Zbuild-std-features=panic-unwind "$@"
