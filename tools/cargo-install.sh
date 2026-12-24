# Run by "Install" (cargo-installer.c), in the user's home folder. $1 is the disk with the files.
disk=$1; lib=/usr/lib/rust
fail() { echo "That failed: $*"; exit 1; }
step() { echo "$1"; shift; "$@" || fail "$*"; }
# The folder $2 of the disk, in place of an older one here.
folder() { [ ! -e "$lib/$2" ] || rm -r "$lib/$2" || fail "rm $lib/$2"; step "$1" cp -r "$disk/files/$2" "$lib/$2"; }
mkdir -p $lib /etc/profile.d .cargo || exit 1
step "cargo (39 MB)" cp "$disk/files/cargo" /usr/bin/cargo
step "rustc (139 MB)" cp "$disk/files/rustc" /usr/bin/rustc
step "pef-ld (6 MB)" cp "$disk/files/pef-ld" /usr/bin/pef-ld
folder "Rust's libraries (69 MB)" sysroot
folder "the C library (3 MB)" maclib
folder "the Toolbox crates (9 MB)" toolbox
step "cargo's settings" cp "$disk/files/config.toml" $lib/config.toml
step "" cp "$disk/files/rust.sh" /etc/profile.d/rust.sh
cp $lib/config.toml .cargo/config.toml || fail "writing .cargo/config.toml"
# The example is the user's to change: one that is there stays.
[ -e window ] || step "an example with a window: $PWD/window" cp -r "$disk/files/window" window

export PATH=/usr/bin; . /etc/profile.d/rust.sh
echo; rustc --version && cargo --version || fail "starting them"

# cargo keeps what it compiles for all projects, so the first program with a window need not wait for the Toolbox crates.
echo; echo "Compiling the Toolbox crates, once for all projects. This takes about 2 minutes and needs the Internet."
(cd window && cargo build 2>&1) || echo "That did not work now. The first cargo build of a program with a window will do it."
