#!/usr/bin/env python3
"""sources.py FOLDER VERSION: the source code of everything in MacBash's programs, in two archives:
  macbash-VERSION.tar.gz             this repository, as the commit that is checked out has it: MacBash, git, make and the others with our
                                     changes, and the scripts that build them
  macbash-VERSION-libraries.tar.gz   what the scripts take from elsewhere: the crates as crates.io has them, the C library (the SDK and picolibc),
                                     LLVM's runtime and Rust's standard library, as they were built (target/)
The licenses of git, make, nano, gzip and patch ask for all of it, since the libraries are linked into the programs."""
import io, os, pathlib, subprocess, sys, tarfile, tempfile
from crates import PROGRAMS, crates, env, root

ABOUT = '''The libraries in MacBash's programs, as source code. MacBash's own archive, {name}.tar.gz, has the rest and the scripts.

crates/     the Rust crates as crates.io has them (each is a tar.gz file); the changed ones are in vendor/ of MacBash's archive
sdk/        the C library for classic Mac OS, from https://github.com/mac-toolbox-rs/mac-sdk
picolibc/   its portable half, from https://github.com/mac-toolbox-rs/picolibc
llvm/       LLVM's runtime: compiler-rt's builtins and libunwind, from https://github.com/mac-toolbox-rs/llvm
rust/       Rust's standard library, from https://github.com/mac-toolbox-rs/rust

tools/fetch-tools.sh and tools/prepare.sh of MacBash put the same into host/tools and target, and cargo gets the crates.
The licenses are in the folders and in the crates.
'''

def crate_files():
    """The published archive of each crate that the programs are built from."""
    cache = pathlib.Path(os.environ.get('CARGO_HOME') or pathlib.Path.home() / '.cargo') / 'registry/cache'; found, missing = {}, []
    for program in PROGRAMS:
        for p in crates(program, build=True):
            if p['source'] is None: continue             # a folder of this repository or of Rust's library
            if not p['source'].startswith('registry+'): sys.exit(f'{p["name"]}: comes from {p["source"]}, which sources.py does not know')
            name = f'{p["name"]}-{p["version"]}.crate'; f = next(cache.glob(f'*/{name}'), None)
            if f: found[name] = f
            else: missing.append(name)
    if missing: sys.exit(f'not in {cache}: {" ".join(sorted(set(missing)))}')
    return found

def make(out, version):
    name = f'macbash-{version}'; own, libraries = out / f'{name}.tar.gz', out / f'{name}-libraries.tar.gz'
    if subprocess.run(['git', '-C', root, 'status', '--porcelain', '--untracked-files=no'], check=True, capture_output=True, text=True).stdout:
        print('sources.py: there are changes that are not committed, and the source code will not have them', file=sys.stderr)
    subprocess.run(['git', '-C', root, 'archive', '--format=tar.gz', f'--prefix={name}/', '-o', own, 'HEAD'], check=True)
    top = f'{name}-libraries'; llvm = pathlib.Path(env['LLVM']); rust = pathlib.Path(env['RUST'])
    def tidy(t):
        parts = t.name.split('/')
        if '.git' in parts or '__pycache__' in parts or parts[1:3] == ['sdk', 'lib'] or parts[1:] == ['rust', 'library', 'Cargo.toml']: return None
        t.uid = t.gid = 0; t.uname = t.gname = ''; return t
    with tarfile.open(libraries, 'w:gz', compresslevel=6) as tar, tempfile.TemporaryDirectory() as box:
        about = pathlib.Path(box) / 'About'; about.write_text(ABOUT.format(name=name)); tar.add(about, f'{top}/About', filter=tidy)
        for crate, f in sorted(crate_files().items()): tar.add(f, f'{top}/crates/{crate}', filter=tidy)
        for folder in ('sdk', 'picolibc'): tar.add(root / 'target' / folder, f'{top}/{folder}', filter=tidy)
        for x in ('compiler-rt/LICENSE.TXT', 'compiler-rt/lib/builtins', 'libunwind'): tar.add(llvm / x, f'{top}/llvm/{x}', filter=tidy)
        for x in ('library', 'Cargo.toml', 'Cargo.lock'): tar.add(root / 'target/std' / x, f'{top}/rust/{x}', filter=tidy)
        # prepare.sh has written this repository's path into it
        text = (root / 'target/std/library/Cargo.toml').read_text().replace(str(root), f'../../../{name}').encode(); entry = tarfile.TarInfo(f'{top}/rust/library/Cargo.toml')
        entry.size = len(text); entry.mode = 0o644; tar.addfile(entry, io.BytesIO(text))
        for x in ('COPYRIGHT', 'LICENSE-APACHE', 'LICENSE-MIT'): tar.add(rust / x, f'{top}/rust/{x}', filter=tidy)
    return [own, libraries]

if __name__ == '__main__':
    if len(sys.argv) != 3: sys.exit(__doc__)
    folder = pathlib.Path(sys.argv[1]).resolve(); folder.mkdir(parents=True, exist_ok=True)
    for f in make(folder, sys.argv[2]): print(f'{f} {f.stat().st_size // 1_000_000} MB')
