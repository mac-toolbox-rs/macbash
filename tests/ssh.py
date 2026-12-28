#!/usr/bin/env python3
"""ssh.py host: starts the server (built for this computer) and checks it with the ssh client here.
(cd sshd && CARGO_TARGET_DIR=../target/host-sshd cargo build --release)
ssh.py FOLDER: checks the one in Mac OS 9 that tools/run.py started from FOLDER's disks.
The keys are made for the test, and the client reads no other keys, settings or known hosts."""
import concurrent.futures, hashlib, io, os, pathlib, pty, random, re, select, shutil, struct, subprocess, sys, tarfile, tempfile, termios, fcntl, time, unicodedata
root = pathlib.Path(__file__).resolve().parent.parent
host = sys.argv[1] == 'host'; only = sys.argv[2:]; server = None
if host:
    work = pathlib.Path(tempfile.mkdtemp()); port = 2299; (work / 'ssh').mkdir()
    for k in ('id', 'other', 'ssh/host_key'): subprocess.run(['ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-C', 'test', '-f', work / k], check=True)
    (work / 'ssh/authorized_keys').write_text('# for the test\n' + (work / 'id.pub').read_text())
    (work / 'known').write_text(f'[127.0.0.1]:{port} ' + (work / 'ssh/host_key.pub').read_text())
    (work / 'ssh/settings').write_text(f'home {work}\nshell /bin/bash\nsftp {root}/target/host-sshd/release/sftp-server\nlog -\naddress 127.0.0.1\nport {port}\n')
    server = subprocess.Popen([root / 'target/host-sshd/release/sshd', work / 'ssh'],
      stdout=open(work / 'log', 'w'), stderr=subprocess.STDOUT)
    # macOS looks at a new program when it runs first, which takes a while
    for _ in range(100):
        time.sleep(.1)
        if 'may log in' in (work / 'log').read_text(): break
    key, known, other = work / 'id', work / 'known', work / 'other'
else:
    work = pathlib.Path(sys.argv[1]).resolve(); port = int(os.environ.get('MAC_PORT', 2222)); key, known, other = work / 'ssh/id', work / 'ssh/known_hosts', work / 'ssh/other'
    # a Mac that calls (tools/install-disk.py) is reached as its configuration says
    proxy = [f'-oProxyCommand={l.split(None, 1)[1]}' for l in (work / 'ssh/config').read_text().splitlines() if l.split()[:1] == ['ProxyCommand']]
    if not other.exists(): subprocess.run(['ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-C', 'test', '-f', other], check=True)

def client(*args, k=None):
    return ['ssh', '-F', 'none', '-i', str(k or key), '-o', 'IdentitiesOnly=yes', '-o', 'IdentityAgent=none', '-o', f'UserKnownHostsFile={known}', *([] if host else ['-o', 'HostKeyAlias=mac-os-9', *proxy]),
      '-o', 'GlobalKnownHostsFile=/dev/null', '-o', 'BatchMode=yes', '-o', 'StrictHostKeyChecking=yes', '-p', str(port), 'mac@127.0.0.1', *args]
def run(text, data=b'', limit=60, **k): return subprocess.run(client(text, **k), input=data, capture_output=True, timeout=limit)

bad = 0
def check(name, got, want):
    global bad
    good = want(got) if callable(want) else got == want
    bad += not good; print(f'{name}: ' + ('ok' if good else f'{got!r}' + ('' if callable(want) else f', not {want!r}')), flush=True)

