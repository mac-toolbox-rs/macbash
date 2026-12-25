#!/bin/bash
# build-cmake.sh [CMAKE_WORDS...]: builds CMake (ports/cmake) for Mac OS 9, out/cmake.bin, with the CMake of this computer. After
# tools/prepare.sh and tools/build-llvm.sh, whose C and C++ libraries it takes. All it makes is in target/cmake. JOBS=N: so many compilers at once.
set -e
. "$(dirname "$0")/env.sh"; cd "$ROOT"
export BINDIR=$LLVM/build/bin MAC_LINK='--size 65536 --min-size 32768 --stack 1048576 --gc-sections'
look=target/cmake-root       # what CMake takes for the Mac's own disk
mkdir -p $look/usr/lib; ln -sfn "$ROOT/target/lib/include" $look/usr/include; ln -sfn "$ROOT/target/lib/ppc" $look/usr/lib/macos
[ -f target/cmake/build.ninja ] && [ $# = 0 ] || cmake -G Ninja -S ports/cmake -B target/cmake -DCMAKE_TOOLCHAIN_FILE="$ROOT/tools/cmake/macos9.cmake" \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_C_FLAGS_RELEASE="-Os -DNDEBUG" -DCMAKE_CXX_FLAGS_RELEASE="-Os -DNDEBUG" -DBUILD_TESTING=OFF -DBUILD_CursesDialog=OFF \
  -DBUILD_QtDialog=OFF -DCMake_ENABLE_DEBUGGER=OFF -DCMAKE_USE_OPENSSL=OFF -DCMake_VERSION_NO_GIT=ON -DENABLE_ACL=OFF "$@" > target/cmake.log 2>&1 || { tail -30 target/cmake.log; exit 1; }
ninja -C target/cmake ${JOBS:+-j $JOBS} cmake > target/cmake-ninja.log 2>&1 || { grep -A9 "error:\|FAILED\|undefined" target/cmake-ninja.log | head -40; exit 1; }
cp target/cmake/bin/cmake out/cmake.bin; ls -l out/cmake.bin
