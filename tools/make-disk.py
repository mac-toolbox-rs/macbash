#!/usr/bin/env python3
"""make-disk.py FOLDER [--size MB] [--rust] [--clang] [--put SOURCE=PATH ...] [--no-ssh]

Makes FOLDER/cd.img (the Mac OS 9.2.1 CD, which starts Terminal) and FOLDER/work.img (the disk Work, whose folder Unix is "/"
for the programs: docs/layout.md; with cargo and rustc if --rust, with clang, cc and the C headers if --clang, and with what --put names). A SOURCE that ends in .bin is a MacBinary file and becomes
the Mac file in it; a folder is copied whole. Work is HFS Plus, for names over 31 characters.
The CD's Extensions folder gets the SSH server, which so starts with the Mac, and its Preferences folder the
server's settings and keys. The keys are made here, in FOLDER/ssh/, once for the folder: tools/ssh.sh and tools/copy_mac.py
log in with them. Work's folder ssh has all that "ssh/sshd install" needs on another system.
The disks and FOLDER/ssh/ hold private keys, so don't give them away.
"""
import argparse, os, pathlib, subprocess
from disklib import library, make_keys, put_ssh, put_unix, root, run, volume

p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
p.add_argument('folder', type=pathlib.Path); p.add_argument('--size', type=int, default=192)
p.add_argument('--rust', action='store_true'); p.add_argument('--clang', action='store_true'); p.add_argument('--put', action='append', default=[])
p.add_argument('--no-ssh', action='store_true')
a = p.parse_args(); out = a.folder.resolve(); out.mkdir(parents=True, exist_ok=True)

keys = None if a.no_ssh else make_keys(out)

# the CD, with a program in Startup Items that starts brush
cd = out / 'cd.img'; cd.unlink(missing_ok=True)
run('cp', '-c', library / 'disks/system-software/mac-os-9.2.1_cd/macos_921_ppc.iso', cd); cd.chmod(0o644)
home = out / 'home'; home.mkdir(exist_ok=True); (home / '.hcwd').unlink(missing_ok=True)
env = dict(os.environ, HOME=str(home)); items = ':System Folder:Startup Items'
run('hmount', cd, env=env); subprocess.run(['hmkdir', items], env=env, capture_output=True)
run('hcopy', '-m', root / 'out/starter.bin', items + ':starter', env=env)
if not a.no_ssh:
    (home / 'settings').write_text('# the CD is locked, so these are on Work\nroot /Work/Unix\nsftp /Work/ssh/sftp-server\n')
    settings = ':System Folder:Preferences:SSH Server'; run('hmkdir', settings, env=env)
    run('hcopy', '-m', root / 'out/sshd.bin', ':System Folder:Extensions:SSH Server', env=env)
    for source, name in (home / 'settings', 'settings'), (keys / 'host_key', 'host_key'), (keys / 'id.pub', 'authorized_keys'):
        run('hcopy', '-r', source, f'{settings}:{name}', env=env)
run('humount', env=env)

with volume(out, out / 'work.img', a.size, 'Work') as put:
    put_unix(put, 'Unix/', rust=a.rust, clang=a.clang)   # a whole disk can't be "/"
    for name in ('story.txt', 'words.txt'): put(root / 'tests' / name, 'Unix/home/mac/' + name)
    if keys: put_ssh(put, keys)
    for x in a.put:
        source, _, path = x.partition('='); put(pathlib.Path(source), path)
print(out / 'work.img')
