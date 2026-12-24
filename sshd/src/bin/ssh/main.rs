//! ssh and ssh-keygen for Mac OS 9, one program under two names: enough for git, a command on another computer, and a
//! session there. A key logs in (ssh-ed25519, without a passphrase); there are no passwords, no agent and no forwarding.

mod files;

use std::io::{ErrorKind, IsTerminal, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::os::fd::{AsRawFd, RawFd};
use std::process::ExitCode;
use std::time::Duration;

use sunset::{ChanData, ChanHandle, CliEvent, CliSessionExit, Client, Event, Pty, Runner};

const USAGE: &str = "usage: ssh [-p PORT] [-l USER] [-i KEY] [-T] [-t] [-v] [-o NAME=VALUE] [USER@]HOST [COMMAND]
Without -i, the key is ~/.ssh/id_ed25519; ssh-keygen makes one. ~/.ssh/config may have
Host, HostName, Port, User, IdentityFile and StrictHostKeyChecking.
~/.ssh/known_hosts has the keys of the computers that you have trusted.";

#[derive(Default)]
struct Options {
    host: String,
    user: Option<String>,
    port: Option<u16>,
    key: Vec<String>,
    /// yes, no, accept-new or ask
    check: Option<String>,
    terminal: Option<bool>,
    verbose: bool,
    command: Vec<String>,
}

impl Options {
    /// A line of the configuration, or -o. What came first counts, as in OpenSSH.
    fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        match name.to_ascii_lowercase().as_str() {
            "port" => {
                let port = value.parse().map_err(|_| format!("bad port {value}"))?;
                self.port.get_or_insert(port);
            }
            "user" => drop(self.user.get_or_insert_with(|| value.into())),
            "identityfile" => self.key.push(value.into()),
            "stricthostkeychecking" => drop(self.check.get_or_insert_with(|| value.to_ascii_lowercase())),
            // git asks for a protocol version with SendEnv, and can do without the answer.
            _ => {}
        }
        Ok(())
    }
}

fn parse() -> Result<Options, String> {
    let mut o = Options::default();
    let mut args = std::env::args().skip(1);
    let mut place = None;
    while let Some(a) = args.next() {
        let Some(flags) = a.strip_prefix('-').filter(|f| !f.is_empty()) else {
            place = Some(a);
            break;
        };
        for (i, c) in flags.char_indices() {
            match c {
                'T' => o.terminal = Some(false),
                't' => o.terminal = Some(true),
                'v' => o.verbose = true,
                'x' | 'a' | 'q' | 'n' | '4' | 'C' => {}
                'p' | 'l' | 'i' | 'o' => {
                    let rest = &flags[i + 1..];
                    let value = if rest.is_empty() { args.next().ok_or(USAGE)? } else { rest.into() };
                    match c {
                        'p' => o.set("port", &value)?,
                        'l' => o.set("user", &value)?,
                        'i' => o.set("identityfile", &value)?,
                        _ => {
                            let (n, v) = value.split_once(['=', ' ']).ok_or(USAGE)?;
                            o.set(n.trim(), v.trim())?;
                        }
                    }
                    break;
                }
                _ => return Err(USAGE.into()),
            }
        }
    }
    let place = place.ok_or(USAGE)?;
    let (user, host) = place.rsplit_once('@').map_or((None, &*place), |(u, h)| (Some(u), h));
    if let Some(user) = user {
        o.set("user", user)?;
    }
    o.command = args.collect();
    o.host = files::configure(host, &mut |n, v| o.set(n, v))?;
    Ok(o)
}

/// Asks on the terminal, not on standard input: that is git's.
fn ask(question: &str) -> bool {
    let Ok(mut tty) = std::fs::OpenOptions::new().read(true).write(true).open("/dev/tty") else { return false };
    let _ = write!(tty, "{question}");
    let (mut line, mut c) = (vec![], [0]);
    while matches!(tty.read(&mut c), Ok(1)) && c[0] != b'\n' {
        line.push(c[0]);
    }
    String::from_utf8_lossy(&line).trim().eq_ignore_ascii_case("yes")
}