class Typed:
    """A client on a terminal of ours."""
    def __init__(self, *args, rows=30, columns=100):
        self.pid, self.fd = pty.fork()
        if self.pid == 0: os.execvp('ssh', client(*args)[:1] + ['-tt'] + client(*args)[1:])
        self.size(rows, columns); self.seen = ''
    def size(self, rows, columns): fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack('HHHH', rows, columns, 0, 0))
    def type(self, text): os.write(self.fd, text.encode())
    def until(self, pattern, limit=20):
        """What it shows up to the pattern."""
        end = time.time() + limit; got = ''
        while time.time() < end:
            m = re.search(pattern, self.seen)
            if m: got, self.seen = self.seen[:m.end()], self.seen[m.end():]; return got
            if select.select([self.fd], [], [], .2)[0]:
                try: b = os.read(self.fd, 65536)
                except OSError: b = b''
                if not b: break
                self.seen += b.decode('utf8', 'replace')
        return f'NOT SEEN: {pattern} in {self.seen[-300:]!r}'
    def end(self, limit=20):
        end = time.time() + limit
        while time.time() < end:
            if select.select([self.fd], [], [], .1)[0]:
                try: self.seen += os.read(self.fd, 65536).decode('utf8', 'replace')
                except OSError: pass
            pid, status = os.waitpid(self.pid, os.WNOHANG)
            if pid: return os.waitstatus_to_exitcode(status)
        os.kill(self.pid, 9); return 'still there'

def commands():
    t = time.time(); r = run('echo hello; echo wrong >&2; exit 7')
    check(f'a command ({time.time() - t:.1f} s)', (r.stdout, r.stderr, r.returncode), (b'hello\n', b'wrong\n', 7))
    check('its input', run('cat', b'one\ntwo\n').stdout, b'one\ntwo\n')
    check('a pipe', run('seq 1 2000 | tail -n 1').stdout, b'2000\n')
    check('no command by that name', run('nosuchthing').returncode, 127)
    check('another subsystem', subprocess.run(client()[:-1] + ['-s', 'mac@127.0.0.1', 'other'], stdin=subprocess.DEVNULL, capture_output=True, timeout=20).returncode, lambda c: c != 0)
def scripts():
    """Scripts, sh, and the utilities as programs of their own: what make and configure need."""
    text = """cd /tmp; rm -f t.sh; printf '#!/bin/sh\\necho "[${0##*/}] $1"; exit 7\\n' > t.sh; test -x t.sh; echo $?
chmod +x t.sh; ./t.sh a; echo $?; test -x t.sh; echo $?; chmod -x t.sh; /usr/bin/env test -x t.sh; echo $?
/usr/bin/env A=1 sh -c 'echo $A'; echo x | /usr/bin/tr x y; echo 'echo from input' | bash; git -c alias.x='!echo alias' x"""
    check('scripts and sh', run(text).stdout, b'1\n[t.sh] a\n7\n0\n1\n1\ny\nfrom input\nalias\n')

def tools():
    """The tools of ports/, in the shell and as programs."""
    text = """cd /tmp; rm -rf tt; mkdir tt; cd tt; printf 'one\\ntwo\\nthree\\n' > a; sed 's/two/2/' a > b
grep -c t a; grep -n '^t[wh]' a | cut -d: -f1 | tr '\\n' ' '; echo; grep -q zzz a; echo $?; diff a b; echo $?; cmp a a; echo $?
awk '{ n += length($0) } END { print n, NR }' a; find . -name '[ab]' | sort | xargs echo; tar cf t.tar a b; mkdir x; tar xf t.tar -C x; cmp a x/a && echo same
gzip -c a | gunzip -c | cmp - a && echo same; diff -u a b > p; patch -s a p && cmp a b && echo patched; /usr/bin/grep -o hre b
sed -i 's/three/3/' b && sed -i.old s/one/1/ b && cat b b.old | tr '\\n' ' '; echo; ls -A | wc -l; cmp a b | cut -c1-10
printf 'all: c\\n\\t@echo made $<\\nc: b\\n\\t@sed s/2/II/ b > $@\\n' > Makefile; make; make -s; cat c; make -n -B"""
    check('grep, sed, awk, find, tar, gzip, patch, make', run(text).stdout, b'''2
2 3 
1
2c2
< two
---
> 2
1
0
11 3
./a ./b
same
same
patched
hre
1 2 3 one 2 3 
6
a b differ
made c
made c
1
II
3
sed s/2/II/ b > c
echo made c
''')

