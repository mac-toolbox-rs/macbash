#!/usr/bin/env python3
"""install-disk.py FOLDER [--cd VERSION] [--ssh [--address ADDRESS ...] [--port 2299]]

Makes "FOLDER/Install MacBash.img", the disk of MacBash: open Install MacBash on it. That is a window that asks where the
folder Unix goes (docs/layout.md), what to install, and about the user's name, the SSH server and keys (installer/installer.c).

With --cd it makes "FOLDER/MacBash-VERSION-PowerPC-CD.iso" instead, for a release: the image of a CD for a real Mac, or for an
emulator. It has the same. It has a partition map and one volume of Mac OS Extended, and no driver: Mac OS has its own for CDs.

Both have the source code of everything on them (tools/sources.py; of the commit that is checked out), as the licenses of git, make and
others ask for.

With --ssh the disk is for one Mac that this computer is to reach, such as a machine of Ptolemy. Nobody can connect to such a Mac, so
its server calls this computer, at ADDRESS (one of this computer's own, but not 127.0.0.1, which Ptolemy keeps from the Mac). By
default these are the address of Tailscale, which stays the same, and the one of the local network now. tools/ssh.sh FOLDER,
sftp -F FOLDER/ssh/config mac and tools/copy_mac.py FOLDER answer the call. That disk and FOLDER/ssh/ hold private keys, made
for this folder alone: don't give them away.
"""
import argparse, ipaddress, os, pathlib, re, shlex, subprocess, tempfile
import sources
from disklib import PARTS, about, make_keys, put_base, put_part, put_ssh, root, version, volume, with_version

p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
p.add_argument('folder', type=pathlib.Path); p.add_argument('--cd', metavar='VERSION'); p.add_argument('--ssh', action='store_true'); p.add_argument('--address', action='append', default=[]); p.add_argument('--port', type=int, default=2299)
a = p.parse_args()
if a.cd and (a.ssh or not re.fullmatch(r'[\w.-]+', a.cd)): p.error('--cd VERSION is a version, and its disk has no keys')
if a.cd: os.environ['MACBASH_VERSION'] = a.cd
out = a.folder.resolve(); out.mkdir(parents=True, exist_ok=True)

def own_addresses():
    text = subprocess.run(['ifconfig'], check=True, capture_output=True, text=True).stdout
    found = [ipaddress.ip_address(x) for x in re.findall(r'^\s+inet (\S+)', text, re.M)]
    stays = [x for x in found if x in ipaddress.ip_network('100.64.0.0/10')]      # Tailscale's
    return [str(x) for x in stays + [x for x in found if x not in stays and not x.is_loopback]]
addresses = (a.address or own_addresses()) if a.ssh else []
if a.ssh and not addresses: p.error('this computer has no network address now: name one with --address')

READ_ME = """MacBash is a Unix shell for Mac OS 9 with its tools: bash, more than a hundred utilities, and more to choose from, such as git, ssh and the editors nano and vi.

Open Install MacBash. It asks what to install and where, and changes nothing before you click Install.

It needs a PowerPC Mac with Mac OS 8.6 or newer.

Open Install MacBash again for a new version, or to add what you left out. Your files and settings stay."""

ABOUT_SOURCE = """This is the source code of everything on this disk. You need it only to change MacBash. The files are Unix archives (tar and gzip).

%s has MacBash and the programs that come with it, with our changes and the scripts that build them.

%s has the libraries that are in the programs: the Rust crates as they were published, the C library, LLVM's runtime and Rust's standard library.

The licenses are in it, and on a Mac with MacBash in the folder Unix:usr:share:licenses.

https://github.com/mac-toolbox-rs/macbash"""

image = out / (f'MacBash-{a.cd}-PowerPC-CD.iso' if a.cd else 'Install MacBash.img'); files = 'MacBash Files/'; packages = files + 'Packages/'
# A disk with keys is for one's own Mac
archives = [] if a.ssh else sources.make(out, a.cd or subprocess.run(['git', '-C', root, 'describe', '--always'], check=True, capture_output=True, text=True).stdout.strip())
room = 120 + sum(f.stat().st_size for f in archives) // 1_000_000
with volume(out, image, room, 'MacBash', bool(a.cd)) as put, tempfile.TemporaryDirectory() as box:
    put(with_version(root / 'out/installer.bin', box, 'installer'), 'Install MacBash')
    read_me = pathlib.Path(box) / 'Read Me'; read_me.write_text(READ_ME.replace('\n', '\r')); put(read_me, 'Read Me')
    subprocess.run(['xattr', '-wx', 'com.apple.FinderInfo', (b'ttrottxt' + bytes(24)).hex(), put.mount / 'Read Me'], check=True)
    put(with_version(root / 'out/terminal.bin', box, 'terminal'), files + 'Terminal'); put(root / 'out/sshd.bin', files + 'sshd')     # which copies
    now = pathlib.Path(box) / 'version'; now.write_text(version() + '\n'); put(now, files + 'version')
    put_base(put, files + 'Unix/'); sizes = [about(put, files + 'Unix', files + 'about', 'MacBash')]
    for order, (name, (text, _)) in enumerate(PARTS.items()):
        put_part(put, f'{packages}{name}/', name)
        sizes.append(about(put, packages + name, f'{packages}{name}/about', name, text, f'order {order}', *(['program usr/lib/macbash/sshd', 'needs ssh', 'extra'] if name == 'sshd' else [f'program usr/bin/{name}'])))
    # The installer's page: what is free about it, and MacBash's own license, a line for each paragraph
    texts = [(root / 'out/licenses/base/Read Me').read_text(), (root / 'LICENSE').read_text().split('   APPENDIX:')[0]]
    paragraphs = [' '.join(p.split()) for t in texts for p in re.split(r'\n\s*\n', t) if p.strip()]
    license = pathlib.Path(box) / 'License'; license.write_text('\n\n'.join(paragraphs) + '\n'); put(license, files + 'License')
    if archives:
        for f in archives: put(f, f'Source/{f.name}')
        about_source = pathlib.Path(box) / 'About'; about_source.write_text((ABOUT_SOURCE % tuple(f.name for f in archives)).replace('\n', '\r')); put(about_source, 'Source/About the Source')
        subprocess.run(['xattr', '-wx', 'com.apple.FinderInfo', (b'ttrottxt' + bytes(24)).hex(), put.mount / 'Source/About the Source'], check=True)
    if a.ssh:
        # ssh reads % as its own
        answer = ' '.join(shlex.quote(str(x)).replace('%', '%%') for x in (root / 'tools/answer.py', a.port, *addresses))
        settings = pathlib.Path(box) / 'settings'; settings.write_text(''.join(f'connect {x}:{a.port}\n' for x in addresses))
        put_ssh(put, make_keys(out, f'ProxyCommand {answer}'), files + 'ssh/'); put(settings, files + 'ssh/settings')
print(f'{image}\n{sizes[0] // 1024} MB, and {sum(sizes[1:]) // 1024} MB to choose from')
if a.ssh: print(f'The Mac will call {", ".join(addresses)}, port {a.port}')
if a.cd:
    # What a Mac needs of a CD: whole sectors of 2048 bytes; and nothing of Apple's, which can't be given away
    head = image.read_bytes()[:64 * 512]
    assert image.stat().st_size % 2048 == 0 and head[:2] == b'ER' and b'Apple_HFS' in head and b'Apple_Driver' not in head and head[16:18] == bytes(2), 'this is no image for a CD'
