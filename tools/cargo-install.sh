# Run by "Install" (cargo-installer.c), in the folder brush of the startup disk. $1 is the disk with the files.
home=$PWD; disk=$1
fail() { echo "That failed: $*"; exit 1; }
step() { echo "$1"; shift; "$@" || fail "$*"; }
# The folder $2 of the disk, in place of an older one here.
folder() { [ ! -e "rust/$2" ] || rm -r "rust/$2" || fail "rm rust/$2"; step "$1" cp -r "$disk/files/$2" "rust/$2"; }
mkdir -p bin rust cargo-home || exit 1
step "cargo (39 MB)" cp "$disk/files/cargo" bin/cargo
step "rustc (139 MB)" cp "$disk/files/rustc" bin/rustc
step "pef-ld (6 MB)" cp "$disk/files/pef-ld" bin/pef-ld
folder "Rust's libraries (69 MB)" sysroot
folder "the C library (3 MB)" maclib
folder "the Toolbox crates (9 MB)" toolbox
# The example is the user's to change: it stays when it is there.
[ -e rust/window ] || step "an example with a window: rust/window" cp -r "$disk/files/window" rust/window

# cargo reads this file for a project in any folder
text=$(cat "$disk/files/config.toml") && [ -n "$text" ] || fail "reading config.toml"
echo "${text//@HOME@/"$home"}" > cargo-home/config.toml || fail "writing cargo-home/config.toml"

# The shell's settings get one line, once.
[ -e bashrc ] || [ ! -e brushrc ] || mv brushrc bashrc
line='. "$HOME/cargo-home/env"'
echo 'export CARGO_HOME="$HOME/cargo-home" CARGO="$HOME/bin/cargo"' > cargo-home/env || fail "writing cargo-home/env"
[ -e bashrc ] || echo "PS1='\\w \\\$ '" > bashrc
case $(cat bashrc) in *"$line"*) ;; *) echo "$line" >> bashrc;; esac
. cargo-home/env; export PATH=$home/bin
echo; rustc --version && cargo --version || fail "starting them"

# cargo keeps what it compiles for all projects, so the first program with a window need not wait for the Toolbox crates.
echo; echo "Compiling the Toolbox crates, once for all projects. This takes about 3 minutes and needs the Internet."
(cd rust/window && cargo build 2>&1) || echo "That did not work now. The first cargo build of a program with a window will do it."