def archives():
    """bzip2, xz, zip, unzip and tar with them, with archives made here and there, which curl gets from this computer."""
    import functools, http.server, io, threading, zipfile
    folder = pathlib.Path(tempfile.mkdtemp()); (folder / 'pkg/src').mkdir(parents=True)
    (folder / 'pkg/list').write_text(''.join(f'line {n}\n' for n in range(5000))); (folder / 'pkg/src/a.c').write_text('int x;\n')
    env = os.environ | {'COPYFILE_DISABLE': '1'}
    for option, name in ('-cjf', 'p.tar.bz2'), ('-cJf', 'p.tar.xz'): subprocess.run(['tar', option, name, 'pkg'], cwd=folder, env=env, check=True)
    subprocess.run(['zip', '-qr', 'p.zip', 'pkg'], cwd=folder, check=True)
    class Quiet(http.server.SimpleHTTPRequestHandler):
        def log_message(self, *a): pass
    server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), functools.partial(Quiet, directory=folder))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    url = f'http://10.0.2.2:{server.server_port}'; want = hashlib.md5((folder / 'pkg/list').read_bytes()).hexdigest().encode()
    try:
        check('curl', run(f"""cd /tmp; rm -rf ar; mkdir ar; cd ar; for f in p.tar.bz2 p.tar.xz p.zip; do curl -sSO {url}/$f || echo bad; done; ls
curl -sf {url}/none; echo $?; curl -s -o /dev/null -w '%{{http_code}}\\n' {url}/none; curl -s {url}/pkg/src/a.c""").stdout, b'p.tar.bz2\np.tar.xz\np.zip\n22\n404\nint x;\n')
        check('archives made elsewhere', run("""cd /tmp/ar; for f in p.tar.bz2 p.tar.xz; do rm -rf pkg; tar -xf $f; md5sum < pkg/list; tar -tf $f | wc -l; done
rm -rf pkg; unzip -q p.zip; md5sum < pkg/list; cat pkg/src/a.c; unzip -l p.zip | tail -1""").stdout,
              lambda g: g.count(want) == 3 and g.count(b'\n4\n') == 2 and b'int x;\n' in g and g.endswith(b'4 files\n'))
        check('archives made there', run("""cd /tmp/ar; tar -cJf q.tar.xz pkg; tar cjf q.tar.bz2 pkg; xz -t q.tar.xz && bzip2 -t q.tar.bz2 && echo good; mkdir y; tar xf q.tar.xz -C y; cmp pkg/list y/pkg/list && echo same
bzip2 -k pkg/list; bunzip2 -c pkg/list.bz2 | cmp - pkg/list && echo same; xz -c pkg/list | xzcat | cmp - pkg/list && echo same; rm pkg/list.bz2
cp /usr/bin/awk T; zip -qr q pkg T; mkdir z; cd z; unzip -q ../q; cmp T ../T && cmp T/..namedfork/rsrc ../T/..namedfork/rsrc && echo forks; ./T 'BEGIN { print 6 * 7 }'
cd ..; zip -d q.zip T; echo n | unzip q pkg/src/a.c > /dev/null 2>&1; echo $?; tar -xf p.zip 2> /dev/null; echo $?""").stdout,
              b'good\nsame\nsame\nsame\nforks\n42\ndeleting: T\ndeleting: __MACOSX/._T\n0\n2\n')
        got = run('cat /tmp/ar/q.zip').stdout; z = zipfile.ZipFile(io.BytesIO(got))
        check('a zip from there, here', (z.testzip(), hashlib.md5(z.read('pkg/list')).hexdigest().encode(), len(z.namelist())), (None, want, 4))
        for name, option in ('q.tar.xz', '-xJOf'), ('q.tar.bz2', '-xjOf'):
            got = run(f'cat /tmp/ar/{name}').stdout
            check(f'{name} from there, here', hashlib.md5(subprocess.run(['tar', option, '-', 'pkg/list'], input=got, capture_output=True).stdout).hexdigest().encode(), want)
    finally: server.shutdown()

