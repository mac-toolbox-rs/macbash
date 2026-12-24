#!/usr/bin/env python3
"""install-disk.py FOLDER [--address ADDRESS ...] [--port 2299]

Makes "FOLDER/Install brush.img", a disk for a Mac OS 9 that has a hard disk of its own, such as a machine of Ptolemy:
insert it, open Install on it, and restart the Mac. That puts the folder brush on the startup disk, and the SSH server
starts with the Mac from then on.

Nobody can connect to a Mac in Ptolemy, so its server calls this computer, at ADDRESS (one of this computer's own, but not
127.0.0.1, which Ptolemy keeps from the Mac). By default these are the address of Tailscale, which stays the same, and the
one of the local network now. tools/ssh.sh FOLDER, sftp -F FOLDER/ssh/config mac and tools/copy_mac.py FOLDER answer the
call. The disk and FOLDER/ssh/ hold private keys, made for this folder alone: don't give them away.
"""
import argparse, ipaddress, pathlib, re, shlex, subprocess, tempfile
from disklib import make_keys, put_brush, put_ssh, root, volume

p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
p.add_argument('folder', type=pathlib.Path); p.add_argument('--address', action='append', default=[]); p.add_argument('--port', type=int, default=2299)
a = p.parse_args(); out = a.folder.resolve(); out.mkdir(parents=True, exist_ok=True)

def own_addresses():
    text = subprocess.run(['ifconfig'], check=True, capture_output=True, text=True).stdout
    found = [ipaddress.ip_address(x) for x in re.findall(r'^\s+inet (\S+)', text, re.M)]
    stays = [x for x in found if x in ipaddress.ip_network('100.64.0.0/10')]      # Tailscale's
    return [str(x) for x in stays + [x for x in found if x not in stays and not x.is_loopback]]
addresses = a.address or own_addresses()
if not addresses: p.error('this computer has no network address now: name one with --address')

# ssh reads % as its own
answer = ' '.join(shlex.quote(str(x)).replace('%', '%%') for x in (root / 'tools/answer.py', a.port, *addresses))
keys = make_keys(out, f'ProxyCommand {answer}')
image = out / 'Install brush.img'
with volume(out, image, 64, 'Install brush') as put, tempfile.TemporaryDirectory() as box:
    settings = pathlib.Path(box) / 'settings'; settings.write_text(''.join(f'connect {x}:{a.port}\n' for x in addresses))
    put(root / 'out/installer.bin', 'Install')
    put_brush(put, root / 'tests/brushrc', 'brush/'); put_ssh(put, keys, 'brush/'); put(settings, 'brush/ssh/settings')
print(f'{image}\nThe Mac will call {", ".join(addresses)}, port {a.port}')
