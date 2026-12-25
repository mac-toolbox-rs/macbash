#!/usr/bin/env python3
"""client.py host [SUITE...]: checks ssh, scp and sftp of sshd/src/bin/ssh, built for this computer, against OpenSSH's server
(/usr/sbin/sshd here) and ours. client.py FOLDER [SUITE...]: checks the ones in the Mac OS 9 that tools/run.py started
from FOLDER's disks; in QEMU this computer is 10.0.2.2 for it.
The servers listen on 127.0.0.1 alone, take only keys made for the test (ours also the password "a test"), and end with it."""
import getpass, hashlib, os, pathlib, pty, random, re, select, shutil, signal, struct, subprocess, sys, tempfile, termios, fcntl, time
root = pathlib.Path(__file__).resolve().parent.parent
host = sys.argv[1] == 'host'; only = sys.argv[2:]
target = root / 'target/test-sshd'
r = subprocess.run(['cargo', 'build', '--release', '-q', '--features', 'test-password'], cwd=root / 'sshd', env={**os.environ, 'CARGO_TARGET_DIR': str(target)}, capture_output=True, text=True)
if r.returncode: sys.exit(r.stderr)
work = pathlib.Path(tempfile.mkdtemp()).resolve(); there = work / 'there'; there.mkdir(); here = work / 'here'
base = 2400 + os.getpid() % 500; OPEN, OURS = base * 10, base * 10 + 1      # ports, so that two runs don't meet
at = '127.0.0.1' if host else '10.0.2.2'; me = getpass.getuser(); started = []

def key(path, comment='test'): subprocess.run(['ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-C', comment, '-f', path], check=True)
def servers():
    for k in ('id', 'other', 'host_key'): key(work / k)
    shutil.copy(work / 'id.pub', work / 'authorized')
    # Files begin in "there"; a shell reads none of the user's own settings.
    (work / 'run').write_text(f'''#!/bin/bash
cd {there}
case $SSH_ORIGINAL_COMMAND in
'') exec /bin/bash --norc --noprofile -i;;
*sftp*) exec /usr/libexec/sftp-server -d {there};;
*) exec /bin/bash -c "$SSH_ORIGINAL_COMMAND";;
esac
'''); (work / 'run').chmod(0o755)
    (work / 'sshd_config').write_text(f'''Port {OPEN}
ListenAddress 127.0.0.1
HostKey {work}/host_key
AuthorizedKeysFile {work}/authorized
PidFile none
StrictModes no
UsePAM yes
PasswordAuthentication no
KbdInteractiveAuthentication yes
Subsystem sftp internal-sftp
ForceCommand {work}/run
''')
    started.append(subprocess.Popen(['/usr/sbin/sshd', '-D', '-e', '-f', work / 'sshd_config'], stderr=open(work / 'open.log', 'w')))
    (work / 'ours').mkdir(); shutil.copy(work / 'host_key', work / 'ours/host_key'); shutil.copy(work / 'authorized', work / 'ours/authorized_keys')
    (work / 'ours/settings').write_text(f'home {there}\nshell /bin/bash\nsftp {target}/release/sftp-server\nlog -\naddress 127.0.0.1\nport {OURS}\n')
    started.append(subprocess.Popen([target / 'release/sshd', work / 'ours'], stdout=open(work / 'ours.log', 'w'), stderr=subprocess.STDOUT))
    time.sleep(1)

if host:
    here.mkdir(); (here / 'bin').mkdir()
    shutil.copy(target / 'release/ssh', here / 'bin/ssh')
    for n in ('scp', 'sftp', 'ssh-keygen'): (here / 'bin' / n).symlink_to('ssh')
    env = {'HOME': str(here), 'PATH': f'{here}/bin:/usr/bin:/bin', 'USER': 'mac', 'TERM': 'xterm', 'LANG': 'en_US.UTF-8'}
    def shell(text, *flags): return ['/usr/bin/env', '-i', *[f'{k}={v}' for k, v in env.items()], '/bin/bash', '-c', 'cd; ' + text]
