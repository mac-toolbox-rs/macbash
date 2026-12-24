#!/bin/bash
# update-mac.sh FOLDER: sends the new Terminal, bash, fetch and SSH server to a Mac that has them already, over SSH, and installs
# them as "Install bash" does. Restart the Mac then. FOLDER is the one of install-disk.py (target/ptolemy).
cd "$(dirname "$0")/.."
m() { tools/ssh.sh "$1" "$2" </dev/null; }
m "$1" 'cd "/Macintosh HD/brush" && mkdir -p tmp/new/brush/bin tmp/new/brush/ssh && cp ssh/host_key ssh/authorized_keys ssh/settings tmp/new/brush/ssh && ls tmp/new/brush/ssh' || exit 1
tools/copy_mac.py "$1" out/terminal.bin tests/bashrc 'mac:/Macintosh HD/brush/tmp/new/brush' || exit 1
tools/copy_mac.py "$1" out/bash.bin out/fetch.bin 'mac:/Macintosh HD/brush/tmp/new/brush/bin' || exit 1
tools/copy_mac.py "$1" out/sshd.bin out/sftp-server.bin 'mac:/Macintosh HD/brush/tmp/new/brush/ssh' || exit 1
m "$1" 'cd "/Macintosh HD/brush/tmp/new/brush"; mv terminal t; mv t Terminal; ls -l . bin ssh'
m "$1" 'cd "/Macintosh HD/brush/tmp/new/brush" && ssh/sshd install --copy ssh; echo "[$?]"'
m "$1" 'cd "/Macintosh HD/brush"; rm -r tmp/new; ls -l . bin ssh; cat "/Macintosh HD/System Folder/Preferences/SSH Server/settings"; cksum ssh/sshd "/Macintosh HD/System Folder/Extensions/SSH Server"'