def reading():
    """less, vi (as ex) and file."""
    text = r"""cd /tmp; rm -rf rd; mkdir rd; cd rd; printf 'one\ntwo\nthree\n' > v; vi -es v <<< '%s/two/2/
wq' > /dev/null; ex -s v <<< '$d
wq' > /dev/null; cat v; less v | wc -l; more v | head -1; printf 'int x;\n' > a.c; echo '#include <stdio.h>
int main(void) { return 0; }' > b.c; xz -k b.c; zip -q b.zip b.c; printf '\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x10\0\0\0\x20\x08\x02\0\0\0' > p.png
file b.c b.c.xz p.png | tr -s ' '; file -b b.zip | cut -c1-16; echo hello | file -; file -b --mime-type p.png /usr/bin/sh; file -b /usr/bin/make; xz -dc - < b.c.xz | cmp - b.c && echo same; tar -cf - v | xz -c - | tar -tJf -"""
    check('less, vi, file', run(text).stdout, b'''one
2
2
one
b.c: C source, ASCII text
b.c.xz: XZ compressed data, checksum CRC64
p.png: PNG image data, 16 x 32, 8-bit/color RGB, non-interlaced
Zip archive data
/dev/stdin: ASCII text
image/png
text/x-shellscript
header for PowerPC PEF executable
same
v
''')

def screens():
    """vi, less and git's pager in a window."""
    s = Typed(); prompt = r'\$ (\x1b\[[0-9;?]*[A-Za-z])*'; s.until(prompt)
    seen = lambda g: 'NOT SEEN' not in g
    s.type('export TERM=xterm; cd /tmp; rm -rf scr; mkdir scr; cd scr; seq 1 500 > n; vi n\r'); check('vi opens a file', s.until('500L'), seen)
    s.type('3Gdd'); time.sleep(.5); s.type('\x1a'); time.sleep(.5); s.type('ochanged\x1b'); time.sleep(1); s.type(':wq\r'); s.until(prompt)
    s.type('sed -n 2,4p n | xargs echo\r'); check('and changes it', s.until('2 4 changed'), seen); s.until(prompt)
    s.type('less n\r'); s.until('changed'); s.type('/^321\r'); check('less finds a line', s.until(r'\x1b\[7m321\x1b\[[0-9;]*m\r\n322'), seen)
    s.type('\x03'); time.sleep(1); s.type('/^499\r'); check('and goes on after Control-C', s.until(r'\x1b\[7m499\x1b\[[0-9;]*m\r\n500'), seen); s.type('q'); s.until(prompt)
    s.type('export GIT_AUTHOR_NAME=T GIT_AUTHOR_EMAIL=t@t GIT_COMMITTER_NAME=T GIT_COMMITTER_EMAIL=t@t\r'); s.until(prompt)
    s.type('git init -q; git add n; git commit -qm first; for i in 1 2 3 4 5 6 7 8; do git commit -qm c$i --allow-empty; done; git log\r'); check('git log goes through less', s.until(r'    c8(\x1b\[m)?\r\n[^$]*\n:', 60), seen)
    s.type('G'); check('to its end', s.until(r'    first(\x1b\[m)?\r\n', 20), seen); s.type('q'); s.until(prompt)
    s.type('git log -1 --format=ab%s\r'); check('and a short one ends by itself', s.until(r'\rabc8[^$]*\$ ', 20), seen); s.type('exit\r'); s.end()

