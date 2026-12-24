#!/bin/bash
# build-ports.sh [NAME...]: builds the C tools in ports/ for Mac OS 9: awk, make, patch, gzip, nano (with ncurses).
# Each is built in target/ports/NAME; the programs go to out/. Delete that folder to configure a tool anew.
set -e
. "$(dirname "$0")/env.sh"
export CC=$ROOT/tools/mac-cc AR=$LLVM/build/bin/llvm-ar RANLIB=$LLVM/build/bin/llvm-ranlib NM=$LLVM/build/bin/llvm-nm STRIP=true
export CFLAGS="-Os -w -fno-strict-aliasing"
export SHELL=/bin/bash CONFIG_SHELL=/bin/bash
compat=$ROOT/target/ports/compat; mkdir -p "$compat"      # what the C library lacks (ports/compat)
"$CC" -Os -Wall -Werror -c "$ROOT/ports/compat/compat.c" -o "$compat/compat.$$"
cmp -s "$compat/compat.$$" "$compat/compat.o" || mv "$compat/compat.$$" "$compat/compat.o"; rm -f "$compat/compat.$$"
export CPPFLAGS=-I$ROOT/ports/compat LIBS=$compat/compat.o

# configure FOLDER WORDS...: runs the configure script of ports/FOLDER once, in target/ports/FOLDER. What it cannot run
# here to find out is in tools/ports.cache.
configure() {
  local name=$1 dir=$ROOT/target/ports/$1; shift; mkdir -p "$dir"; cd "$dir"
  [ -f Makefile ] || { cp "$ROOT/tools/ports.cache" config.cache
    "$ROOT/ports/$name/configure" --host=powerpc-apple-macos9 --build="$("$ROOT/ports/make/build-aux/config.guess")" --cache-file=config.cache \
      --prefix=/usr --sysconfdir=/etc --disable-nls --disable-dependency-tracking "$@" > configure.log 2>&1 || { tail -20 configure.log; exit 1; }; }
}
# run WORDS...: make, showing only what goes wrong
run() { command make -j8 "$@" > make.log 2>&1 || { grep -E "error|\*\*\*" -A6 make.log | head -60; exit 1; }; }

awk() {
  mkdir -p "$ROOT/target/ports/awk"; rsync -a "$ROOT/ports/awk/" "$ROOT/target/ports/awk/"; cd "$ROOT/target/ports/awk"
  run YACC="bison -d" HOSTCC="cc -w" CC="$CC" CFLAGS="$CFLAGS"; cp a.out "$ROOT/out/awk.bin"
}
make_() { configure make --without-guile --disable-load; run; cp make "$ROOT/out/make.bin"; }
gzip() { configure gzip; run -C lib; run version.h; run gzip; cp gzip "$ROOT/out/gzip.bin"; }
patch() { configure patch; run -C lib; run -C src patch; cp src/patch "$ROOT/out/patch.bin"; }

# The terminals that ncurses knows by itself; others would come from /usr/share/terminfo.
ncurses() {
  local terminals=xterm,xterm-256color,xterm-color,vt100,vt220,ansi,screen,linux,dumb
  configure ncurses --without-cxx --without-cxx-binding --without-ada --without-manpages --without-progs --without-tests --without-shared \
    --without-debug --enable-widec --disable-db-install --with-default-terminfo-dir=/usr/share/terminfo \
    --with-fallbacks=$terminals --with-tic-path=/usr/bin/tic --with-infocmp-path=/usr/bin/infocmp \
    --with-build-cc=cc --with-build-cflags= --with-build-cppflags= --with-build-ldflags= --with-build-libs=
  # macOS's tic does not get through ncurses' whole list: these are the descriptions that this computer has.
  for t in ${terminals//,/ }; do infocmp -x "$t"; done > few.src
  run -C include; run -C ncurses TERMINFO_SRC="$PWD/few.src" fallback.c ./fallback.c
  # This infocmp writes the numbers as short; ncurses 6 has int.
  sed -i '' -E 's/^static short /static int /' ncurses/fallback.c
  run -C ncurses
}
nano() {
  (ncurses); local n=$ROOT/target/ports/ncurses
  configure nano --enable-utf8 --disable-libmagic --disable-speller --sysconfdir=/etc NCURSESW_CFLAGS="-I$n/include -DNCURSES_WIDECHAR" \
    NCURSESW_LIBS="-L$n/lib -lncursesw" CFLAGS="$CFLAGS -I$n/include"
  run -C lib; run -C src; cp src/nano "$ROOT/out/nano.bin"
}

mkdir -p "$ROOT/out"
for tool in "${@:-awk make gzip patch nano}"; do for t in $tool; do case $t in make) (make_);; *) ($t);; esac; done; done
