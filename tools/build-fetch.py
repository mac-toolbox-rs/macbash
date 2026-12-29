#!/usr/bin/env python3
"""build-fetch.py: builds the command fetch (fastfetch, in fetch/) for Mac OS 9 as out/fetch.bin. It does what fastfetch's
CMakeLists.txt does for other systems: the lists of files come from there."""
import concurrent.futures, json, os, pathlib, re, subprocess, sys
root = pathlib.Path(__file__).resolve().parent.parent; S = root / 'fetch'; O = root / 'target/fetch'; O.mkdir(parents=True, exist_ok=True)
sdk = root / 'target/sdk'
clang = os.environ.setdefault('CLANG', subprocess.run(['bash', '-c', '. "$0"; echo "$CLANG"', root / 'tools/env.sh'], check=True, capture_output=True, text=True).stdout.strip())
cmake = (S / 'CMakeLists.txt').read_text()

# The files: the shared ones, the modules, src/macosclassic/, and a stand-in for each part that Mac OS lacks
ours = 'cpu cpuusage disk display displayserver font gpu host initsystem localip memory os packages processes swap terminalshell uptime users de terminalsize'.split()
unix = 'common/impl/io_unix common/impl/FFPlatform_unix common/impl/kmod_nosupport common/impl/networking_linux common/impl/processing_linux'
unix += ' common/impl/binary_linux common/impl/memrchr detection/locale/locale_linux fastfetch 3rdparty/yyjson/yyjson macosclassic/detect'
files = re.search(r'set\(LIBFASTFETCH_SRC(.*?)\)', cmake, re.S).group(1).split()
files += [f'src/modules/{d.name}/{d.name}.c' for d in sorted((S / 'src/modules').iterdir()) if d.is_dir()]
files += [f'src/{f}.c' for f in unix.split()]
files += [str(p.relative_to(S)) for p in sorted((S / 'src/detection').glob('*/*_nosupport.c')) if p.parent.name not in ours]

def write(name, text):
    p = O / name
    if not p.exists() or p.read_text() != text: p.write_text(text)
v = re.search(r'VERSION (\d+)\.(\d+)\.(\d+)', cmake).groups()
values = dict(PROJECT_NAME='fastfetch', PROJECT_VERSION='.'.join(v), PROJECT_VERSION_MAJOR=v[0], PROJECT_VERSION_MINOR=v[1], PROJECT_VERSION_PATCH=v[2],
  PROJECT_VERSION_TWEAK_NUM='0', CMAKE_BUILD_TYPE='Release', PROJECT_LICENSE='MIT license', PROJECT_HOMEPAGE_URL='https://github.com/fastfetch-cli/fastfetch',
  PROJECT_DESCRIPTION='Fast neofetch-like system information tool', TARGET_DIR_ETC='/etc', TARGET_DIR_USR='/usr', CMAKE_INSTALL_SYSCONFDIR='/etc')
write('fastfetch_config.h', re.sub(r'@(\w+)@', lambda m: values.get(m.group(1), ''), (S / 'src/fastfetch_config.h.in').read_text()))
shown = 'Title:Separator:OS:Host:Uptime:Shell:Display:DE:Font:Terminal:CPU:GPU:Memory:Disk:LocalIp:Break:Colors'
text = json.dumps(json.dumps(json.loads((S / 'doc/help.json').read_text()), separators=(',', ':')))
write('fastfetch_datatext.h', f'#pragma once\n#define FASTFETCH_DATATEXT_JSON_HELP {text}\n#define FASTFETCH_DATATEXT_STRUCTURE "{shown}"\n')
# Apple's logos only: all of them are 1 MB more in the program's memory
logos = [p for p in sorted((S / 'src/logo/ascii').glob('[a-z_]/*.txt')) if p.stem.startswith('macos') or p.stem == 'unknown']
c = lambda t: '"' + t.rstrip('\n').replace('\\', '\\\\').replace('"', '\\"').replace('?', '\\?').replace('\n', '\\n') + '"'
write('logo_builtin.h', '#pragma once\n' + ''.join(f'#define FASTFETCH_DATATEXT_LOGO_{p.stem.upper()} {c(p.read_text())}\n' for p in logos))

flags = ['--target=powerpc-apple-macos9', '-c', '-Os', '-std=gnu23', '-ffunction-sections', '-fdata-sections', '-D_GNU_SOURCE', '-DFF_PACKAGES_DISABLE_LIST=0',
  '-w', '-I', O, '-I', S / 'src', '-I', S / 'src/macosclassic/include', '-I', S / 'src/3rdparty/yyjson', '-isystem', root / 'target/lib/include', '-isystem', sdk / 'include']
headers = max(p.stat().st_mtime for p in [*(S / 'src').rglob('*.h'), *(S / 'src').rglob('*.inc'), *O.glob('*.h')])
def compile(f):
    o = O / (f.replace('/', '_') + '.o')
    if o.exists() and o.stat().st_mtime > max(headers, (S / f).stat().st_mtime): return o, ''
    r = subprocess.run([clang, *map(str, flags), '-o', str(o), str(S / f)], capture_output=True, text=True)
    return o, r.stderr if r.returncode else ''
with concurrent.futures.ThreadPoolExecutor(8) as pool: done = list(pool.map(compile, dict.fromkeys(files)))
errors = [e for _, e in done if e]
if errors: sys.exit('\n'.join(errors[:12]))
subprocess.run([sys.executable, sdk / 'tools/macapp.py', '--cpu', 'ppc', '--lib', root / 'target/lib', '--background-only', '--name', 'fetch', '--size', '3072',
  '--min-size', '2048', '-o', root / 'out/fetch.bin', *[o for o, _ in done]], check=True, stdout=subprocess.DEVNULL)
