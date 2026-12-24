#!/usr/bin/env python3
"""make-disk.py FOLDER [--size MB] [--rc FILE] [--put SOURCE=PATH ...]

Makes FOLDER/cd.img (the Mac OS 9.2.1 CD, which starts brush) and FOLDER/work.img (the disk Work:
brush, its settings, and what --put names). A SOURCE that ends in .bin is a MacBinary file and becomes
the Mac file in it; a folder is copied whole. Work is HFS Plus, for names over 31 characters.
"""
import argparse, os, pathlib, plistlib, shutil, struct, subprocess, sys
root = pathlib.Path(__file__).resolve().parent.parent
projects = pathlib.Path(os.environ.get('CLASSIC_MAC_PROJECTS', root.parent)); library = projects.parent
sys.path.insert(0, str(projects / 'toolchain-macos9/test-programs/rust-std'))
import macdisk

p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
p.add_argument('folder', type=pathlib.Path); p.add_argument('--size', type=int, default=192)
p.add_argument('--rc', type=pathlib.Path, default=root / 'tests/brushrc'); p.add_argument('--put', action='append', default=[])
a = p.parse_args(); out = a.folder.resolve(); out.mkdir(parents=True, exist_ok=True)

def run(*c, **k): return subprocess.run([str(x) for x in c], check=True, capture_output=True, **k).stdout

# the CD, with a program in Startup Items that starts brush
cd = out / 'cd.img'; cd.unlink(missing_ok=True)
run('cp', '-c', library / 'disks/system-software/mac-os-9.2.1_cd/macos_921_ppc.iso', cd); cd.chmod(0o644)
home = out / 'home'; home.mkdir(exist_ok=True); (home / '.hcwd').unlink(missing_ok=True)
env = dict(os.environ, HOME=str(home)); items = ':System Folder:Startup Items'
run('hmount', cd, env=env); subprocess.run(['hmkdir', items], env=env, capture_output=True)
run('hcopy', '-m', root / 'out/starter.bin', items + ':starter', env=env); run('humount', env=env)

# Work
work = out / 'work.img'; work.unlink(missing_ok=True); os.environ['HOME'] = str(home)
macdisk.blank_volume(work, a.size, 'Work', root / 'tools/header.raw')
def attach(*more):
    entities = plistlib.loads(run('hdiutil', 'attach', '-plist', '-nobrowse', '-imagekey', 'diskimage-class=CRawDiskImage', *more, work))['system-entities']
    whole = min((e['dev-entry'] for e in entities), key=len)
    return whole, next(e for e in entities if e.get('content-hint') == 'Apple_HFS')
whole, part = attach('-nomount')
try: run('newfs_hfs', '-v', 'Work', part['dev-entry'].replace('/dev/disk', '/dev/rdisk'))
finally: run('hdiutil', 'detach', whole)
mount = out / 'mnt'; mount.mkdir(exist_ok=True); whole, part = attach('-mountpoint', mount)
def put(source, path):
    target = mount / path; target.parent.mkdir(parents=True, exist_ok=True)
    if source.is_dir(): shutil.copytree(source, target, dirs_exist_ok=True)
    elif source.suffix == '.bin':
        b = source.read_bytes(); data, rsrc = struct.unpack('>II', b[83:91]); at = 128 + (data + 127) // 128 * 128
        target.write_bytes(b[128:128 + data]); (target / '..namedfork/rsrc').write_bytes(b[at:at + rsrc])
        run('xattr', '-wx', 'com.apple.FinderInfo', (b[65:73] + bytes(24)).hex(), target)
    else: target.write_bytes(source.read_bytes())
try:
    put(root / 'out/brush.bin', 'brush'); put(a.rc, 'brushrc')
    for name in ('story.txt', 'words.txt'): put(root / 'tests' / name, name)
    for folder in ('bin', 'tmp'): (mount / folder).mkdir(exist_ok=True)
    for x in a.put:
        source, _, path = x.partition('='); put(pathlib.Path(source), path)
finally: run('hdiutil', 'detach', whole)
print(work)