def system():
    """df, du and ps."""
    text = """cd /tmp; rm -rf du; mkdir -p du/s; cd du; head -c 100000 /usr/bin/awk > a; head -c 9000 /usr/bin/awk > s/b
du -a | sort -k2 | sed -n 2p; du -s --apparent-size -B1 a; du -sk nothing; echo $?; cp a f; cat a > f/..namedfork/rsrc; du -k f
df . | sed -n '1s/ .*//p'; df --output=fstype . | tail -1; df -h > /dev/null && df nothing; echo $?
df --output=size,used,avail -k . | tail -1 | awk '{ print ($1 >= $2 && $1 >= $3 && $2 > 0) }'"""
    check('df, du', run(text).stdout, b'100\t./a\n100000\ta\n1\n200\tf\nFilesystem\nhfs+\n1\n1\n')
    text = """ps -o pid= -p $$ | tr -d ' ' | grep -c "^$$\\$"; ps -e -o comm= | grep -c Finder; ps -o comm=,args= -p $$ | cut -c1-20; ps -p 1 > /dev/null; echo $?
bash -c 'sleep 3; :' name & for i in 1 2 3 4 5 6 7 8; do sleep .5; n=$(ps -e -o ppid= | tr -d ' ' | grep -cx $$); test $n = 1 && break; done; echo $n; wait; ps -C none; echo $?; ps aux | head -1 | cut -c1-4; /usr/bin/ps -C utils,ps | wc -l"""
    check('ps', run(text).stdout, b'1\n1\nbash /usr/bin/bash -\n1\n1\nPID TIME COMMAND\n1\nUSER\n2\n')

def keys():
    refused = lambda r: (r.returncode, r.stdout, b'Permission denied' in r.stderr); no = (255, b'', True)
    check('another key', refused(run('echo in', k=other)), no)
    if not host: return     # the Mac started from the CD has its key list there, where nothing can be written
    # a key that is added counts at once, and so does one that is taken away
    file = work / 'ssh/authorized_keys'; was = file.read_text(); file.write_text(was + 'ssh-rsa AAAA old\r' + (work / 'other.pub').read_text())
    check('a key added', run('echo in', k=other).stdout, b'in\n'); file.write_text(was); check('and taken away', refused(run('echo in', k=other)), no)
def files():
    n = 3_000_000 if host else 600_000; data = random.Random(1).randbytes(n); want = hashlib.md5(data).hexdigest()
    t = time.time(); r = run('cat > up.bin', data); a = time.time() - t
    check(f'a file up ({n / a / 1024:.0f} KB/s)', r.returncode, 0)
    t = time.time(); r = run('cat up.bin; rm up.bin'); a = time.time() - t
    check(f'and down ({n / a / 1024:.0f} KB/s)', hashlib.md5(r.stdout).hexdigest(), want)
