#!/bin/bash
# link.sh: rustc's linker for brush (a large TOC, a pool of its own, the console window).
. "$(dirname "$0")/env.sh"
out=; args=()
while [ $# -gt 0 ]; do
  case $1 in -flavor) shift ;; -o) out=$2; shift ;; *) args+=("$1") ;; esac
  shift
done
exec "$PEF_LD" -o "$out" --pef "$out.pef" --map "$out.map" --entry __crt_main \
  --imports "$SDK/tools/link/imports.json" --size 49152 --min-size 40960 --pool 16384 --stack 524288 \
  --name brush "${args[@]}" -L"$ROOT/target/lib/ppc" -L"$UNWIND" -lunwind -lmacconsole -lmacos -lc -lmacrt