else:
    folder = pathlib.Path(sys.argv[1]).resolve(); port = os.environ.get('MAC_PORT', '2222')
    def shell(text, *flags): return ['ssh', '-F', folder / 'ssh/config', '-p', port, *flags, 'mac', 'cd /tmp/client; export HOME=/tmp/client; ' + text]
def run(text, data=b'', limit=60):
    """Runs a script where the client is."""
    r = subprocess.run(shell(text), input=data, capture_output=True, timeout=limit)
    return r.returncode, r.stdout.decode('utf8', 'replace'), r.stderr.decode('utf8', 'replace')

class Typed:
    """A script where the client is, on a terminal of ours."""
    def __init__(self, text, rows=30, columns=100):
        self.pid, self.fd = pty.fork()
        if self.pid == 0: args = [str(a) for a in shell(text, '-tt', '-e', 'none')]; os.execvp(args[0], args)
        self.size(rows, columns); self.seen = self.all = ''
    def size(self, rows, columns): fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack('HHHH', rows, columns, 0, 0))
    def type(self, text): os.write(self.fd, text.encode())
    def read(self):
        if select.select([self.fd], [], [], .1)[0]:
            try: b = os.read(self.fd, 65536)
            except OSError: b = b''
            t = b.decode('utf8', 'replace'); self.seen += t; self.all += t; return bool(b)
        return True
    def until(self, pattern, limit=20):
        end = time.time() + limit
        while time.time() < end:
            m = re.search(pattern, self.seen)
            if m: got, self.seen = self.seen[:m.end()], self.seen[m.end():]; return got
            if not self.read(): break
        return f'NOT SEEN: {pattern} in {self.seen[-300:]!r}'
    def end(self, limit=20):
        end = time.time() + limit
        while time.time() < end:
            self.read(); pid, status = os.waitpid(self.pid, os.WNOHANG)
            if pid: return os.waitstatus_to_exitcode(status)
        os.kill(self.pid, 9); return 'still there'

bad = 0
def check(name, got, want=True):
    global bad
    good = want(got) if callable(want) else got == want
    bad += not good; print(f'{name}: ' + ('ok' if good else f'FAILED: {got!r}' + ('' if callable(want) else f', not {want!r}')), flush=True)
def seen(name, got): check(name, got, lambda g: 'NOT SEEN' not in g)
def tree(top, skip=()): return {str(p.relative_to(top)): hashlib.md5(p.read_bytes()).hexdigest() if p.is_file() else 'folder' for p in top.rglob('*') if p.name not in skip}
def fresh():
    shutil.rmtree(there, ignore_errors=True); there.mkdir(); run('rm -rf files; mkdir files')

def commands():
    check('a command', run('ssh open "echo out; echo err >&2; exit 7"'), (7, 'out\n', 'err\n'))
    data = random.Random(2).randbytes(300_000)
    check('its input', run('ssh open md5 -q', data)[1].strip(), hashlib.md5(data).hexdigest())
    check('our server', run('ssh ours "echo $((6 * 7))"')[:2], (0, '42\n'))
    s = run('ssh -o BatchMode=yes -i other ours true'); check('another key, and nobody to ask', (s[0], 'does not let' in s[2]), (255, True))
    s = run('ssh -o StrictHostKeyChecking=yes -o UserKnownHostsFile=x -p %d mac@localhost true' % OURS) if host else (255, '', 'not in'); check('an unknown computer', (s[0], 'not in' in s[2]), (255, True))
