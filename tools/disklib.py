"""What make-disk.py and install-disk.py share: a folder's SSH keys, and an HFS Plus volume in a disk image."""
import contextlib, os, pathlib, plistlib, re, shutil, struct, subprocess, sys
root = pathlib.Path(__file__).resolve().parent.parent
projects = pathlib.Path(os.environ.get('CLASSIC_MAC_PROJECTS', root.parent)); library = projects.parent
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
def volume(out, image, size, name, cd=False):
    """Makes the image with an empty volume, and gives put(SOURCE, PATH) for it. A SOURCE that ends in .bin is a
    MacBinary file and becomes the Mac file in it; a folder is copied whole. With cd it is for a CD, and to give away: no driver is on it."""
    home = out / 'home'; home.mkdir(exist_ok=True); os.environ['HOME'] = str(home); image.unlink(missing_ok=True)
    # host/header.raw, if it is there: the start of a disk that Apple's software set up, with Apple's driver, so that an emulated Mac
    # takes the image as a hard disk. The driver is Apple's: it is not in git, and no image that is given away may have it.
    drivers = root / 'host/header.raw'
    macdisk.blank_volume(image, size, name, drivers if drivers.exists() and not cd else None)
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
        elif isinstance(source, str):       # the text of a script, marked as one to run (chmod +x; the SDK's MAC_EXEC)
            target.write_text(source); mark(target)
        elif source.is_dir():
            shutil.copytree(source, target, dirs_exist_ok=True)
            for item in source.rglob('*'): text(target / item.relative_to(source))
        elif source.suffix == '.bin':
            b = source.read_bytes(); data, rsrc = struct.unpack('>II', b[83:91]); at = 128 + (data + 127) // 128 * 128
            target.write_bytes(b[128:128 + data]); (target / '..namedfork/rsrc').write_bytes(b[at:at + rsrc])
            run('xattr', '-wx', 'com.apple.FinderInfo', (b[65:73] + b[73:74] + b[101:102] + bytes(22)).hex(), target)
        else: target.write_bytes(source.read_bytes()); text(target)
    put.mount = mount
    try: yield put
    finally: run('hdiutil', 'detach', whole)

def text(item):
    """Gives a text file to Terminal (creator bTrm), so that a double click opens it in the editor."""
    if item.is_file() and (start := item.read_bytes()[:4096]) and 0 not in start:
        run('xattr', '-wx', 'com.apple.FinderInfo', (b'TEXTbTrm' + bytes(24)).hex(), item)

def mark(script):
    """Marks a text file as one to run on the Mac, as chmod +x does there: a Finder flag, the SDK's MAC_EXEC."""
    run('xattr', '-wx', 'com.apple.FinderInfo', (b'TEXTbTrm\0\x40' + bytes(22)).hex(), script)

def version():
    """MacBash's version: the file VERSION and -dev, or what MACBASH_VERSION says, for a release."""
    return os.environ.get('MACBASH_VERSION') or (root / 'VERSION').read_text().strip() + '-dev'