fn trust(o: &Options, name: &str, key: &sunset::PubKey) -> Result<(), String> {
    let sunset::PubKey::Ed25519(k) = key else { return Err("the server's key is of a kind that this ssh does not know".into()) };
    let text = files::public_text(&k.key.0);
    let print = key.fingerprint().map_or_else(|_| text.clone(), |f| f.to_string());
    match files::known(name, &text) {
        files::Known::Yes => return Ok(()),
        files::Known::Other => {
            return Err(format!(
                "THE KEY OF {name} HAS CHANGED. Somebody may be listening in, or the computer was set up anew.\n\
                 It is now {print}. If that is right, remove the line of {name} from ~/.ssh/known_hosts."
            ));
        }
        files::Known::No => {}
    }
    match o.check.as_deref() {
        Some("no" | "accept-new") => {}
        Some("yes") => return Err(format!("{name} is not in ~/.ssh/known_hosts (its key is {print})")),
        _ => {
            let question = format!("ssh: {name} is new to this Mac. Its key is {print} (ED25519).\nTrust it, and remember it? (yes/no) ");
            if !ask(&question) {
                return Err(format!("{name} is not trusted"));
            }
        }
    }
    files::remember(name, &text).map_err(|e| format!("can't write ~/.ssh/known_hosts: {e}"))
}

/// Every key at once on this terminal, and as it was at the end.
struct Raw(libc::termios);

impl Raw {
    fn new() -> Option<Self> {
        // SAFETY: calls on descriptor 0 with a record of their own.
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(0, &raw mut t) != 0 {
                return None;
            }
            let was = Self(t);
            libc::cfmakeraw(&raw mut t);
            libc::tcsetattr(0, libc::TCSANOW, &raw const t);
            Some(was)
        }
    }
}
impl Drop for Raw {
    fn drop(&mut self) {
        // SAFETY: as above.
        unsafe { libc::tcsetattr(0, libc::TCSANOW, &raw const self.0) };
    }
}

fn size() -> (u32, u32) {
    // SAFETY: a record of the call's own.
    unsafe {
        let mut w: libc::winsize = std::mem::zeroed();
        if libc::ioctl(0, libc::TIOCGWINSZ as _, &raw mut w) == 0 && w.ws_col > 0 { (w.ws_col.into(), w.ws_row.into()) } else { (80, 24) }
    }
}

fn poll(wants: [(RawFd, i16); 4], ms: i32) -> [bool; 4] {
    let mut fds = wants.map(|(fd, events)| libc::pollfd { fd: if events == 0 { -1 } else { fd }, events: events as _, revents: 0 });
    // SAFETY: a list with its length.
    unsafe { libc::poll(fds.as_mut_ptr(), 4, ms) };
    fds.map(|f| f.fd >= 0 && f.revents != 0)
}

/// What a write that poll allows takes for sure, and what is held for a slow reader before the server must wait.
const PART: usize = 512;
const HELD: usize = 64 * 1024;

