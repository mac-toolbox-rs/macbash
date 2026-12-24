#!/usr/bin/env python3
"""run.py FOLDER SECONDS [KEYS...] [--ram MB]: starts the disks of make-disk.py in QEMU without a window, types
KEYS, and prints /Work/out.txt. Each argument is a line to type, or: @until TEXT (wait until TEXT is on the disk
Work), @wait SECONDS, @key NAME (a QEMU key), @shot NAME (a picture, NAME.png).
run.py FOLDER --window: starts them in a window, for you to type in."""
import os, pathlib, plistlib, socket, subprocess, sys, time
args = sys.argv[1:]; ram = '512'
if '--ram' in args: i = args.index('--ram'); ram = args[i + 1]; del args[i:i + 2]
window = '--window' in args
if window: args.remove('--window')
os.chdir(args[0]); work = 'work.img'; sock = 'qemu.sock'; pathlib.Path(sock).unlink(missing_ok=True)
secs = 0 if window else float(args[1])
command = ['qemu-system-ppc', '-name', 'Mac OS 9 - brush', '-M', 'mac99,via=pmu', '-m', ram, '-g', '1024x768x32',
  '-drive', 'file=cd.img,format=raw,media=cdrom,snapshot=on', '-boot', 'd', '-drive', f'file={work},format=raw,media=disk',
  '-nic', 'none', '-prom-env', 'auto-boot?=true', '-monitor', f'unix:{sock},server,nowait']
if window: sys.exit(subprocess.run(command).returncode)
q = subprocess.Popen(command + ['-display', 'none'], stdout=open('qemu.log', 'w'), stderr=subprocess.STDOUT)
print('pid', q.pid)
M={' ':'spc','\n':'ret','-':'minus','.':'dot','/':'slash','|':'shift-backslash','>':'shift-dot','<':'shift-comma','$':'shift-4','(':'shift-9',')':'shift-0','"':'shift-apostrophe',"'":'apostrophe',';':'semicolon','*':'shift-8','=':'equal','_':'shift-minus','{':'shift-bracket_left','}':'shift-bracket_right','!':'shift-1','&':'shift-7',',':'comma','+':'shift-equal','?':'shift-slash','~':'shift-grave_accent'}
s = socket.socket(socket.AF_UNIX)
for _ in range(50):
    try: s.connect(sock); break
    except OSError: time.sleep(.1)
time.sleep(.2); s.recv(9999)
def c(x): s.sendall((x + '\n').encode()); time.sleep(.05); s.recv(99999)
def shot(n):
    c(f'screendump {n}.ppm'); time.sleep(.6)
    subprocess.run(['sips', '-s', 'format', 'png', f'{n}.ppm', '--out', f'{n}.png'], capture_output=True); os.unlink(f'{n}.ppm')
t0 = time.time()
def seen(mark):
    with open(work, 'rb') as f: return mark in f.read()
try:
    for a in args[2:]:
        if a.startswith('@shot '): shot(a[6:])
        elif a.startswith('@wait '): time.sleep(float(a[6:]))
        elif a.startswith('@key '): c('sendkey ' + a[5:] + ' 60')
        elif a.startswith('@until '):
            while time.time() - t0 < secs and not seen(a[7:].encode()): time.sleep(1)
            print(f'{a[7:]!r} after {time.time() - t0:.0f}s')
        else:
            for ch in a + '\n':
                c('sendkey ' + (M.get(ch) or ('shift-' + ch.lower() if ch.isupper() else ch)) + ' 20'); time.sleep(.03)
            time.sleep(1.2)
    shot('end')
finally:
    c('quit'); q.wait(10)

m = pathlib.Path('mnt'); m.mkdir(exist_ok=True)
e = plistlib.loads(subprocess.run(['hdiutil', 'attach', '-plist', '-nobrowse', '-readonly', '-imagekey', 'diskimage-class=CRawDiskImage',
  '-mountpoint', str(m), work], check=True, capture_output=True).stdout)['system-entities']
try: print((m / 'out.txt').read_bytes().decode('utf8', 'replace').replace('\r', '\n') if (m / 'out.txt').exists() else 'no out.txt')
finally: subprocess.run(['hdiutil', 'detach', '-force', min((x['dev-entry'] for x in e), key=len)], capture_output=True)