def with_version(program, box, name):
    """A copy of a program in the folder box that has its version for Get Info in the Finder (the resources vers)."""
    sys.path.insert(0, str(root / 'target/sdk/tools/link')); import macres
    title, kind, creator, data, rsrc = macres.read_macbinary(program.read_bytes()); v = version(); n = [int(x) for x in re.findall(r'\d+', v.split('-')[0])] + [0, 0]
    stage = 0x80 if '-' not in v else 0x60 if 'beta' in v else 0x20
    about = bytes([n[0] // 10 << 4 | n[0] % 10, n[1] << 4 | n[2], stage, 0, 0, 0]) + bytes([len(v)]) + v.encode()
    new = [(b'vers', i, about + bytes([len(t)]) + t.encode()) for i, t in ((1, f'{v}, by the MacBash contributors'), (2, f'MacBash {v}'))]
    b = bytearray(macres.macbinary(title, kind, creator, data, macres.resource_fork(macres.read_resource_fork(rsrc) + new))); b[73] = program.read_bytes()[73]
    struct.pack_into('>H', b, 124, macres.crc16_xmodem(b[:124])); out = pathlib.Path(box) / f'{name}.bin'; out.write_bytes(b); return out

# What the installer offers, in its order: the name, what it says of it, and other names of the program with their commands.
# The program is out/NAME.bin, except for git, ssh and sshd. sshd is an extra: the installer has it unchecked.
PARTS = {
    'git': ('version control', {}),
    'ssh': ('logs in to other computers', {}),
    'sshd': ('SSH server, to log in to this Mac', {}),
    'curl': ('downloads files', {}),
    'nano': ('easy text editor', {}),
    'vi': ('classic text editor', {'ex': 'vi -e'}),
    'less': ('shows long texts', {'more': 'less'}),
    'awk': ('works on tables of text', {}),
    'make': ('builds projects', {}),
    'patch': ('applies changes to files', {}),
    'file': ('tells what a file is', {}),
    'gzip': ('compressed files, .gz', {'gunzip': 'gzip -d', 'zcat': 'gzip -cd'}),
    'bzip2': ('compressed files, .bz2', {'bunzip2': 'bzip2 -d', 'bzcat': 'bzip2 -cd'}),
    'xz': ('compressed files, .xz', {'unxz': 'xz -d', 'xzcat': 'xz -cd'}),
    'fetch': ('facts about this Mac', {}),
}

def utilities():
    """The names that out/utils.bin answers to: uutils' (brush-coreutils-builtins) and ours (bundled.rs), and those of ports/tools."""
    features = (root / 'brush/brush-shell/Cargo.toml').read_text().split('\nexperimental-bundled-coreutils = [')[1].split('\n]')[0]
    ours = (root / 'brush/brush-shell/src/mac_commands.rs').read_text().split('pub(crate) fn commands()')[1].split('\n    }')[0]
    names = re.findall(r'builtins/coreutils\.([^"]+)"', features) + re.findall(r'\("(\w+)", [\w:]+\)', ours)
    names += re.findall(r'\("(\w+)", [\w:]+\)', (root / 'ports/tools/src/lib.rs').read_text())
    return sorted({*names, '[', 'clear', 'mac2unix', 'memstat', 'open', 'shutdown', 'unix2mac', 'which'})

def put_unix(put, top='', rust=False, clang=False):
    """The folder that is "/" for the programs (docs/layout.md), with everything in it, for a test disk: Terminal is at its top."""
    put_base(put, top); put(root / 'out/terminal.bin', top + 'Terminal')
    for name in PARTS: put_part(put, top, name)
    if clang: put_clang(put, top)
    if rust: put_rust(put, top)

def put_base(put, top):
    """What is always installed: the shell and the utilities of out/utils.bin."""
    put(root / 'unix', top.rstrip('/') or '.')
    for folder in ('tmp', 'var/log', 'usr/local/bin', 'usr/local/lib', 'home/mac'): put(None, top + folder)
    put(root / 'out/bash.bin', top + 'usr/bin/bash')
    # The Mac has no symbolic links: one-line scripts give a program its other names.
    put(root / 'out/utils.bin', top + 'usr/lib/macbash/utils'); put('#!/usr/bin/bash --as-sh\n', top + 'usr/bin/sh')
    for name in utilities(): put(f'#!/usr/lib/macbash/utils {name}\n', f'{top}usr/bin/{name}')
    put(root / 'out/licenses/base', top + 'usr/share/licenses')       # tools/licenses.py

def put_part(put, top, name):
    """One of PARTS."""
    if name == 'sshd':      # for Terminal's menu SSH; its licenses are those of ssh, without which the installer does not install it
        for x in ('sshd', 'sftp-server'): put(root / f'out/{x}.bin', f'{top}usr/lib/macbash/{x}')
        return
    put(root / f'out/{name}.bin', f'{top}usr/bin/{name}')
    for other, words in PARTS[name][1].items(): put(f'#!/usr/bin/sh\nexec {words} "$@"\n', f'{top}usr/bin/{other}')
    put(root / 'out/licenses' / name, top + 'usr/share/licenses')
    if name == 'file': put(root / 'out/share/magic.mgc', top + 'usr/share/misc/magic.mgc')      # the file types that it knows
    if name == 'git':
        put(root / 'out/git-remote-http.bin', top + 'usr/lib/git-core/git-remote-http')
        for other in ('upload-pack', 'receive-pack', 'upload-archive'): put(root / 'out/git-command.bin', f'{top}usr/bin/git-{other}')
    if name == 'ssh':
        put(root / 'out/ssh.bin', top + 'usr/bin/ssh-keygen')       # it goes by its name
        for other in ('scp', 'sftp'): put(f'#!/usr/bin/ssh --as-{other}\n', f'{top}usr/bin/{other}')    # and ssh is these too

def put_clang(put, top):
    """clang, cc (tools/cc.sh), the headers and libraries of C and C++ programs, and CMake."""
    put_cmake(put, top)
    for name in ('clang', 'pef-ld'): put(root / f'host/mac/{name}.bin', f'{top}usr/bin/{name}')
    put((root / 'tools/cc.sh').read_text(), top + 'usr/bin/cc'); put('#!/usr/bin/bash\nexec /usr/bin/cc --c++ "$@"\n', top + 'usr/bin/c++')
    put(root / 'out/ar.bin', top + 'usr/bin/ar'); put('#!/usr/bin/sh\nexec ar s "$@"\n', top + 'usr/bin/ranlib')
    cxx = root / 'target/pef-ld/lib'      # libc++, without its copy for C++03
    for f in (cxx / 'include/c++/v1').iterdir():
        if f.name != '__cxx03': put(f, f'{top}usr/include/c++/v1/{f.name}')
    for name in ('libc++.a', 'libc++abi.a'): put(cxx / 'ppc' / name, f'{top}usr/lib/macos/{name}')
    put(root / 'target/lib/include', top + 'usr/include')
    put(root / 'examples/hello-c', top + 'home/mac/hello-c')
    put(root / 'target/sdk/include', top + 'usr/include/toolbox')
    own = max((projects / 'clang-retro-llvm/build/lib/clang').glob('*/include'))      # the compiler's: no other processor's
    for f in own.iterdir():
        if f.name.startswith(('std', '__std', 'float', 'limits', 'iso646', 'altivec', 'tgmath', 'unwind', 'varargs')): put(f, f'{top}usr/lib/clang/include/{f.name}')
    for name in ('libc.a', 'libmacos.a', 'libmacconsole.a', 'libmacrt.a', 'libunwind.a', 'imports.json'): put(root / 'host/mac/maclib' / name, f'{top}usr/lib/macos/{name}')

def put_cmake(put, top):
    """CMake, which makes the makefiles for cc and make."""
    put(root / 'out/cmake.bin', top + 'usr/bin/cmake'); share = top + 'usr/share/cmake-4.5/'
    for name in ('Modules', 'Templates'): put(root / 'ports/cmake' / name, share + name)
    for name in ('hello-cmake', 'shapes-cmake'): put(root / 'examples' / name, f'{top}home/mac/{name}')

def put_rust(put, top):
    mac = root / 'host/mac'
    for name in ('cargo', 'rustc', 'pef-ld'): put(mac / f'{name}.bin', f'{top}usr/bin/{name}')
    for name in ('sysroot', 'maclib', 'toolbox', 'config.toml'): put(mac / name, f'{top}usr/lib/rust/{name}')
    put(mac / 'config.toml', top + 'home/mac/.cargo/config.toml'); put(mac / 'window', top + 'home/mac/window')
    put(root / 'tools/rust.sh', top + 'etc/profile.d/rust.sh')

def about(put, folder, file, title, text='', *more):
    """Writes the file that tells the installer of a folder of the disk (installer/installer.c), with the space that it takes."""
    kb = sum((f.stat().st_size + 4095) // 4096 * 4 for f in (put.mount / folder).rglob('*') if f.is_file())
    (put.mount / file).write_text('\n'.join([f'title {title}', *([f'about {text}'] if text else []), f'size {kb}', *more, '']))
    return kb

def put_ssh(put, keys, top='ssh/'):
    """All that "sshd install" needs."""
    for source, name in (root / 'out/sshd.bin', 'sshd'), (root / 'out/sftp-server.bin', 'sftp-server'), (keys / 'host_key', 'host_key'), (keys / 'id.pub', 'authorized_keys'):
        put(source, top + name)
