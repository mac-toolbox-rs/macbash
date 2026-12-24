#!/usr/bin/env python3
"""cargo-install-disk.py FOLDER

Makes "FOLDER/Install Rust.img", a disk that adds cargo, rustc and pef-ld to a Mac OS 9 that has brush in the folder
"brush" of its startup disk (install-disk.py). Insert it and open Install on it. The Mac needs 1 GB of memory, 270 MB on the
startup disk, and Mac OS Extended there, for names over 31 characters. The files come from host/mac/ (take-toolchain.py).
"""
import pathlib, sys, tempfile
from disklib import root, volume

if len(sys.argv) != 2 or sys.argv[1].startswith('-'): sys.exit(__doc__)
out = pathlib.Path(sys.argv[1]).resolve(); out.mkdir(parents=True, exist_ok=True); mac = root / 'host/mac'
config = (mac / 'config.toml').read_text()
if '/Work/' not in config: sys.exit(f'{mac}/config.toml has no path that begins with /Work/')
image = out / 'Install Rust.img'
with volume(out, image, 340, 'Install Rust') as put, tempfile.TemporaryDirectory() as box:
    settings = pathlib.Path(box) / 'config'; settings.write_text(config.replace('/Work/', '@HOME@/'))
    put(root / 'out/cargo-installer.bin', 'Install'); put(root / 'out/bash.bin', 'shell'); put(root / 'tools/cargo-install.sh', 'install.sh')
    for name in ('cargo', 'rustc', 'pef-ld'): put(mac / f'{name}.bin', f'files/{name}')
    for name in ('sysroot', 'maclib', 'toolbox', 'window'): put(mac / name, f'files/{name}')
    put(settings, 'files/config.toml')
print(image)
