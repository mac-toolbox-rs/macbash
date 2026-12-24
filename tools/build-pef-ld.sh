#!/bin/bash
# build-pef-ld.sh: builds the linker that runs in Mac OS 9, out/pef-ld.bin, from main of the forks: lld and LLVM (LLVM_REF),
# and self-host/pefld.cpp of the toolchain repository (TOOLCHAIN_REF). After tools/prepare.sh, whose C library it takes.
# Everything it makes is in target/pef-ld. JOBS=N: so many compilers at once. HOST_CLANG=FOLDER: the folder of the clang and
# clang++ to compile with, when the ones in clang-retro-llvm/build are from before llvm pull request 2 (2026-12-24): those
# stop at LLVM's FunctionComparator.cpp.
set -e
. "$(dirname "$0")/env.sh"
export LLVM_REF=${LLVM_REF:-fork/main} BINDIR=$LLVM/build/bin HOST_CLANG=${HOST_CLANG:-$LLVM/build/bin}
work=$ROOT/target/pef-ld; src=$work/src; build=$work/build; export MACLIB=$work/lib; mkdir -p "$work"
commit=$(git -C "$LLVM" rev-parse "$LLVM_REF")
if [ "$(cat "$work/commit" 2>/dev/null)" != "$commit" ]; then
  rm -rf "$src.new"; mkdir "$src.new"
  git -C "$LLVM" archive "$commit" llvm lld cmake third-party libunwind libcxx libcxxabi libc runtimes | tar x -C "$src.new"
  mkdir -p "$src"; rsync -rlc --delete "$src.new/" "$src/"; rm -rf "$src.new"      # only what changed is compiled again
  echo "$commit" > "$work/commit"
fi
if [ ! -f "$MACLIB/ppc/libc++.a" ] || [ "$ROOT/target/lib/ppc/libc.a" -nt "$MACLIB/ppc/libc.a" ]; then
  mkdir -p "$MACLIB"; rsync -a "$ROOT/target/lib/" "$MACLIB/"
  CPUS=ppc LLVM_SRC=$src sh "$ROOT/target/sdk/runtime/build-libcxx.sh" "$MACLIB" > "$work/libcxx.log" 2>&1 || { tail -20 "$work/libcxx.log"; exit 1; }
fi
off=(); for x in PLUGINS ASSERTIONS ZLIB ZSTD LIBXML2 LIBEDIT PIC BACKTRACES CRASH_OVERRIDES UNWIND_TABLES; do off+=("-DLLVM_ENABLE_$x=OFF"); done
for x in TESTS BENCHMARKS EXAMPLES DOCS; do off+=("-DLLVM_INCLUDE_$x=OFF"); done
# Functions that are in the headers and not in the library.
for x in GETAUXVAL DEREGISTER_FRAME REGISTER_FRAME MALLINFO SBRK UNW_ADD_DYNAMIC_FDE; do off+=("-DHAVE_$x=0"); done
[ -f "$build/build.ninja" ] || cmake -G Ninja -S "$src/llvm" -B "$build" -DCMAKE_TOOLCHAIN_FILE="$ROOT/tools/pef-ld/macos9.cmake" \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS_RELEASE="-O2 -DNDEBUG" -DCMAKE_C_FLAGS_RELEASE="-O2 -DNDEBUG" \
  -DLLVM_ENABLE_PROJECTS=lld -DLLVM_TARGETS_TO_BUILD=PowerPC -DLLVM_HOST_TRIPLE=powerpc-apple-macos9 \
  -DLLVM_DEFAULT_TARGET_TRIPLE=powerpc-apple-macos9 -DLLVM_NATIVE_TOOL_DIR="$BINDIR" -DLLVM_TABLEGEN="$BINDIR/llvm-tblgen" \
  "${off[@]}" > "$work/cmake.log" 2>&1 || { tail -30 "$work/cmake.log"; exit 1; }
# lld's library for PEF, and what it needs of LLVM.
ninja -C "$build" ${JOBS:+-j $JOBS} lldPEF > "$work/ninja.log" 2>&1 || { grep -A12 "error:\|FAILED" "$work/ninja.log" | head -40; exit 1; }
TOOLCHAIN=$PROJECTS/rust-classic-mac-toolchain; ref=${TOOLCHAIN_REF:-origin/main}
git -C "$TOOLCHAIN" show "$ref:self-host/pefld.cpp" > "$work/pefld.cpp"
inc="$MACLIB/include"
"$HOST_CLANG/clang++" --target=powerpc-apple-macos9 -O2 -Xclang -mcmodel=large -mcpu=750 -std=c++17 -fno-exceptions -fno-rtti \
  -ffunction-sections -fdata-sections -D_GNU_SOURCE -D_POSIX_TIMERS=1 -UMacintosh -DLLVM_CLASSIC_MACOS=1 \
  -isystem "$inc/c++/v1/powerpc-apple-macos9" -isystem "$inc/c++/v1" -isystem "$inc" \
  -I"$src/lld/include" -I"$src/llvm/include" -I"$build/include" -c "$work/pefld.cpp" -o "$work/pefld.o"
mkdir -p "$ROOT/out"
"$PEF_LD" -o "$ROOT/out/pef-ld.bin" --pef "$work/pef-ld.pef" --map "$work/pef-ld.map" --entry __crt_main \
  --imports "$ROOT/target/sdk/tools/link/imports.json" --background-only --size 49152 --min-size 49152 --pool 32768 \
  --stack 1048576 --name pef-ld --gc-sections "$work/pefld.o" "$build"/lib/liblld*.a "$build"/lib/libLLVM*.a \
  -L"$MACLIB/ppc" -lc++ -lc++abi -lunwind -lmacos -lc -lmacrt
ls -l "$ROOT/out/pef-ld.bin"