fn session(o: &Options, name: &str, stream: &mut TcpStream) -> Result<u8, String> {
    let error = |e: sunset::Error| e.to_string();
    let mut keys = files::keys(&o.key, o.verbose)?.into_iter();
    let mut runner = Runner::<Client>::new_client_owned();
    let mut channel: Option<ChanHandle> = None;
    let terminal = o.terminal.unwrap_or(o.command.is_empty()) && std::io::stdin().is_terminal();
    let command = o.command.join(" ");
    let user = o.user.clone().or_else(|| std::env::var("USER").ok()).unwrap_or_else(|| "mac".into());
    let (mut received, mut taken) = (vec![], 0);
    let (mut out, mut err): (Vec<u8>, Vec<u8>) = (vec![], vec![]);
    let mut input: Vec<u8> = vec![];
    let (mut started, mut input_over, mut told_over, mut closed) = (false, false, false, false);
    let (mut logged_in, mut status) = (false, None);
    let mut raw = None;
    loop {
        let mut moved = false;
        // The connection to the protocol
        while taken < received.len() {
            let n = runner.input(&received[taken..]).map_err(error)?;
            taken += n;
            if n == 0 {
                break;
            }
            moved = true;
        }
        match runner.progress().map_err(|e| if closed { "the connection was closed".into() } else { error(e) })? {
            Event::Cli(event) => {
                moved = true;
                match event {
                    CliEvent::Hostkey(h) => {
                        let trusted = h.hostkey().map_err(error).and_then(|k| trust(o, name, &k));
                        match trusted {
                            Ok(()) => h.accept().map_err(error)?,
                            Err(why) => return Err(why),
                        }
                    }
                    CliEvent::Banner(b) => eprint!("{}", b.banner().unwrap_or_default()),
                    CliEvent::Username(u) => u.username(&user).map_err(error)?,
                    CliEvent::Password(p) => p.skip().map_err(error)?,
                    CliEvent::Pubkey(p) => match keys.next() {
                        Some(k) => p.pubkey(k).map_err(error)?,
                        None => return Err(format!("{name} does not let {user} in with the keys of this Mac. Its administrator (or the settings of a site such as GitHub) needs your public key, ~/.ssh/id_ed25519.pub")),
                    },
                    CliEvent::AgentSign(a) => a.skip().map_err(error)?,
                    CliEvent::Authenticated => {
                        if o.verbose {
                            eprintln!("ssh: logged in as {user}");
                        }
                        logged_in = true;
                    }
                    CliEvent::SessionOpened(mut s) => {
                        if terminal {
                            let (cols, rows) = size();
                            let term = std::env::var("TERM").unwrap_or_else(|_| "xterm".into());
                            s.pty(Pty { term: term.as_str().try_into().unwrap_or_default(), cols, rows, width: 0, height: 0, modes: Default::default() }).map_err(error)?;
                            raw = Raw::new();
                        }
                        if command.is_empty() { s.shell() } else { s.exec(&command) }.map_err(error)?;
                        started = true;
                    }
                    CliEvent::SessionExit(e) => {
                        status = Some(match e {
                            CliSessionExit::Status(n) => n as u8,
                            CliSessionExit::Signal(_) => 255,
                        });
                    }
                    CliEvent::Defunct => closed = true,
                    CliEvent::PollAgain => {}
                }
            }
            _ => {}
        }
        if logged_in && channel.is_none() {
            channel = Some(runner.open_client_session().map_err(error)?);
        }
        if let Some(c) = channel.as_ref().filter(|_| started) {
            // From the other computer
            while out.len().max(err.len()) < HELD && runner.read_channel_ready().is_some() {
                let mut part = [0; 8192];
                let (n, kind) = runner.read_channel_either(c, &mut part).map_err(error)?;
                if n == 0 {
                    break;
                }
                if matches!(kind, ChanData::Stderr) { &mut err } else { &mut out }.extend_from_slice(&part[..n]);
                moved = true;
            }
            // To it
            while !input.is_empty() {
                let n = match runner.write_channel(c, ChanData::Normal, &input) {
                    Ok(n) => n,
                    Err(sunset::Error::ChannelEOF) => {
                        input_over = true;
                        input.len()
                    }
                    Err(e) => return Err(error(e)),
                };
                if n == 0 {
                    break;
                }
                input.drain(..n);
                moved = true;
            }
            if input_over && input.is_empty() && !told_over && !runner.is_channel_eof(c) {
                told_over = runner.send_eof(c).map_err(error)?;
                moved |= told_over;
            }
            if out.is_empty() && err.is_empty() && runner.read_channel_ready().is_none() && taken == received.len()
                && (status.is_some() && runner.is_channel_eof(c) || runner.is_channel_closed(c) || closed)
            {
                drop(raw);
                return status.ok_or_else(|| "the connection was closed".into());
            }
        } else if closed {
            return Err("the connection was closed".into());
        }
        let ready = poll(
            [
                (stream.as_raw_fd(), if taken == received.len() && !closed { libc::POLLIN } else { 0 } as i16 | if runner.is_output_pending() { libc::POLLOUT } else { 0 } as i16),
                (0, if started && !input_over && input.is_empty() { libc::POLLIN as i16 } else { 0 }),
                (1, if out.is_empty() { 0 } else { libc::POLLOUT as i16 }),
                (2, if err.is_empty() { 0 } else { libc::POLLOUT as i16 }),
            ],
            if moved { 0 } else { 1000 },
        );
        if ready[0] {
            while runner.is_output_pending() {
                match stream.write(runner.output_buf()) {
                    Ok(n) => runner.consume_output(n),
                    Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => break,
                    Err(e) => return Err(e.to_string()),
                }
            }
            if taken == received.len() && !closed {
                taken = 0;
                received.resize(16 * 1024, 0);
                let got = stream.read(&mut received);
                received.truncate(*got.as_ref().unwrap_or(&0));
                match got {
                    Ok(0) => {
                        closed = true;
                        runner.close_input();
                    }
                    Ok(_) => {}
                    Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                    Err(e) => return Err(e.to_string()),
                }
            }
        }
        if ready[1] {
            let mut part = [0; 16 * 1024];
            match std::io::stdin().lock().read(&mut part) {
                Ok(0) => input_over = true,
                Ok(n) => input.extend_from_slice(&part[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                Err(_) => input_over = true,
            }
        }
        for (i, fd, data) in [(2, 1, &mut out), (3, 2, &mut err)] {
            if ready[i] {
                // SAFETY: a buffer with its length.
                let n = unsafe { libc::write(fd, data.as_ptr().cast(), data.len().min(PART) as _) };
                match usize::try_from(n) {
                    Ok(n) => drop(data.drain(..n)),
                    Err(_) if std::io::Error::last_os_error().kind() == ErrorKind::BrokenPipe => return Ok(255),
                    Err(_) => {}
                }
            }
        }
    }
}

fn ssh() -> Result<u8, String> {
    let o = parse()?;
    let port = o.port.unwrap_or(22);
    let given = if port == 22 { o.host.clone() } else { format!("[{}]:{port}", o.host) };
    let places = (o.host.as_str(), port).to_socket_addrs().map_err(|e| format!("{}: {e}", o.host))?;
    let mut made = Err(format!("{}: no address", o.host));
    for place in places.filter(|p| p.is_ipv4()) {
        if o.verbose {
            eprintln!("ssh: connecting to {place}");
        }
        made = TcpStream::connect_timeout(&place, Duration::from_secs(20)).map_err(|e| format!("{given}: {e}"));
        if made.is_ok() {
            break;
        }
    }
    let mut stream = made?;
    stream.set_nonblocking(true).map_err(|e| e.to_string())?;
    let _ = stream.set_nodelay(true);
    session(&o, &given, &mut stream)
}

fn main() -> ExitCode {
    // Of a pipe whose reader has gone, the write tells.
    // SAFETY: a plain call.
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) };
    let name = std::env::args().next().unwrap_or_default();
    let keygen = name.rsplit('/').next().is_some_and(|n| n.starts_with("ssh-keygen"));
    let done = if keygen { files::keygen().map(|()| 0) } else { ssh() };
    match done {
        Ok(status) => ExitCode::from(status),
        Err(e) => {
            eprintln!("{}: {e}", if keygen { "ssh-keygen" } else { "ssh" });
            ExitCode::from(255)
        }
    }
}