def sftp():
    """OpenSSH's sftp and scp, with files, folders and names of every kind, and a whole Mac file (tools/copy_mac.py)."""
    options = client()[1:-3]; box = pathlib.Path(tempfile.mkdtemp()); n = 3_000_000 if host else 600_000
    def batch(text):
        r = subprocess.run(['sftp', *options, '-P', str(port), '-b', '-', 'mac@127.0.0.1'], input=text.encode(), capture_output=True, timeout=60)
        return r.returncode, r.stdout.decode('utf8', 'replace') + r.stderr.decode('utf8', 'replace')
    big = random.Random(2).randbytes(n); (box / 'big').write_bytes(big); (box / 'tree/in/deep').mkdir(parents=True); (box / 'tree/empty').write_bytes(b'')
    names = ['in/one', 'in/deep/two words', 'in/déjà vu', 'in/a name of more than thirty-one characters.txt']
    for i, x in enumerate(names): (box / 'tree' / x).write_text(f'{i}\n')
    t = time.time(); code, out = batch(f'put {box}/big big.bin'); a = time.time() - t; check(f'sftp: a file up ({n / a / 1024:.0f} KB/s)', code, 0)
    t = time.time(); code, out = batch(f'get big.bin {box}/back'); a = time.time() - t
    check(f'and down ({n / a / 1024:.0f} KB/s)', code == 0 and (box / 'back').read_bytes() == big, True)
    code, out = batch('pwd\nls -l big.bin\nrename big.bin big2\n-rename big2 bashrc-none/x\nls big*\nrm big2\n-ls big2\nmkdir f\n-rmdir nothing\nrmdir f')
    check('its commands', (code, str(n) in out, 'big2' in out, "Can't ls" in out), (0, True, True, True))
    code, out = batch(f'put -rp {box}/tree tree\nget -rp tree {box}/tree2\nls -la tree/in'); got = {str(p.relative_to(box / 'tree2')): p.read_bytes() for p in (box / 'tree2').rglob('*') if p.is_file()}
    check('a folder there and back', (code, got), (0, {'empty': b'', **{x: f'{i}\n'.encode() for i, x in enumerate(names)}}))
    old = 946_684_800; os.utime(box / 'tree/in/one', (old, old))
    code, out = batch(f'put -p {box}/tree/in/one old\nget -p old {box}/old\nls -l old\nrm old'); check('its date', (code, (box / 'old').stat().st_mtime, '2000' in out or '1999' in out), (0, old, True))
    r = subprocess.run(['scp', *options, '-P', str(port), '-r', f'{box}/tree', 'mac@127.0.0.1:tree3'], capture_output=True, timeout=60)
    r2 = subprocess.run(['scp', *options, '-P', str(port), 'mac@127.0.0.1:tree3/in/one', f'{box}/one'], capture_output=True, timeout=60)
    check('scp', (r.returncode, r2.returncode, (box / 'one').exists() and (box / 'one').read_text()), (0, 0, '0\n'))
    app = box / 'An App'; app.write_bytes(b'data'); fork = random.Random(3).randbytes(100_000); (app / '..namedfork/rsrc').write_bytes(fork)
    info = b'APPLtest\x20' + bytes(23); subprocess.run(['xattr', '-wx', 'com.apple.FinderInfo', info.hex(), app], check=True)
    sys.path.insert(0, str(root / 'tools')); import copy_mac
    (box / 'config').write_text(f'Host mac\n HostName 127.0.0.1\n Port {port}\n User mac\n IdentityFile "{key}"\n IdentitiesOnly yes\n IdentityAgent none\n UserKnownHostsFile "{known}"\n GlobalKnownHostsFile /dev/null\n' + ('' if host else ' HostKeyAlias mac-os-9\n' + ''.join(f' ProxyCommand {x.split(chr(61), 1)[1]}\n' for x in proxy)))
    copy_mac.copy(['-F', str(box / 'config')], [str(app)], 'mac:.'); (box / 'here').mkdir(); copy_mac.copy(['-F', str(box / 'config')], ['mac:An App'], str(box / 'here'))
    came = box / 'here/An App'; check('a Mac file, whole', (came.read_bytes(), (came / '..namedfork/rsrc').read_bytes() == fork,
      bytes.fromhex(subprocess.run(['xattr', '-px', 'com.apple.FinderInfo', came], capture_output=True, text=True).stdout)[:9], os.listdir(box / 'here')), (b'data', True, info[:9], ['An App']))
    run("rm -r tree tree3 'An App'"); shutil.rmtree(box)
