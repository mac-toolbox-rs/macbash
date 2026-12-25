#!/bin/bash
# build-host-ld.sh: builds the linker that the other scripts use on this computer, host/pef-ld, from main of the LLVM fork
# (LLVM_REF). Only lld's part is compiled; the rest is in clang-retro-llvm/build.
set -e
. "$(dirname "$0")/env.sh"
work=$ROOT/target/host-ld; ref=${LLVM_REF:-fork/main}; b=$LLVM/build
rm -rf "$work"; mkdir -p "$work/gen/lld/Common" "$work/src"; cd "$work"
git -C "$LLVM" archive "$ref" lld | tar x -C src
"$b/bin/llvm-tblgen" -gen-opt-parser-defs -I "$LLVM/llvm/include" -I src/lld/PEF src/lld/PEF/Options.td -o gen/Options.inc
printf '#define LLD_VERSION_STRING "%s"\n' "$(git -C "$LLVM" rev-parse --short "$ref")" > gen/lld/Common/Version.inc
echo '#undef LLD_REVISION' > gen/VCSVersion.inc
cat > main.cpp <<'X'
#include "lld/Common/Driver.h"
#include "llvm/Support/raw_ostream.h"
namespace lld::pef { bool link(llvm::ArrayRef<const char *>, llvm::raw_ostream &, llvm::raw_ostream &, bool, bool); }
int main(int argc, char **argv) {
  std::vector<const char *> a(argv, argv + argc);
  return !lld::pef::link(a, llvm::outs(), llvm::errs(), true, false);
}
X
export include="-I gen -I src/lld/include -I src/lld/PEF -I src/lld -I $b/tools/lld/include -I $b/include -I $LLVM/llvm/include"
printf '%s\n' src/lld/{PEF,XCOFF,Common}/*.cpp main.cpp |
  xargs -P 8 -I F sh -c 'clang++ -std=c++17 -O2 -fno-exceptions -fno-rtti -w $include -c F -o "$(echo F | tr / _).o"'
clang++ -o pef-ld ./*.o "$b"/lib/libLLVM*.a -lz -lzstd -lcurses -llzma -L/opt/homebrew/lib 2> link.log || { tail -20 link.log; exit 1; }
mkdir -p "$ROOT/host"; cp pef-ld "$ROOT/host/pef-ld.new"; mv "$ROOT/host/pef-ld.new" "$ROOT/host/pef-ld"; ls -l "$ROOT/host/pef-ld"
