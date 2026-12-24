#!/bin/bash
# link.sh: rustc's linker for brush (a large TOC, a pool of its own, the console window) and for the SSH
# server's programs, which have no windows and need less memory. sshd has the type of a program that
# Mac OS starts from the Extensions folder.
. "$(dirname "$0")/env.sh"
out=; args=()
while [ $# -gt 0 ]; do
  case $1 in -flavor) shift ;; -o) out=$2; shift ;; *) args+=("$1") ;; esac
  shift
done
case $(basename "$out") in
  sshd*) kind=(--name sshd --type appe --creator SSHd --background-only --size 8192 --min-size 6144 --pool 4096 --stack 262144) ;;
  sftp*) kind=(--name sftp-server --background-only --size 4096 --min-size 3072 --pool 1536 --stack 262144) ;;
  *) kind=(--name brush --size 49152 --min-size 40960 --pool 16384 --stack 524288) ;;
esac
exec "$PEF_LD" -o "$out" --pef "$out.pef" --map "$out.map" --entry __crt_main \
  --imports "$SDK/tools/link/imports.json" "${kind[@]}" \
  "${args[@]}" -L"$ROOT/target/lib/ppc" -L"$UNWIND" -lunwind -lmacconsole -lmacos -lc -lmacrt
