#!/bin/bash
# link.sh: rustc's linker for brush (a large TOC, a pool of its own) and for the SSH server's programs, which
# need less memory, and for cargo (build-cargo.sh). None has windows: brush's are Terminal's (terminal/). sshd has the type of a program that
# Mac OS starts from the Extensions folder. main runs in a preemptive task where the program does not call the Toolbox, which
# pef-ld finds out; bash and utils do for ps and shutdown, and sshd to install itself, but on the main thread
# (--main-task). cargo has it too: its SQLite can load plug-ins (dlopen), for which pef-ld would keep main on the main thread,
# but it loads none.
. "$(dirname "$0")/env.sh"
out=; args=()
while [ $# -gt 0 ]; do
  case $1 in -flavor) shift ;; -o) out=$2; shift ;; *) args+=("$1") ;; esac
  shift
done
case $(basename "$out") in
  sshd*) kind=(--name sshd --type appe --creator SSHd --background-only --main-task --size 8192 --min-size 6144 --pool 4096 --stack 262144) ;;
  ssh*) kind=(--name ssh --background-only --size 8192 --min-size 5120 --pool 2048 --stack 262144) ;;   # also scp and sftp
  sftp*) kind=(--name sftp-server --background-only --size 4096 --min-size 3072 --pool 1536 --stack 262144) ;;
  utils*) kind=(--name utils --background-only --main-task --size 8192 --min-size 4096 --pool 1024 --stack 262144) ;;
  cargo*) kind=(--name Cargo --background-only --main-task --size 131072 --min-size 131072 --pool 65536 --stack 2097152) ;;
  *) kind=(--name bash --background-only --main-task --size 49152 --min-size 40960 --pool 16384 --stack 524288) ;;
esac
exec "$PEF_LD" -o "$out" --pef "$out.pef" --map "$out.map" --entry __crt_main \
  --imports "$ROOT/target/sdk/tools/link/imports.json" "${kind[@]}" \
  "${args[@]}" $EXTRA_OBJECT -L"$ROOT/target/lib/ppc" -L"$UNWIND" -lunwind -lmacconsole -lmacos -lc -lmacrt
