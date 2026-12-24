#!/usr/bin/env python3
"""make-disk.py FOLDER [--size MB] [--rc FILE] [--put SOURCE=PATH ...] [--no-ssh]

Makes FOLDER/cd.img (the Mac OS 9.2.1 CD, which starts brush) and FOLDER/work.img (the disk Work:
brush, its settings, and what --put names). A SOURCE that ends in .bin is a MacBinary file and becomes
the Mac file in it; a folder is copied whole. Work is HFS Plus, for names over 31 characters.
The CD's Extensions folder gets the SSH server, which so starts with the Mac, and its Preferences folder the
server's settings and keys. The keys are made here, in FOLDER/ssh/, once for the folder: tools/ssh.sh and tools/copy_mac.py
log in with them. Work's folder ssh has all that "ssh/sshd install" needs on another system.
The disks and FOLDER/ssh/ hold private keys, so don't give them away.
"""
import argparse, os, pathlib, plistlib, shutil, struct, subprocess, sys
root = pathlib.Path(__file__).resolve().parent.parent
projects = pathlib.Path(os.environ.get('CLASSIC_MAC_PROJECTS', root.parent)); library = projects.parent
sys.path.insert(0, str(projects / 'toolchain-macos9/test-programs/rust-std'))
import macdisk

p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
p.add_argument('folder', type=pathlib.Path); p.add_argument('--size', type=int, default=192)
p.add_argument('--rc', type=pathlib.Path, default=root / 'tests/brushrc'); p.add_argument('--put', action='append', default=[])
p.add_argument('--no-ssh', action='store_true')
a = p.parse_args(); out = a.folder.resolve(); out.mkdir(parents=True, exist_ok=True)

def run(*c, **k): return subprocess.run([str(x) for x in c], check=True, capture_output=True, **k).stdout

# the keys: the server's (a Mac without much chance in it is no place to make one) and the one that logs in
keys = out / 'ssh'
if not a.no_ssh and not (keys / 'config').exists():
    keys.mkdir(mode=0o700, exist_ok=True)
    for k in ('host_key', 'id'):
        (keys / k).unlink(missing_ok=True)
        run('ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-C', f'brush-classic-mac {k}', '-f', keys / k)
    (keys / 'known_hosts').write_text('mac-os-9 ' + (keys / 'host_key.pub').read_text())
    (keys / 'config').write_text(f'''Host mac
  HostName 127.0.0.1
  Port 2222
  User mac
  HostKeyAlias mac-os-9
  UserKnownHostsFile "{keys / 'known_hosts'}"
  GlobalKnownHostsFile /dev/null
  StrictHostKeyChecking yes
  IdentityFile "{keys / 'id'}"
  IdentitiesOnly yes
  IdentityAgent none
''')

# the CD, with a program in Startup Items that starts brush
cd = out / 'cd.img'; cd.unlink(missing_ok=True)
run('cp', '-c', library / 'disks/system-software/mac-os-9.2.1_cd/macos_921_ppc.iso', cd); cd.chmod(0o644)
home = out / 'home'; home.mkdir(exist_ok=True); (home / '.hcwd').unlink(missing_ok=True)
env = dict(os.environ, HOME=str(home)); items = ':System Folder:Startup Items'
run('hmount', cd, env=env); subprocess.run(['hmkdir', items], env=env, capture_output=True)
run('hcopy', '-m', root / 'out/starter.bin', items + ':starter', env=env)
if not a.no_ssh:
    (home / 'settings').write_text('# the CD is locked, so these are on Work\nhome /Work\nsftp /Work/ssh/sftp-server\nlog /Work/ssh/log.txt\n')
    settings = ':System Folder:Preferences:SSH Server'; run('hmkdir', settings, env=env)
    run('hcopy', '-m', root / 'out/sshd.bin', ':System Folder:Extensions:SSH Server', env=env)
    for source, name in (home / 'settings', 'settings'), (keys / 'host_key', 'host_key'), (keys / 'id.pub', 'authorized_keys'):
        run('hcopy', '-r', source, f'{settings}:{name}', env=env)
run('humount', env=env)

# Work
work = out / 'work.img'; work.unlink(missing_ok=True); os.environ['HOME'] = str(home)
macdisk.blank_volume(work, a.size, 'Work', root / 'tools/header.raw')
def attach(*more):
    entities = plistlib.loads(run('hdiutil', 'attach', '-plist', '-nobrowse', '-imagekey', 'diskimage-class=CRawDiskImage', *more, work))['system-entities']
    whole = min((e['dev-entry'] for e in entities), key=len)
    return whole, next(e for e in entities if e.get('content-hint') == 'Apple_HFS')
whole, part = attach('-nomount')
try: run('newfs_hfs', '-v', 'Work', part['dev-entry'].replace('/dev/disk', '/dev/rdisk'))
finally: run('hdiutil', 'detach', whole)
mount = out / 'mnt'; mount.mkdir(exist_ok=True); whole, part = attach('-mountpoint', mount)
def put(source, path):
    target = mount / path; target.parent.mkdir(parents=True, exist_ok=True)
    if source.is_dir(): shutil.copytree(source, target, dirs_exist_ok=True)
    elif source.suffix == '.bin':
        b = source.read_bytes(); data, rsrc = struct.unpack('>II', b[83:91]); at = 128 + (data + 127) // 128 * 128
        target.write_bytes(b[128:128 + data]); (target / '..namedfork/rsrc').write_bytes(b[at:at + rsrc])
        run('xattr', '-wx', 'com.apple.FinderInfo', (b[65:73] + bytes(24)).hex(), target)
    else: target.write_bytes(source.read_bytes())
try:
    put(root / 'out/brush.bin', 'brush'); put(a.rc, 'brushrc')
    for name in ('story.txt', 'words.txt'): put(root / 'tests' / name, name)
    for folder in ('bin', 'tmp'): (mount / folder).mkdir(exist_ok=True)
    if not a.no_ssh:
        put(root / 'out/sshd.bin', 'ssh/sshd'); put(root / 'out/sftp-server.bin', 'ssh/sftp-server'); put(keys / 'host_key', 'ssh/host_key'); put(keys / 'id.pub', 'ssh/authorized_keys')
    for x in a.put:
        source, _, path = x.partition('='); put(pathlib.Path(source), path)
finally: run('hdiutil', 'detach', whole)
print(work)