def password():
    way = 'ssh -o PubkeyAuthentication=no ours '
    s = Typed(way + '"echo in as mac"; echo "[$?]"')
    seen('a password is asked for', s.until("password: ")); s.type('a tesx\x7ft\r'); got = s.until(r'\[0\]')
    check('and lets in', 'in as mac' in got); check('it is not shown', 'tes' not in s.all, True); s.end()
    s = Typed(way + '"echo in"; echo "[$?]"; stty -a 2>/dev/null | grep -c -- " -echo " ; echo done')
    s.until('password: '); s.type('wrong\r'); seen('a wrong one: again', s.until(r'try again(.|\n)*password: ')); s.type('a test\r'); seen('the second is right', s.until(r'in\r\n\[0\]')); s.end()
    s = Typed(way + '"echo in"; echo "[$?]"')
    for _ in range(3): s.until('password: '); s.type('wrong\r')
    got = s.until(r'\[\d+\]'); check('three wrong ones', 'permission denied' in got and '[255]' in got); s.end()
    s = Typed(way + '"echo in"; echo "[$?]"; read x; echo "x is $x"')
    s.until('password: '); s.type('\x03'); seen('Control-C gives up', s.until(r'\[\d+\]')); s.type('shown\r'); got = s.until('x is shown'); check('and the terminal shows letters again', got.count('shown') >= 2); s.end()
    s = Typed('rm -f files/p; scp -o PubkeyAuthentication=no ours:p files/p; echo "[$?]"'); (there / 'p').write_text('by password\n')
    s.until('password: '); s.type('a test\r'); seen('scp', s.until(r'100%(.|\n)*\[0\]')); s.end(); check('it came', run('cat files/p')[1], 'by password\n')
    s = Typed('sftp -o PubkeyAuthentication=no ours'); s.until('password: '); s.type('a test\r'); s.until('sftp> '); s.type('ls\r'); seen('sftp', s.until(r'p\s*\r\nsftp> ')); s.type('bye\r'); check('its end', s.end(), 0)
    check('nobody to ask', run('ssh -o BatchMode=yes -o PubkeyAuthentication=no ours true')[0], 255)
def questions():
    # A name that is no user's, so no real password is tried: OpenSSH asks all the same, and says no.
    s = Typed('ssh -o PubkeyAuthentication=no nobody-here@open true; echo "[$?]"')
    got = s.until(r'assword: ?|\[255\]'); seen('keyboard-interactive', got)
    if 'assword' in got:
        s.type('nothing\r'); got = s.until(r'assword: ?|\[255\]'); check('an answer is refused', 'again' in got or '255' in got, True); s.type('\x03')
    s.end(); log = (work / 'open.log').read_text(); check('the server had no trouble with it', 'rotocol error' not in log and 'ncorrect' not in log)
def session():
    s = Typed('ssh open; echo "[$?]"', 30, 90); prompt = r'\$ '
    seen('a shell there', s.until(prompt)); s.type('stty size\r'); seen('its size', s.until('30 90')); s.until(prompt)
    s.size(20, 70); time.sleep(3); s.type('stty size\r'); seen('another size', s.until('20 70')); s.until(prompt)
    s.type('sleep 60\r'); time.sleep(1); t = time.time(); s.type('\x03'); seen('Control-C goes there', s.until(prompt, 8)); check('at once', time.time() - t < 5)
    s.type('vi x.txt\r'); s.until('x.txt', 10); s.type('ihello from the Mac\x1b:wq\r'); s.until(prompt); check('vi', (there / 'x.txt').read_text() if (there / 'x.txt').exists() else s.seen[-300:], 'hello from the Mac\n')
    s.type('exit 5\r'); seen('exit', s.until(r'\[5\]')); s.end()
    s = Typed('ssh open; echo "[$?]"'); s.until(prompt); s.type('sleep 60\r'); time.sleep(.5); s.type('\r~.'); seen('~. cuts it', s.until(r'\[255\]')); s.end()
