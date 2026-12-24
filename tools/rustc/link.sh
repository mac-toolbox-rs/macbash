#!/bin/bash
O=$SELFHOST; P=$PROJECTS
out=; args=(); while [ $# -gt 0 ]; do case $1 in -flavor) shift;; -o) out=$2; shift;; */clib-cmd*) args+=("/var/empty");; *) args+=("$1");; esac; shift; done
exec $MACBASH/host/pef-ld --verbose -o "$out" --pef "$out.pef" --map "$out.map" --entry __crt_main --plugin-host $MACBASH/target/sdk/tools/link/plugin-host.json --imports $MACBASH/target/sdk/tools/link/imports.json --background-only --main-task --size 400000 --min-size 400000 --pool 163840 --stack 2097152 --name Rustc "${args[@]}" $O/shim/posixgap.o -L$MACBASH/target/lib/ppc -L$O/sdklib/ppc -lc++ -lc++abi -lunwind $MACBASH/target/lib/ppc/libmacos.a $MACBASH/target/lib/ppc/libc.a $MACBASH/target/lib/ppc/libmacrt.a
