#!/bin/bash
# prepare.sh: builds what brush needs besides its own source, in target/: the SDK's C library
# (target/lib) and a copy of Rust's standard library that can start programs (target/std).
set -e
. "$(dirname "$0")/env.sh"
cd "$ROOT"; mkdir -p target
rm -rf target/sdk target/lib target/std; mkdir target/sdk
git -C "$SDK" archive "$SDK_REF" | tar x -C target/sdk
export LLVM_SRC=$LLVM PICOLIBC_SRC=$PROJECTS/clang-retro-picolibc
(cd target/sdk && sh runtime/build.sh "$ROOT/target/lib" && sh runtime/build-libc.sh "$ROOT/target/lib") > target/lib.log 2>&1 ||
  { tail -20 target/lib.log; exit 1; }
# The patch is not needed once the branch macos9-command is merged.
mkdir -p target/std; rsync -aL --exclude target "$RUST/library" target/std/
rsync -a "$RUST/Cargo.toml" "$RUST/Cargo.lock" target/std/ 2>/dev/null || true
[ -f target/std/library/std/src/sys/process/unix/macosclassic.rs ] || patch -s -p1 -d target/std < "$STD_PATCH"
# fs::copy reads 256 KB at a time: a call for 8 KB takes a Mac almost as long as one for 64 KB.
perl -0pi -e 's#(pub fn copy\(from: &Path, to: &Path\) -> io::Result<u64> \{\n    let \(mut reader, reader_metadata\) = open_from\(from\)\?;\n    let \(mut writer, _\) = open_to_and_set_permissions\(to, &reader_metadata\)\?;\n)    let bytes = io::copy\(&mut reader, &mut writer\)\?;#$1    let mut buffered = io::BufWriter::with_capacity(256 * 1024, \&mut writer);\n    let bytes = io::copy(\&mut reader, \&mut buffered)?;\n    io::Write::flush(\&mut buffered)?;\n    drop(buffered);#' target/std/library/std/src/sys/fs/unix.rs
grep -q "256 \* 1024, &mut writer" target/std/library/std/src/sys/fs/unix.rs || { echo "prepare: std's copy has changed"; exit 1; }
perl -pi -e 's#^libc = \{ path = .*#libc = { path = "'"$ROOT"'/vendor/libc-std" }#' target/std/library/Cargo.toml
echo "prepared: target/lib, target/std"