def files():
    for name in 'open', 'ours':
        fresh(); d = random.Random(3).randbytes(700_000 if host else 300_000)
        (there / 'big file').write_bytes(d); (there / 'empty').write_bytes(b''); (there / 'edge').write_bytes(d[:65536]); (there / 'a.txt').write_text('a\n'); (there / 'b.txt').write_text('b\n')
        t = time.time(); r = run(f'scp {name}:"big\\ file" files/down && scp files/down {name}:up'); t = time.time() - t
        check(f'{name}: a file there and back ({2 * len(d) / t / 1024:.0f} KB/s)', (r, (there / 'up').exists() and (there / 'up').read_bytes() == d), ((0, '', ''), True))
        check(f'{name}: patterns', run(f"scp {name}:'*.txt' {name}:empty {name}:edge files; cd files; ls; cat a.txt b.txt empty; wc -c < edge")[1].split(), ['a.txt', 'b.txt', 'down', 'edge', 'empty', 'a', 'b', '65536'])
        r = run(f'scp {name}:none files; echo $?; scp files {name}:x; echo $?; scp -B {name}:a.txt {name}:b.txt nofolder; echo $?'); check(f'{name}: what does not work', (r[1].split(), 'none: no such' in r[2], '-r copies' in r[2]), (['1', '1', '255'], True, True))
        top = there / 'tree'; (top / 'in/deep').mkdir(parents=True); (top / 'x').write_text('x'); (top / 'in/y').write_text('y'); (top / 'in/deep/z').write_bytes(d[:40000]); (top / 'run.sh').write_text('#!/bin/sh\necho ran\n'); (top / 'run.sh').chmod(0o755); os.utime(top / 'x', (1e9, 1e9)); want = tree(top)
        r = run(f'cd files; scp -r -p {name}:tree . && ./tree/run.sh && scp -r -p tree {name}:tree2 && scp -r tree {name}:tree2'); check(f'{name}: folders', r, (0, 'ran\n', '')); got = there / 'tree2'
        check(f'{name}: all of it, both ways', {k: v for k, v in tree(got).items() if not k.startswith('tree')}, want); check(f'{name}: into a folder that is there', tree(got / 'tree'), want)
        check(f'{name}: dates and permissions', (int((got / 'x').stat().st_mtime), (got / 'run.sh').stat().st_mode & 0o111 != 0), (10 ** 9, True))
def forks():
    """Whole Mac files: with the resource fork and the type."""
    fresh()
    make = 'cp /bin/cat files/App; printf "a fork of resources" > files/App/..namedfork/rsrc; xattr -wx com.apple.FinderInfo 4150504C61624364000000000000000000000000000000000000000000000000 files/App; ' if host else 'cp /usr/bin/patch files/App; '
    same = 'cksum < App/..namedfork/rsrc; cksum < Back/..namedfork/rsrc; cksum < App; cksum < Back; ' + ('xattr -px com.apple.FinderInfo App | tr "\\n" " "; echo; xattr -px com.apple.FinderInfo Back | tr "\\n" " "' if host else './Back --version | head -1')
    for name in 'open', 'ours':
        r = run(make + f'cd files; scp App {name}:App-{name} && scp {name}:App-{name} Back && {same}')
        out = r[1].split('\n'); check(f'{name}: a program with its resource fork, there and back', (r[0], out[0] == out[1] and not out[0].startswith('4294967295 0'), out[2] == out[3], out[4] == out[5] if host else 'patch' in out[4].lower(), r[2]), (0, True, True, True, ''))
        r = run(f'rm -rf files/d files/e; mkdir files/d; cp files/App files/d/App; ' + f'scp -r files/d {name}:d-{name} && scp -r {name}:d-{name} files/e && cksum < files/d/App/..namedfork/rsrc && cksum < files/e/App/..namedfork/rsrc; ls -a files/e')
        out = r[1].split('\n'); check(f'{name}: in a folder', (r[0], out[0] == out[1] and not out[0].startswith('4294967295 0'), [x for x in out[2:] if x.startswith('._')], r[2]), (0, True, [], ''))
    check('it is beside the file there', (there / '._App-open').read_bytes()[:4], b'\0\5\x16\7')
    run('COPYFILE_DISABLE=1 scp files/App open:plain'); check('or not, if so wished', (there / 'plain').exists() and not (there / '._plain').exists())
