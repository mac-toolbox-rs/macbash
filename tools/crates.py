"""crates.py: which Rust crates MacBash's programs are made of, for licenses.py and sources.py."""
import json, os, pathlib, re, subprocess, sys
root = pathlib.Path(__file__).resolve().parent.parent
env = dict(x.split('=', 1) for x in subprocess.run(['bash', '-c', '. "$0"; for x in SDK LLVM RUST PICOLIBC MAC_RUSTC MAC_CARGO TARGET_SPEC; do echo "$x=${!x}"; done', root / 'tools/env.sh'],
                                                   check=True, capture_output=True, text=True).stdout.splitlines())
# What build.sh and build-https.sh build
PROGRAMS = {'base': ('brush/brush-shell', '--no-default-features', '--features', 'minimal,vt,experimental-bundled-coreutils'), 'ssh': ('sshd',), 'https': ('ports/https',),
            'rust': ('target/std/library/std',)}

def cargo(folder, *args):
    r = subprocess.run([env['MAC_CARGO'], *args, '-Zjson-target-spec'], cwd=root / folder, capture_output=True, text=True, env={**os.environ, 'RUSTC': env['MAC_RUSTC'], 'RUSTC_BOOTSTRAP': '1'})
    if r.returncode: sys.exit(f'{folder}: {r.stderr[-1500:]}')
    return r.stdout

def crates(program, build=False):
    """The packages of a program for this target, as cargo describes them: those that are linked into it, or with build=True all that cargo could
    need to make it (also build scripts, macros, and packages of features that are off)."""
    folder, *features = PROGRAMS[program]
    m = json.loads(cargo(folder, 'metadata', '--format-version', '1', '--filter-platform', env['TARGET_SPEC'], *features)); packages = {p['id']: p for p in m['packages']}
    if not build:
        # `cargo metadata` names packages of features that are off, too, such as ring of rustls; `cargo tree` does not. How a program ends is a package beside std.
        start = [x for p in ('std', 'panic_unwind', 'panic_abort') for x in ('-p', p)] if program == 'rust' else []
        tree = cargo(folder, 'tree', '--target', env['TARGET_SPEC'], '-e', 'normal,no-proc-macro', '--prefix', 'none', '-f', '{p}', *start, *features)
        linked = {tuple(x.split()[:2]) for x in tree.splitlines() if x.strip()}; found = [p for p in packages.values() if (p['name'], f'v{p["version"]}') in linked]
        if len(found) != len(linked): sys.exit(f'{folder}: cargo tree and cargo metadata do not agree: {linked ^ {(p["name"], "v" + p["version"]) for p in found}}')
        return found
    nodes = {n['id']: n for n in m['resolve']['nodes']}
    start = m['resolve']['root'] or next(p for p in packages if packages[p]['manifest_path'] == str(root / folder / 'Cargo.toml'))
    seen, todo = set(), [start]
    while todo:
        i = todo.pop()
        if i in seen: continue
        seen.add(i)
        todo += [d['pkg'] for d in nodes[i]['deps'] if any(k['kind'] in (None, 'build') for k in d['dep_kinds'])]
    return [packages[i] for i in seen]