def names():
    """File names in UTF-8: characters that MacRoman has, others, long ones, and what Mac OS 9 can't name."""
    all_ = ['QuickDraw™ 3D', 'déjà vu', '日本語.txt', 'Zażółć', '한국어 노트.md', '😀', '本' * 40 + '.txt', 'Ünïcödé name of more than thirty-one characters']
    def sh(text, data=b''): r = run(text, data); return r.stdout.decode('utf8', 'replace') + r.stderr.decode('utf8', 'replace')
    same = lambda t: sorted(unicodedata.normalize('NFC', x) for x in t.split('\n') if x)
    sh('rm -rf names; mkdir names'); check('names: made', sh('cd names; ' + '; '.join(f"echo '{n}' > '{n}'" for n in all_)), '')
    check('listed', same(sh('cd names; ls')), sorted(all_)); check('with *', same(sh('cd names; for f in *; do echo "$f"; done')), sorted(all_))
    check('read with *', same(sh('cd names; cat *')), sorted(all_)); check('one with a pattern', same(sh('cd names; cat *語*; cat Quick*; cat Za*')), sorted(['日本語.txt', all_[0], 'Zażółć']))
    check('find, grep', (same(sh("cd names; find . -name '*.txt' | sed 's/^..//'")), same(sh('cd names; grep -l -r . . | sed "s/^..//"'))), (sorted([all_[2], all_[6]]), sorted(all_)))
    got = same(sh("cd names; mkdir 'Größe 大'; cd 'Größe 大'; pwd; cp ../日本語.txt ../déjà* .; mv 日本語.txt ../moved™; ls; cat ../moved™; cd ..; rm -r Gr* moved*; ls | wc -l"))
    check('a folder', got, sorted(['/home/mac/names/Größe 大', 'déjà vu', '日本語.txt', '8']))
    check('tar', same(sh('tar cf n.tar names; mkdir n2; cd n2; tar xf ../n.tar; cd names; cat *; cd ../..; rm -r n2 n.tar')), sorted(all_))
    check('git', same(sh('cd names; git init -q . 2>/dev/null; git add . 2>&1; git -c core.quotepath=off ls-files; git status --short | grep -v "^A " ; rm -rf .git')), sorted(all_))
    old = io.BytesIO()                  # an archive from a Mac of the time
    with tarfile.open(fileobj=old, mode='w', format=tarfile.USTAR_FORMAT, encoding='latin-1') as t:
        one = tarfile.TarInfo('QuickDraw\xAA 3D'); one.size = 4; t.addfile(one, io.BytesIO(b'old\n'))
    check('a name in MacRoman', sh('cd names; tar xf -; cat Quick*; ls | wc -l; echo "QuickDraw™ 3D" > Quick*', old.getvalue()).split(), ['old', '8'])
    many = '本' * 60; r = run(f"cd names; echo x > '{many}'; mkdir '{many}'; mv 😀 '{many}'; ls | wc -l; cat 😀")
    check('one that Mac OS has no name for', (r.stdout.decode().split(), r.stderr.decode().count('too long')), (['8', '😀'], 3))
    options = client()[1:-3]; box = pathlib.Path(tempfile.mkdtemp())
    for form in ('NFC', 'NFD'):         # this computer's own names may come with the accents apart
        (box / form).mkdir()
        for n in all_: (box / form / unicodedata.normalize(form, n)).write_text(n + '\n')
        r = subprocess.run(['sftp', *options, '-P', str(port), '-b', '-', 'mac@127.0.0.1'], input=f'put -r {box}/{form} names\nget -r names/{form} {box}/back{form}\n'.encode(), capture_output=True, timeout=90)
        check(f'SFTP, {form}', (r.returncode, sorted((unicodedata.normalize('NFC', x.name), x.read_text()) for x in (box / ('back' + form)).glob('*'))), (0, sorted((n, n + '\n') for n in all_)))
    check('deleted with *', sh('rm -r names/*; ls -a names | wc -l; rmdir names').split(), ['2']); shutil.rmtree(box)
def both():
    data = bytes(range(256)) * (8000 if host else 1200)
    check('both ways at once', run('cat', data).stdout == data, True)
def several():
    with concurrent.futures.ThreadPoolExecutor(4) as p:
        r = [x.stdout for x in p.map(lambda i: run(f'echo {i}; sleep 1; echo {i}'), range(4))]
    check('four at once', r, [b'%d\n%d\n' % (i, i) for i in range(4)])
