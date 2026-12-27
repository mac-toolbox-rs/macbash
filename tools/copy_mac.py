#!/usr/bin/env python3
"""copy_mac.py FOLDER SOURCE... TARGET: copies files and folders to or from the Mac OS 9 that tools/run.py started from
FOLDER's disks, whole: with their resource forks and types, which programs need. Either TARGET or every SOURCE is on the
Mac and begins with "mac:", for example mac:bin or "mac:/Work/My Folder" (without a / first it is in the server's home).
A SOURCE here that ends in .bin and is a MacBinary file becomes the Mac file in it, without the .bin.
MAC_PORT names another port than 2222. Instead of FOLDER, "-F CONFIG" names a configuration file for ssh with a host mac.
"""
import ctypes, os, pathlib, shutil, struct, subprocess, sys, tempfile
PACK, UNPACK, METADATA = 1 << 22, 1 << 23, 7
libc = ctypes.CDLL(None, use_errno=True)

def copyfile(source, target, how=8): # 8 is the data; Python's own copies leave out the resource fork
    if libc.copyfile(os.fsencode(source), os.fsencode(target), None, how | METADATA) != 0:
        raise OSError(ctypes.get_errno(), os.strerror(ctypes.get_errno()), str(source))
def files(top): return [top] if top.is_file() else [p for p in top.rglob('*') if p.is_file()]
def fork(path):
    try: return os.path.getsize(path / '..namedfork/rsrc') > 0
    except OSError: return False
def typed(path): return subprocess.run(['xattr', '-p', 'com.apple.FinderInfo', path], capture_output=True).returncode == 0
def macbinary(path):
    b = path.read_bytes()[:128]
    return path.suffix == '.bin' and len(b) == 128 and b[0] == b[74] == b[82] == 0 and 0 < b[1] < 64 and b[122] in (129, 130)
def unpack(source, target):
    b = source.read_bytes(); data, rsrc = struct.unpack('>II', b[83:91]); at = 128 + (data + 127) // 128 * 128
    target.write_bytes(b[128:128 + data])
    if rsrc: (target / '..namedfork/rsrc').write_bytes(b[at:at + rsrc])
    subprocess.run(['xattr', '-wx', 'com.apple.FinderInfo', (b[65:74] + b[101:102] + bytes(22)).hex(), target], check=True)

def sftp(options, commands):
    quoted = lambda x: '"' + str(x).replace('\\', '\\\\').replace('"', '\\"') + '"'
    text = '\n'.join(c if isinstance(c, str) else ' '.join([c[0], *map(quoted, c[1:])]) for c in commands) + '\n'
    r = subprocess.run(['sftp', *options, '-b', '-', 'mac'], input=text, text=True, capture_output=True)
    if r.returncode: sys.exit(r.stderr.strip() or r.stdout)

def copy(options, sources, target):
    """The copy, with sftp and these options of it."""
    up = target.startswith('mac:')
    if any(s.startswith('mac:') == up for s in sources): sys.exit('either the target or every source is on the Mac (mac:...)')
    with tempfile.TemporaryDirectory() as box:
        box = pathlib.Path(box)
        if up:
            # A copy with a ._ file beside each file that needs one: the server takes them apart.
            for s in map(pathlib.Path, sources):
                to = box / s.resolve().name
                if s.is_dir(): shutil.copytree(s, to, copy_function=copyfile)
                elif macbinary(s): to = to.with_suffix(''); unpack(s, to)
                else: copyfile(s, to)
                for p in files(to):
                    if not p.name.startswith('._') and (fork(p) or typed(p)): copyfile(p, p.with_name('._' + p.name), PACK)
            sftp(options, [('put -rp', p, target[4:].rstrip('/') + '/' + p.name) for p in sorted(box.iterdir())])
            return
        for s in sources:
            path = pathlib.PurePosixPath(s[4:]); here = box / path.name
            side = path.with_name('._' + path.name)
            # The - allows that there is none, as for a folder.
            sftp(options, [('get -rp', path, here), ('-get -p', side, box / side.name)])
        for p in files(box):
            if p.name.startswith('._') and p.with_name(p.name[2:]).is_file():
                copyfile(p, p.with_name(p.name[2:]), UNPACK); p.unlink()
        to = pathlib.Path(target)
        for p in box.iterdir(): shutil.move(p, to / p.name if to.is_dir() else to)

if __name__ == '__main__':
    a = sys.argv[1:]
    if len(a) > 3 and a[0] == '-F': options, a = a[:2], a[2:]
    elif len(a) > 2: options, a = ['-F', str(pathlib.Path(a[0]) / 'ssh/config')], a[1:]
    else: sys.exit(__doc__)
    if 'MAC_PORT' in os.environ: options += ['-P', os.environ['MAC_PORT']]
    copy(options, a[:-1], a[-1])
