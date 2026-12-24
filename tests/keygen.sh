#!/bin/bash
# keygen.sh: tries ssh-keygen's --check, --install and --allow with good and bad keys, on this computer, in a folder of its own.
# Terminal's windows "Install Key Pair" and "Allow Public Key" use them.
cd "$(dirname "$0")/.."; (cd sshd && CARGO_TARGET_DIR=../target/host-sshd cargo build --release -q 2>/dev/null) || exit 1
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT; ln -s "$PWD/target/host-sshd/release/ssh" "$T/ssh-keygen"; cd "$T"; mkdir home; failed=0
make() { /usr/bin/ssh-keygen -q "$@"; }
make -t ed25519 -N '' -C one -f one; make -t ed25519 -N '' -C two -f two; make -t ed25519 -N 'a phrase' -f locked; make -t rsa -b 2048 -N '' -f rsa
g() { HOME=$T/home ./ssh-keygen "$@" 2>&1; }
ok() { if [ "$2" = "$3" ]; then echo "$1: ok"; else echo "$1: FAILED: $2"; failed=1; fi; }
has() { case $2 in *"$3"*) echo "$1: ok";; *) echo "$1: FAILED: $2"; failed=1;; esac; }
S=home/.ssh
has "check writes nothing" "$(g --check one; ls home/.ssh 2>&1)" "No such file"
has "both keys, with a Mac's line ends" "$(cat one one.pub | tr '\n' '\r' | g --install -)" "is installed"
ok "the files are the same" "$(cat $S/id_ed25519 $S/id_ed25519.pub)" "$(cat one one.pub)"
has "one is there already" "$(g --install two)" "is there already"
has "replaced" "$(g --install --replace two)" "is installed"
ok "the old pair stays" "$(cat $S/id_ed25519.old $S/id_ed25519.pub.old)" "$(cat one one.pub)"
has "an invisible character" "$( (cat two; printf '\177\n') | g --check -)" "works here"
has "keys that don't belong together" "$(cat one two.pub | g --check -)" "does not belong"
has "a passphrase" "$(g --check locked)" "passphrase"
has "an RSA key" "$(g --check rsa)" "ssh-rsa"
has "a public key for a private one" "$(g --check one.pub)" "public key"
has "the end is missing" "$(head -4 one | g --check -)" "end of the private key"
has "nothing" "$(g --check - < /dev/null)" "no private key"
has "allow" "$(g --allow one.pub; g --allow one.pub; g --allow - < two.pub)" "two may log in"
ok "each key once" "$(cat $S/authorized_keys)" "$(cat one.pub two.pub)"
has "allow a private key" "$(g --allow one)" "private key"
has "allow an RSA key" "$(g --allow rsa.pub)" "no ed25519"
[ $failed = 0 ] && echo "all ok"; exit $failed
