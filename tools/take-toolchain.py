#!/usr/bin/env python3
"""take-toolchain.py DISC FOLDER: takes the toolchain that runs on Mac OS 9 from the mounted disc that the project
toolchain-macos9 makes (test-programs/self-host/disc), as FOLDER (host/mac is what the other scripts use)."""
import binascii, pathlib, shutil, struct, subprocess, sys
if len(sys.argv) != 3: sys.exit(__doc__)
disc, out = (pathlib.Path(a) for a in sys.argv[1:]); top = disc / 'std-test'
if out.exists(): sys.exit(f'{out} exists')
out.mkdir(parents=True)
def macbinary(path, name):
    data = path.read_bytes(); rsrc = (path / '..namedfork/rsrc').read_bytes(); n = name.encode()
    info = bytes.fromhex(subprocess.run(['xattr', '-px', 'com.apple.FinderInfo', path], check=True, capture_output=True, text=True).stdout)
    h = bytearray(128); h[1] = len(n); h[2:2 + len(n)] = n; h[65:73] = info[:8]; h[122] = h[123] = 129
    h[83:91] = struct.pack('>II', len(data), len(rsrc)); h[124:126] = struct.pack('>H', binascii.crc_hqx(bytes(h[:124]), 0))
    pad = lambda b: b + bytes(-len(b) % 128)
    return bytes(h) + pad(data) + pad(rsrc)
for path, name in (top / 'Cargo', 'cargo'), (top / 'bin/rustc', 'rustc'), (top / 'bin/pef-ld', 'pef-ld'):
    (out / f'{name}.bin').write_bytes(macbinary(path, name))
for name in ('sysroot', 'maclib', 'toolbox', 'window'): shutil.copytree(top / name, out / name, ignore=shutil.ignore_patterns('._*', '.DS_Store'))
