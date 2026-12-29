#!/bin/bash
# check-tree.sh: fails when git has something that may not be published: a private key, Apple's disk driver or ROM, or a path of one computer.
cd "$(dirname "$0")/.." || exit 1; bad=0
found() { [ -z "$2" ] || { echo "$1:"; echo "$2" | head -20; bad=1; }; }
# The copies of other projects have keys for their own tests
found "a private key" "$(git grep -lI -e '-----BEGIN [A-Z ]*PRIVATE KEY-----' -- . ':!git' ':!ports/*/' ':!vendor' ':!coreutils' ':!brush' ':!tests' ':!sshd' ':!terminal' ':!installer' ':!tools/check-tree.sh')"
found "a path of one computer" "$(git grep -nIE '/Users/[a-z]+/repos|/private/tmp/claude' -- . ':!tools/check-tree.sh')"
found "a disk, ROM or program" "$(git ls-files | grep -vE '^(git|ports/[a-z]+|vendor|coreutils|brush|fetch)/' | grep -iE '\.(img|iso|dsk|rom|toast|hda|qcow2|bin)$|header\.raw$')"
found "a file with a disk's driver" "$(git grep -la 'Apple_Driver' -- . ':!tools/macdisk.py' ':!tools/install-disk.py' ':!tools/check-tree.sh')"
exit $bad