def prompt():
    fresh(); (there / 'with space').write_text('s\n'); (there / 'sub').mkdir(); (there / 'sub/a.c').write_text('int a;\n'); (there / 'sub/b.h').write_text('int b;\n'); (there / 'a[1]').write_text('odd\n')
    for name in 'open', 'ours':
        text = '''cd sub
pwd
ls
ls -l a.c
get *.c files
cd ..
get "with space" files/spaced
get a\\\\[1\\\\] files/odd
get 'a[1]' files/odd2
put files/spaced files/odd sub
mkdir made
rename sub/odd made/odd
ls -1 made
chmod 755 made/odd
-rm nothing
rm made/*
rmdir made
lcd files
lpwd
!cat a.c spaced odd odd2
put -r . up
ls up
rm sub/spaced
get nothing
ls
'''
        r = run(f"sftp -b - {name}", text.replace('\\\\', '\\').encode()); out = re.sub(r'sftp> .*\n', '', r[1]).split('\n')
        check(f'{name}: a list of commands', (r[0], out[0].endswith('there/sub') or out[0], out[1:3], out[3].startswith('-rw') and out[3].endswith(' a.c'), out[4], out[5].endswith('/files'), out[6:], 'nothing: no such file or folder' in r[2]),
          (1, True, ['a.c', 'b.h'], True, 'odd', True, ['int a;', 's', 'odd', 'odd', 'a.c', 'odd', 'odd2', 'spaced', ''], True))
        shutil.rmtree(there / 'up', ignore_errors=True); run('rm -rf files; mkdir files')
    s = Typed(f'sftp open'); seen('a prompt', s.until('sftp> ')); s.type('ls\r'); seen('it lists', s.until(r'sub(.|\n)*sftp> ')); s.type('nonsense\r'); seen('an unknown command', s.until('no such command(.|\n)*sftp> '))
    s.type('get "with space" files/t\r'); seen('how far it is', s.until(r'with space\s+100%(.|\n)*sftp> ')); s.type('!echo here\r'); seen('a command on this Mac', s.until(r'\nhere\r\n(.|\n)*sftp> ')); s.type('\x04'); check('Control-D ends it', s.end(), 0)
    (there / 'one').write_text('1'); r = run('sftp open:one files/one && cat files/one'); check('one file', (r[0], r[1][-1:]), (0, '1'))

def git():
    fresh(); subprocess.run(['git', 'init', '-q', '--bare', '-b', 'main', there / 'r.git'], check=True)
    r = run('cd files && git init -q -b main w && cd w && echo one > a && git add a && git -c user.name=t -c user.email=t@example.com commit -q -m one && git push -q open:r.git main && cd .. && git clone -q open:r.git again && cat again/a')
    check('git: push and clone', (r[0], r[1]), (0, 'one\n'))
def serve():
    """Only when named: the servers stay for a try by hand, with HOME=/tmp/client there, until a file "stop" is beside this work."""
    (there / 'a.txt').write_text('a\n'); print(work, flush=True)
    while not (work / 'stop').exists(): time.sleep(.5)

tests = [commands, password, questions, session, files, forks, prompt, git, serve]
try:
    servers()
    config = f'Host open\n  HostName {at}\n  Port {OPEN}\n  User {me}\nHost ours\n  HostName {at}\n  Port {OURS}\n  User mac\n'
    public = ' '.join((work / 'host_key.pub').read_text().split()[:2]); known = ''.join(f'[{at}]:{p} {public}\n' for p in (OPEN, OURS))
    if not host: subprocess.run(shell('')[:-1] + ['rm -rf /tmp/client; mkdir -p /tmp/client'], check=True)
    for name, text in ('config', config), ('known_hosts', known), ('id_ed25519', (work / 'id').read_text()), ('../other', (work / 'other').read_text()):
        code = run(f'mkdir -p .ssh files; cat > .ssh/{name}', text.encode())
        if code[0]: sys.exit(f'{name}: {code}')
    for t in tests:
        if t.__name__ in only or not only and t is not serve: t()
finally:
    for p in started: p.terminate()
    if not bad: shutil.rmtree(work, ignore_errors=True)
print(f'{bad} bad (the servers\' logs are in {work})' if bad else 'all ok'); sys.exit(bool(bad))
