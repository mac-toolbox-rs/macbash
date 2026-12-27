#!/usr/bin/env python3
"""install-disk.py FOLDER [--ssh [--address ADDRESS ...] [--port 2299]]

Makes "FOLDER/Install MacBash.img", the disk of MacBash: open Install MacBash on it. That is a window that asks where the
folder Unix goes (docs/layout.md), what to install, and about the user's name, the SSH server and keys (installer/installer.c).

With --ssh the disk is for one Mac that this computer is to reach, such as a machine of Ptolemy. Nobody can connect to such a Mac, so
its server calls this computer, at ADDRESS (one of this computer's own, but not 127.0.0.1, which Ptolemy keeps from the Mac). By
default these are the address of Tailscale, which stays the same, and the one of the local network now. tools/ssh.sh FOLDER,
sftp -F FOLDER/ssh/config mac and tools/copy_mac.py FOLDER answer the call. That disk and FOLDER/ssh/ hold private keys, made
for this folder alone: don't give them away.
"""
import argparse, ipaddress, pathlib, re, shlex, subprocess, tempfile
from disklib import PARTS, about, make_keys, put_base, put_part, put_ssh, root, volume

p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
p.add_argument('folder', type=pathlib.Path); p.add_argument('--ssh', action='store_true'); p.add_argument('--address', action='append', default=[]); p.add_argument('--port', type=int, default=2299)
a = p.parse_args(); out = a.folder.resolve(); out.mkdir(parents=True, exist_ok=True)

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

image = out / 'Install MacBash.img'; files = 'MacBash Files/'; packages = files + 'Packages/'
with volume(out, image, 120, 'MacBash') as put, tempfile.TemporaryDirectory() as box:
    put(root / 'out/installer.bin', 'Install MacBash')
    read_me = pathlib.Path(box) / 'Read Me'; read_me.write_text(READ_ME.replace('\n', '\r')); put(read_me, 'Read Me')
    subprocess.run(['xattr', '-wx', 'com.apple.FinderInfo', (b'ttrottxt' + bytes(24)).hex(), put.mount / 'Read Me'], check=True)
    put(root / 'out/terminal.bin', files + 'Terminal'); put(root / 'out/sshd.bin', files + 'sshd')     # which copies
    put_base(put, files + 'Unix/'); sizes = [about(put, files + 'Unix', files + 'about', 'MacBash')]
    for order, (name, (text, _)) in enumerate(PARTS.items()):
        put_part(put, f'{packages}{name}/', name)
        sizes.append(about(put, packages + name, f'{packages}{name}/about', name, text, f'order {order}', f'program usr/bin/{name}'))
    if a.ssh:
        # ssh reads % as its own
        answer = ' '.join(shlex.quote(str(x)).replace('%', '%%') for x in (root / 'tools/answer.py', a.port, *addresses))
        settings = pathlib.Path(box) / 'settings'; settings.write_text(''.join(f'connect {x}:{a.port}\n' for x in addresses))
        put_ssh(put, make_keys(out, f'ProxyCommand {answer}'), files + 'ssh/'); put(settings, files + 'ssh/settings')
print(f'{image}\n{sizes[0] // 1024} MB, and {sum(sizes[1:]) // 1024} MB to choose from')
if a.ssh: print(f'The Mac will call {", ".join(addresses)}, port {a.port}')
