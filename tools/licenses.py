#!/usr/bin/env python3
"""licenses.py [OUT]: collects the license texts of everything in MacBash's programs, in OUT (out/licenses): for each package of the disk a
folder, whose folders are what the package is made of. tools/disklib.py puts them into /usr/share/licenses. It fails when a text is missing.

The crates are those that are linked into the programs, as cargo has them for this target."""
import json, os, pathlib, re, shutil, subprocess, sys
root = pathlib.Path(__file__).resolve().parent.parent
env = dict(x.split('=', 1) for x in subprocess.run(['bash', '-c', '. "$0"; for x in SDK LLVM RUST PICOLIBC MAC_RUSTC MAC_CARGO TARGET_SPEC; do echo "$x=${!x}"; done', root / 'tools/env.sh'],
                                                   check=True, capture_output=True, text=True).stdout.splitlines())
out = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else root / 'out/licenses')
SOURCE = 'https://github.com/mac-toolbox-rs/macbash'

def crates(folder, *features):
    """The crates in the programs of a workspace's package: (name, version, license, where)."""
    r = subprocess.run([env['MAC_CARGO'], 'metadata', '--format-version', '1', '-Zjson-target-spec', '--filter-platform', env['TARGET_SPEC'], *features], cwd=root / folder,
                       capture_output=True, text=True, env={**os.environ, 'RUSTC': env['MAC_RUSTC'], 'RUSTC_BOOTSTRAP': '1'})
    if r.returncode: sys.exit(f'{folder}: {r.stderr[-1500:]}')
    m = json.loads(r.stdout); packages = {p['id']: p for p in m['packages']}; nodes = {n['id']: n for n in m['resolve']['nodes']}
    start = m['resolve']['root'] or next(p for p in packages if packages[p]['manifest_path'] == str(root / folder / 'Cargo.toml'))
    seen, todo = set(), [start]
    while todo:
        i = todo.pop()
        if i in seen: continue
        seen.add(i)
        todo += [d['pkg'] for d in nodes[i]['deps'] if any(k['kind'] is None for k in d['dep_kinds']) and not any('proc-macro' in t['kind'] for t in packages[d['pkg']]['targets'])]
    return {(p['name'], p['version'], p['license'] or '', pathlib.Path(p['manifest_path']).parent, ', '.join(re.sub(r' *<.*?>', '', a) for a in p['authors'])) for p in map(packages.get, seen)}

TEXTS = re.compile(r'^(licen[sc]e|copying|copyright|notice|unlicense)', re.I)
def texts(folder, inside=False): return sorted(f for f in (folder.rglob('*') if inside else folder.iterdir()) if f.is_file() and TEXTS.match(f.name) and f.suffix not in ('.rs', '.py', '.json', '.html'))

def crate_file(found, to):
    """One file with the crates' names and, once each, their texts."""
    names, bodies, bare = [], {}, []
    for name, version, license, where, authors in sorted(found):
        # those of this repository have their own folders
        if root in where.parents and 'vendor' not in where.parts: continue
        own = texts(where, name.endswith(('-sys', '_sys'))) or texts(where.parent)       # -sys: a library in C is in it, with its own
        names.append(f'{name} {version}: {license or "see below"}')
        if not own and not license: sys.exit(f'{name} {version} has no license')
        if not own: bare.append(f'{name} {version}, copyright its authors{": " + authors if authors else ""} ({license})')
        for f in own: bodies.setdefault(f.read_text(errors='replace').strip(), []).append(f'{name} {version}')
    if bare: names += ['', 'These come without a text. That of their license is below, with another crate:', *bare]
    to.parent.mkdir(parents=True, exist_ok=True)
    to.write_text('The Rust crates in these programs, with their licenses.\n\n' + '\n'.join(names) + '\n' +
                  ''.join(f'\n{"=" * 72}\n{", ".join(dict.fromkeys(who))}\n{"=" * 72}\n\n{body}\n' for body, who in bodies.items()))

def copy(to, *files):
    to.mkdir(parents=True, exist_ok=True)
    for f in files: shutil.copyfile(f, to / f.name)

if out.exists(): shutil.rmtree(out)
base = out / 'base'
base.mkdir(parents=True); (base / 'Read Me').write_text(f'''MacBash is free software: you may use it, copy it, give it away and change it. Its own code is
under the Apache License 2.0 (macbash/LICENSE). The programs with it are other projects', each under
its own license. Their texts are in the folders here.

git is under the GNU General Public License, version 2. make, nano, gzip and patch are under its
version 3, and less may be. If you give those programs away, give their source code too. The source
code of everything here, with our changes and the scripts that build it, is at

  {SOURCE}

and the release that a disk was made from has it as a file. The C library's is at
https://github.com/mac-toolbox-rs/mac-sdk and https://github.com/mac-toolbox-rs/picolibc, and
Rust's standard library at https://github.com/mac-toolbox-rs/rust.

There is no warranty.
''')
copy(base / 'macbash', root / 'LICENSE', root / 'NOTICE', root / 'LICENSES.md')
for name, folder in {'bash': 'brush', 'coreutils': 'coreutils', **{x: f'ports/{x}' for x in ('sed', 'grep', 'findutils', 'diffutils', 'tar')}}.items(): copy(base / name, *texts(root / folder))
copy(base / 'c-library', *texts(pathlib.Path(env['SDK'])), pathlib.Path(env['PICOLIBC']) / 'COPYING.picolibc')
copy(base / 'llvm-runtime', pathlib.Path(env['LLVM']) / 'compiler-rt/LICENSE.TXT')
copy(base / 'rust', *(pathlib.Path(env['RUST']) / x for x in ('COPYRIGHT', 'LICENSE-APACHE', 'LICENSE-MIT')))
crate_file(crates('brush/brush-shell', '--no-default-features', '--features', 'minimal,vt,experimental-bundled-coreutils') , base / 'crates')
crate_file(crates('sshd'), out / 'ssh/ssh-crates')
https = crates('ports/https')
for part in ('git', 'curl'):
    crate_file(https, out / part / f'{part}-crates')
copy(out / 'git/git', root / 'git/COPYING', root / 'git/LGPL-2.1')
for name in ('sha1dc/LICENSE.txt', 'reftable/LICENSE'): copy(out / 'git/git' / name.split('/')[0], root / 'git' / name)
for part in ('git', 'curl'): copy(out / part / 'curl', root / 'ports/curl/COPYING')
for part in ('nano', 'vi', 'less', 'awk', 'make', 'patch', 'file', 'gzip', 'bzip2', 'xz'): copy(out / part / part, *texts(root / 'ports' / part))
for part in ('nano', 'less'): copy(out / part / 'ncurses', root / 'ports/ncurses/COPYING')
copy(out / 'fetch/fetch', *texts(root / 'fetch'))
(out / 'fetch/yyjson').mkdir(); yyjson = (root / 'fetch/src/3rdparty/yyjson/yyjson.h').read_text()
(out / 'fetch/yyjson/LICENSE').write_text(yyjson[yyjson.index('/*'):yyjson.index('*/') + 3])
for d in sorted(out.iterdir()): print(f'{d.name}: {sum(f.stat().st_size for f in d.rglob("*") if f.is_file()) // 1024} KB, {sum(f.is_file() for f in d.rglob("*"))} files')
