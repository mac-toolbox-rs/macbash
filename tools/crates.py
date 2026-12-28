"""crates.py: which Rust crates MacBash's programs are made of, for licenses.py and sources.py."""
import json, os, pathlib, re, subprocess, sys
root = pathlib.Path(__file__).resolve().parent.parent
env = dict(x.split('=', 1) for x in subprocess.run(['bash', '-c', '. "$0"; for x in SDK LLVM RUST PICOLIBC MAC_RUSTC MAC_CARGO TARGET_SPEC; do echo "$x=${!x}"; done', root / 'tools/env.sh'],
                                                   check=True, capture_output=True, text=True).stdout.splitlines())
# What build.sh and build-https.sh build
PROGRAMS = {'base': ('brush/brush-shell', '--no-default-features', '--features', 'minimal,vt,experimental-bundled-coreutils'), 'ssh': ('sshd',), 'https': ('ports/https',),
            'rust': ('target/std/library/std',)}

def crates(program, build=False):
    """The packages of a program for this target, as cargo describes them: those that are linked into it, and with build=True those that
    only make it, too (build scripts, macros)."""
    folder, *features = PROGRAMS[program]
    r = subprocess.run([env['MAC_CARGO'], 'metadata', '--format-version', '1', '-Zjson-target-spec', '--filter-platform', env['TARGET_SPEC'], *features], cwd=root / folder,
                       capture_output=True, text=True, env={**os.environ, 'RUSTC': env['MAC_RUSTC'], 'RUSTC_BOOTSTRAP': '1'})
    if r.returncode: sys.exit(f'{folder}: {r.stderr[-1500:]}')
    m = json.loads(r.stdout); packages = {p['id']: p for p in m['packages']}; nodes = {n['id']: n for n in m['resolve']['nodes']}
    start = m['resolve']['root'] or next(p for p in packages if packages[p]['manifest_path'] == str(root / folder / 'Cargo.toml'))
    kinds = (None, 'build') if build else (None,); seen, todo = set(), [start]
    while todo:
        i = todo.pop()
        if i in seen: continue
        seen.add(i)
        todo += [d['pkg'] for d in nodes[i]['deps'] if any(k['kind'] in kinds for k in d['dep_kinds'])
                 and (build or not any('proc-macro' in t['kind'] for t in packages[d['pkg']]['targets']))]
    return [packages[i] for i in seen]
