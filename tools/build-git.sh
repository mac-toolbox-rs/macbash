#!/bin/bash
# build-git.sh: builds git (git/) for Mac OS 9: out/git.bin, out/git-command.bin for the names git-upload-pack,
# git-receive-pack and git-upload-archive, and out/git-remote-http.bin for https addresses, with the libraries of
# tools/build-https.sh.
set -e
. "$(dirname "$0")/env.sh"
O=$ROOT/target/git; H=$ROOT/target/https
[ -f "$H/libhttps.txt" ] || "$ROOT/tools/build-https.sh"
mkdir -p "$O/include"; rsync -a --exclude .git "$ROOT/git/" "$O/src/"
cp -R "$H/include/" "$O/include/"
cat > "$O/src/config.mak" <<END
CC = $ROOT/tools/mac-cc
AR = $LLVM_BIN/llvm-ar
CFLAGS = -Os -w -fno-strict-aliasing -Xclang -mcmodel=large
prefix = /usr
sysconfdir = /etc
gitexecdir = lib/git-core
CURLDIR = $O
CURL_CONFIG = false
CURL_CFLAGS =
CURL_LDFLAGS = $(cat "$H/libhttps.txt")
ZLIB_PATH = $O
EXTLIBS = $H/libz.a
END
# git keeps big files in memory: it takes what it needs from the system beyond this
# --thread-stack: 256 KB for each of its threads; a push or a clone has a buffer of 64 KB on the stack of one, and the 32 KB of
# the C library then ended it ("thread crashed") when main is preemptive too.
export MAC_LINK='--size 12288 --min-size 8192 --pool 4096 --stack 524288 --thread-stack 256'
rm -f "$O/src/git" "$O/src/git-remote-http"      # make does not see that MAC_LINK or the C library has changed
make -C "$O/src" -j8 uname_S=MacOS uname_M=powerpc uname_R=9 "$@" git git-remote-http
for p in git git-remote-http; do cp "$O/src/$p" "$ROOT/out/$p.bin"; done
o=$O/git-command.o; "$ROOT/tools/mac-cc" -Os -Wall -Werror -c -o "$o" "$ROOT/git/compat/macosclassic/git-command.c"
# without --min-size: pef-ld works out the least memory from the size of the program, which grows with the C library
MAC_LINK='--size 1024 --pool 64' "$ROOT/tools/mac-cc" -o "$ROOT/out/git-command.bin" "$o"
