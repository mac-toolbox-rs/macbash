#!/bin/bash
# update-mac.sh FOLDER: sends the new programs to a Mac that has the folder Unix already, over SSH, and installs them as
# "Install bash" does. Restart the Mac then. FOLDER is the one of install-disk.py (target/ptolemy). A Mac that still has the
# folder brush needs that disk.
set -e
cd "$(dirname "$0")/.."
m() { tools/ssh.sh "$folder" "$1" </dev/null; }
folder=$1; new=$(mktemp -d); trap 'rm -rf "$new"' EXIT
python3 - "$new" <<'END'
import pathlib, sys; sys.path.insert(0, 'tools')
from copy_mac import unpack
from disklib import mark, put_unix
import shutil
top = pathlib.Path(sys.argv[1]) / 'new'
def put(source, path):
    target = top / path; target.parent.mkdir(parents=True, exist_ok=True)
    if source is None: target.mkdir(exist_ok=True)
    elif isinstance(source, str): target.write_text(source); mark(target)
    elif source.is_dir(): shutil.copytree(source, target, dirs_exist_ok=True)
    elif source.suffix == '.bin': unpack(source, target)
    else: shutil.copyfile(source, target)
put_unix(put, 'Unix/')
root = pathlib.Path.cwd(); put(None, 'ssh')
for name in 'sshd', 'sftp-server': put(root / f'out/{name}.bin', f'ssh/{name}')
END
m '[ -d /usr/bin ] || { echo "This Mac has no Unix folder yet: use Install bash."; exit 1; }; rm -rf /tmp/new'
tools/copy_mac.py "$folder" "$new/new" mac:/tmp
m 'cd /tmp/new && cp "/Macintosh HD/System Folder/Preferences/SSH Server/"{host_key,authorized_keys} ssh && ssh/sshd install --unix Unix ssh' && echo "Restart the Mac now."
# What cannot go yet goes when the Mac starts, which empties /tmp.
m 'rm -rf /tmp/new 2>/dev/null; true'
