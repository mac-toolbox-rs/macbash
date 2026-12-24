#!/usr/bin/bash
# cc ARGS...: clang for programs of this Mac (PowerPC, Mac OS 9). Compiles with -c, -E or -S; else compiles the sources and
# links them with the objects and libraries. A program has a console, or a window of its own when it is opened in the Finder.
# LDFLAGS_MAC has more words for pef-ld, such as "--size 8192" (the memory in KB that the program gets).
compile() {
  /usr/bin/clang --target=powerpc-apple-macos9 -resource-dir /usr/lib/clang -Xclang -mcmodel=large \
    -ffunction-sections -fdata-sections -isystem /usr/include -isystem /usr/include/toolbox "$@"
}
out=a.out sources=() files=() flags=() folders=(/usr/local/lib) link=1
words=("$@")
while [ $# -gt 0 ]; do
  case $1 in
    -c|-E|-S|-M|-MM|--version|-v) link=0;;
    -o) out=$2; shift;;
    -L) folders+=("$2"); shift;;
    -L*) folders+=("${1#-L}");;
    -l*) for d in "${folders[@]}"; do [ -f "$d/lib${1#-l}.a" ] && { files+=("$d/lib${1#-l}.a"); break; }; done;;   # -lm: in the C library
    -Wl,*|-s) ;;
    -I|-D|-U|-include|-isystem) flags+=("$1" "$2"); shift;;
    -*) flags+=("$1");;
    *.c|*.s|*.S) sources+=("$1"); files+=("$1");;
    *) files+=("$1");;
  esac
  shift
done
[ $link = 0 ] && { compile "${words[@]}"; exit; }
[ ${#files[@]} = 0 ] && { echo "cc: no input files" >&2; exit 1; }
made=()
for i in "${!files[@]}"; do
  case ${files[$i]} in
    *.c|*.s|*.S)
      o=${TMPDIR:-/tmp}/cc$$-$i.o
      compile "${flags[@]}" -c "${files[$i]}" -o "$o" || { rm -f "${made[@]}"; exit 1; }
      made+=("$o"); files[$i]=$o;;
  esac
done
lib=/usr/lib/macos
/usr/bin/pef-ld -o "$out" --entry __crt_main --name "${out##*/}" --imports $lib/imports.json --size 4096 $LDFLAGS_MAC \
  "${files[@]}" $lib/libunwind.a $lib/libmacconsole.a $lib/libmacos.a $lib/libc.a $lib/libmacrt.a
status=$?
[ ${#made[@]} = 0 ] || rm -f "${made[@]}"
exit $status
