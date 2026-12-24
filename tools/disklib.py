"""What make-disk.py and install-disk.py share: a folder's SSH keys, and an HFS Plus volume in a disk image."""
import contextlib, os, pathlib, plistlib, shutil, struct, subprocess, sys
root = pathlib.Path(__file__).resolve().parent.parent
projects = pathlib.Path(os.environ.get('CLASSIC_MAC_PROJECTS', root.parent)); library = projects.parent
sys.path.insert(0, str(projects / 'toolchain-macos9/test-programs/rust-std'))
import macdisk

def run(*c, **k): return subprocess.run([str(x) for x in c], check=True, capture_output=True, **k).stdout

def make_keys(out, reach='HostName 127.0.0.1\n  Port 2222'):
    """The server's key (a Mac without much chance in it is no place to make one) and the one that logs in, made
    once for the folder, and the configuration for ssh. reach says how ssh gets to the Mac."""
    keys = out / 'ssh'
    if not (keys / 'config').exists():
        keys.mkdir(mode=0o700, exist_ok=True)
        for k in ('host_key', 'id'):
            (keys / k).unlink(missing_ok=True)
            run('ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-C', f'brush-classic-mac {k}', '-f', keys / k)
        (keys / 'known_hosts').write_text('mac-os-9 ' + (keys / 'host_key.pub').read_text())
    (keys / 'config').write_text(f'''Host mac
  {reach}
  User mac
  HostKeyAlias mac-os-9
  UserKnownHostsFile "{keys / 'known_hosts'}"
  GlobalKnownHostsFile /dev/null
  StrictHostKeyChecking yes
  IdentityFile "{keys / 'id'}"
  IdentitiesOnly yes
  IdentityAgent none
''')
    return keys

@contextlib.contextmanager
def volume(out, image, size, name):
    """Makes the image with an empty volume, and gives put(SOURCE, PATH) for it. A SOURCE that ends in .bin is a
    MacBinary file and becomes the Mac file in it; a folder is copied whole."""
    home = out / 'home'; home.mkdir(exist_ok=True); os.environ['HOME'] = str(home); image.unlink(missing_ok=True)
    macdisk.blank_volume(image, size, name, root / 'tools/header.raw')
    def attach(*more):
        entities = plistlib.loads(run('hdiutil', 'attach', '-plist', '-nobrowse', '-imagekey', 'diskimage-class=CRawDiskImage', *more, image))['system-entities']
        whole = min((e['dev-entry'] for e in entities), key=len)
        return whole, next(e for e in entities if e.get('content-hint') == 'Apple_HFS')
    whole, part = attach('-nomount')
    try: run('newfs_hfs', '-v', name, part['dev-entry'].replace('/dev/disk', '/dev/rdisk'))
    finally: run('hdiutil', 'detach', whole)
    mount = out / 'mnt'; mount.mkdir(exist_ok=True); whole, part = attach('-mountpoint', mount)
    def put(source, path):
        target = mount / path; target.parent.mkdir(parents=True, exist_ok=True)
        if source is None: target.mkdir(exist_ok=True)
        elif source.is_dir(): shutil.copytree(source, target, dirs_exist_ok=True)
        elif source.suffix == '.bin':
            b = source.read_bytes(); data, rsrc = struct.unpack('>II', b[83:91]); at = 128 + (data + 127) // 128 * 128
            target.write_bytes(b[128:128 + data]); (target / '..namedfork/rsrc').write_bytes(b[at:at + rsrc])
            run('xattr', '-wx', 'com.apple.FinderInfo', (b[65:73] + bytes(24)).hex(), target)
        else: target.write_bytes(source.read_bytes())
    try: yield put
    finally: run('hdiutil', 'detach', whole)

def put_brush(put, rc, top=''):
    put(root / 'out/terminal.bin', top + 'Terminal'); put(root / 'out/bash.bin', top + 'bin/bash'); put(rc, top + 'bashrc')
    put(root / 'out/fetch.bin', top + 'bin/fetch')
    for folder in ('bin', 'tmp'): put(None, top + folder)

def put_ssh(put, keys, top=''):
    """All that "ssh/sshd install" needs."""
    for source, name in (root / 'out/sshd.bin', 'sshd'), (root / 'out/sftp-server.bin', 'sftp-server'), (keys / 'host_key', 'host_key'), (keys / 'id.pub', 'authorized_keys'):
        put(source, f'{top}ssh/{name}')
