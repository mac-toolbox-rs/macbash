#!/bin/bash
# fetch-tools.sh [--sources FILE]: downloads what MacBash is built with to host/tools: rustc, cargo and clang for this computer from a
# release of github.com/mac-toolbox-rs/toolchain, and the sources of the libraries (the SDK, picolibc, Rust's standard library and
# LLVM's runtime) at the commits that the release names. TOOLCHAIN_RELEASE=nightly-2026-12-28 takes that release and not the latest one.
# To change the toolchain, move host/tools away and run this again.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd); to=$ROOT/host/tools; new=$ROOT/host/tools.new
[ ! -d "$to" ] || { echo "host/tools is there already: $(cat "$to/release")"; exit 0; }
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) host=aarch64-apple-darwin ;; Linux-x86_64) host=x86_64-unknown-linux-gnu ;; Linux-aarch64) host=aarch64-unknown-linux-gnu ;;
  *) echo "there is no toolchain for $(uname -sm)" >&2; exit 1 ;;
esac
repo=https://github.com/mac-toolbox-rs/toolchain/releases; release=${TOOLCHAIN_RELEASE:-latest}
[ "$release" = latest ] && release=$(basename "$(curl -fsSL -o /dev/null -w '%{url_effective}' "$repo/latest")")
rm -rf "$new"; mkdir -p "$new/unpack"
unpack() { # NAME FOLDER: the archive's one folder becomes FOLDER
  curl -fsSL --retry 4 -o "$new/unpack/$1.tar.xz" "${TOOLCHAIN_FILES:-$repo/download/$release}/$1.tar.xz"
  tar -xJf "$new/unpack/$1.tar.xz" -C "$new/unpack"; mv "$new/unpack/$1" "$new/$2"; rm "$new/unpack/$1.tar.xz"
}
unpack "rust-classic-mac-nightly-$host" rustc & rust=$!
unpack "clang-classic-mac-nightly-$host" clang; wait $rust
source_of() { # NAME REPO COMMIT PATHS...: these folders of one commit, as a git repository without history
  local d=$new/$1 repo=$2 commit=$3 n=0; shift 3
  git init -q "$d"; git -C "$d" remote add origin "$repo"
  [ $# = 0 ] || git -C "$d" sparse-checkout set --no-cone "$@"
  until git -C "$d" fetch -q --depth 1 --filter=blob:none origin "$commit"; do n=$((n + 1)); [ $n -lt 4 ] || return 1; sleep $((n * 10)); done
  git -C "$d" -c advice.detachedHead=false checkout -q FETCH_HEAD
}
. "$new/clang/sources.env"
source_of sdk "$SDK_REPO" "$SDK_REV" & sdk=$!
source_of picolibc "$PICOLIBC_REPO" "$PICOLIBC_REV" & pico=$!
source_of llvm "$LLVM_REPO" "$LLVM_REV" /compiler-rt/LICENSE.TXT /compiler-rt/lib/builtins/ /libunwind/ & llvm=$!
source_of rust "$RUST_REPO" "$RUST_REV" /library/ /Cargo.toml /Cargo.lock /COPYRIGHT /LICENSE-APACHE /LICENSE-MIT /.gitmodules
git -C "$new/rust" submodule update -q --init --depth 1 library/backtrace
wait $sdk; wait $pico; wait $llvm
rmdir "$new/unpack"; echo "$release" > "$new/release"; mv "$new" "$to"; echo "host/tools: $release"
