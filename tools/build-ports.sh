#!/bin/bash
# build-ports.sh [NAME...]: builds the C tools in ports/ for Mac OS 9: awk, make, patch, gzip, nano (with ncurses), bzip2, xz, curl, less, file, vi.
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
# make does not know that the C library has changed: relink PROGRAM...: these are linked anew when they are older than it.
relink() { local f; for f in "$@"; do [ "$f" -nt "$ROOT/target/lib/ppc/libmacos.a" ] && [ "$f" -nt "$ROOT/target/lib/ppc/libc.a" ] || rm -f "$f"; done; }
run() { command make -j8 "$@" > make.log 2>&1 || { grep -E "error|\*\*\*" -A6 make.log | head -60; exit 1; }; }

awk() {
  mkdir -p "$ROOT/target/ports/awk"; rsync -a "$ROOT/ports/awk/" "$ROOT/target/ports/awk/"; cd "$ROOT/target/ports/awk"
  # It uses signal and longjmp, but does not jump out of a handler: its main can be in a preemptive task.
  export MAC_LINK='--size 8192 --main-task'
  relink a.out; run YACC="bison -d" HOSTCC="cc -w" CC="$CC" CFLAGS="$CFLAGS"; cp a.out "$ROOT/out/awk.bin"
}
make_() { configure make --without-guile --disable-load; relink make; run; cp make "$ROOT/out/make.bin"; }
gzip() { configure gzip; run -C lib; run version.h; relink gzip; run gzip; cp gzip "$ROOT/out/gzip.bin"; }
patch() { configure patch; run -C lib; relink src/patch; run -C src patch; cp src/patch "$ROOT/out/patch.bin"; }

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
  run -C lib; relink src/nano; run -C src; cp src/nano "$ROOT/out/nano.bin"
}

# program NAME FLAGS SOURCES...: compiles the sources side by side and links them to out/NAME.bin, with the archives in $libs.
program() {
  local name=$1 flags=$2 dir=$ROOT/target/ports/$1; shift 2; mkdir -p "$dir"; cd "$ROOT/ports/$name"
  { echo "all: program"; echo "objects ="; for f in "$@"; do o=$dir/$(echo "${f%.c}" | tr / _).o; printf 'objects += %s\n%s: %s\n\t"$(CC)" $(CFLAGS) $(FLAGS) -c $< -o $@\n' "$o" "$o" "$f"; done
    printf 'program: $(objects)\n\t"$(CC)" $(CFLAGS) -o "%s" $(objects) $(LIBS)\n' "$dir/$name"; } > "$dir/rules.mk"
  command make -j8 -f "$dir/rules.mk" FLAGS="$flags" LIBS="$libs $LIBS" > "$dir/make.log" 2>&1 || { grep -E "error|undefined|\*\*\*" -A6 "$dir/make.log" | head -60; exit 1; }
  cp "$dir/$name" "$ROOT/out/$name.bin"
}
bzip2() { libs= program bzip2 "-D_FILE_OFFSET_BITS=64" {blocksort,huffman,crctable,randtable,compress,decompress,bzlib,bzip2}.c; }
# The archive has no configure script: ports/compat/xz/config.h has what it would find. One thread.
xz() {
  local d=src/liblzma; cd "$ROOT/ports/xz"
  libs= program xz "-DHAVE_CONFIG_H -DTUKLIB_SYMBOL_PREFIX=lzma_ -I$ROOT/ports/compat/xz -Isrc/common $(printf -- '-I%s ' $d/{api,common,check,lz,rangecoder,lzma,delta,simple})" \
    $(ls src/xz/*.c $d/{common,check,lz,rangecoder,lzma,delta,simple}/*.c src/common/{tuklib_physmem,tuklib_cpucores,tuklib_exit,tuklib_open_stdxxx,tuklib_progname,tuklib_mbstr_width,tuklib_mbstr_fw}.c |
      grep -vE "tablegen|_small|crc32_x86|_mt\.c|outqueue|fastpos_table_|hardware_cputhreads")
}
# The command over the library that tools/build-cargo.sh built for cargo, which git uses too, with the same settings.
curl() {
  local c=$ROOT/target/cargo-cargo/powerpc-apple-macos9/release; cd "$ROOT/ports/curl"
  one() { ls -td $1 | head -1; }
  export MAC_LINK='--size 6144 --min-size 4096 --stack 262144'
  libs="$(one "$c/build/curl-sys-*/out/build/libcurl.a") $(one "$c/build/libnghttp2-sys-*/out/i/lib/libnghttp2.a") $(one "$c/deps/librustls_ffi-*.a") $(one "$c/build/libz-sys-*/out/lib/libz.a")" \
  program curl "-Umacintosh -UMacintosh -DHAVE_CONFIG_H -I$ROOT/ports/compat/curl -Iinclude -Ilib -Isrc" $(ls src/*.c src/toolx/*.c | grep -vE "tool_vms|tool_doswin|curlinfo")
}

less() {
  [ -f "$ROOT/target/ports/ncurses/lib/libncursesw.a" ] || (ncurses); local n=$ROOT/target/ports/ncurses
  configure less --with-regex=posix CFLAGS="$CFLAGS -I$n/include" LDFLAGS="-L$n/lib"
  # Control-C jumps out of the signal's handler (longjmp). Handlers run on the main thread, so main has to be there too.
  export MAC_LINK='--size 8192 --no-main-task'
  relink less; run less; cp less "$ROOT/out/less.bin"
}
# The list of file types is made by the same version of file, built for this computer.
file() {
  local h=$ROOT/target/ports/file-host; mkdir -p "$h"; cd "$h"
  [ -f magic/magic.mgc ] || { env -u CC -u AR -u RANLIB -u NM -u STRIP -u CFLAGS -u CPPFLAGS -u LIBS "$ROOT/ports/file/configure" --disable-shared --disable-dependency-tracking \
    --disable-zlib --disable-bzlib --disable-xzlib --disable-zstdlib --disable-lzlib > configure.log 2>&1 || { tail -20 configure.log; exit 1; }
    env -u CC -u AR -u RANLIB -u CFLAGS -u CPPFLAGS -u LIBS make -j8 > make.log 2>&1 || { tail -20 make.log; exit 1; }; }
  configure file --disable-shared --disable-zlib --disable-bzlib --disable-xzlib --disable-zstdlib --disable-lzlib --disable-libseccomp --datadir=/usr/share
  run -C src magic.h; run -C src LIBS= libmagic.la; relink src/file; run -C src file; cp src/file "$ROOT/out/file.bin"
  mkdir -p "$ROOT/out/share"; cp "$h/magic/magic.mgc" "$ROOT/out/share/magic.mgc"
}
vi() { rm -f "$ROOT/target/ports/vi/vi.o"; libs= program vi "-D_POSIX_C_SOURCE=200809L -D_DEFAULT_SOURCE" vi.c; }     # vi.c includes the others

mkdir -p "$ROOT/out"
for tool in "${@:-awk make gzip patch nano bzip2 xz curl less file vi}"; do for t in $tool; do case $t in make) (make_);; *) ($t);; esac; done; done
