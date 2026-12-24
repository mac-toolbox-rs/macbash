#!/bin/bash
D=$WORK; N=$MACBASH; R=$D/rtarget-fast/powerpc-apple-macos9/release
rm -f $R/rustc-main; for f in $R/build/rustc-main/*/out/rustc_main; do rm -f "$f"; done
bash $D/rcheck-fast.sh build --release -p rustc-main --features llvm,max_level_info --config "patch.crates-io.jobserver.path=\"$MACBASH/host/cargo-src/rcrates/jobserver-0.1.34\"" > $D/rustc-new.log 2>&1; tail -1 $D/rustc-new.log
cp $R/rustc-main $N/host/mac/rustc.new && mv $N/host/mac/rustc.new $N/host/mac/rustc.bin; ls -la $N/host/mac/rustc.bin