def many():
    m = client(); sock = work / 'mux'; mux = ['-o', f'ControlPath={sock}']
    boss = subprocess.Popen(m[:-1] + mux + ['-M', '-N', 'mac@127.0.0.1'], stdin=subprocess.DEVNULL, stderr=subprocess.PIPE)
    end = time.time() + 20
    while not sock.exists() and time.time() < end: time.sleep(.1)
    r = [subprocess.run(m[:-1] + mux + ['mac@127.0.0.1', f'echo {i}'], stdin=subprocess.DEVNULL, capture_output=True, timeout=30).stdout for i in range(12)]
    check('twelve sessions on one connection', r, [b'%d\n' % i for i in range(12)])
    subprocess.run(m[:-1] + mux + ['-O', 'exit', 'mac@127.0.0.1'], capture_output=True); boss.wait(10)
def typing():
    s = Typed(); prompt = r'\$ (\x1b\[[0-9;?]*[A-Za-z])*' if host else r'\$ (\x1b\[[0-9;?]*[A-Za-z])*'
    check('a prompt', s.until(prompt), lambda g: 'NOT SEEN' not in g)
    s.type('echo $((6*7))x\r'); check('typing', s.until('42x'), lambda g: 'NOT SEEN' not in g); s.until(prompt)
    s.type('cat\r'); time.sleep(.5); s.type('li\x7fane\r'); check('a program reads a line', s.until('ane\r\nlane\r\n'), lambda g: 'NOT SEEN' not in g)
    s.type('\x04'); check('Control-D ends its input', s.until(prompt), lambda g: 'NOT SEEN' not in g)
    s.type('sleep 50\r'); time.sleep(1); t = time.time(); s.type('\x03'); check('Control-C', s.until(prompt, 10), lambda g: 'NOT SEEN' not in g)
    check('at once', time.time() - t < 5, True)
    s.type('echo $((6*8))y\r'); check('the shell is still there', s.until('48y'), lambda g: 'NOT SEEN' not in g); s.until(prompt)
    if not host:                        # ls quotes what it takes for unprintable when it writes to a terminal, and only then
        s.type('mkdir -p tn; touch tn/日本語.txt "tn/déjà vu" tn/한국어; ls -1 tn; rm -r tn; echo $((6*9))z\r'); seen = unicodedata.normalize('NFC', s.until('54z'))
        check('ls shows names in UTF-8', [n in seen.split('54z')[0].split('9))z')[-1] for n in ('日本語.txt', "'déjà vu'", '한국어', "\\3")], [True, True, True, False]); s.until(prompt)
    s.type('exit 3\r'); check('exit', s.end(), 3)
def leaving():
    s = Typed(); s.until(r'\$ '); s.type('sleep 1234\r'); time.sleep(.7); os.kill(s.pid, 9)
    os.close(s.fd); os.waitpid(s.pid, 0)      # closed first: macOS holds the process until its output is read
    time.sleep(1.5)
    check('the server goes on', run('echo yes').stdout, b'yes\n')
    if host: check('the programs of a lost connection are gone', subprocess.run(['pgrep', '-f', 'sleep 1234'], capture_output=True).stdout, b'')

tests = [commands, scripts, tools] + ([] if host else [archives, system, reading, screens, names]) + [keys, files, sftp, both, several, many, typing, leaving]
try:
    for t in tests:
        if only and t.__name__ not in only: continue
        began = time.time()
        try: t()
        except Exception as e: bad += 1; print(f'{t.__name__}: {type(e).__name__}: {str(e)[-200:]}', flush=True)
        print(f'  ({t.__name__}: {time.time() - began:.1f} s)', flush=True)
finally:
    if server:
        gone = server.poll()
        if gone is not None: bad += 1; print('the server ended:', gone)
        server.kill(); server.wait(); print((work / 'log').read_text()[-600:] if bad else '', end='')
print(f'{bad} bad' if bad else 'all ok'); sys.exit(bad != 0)
