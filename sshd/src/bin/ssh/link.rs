//! The connection to the other computer: finding it, trusting it, logging in, and one session on it. ssh, scp and sftp
//! share it.

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::os::fd::{AsRawFd, RawFd};
use std::time::Duration;

use sunset::packets::WinChange;
use sunset::{ChanData, ChanHandle, CliEvent, CliSessionExit, Client, Event, Pty, Runner, SignKey};

use crate::{files, terminal};

/// How often a password may be typed.
const TRIES: u32 = 3;
/// What is held for a slow reader before the server must wait.
const HELD: usize = 64 * 1024;
/// So much is given to the protocol at a time.
const PART: usize = 16 * 1024;

#[derive(Clone)]
pub struct Options {
    pub host: String,
    pub user: Option<String>,
    pub port: Option<u16>,
    key: Vec<String>,
    /// yes, no, accept-new or ask
    check: Option<String>,
    /// Nobody is there to answer.
    batch: Option<bool>,
    pub verbose: bool,
    keys: Option<bool>,
    questions: Option<bool>,
    password: Option<bool>,
}

impl Options {
    pub const fn new() -> Self {
        Self { host: String::new(), user: None, port: None, key: vec![], check: None, batch: None, verbose: false, keys: None, questions: None, password: None }
    }

    /// A line of the configuration, or -o. What came first counts, as in OpenSSH.
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        let yes = !value.eq_ignore_ascii_case("no");
        match name.to_ascii_lowercase().as_str() {
            "port" => {
                let port = value.parse().map_err(|_| format!("bad port {value}"))?;
                self.port.get_or_insert(port);
            }
            "user" => drop(self.user.get_or_insert_with(|| value.into())),
            "identityfile" => self.key.push(value.into()),
            "stricthostkeychecking" => drop(self.check.get_or_insert_with(|| value.to_ascii_lowercase())),
            "batchmode" => drop(self.batch.get_or_insert(yes)),
            "pubkeyauthentication" => drop(self.keys.get_or_insert(yes)),
            "passwordauthentication" => drop(self.password.get_or_insert(yes)),
            "kbdinteractiveauthentication" | "challengeresponseauthentication" => drop(self.questions.get_or_insert(yes)),
            "preferredauthentications" => {
                let has = |n: &str| value.split(',').any(|v| v.trim() == n);
                self.keys.get_or_insert(has("publickey"));
                self.questions.get_or_insert(has("keyboard-interactive"));
                self.password.get_or_insert(has("password"));
            }
            // git asks for a protocol version with SendEnv, and can do without the answer.
            _ => {}
        }
        Ok(())
    }

    /// "NAME=VALUE" or "NAME VALUE", as after -o
    pub fn set_line(&mut self, line: &str) -> Result<(), String> {
        let (n, v) = line.split_once(['=', ' ']).ok_or_else(|| format!("-o {line}: not NAME=VALUE"))?;
        self.set(n.trim(), v.trim())
    }

    /// Takes "[USER@]HOST", and what the configuration says about HOST.
    pub fn place(&mut self, place: &str) -> Result<(), String> {
        let (user, host) = place.rsplit_once('@').map_or((None, place), |(u, h)| (Some(u), h));
        if let Some(user) = user {
            self.user = Some(user.into());
        }
        if host.is_empty() {
            return Err("no computer is named".into());
        }
        self.host = files::configure(host, &mut |n, v| self.set(n, v))?;
        Ok(())
    }
}

/// What runs on the other computer.
pub enum Want {
    Shell,
    Command(String),
    Subsystem(&'static str),
}

/// What the events of the protocol are about.
struct State {
    o: Options,
    /// How known_hosts names the computer
    name: String,
    user: String,
    keys: std::vec::IntoIter<SignKey>,
    had_keys: bool,
    tries: u32,
    want: Want,
    terminal: Option<(u32, u32)>,
    raw: Option<terminal::Mode>,
    logged_in: bool,
    started: bool,
    closed: bool,
    status: Option<u8>,
}

pub struct Link {
    s: State,
    stream: TcpStream,
    runner: Runner<'static, Client>,
    channel: Option<ChanHandle>,
    received: Vec<u8>,
    taken: usize,
    told_over: bool,
    /// What came, and what is to go
    pub out: Vec<u8>,
    pub err: Vec<u8>,
    pub input: Vec<u8>,
    pub input_over: bool,
}

fn error(e: sunset::Error) -> String {
    e.to_string()
}

impl State {
    /// Why nobody was let in, when every way was tried.
    fn denied(&self) -> String {
        let (name, user) = (&self.name, &self.user);
        if self.tries > 0 {
            format!("{name} does not let {user} in: permission denied")
        } else if self.had_keys {
            format!("{name} does not let {user} in with the keys of this Mac. Its administrator (or the settings of a site such as GitHub) needs your public key, ~/.ssh/id_ed25519.pub")
        } else {
            format!("{name} wants a key, and you have none yet. Make one with ssh-keygen, and give the other computer the line that it shows")
        }
    }

    /// Whether the user can be asked once more.
    fn may_ask(&mut self, allowed: Option<bool>) -> bool {
        if allowed == Some(false) || self.o.batch == Some(true) || self.tries >= TRIES {
            return false;
        }
        if self.tries > 0 {
            eprintln!("Permission denied, please try again.");
        }
        self.tries += 1;
        true
    }

    /// Deals with one event of the protocol. Tells if there was one.
    fn event(&mut self, runner: &mut Runner<'static, Client>) -> Result<bool, String> {
        let no_way = |s: &Self, e| if matches!(e, sunset::Error::NoAuthMethods) { s.denied() } else { error(e) };
        let event = match runner.progress() {
            Ok(Event::Cli(event)) => event,
            Ok(_) => return Ok(false),
            Err(_) if self.closed => return Err("the connection was closed".into()),
            Err(e) => return Err(no_way(self, e)),
        };
        match event {
            CliEvent::Hostkey(h) => {
                let key = h.hostkey().map_err(error)?;
                trust(&self.o, &self.name, &key)?;
                h.accept().map_err(error)?;
            }
            CliEvent::Banner(b) => eprint!("{}", terminal::harmless(b.banner().unwrap_or_default())),
            CliEvent::Username(u) => u.username(&self.user).map_err(error)?,
            CliEvent::Pubkey(p) => match self.keys.next() {
                Some(k) => p.pubkey(k),
                None => p.skip(),
            }
            .map_err(|e| no_way(self, e))?,
            CliEvent::Interactive(mut i) => {
                let asked = i.request().map_err(error)?;
                // Many servers end with a list of no questions.
                if asked.prompts().next().is_none() {
                    i.answer(&[]).map_err(error)?;
                } else if self.may_ask(self.o.questions) {
                    let mut answers = vec![];
                    for text in [&asked.name, &asked.instruction].iter().filter_map(|t| t.to_str().ok()).filter(|t| !t.is_empty()) {
                        eprintln!("{}", terminal::harmless(text));
                    }
                    for p in asked.prompts() {
                        let prompt = format!("({}@{}) {}", self.user, self.name, terminal::harmless(p.prompt.to_str().unwrap_or("Password: ")));
                        answers.push(terminal::ask(&prompt, p.echo).ok_or("no answer")?);
                    }
                    i.answer(&answers.iter().map(|a| a.0.as_str()).collect::<Vec<_>>()).map_err(error)?;
                } else {
                    i.skip().map_err(|e| no_way(self, e))?;
                }
            }
            CliEvent::Password(p) => {
                if self.may_ask(self.o.password) {
                    let typed = terminal::ask(&format!("{}@{}'s password: ", self.user, self.name), false).ok_or("no password")?;
                    p.password(&typed.0).map_err(error)?;
                } else {
                    p.skip().map_err(|e| no_way(self, e))?;
                }
            }
            CliEvent::AgentSign(a) => a.skip().map_err(error)?,
            CliEvent::Authenticated => {
                if self.o.verbose {
                    eprintln!("ssh: logged in as {}", self.user);
                }
                self.logged_in = true;
            }
            CliEvent::SessionOpened(mut s) => {
                if let Some((cols, rows)) = self.terminal {
                    let term = std::env::var("TERM").unwrap_or_else(|_| "xterm".into());
                    s.pty(Pty { term: term.as_str().try_into().unwrap_or_default(), cols, rows, width: 0, height: 0, modes: Default::default() }).map_err(error)?;
                    self.raw = terminal::Mode::raw(0);
                }
                match &self.want {
                    Want::Shell => s.shell(),
                    Want::Command(c) => s.exec(c),
                    Want::Subsystem(n) => s.subsystem(n),
                }
                .map_err(error)?;
                self.started = true;
            }
            CliEvent::SessionExit(e) => {
                self.status = Some(match e {
                    CliSessionExit::Status(n) => n as u8,
                    CliSessionExit::Signal(_) => 255,
                });
            }
            CliEvent::Defunct => self.closed = true,
            CliEvent::PollAgain => {}
        }
        Ok(true)
    }
}

impl Link {
    pub fn open(o: &Options, want: Want, terminal: bool) -> Result<Self, String> {
        let port = o.port.unwrap_or(22);
        let name = if port == 22 { o.host.clone() } else { format!("[{}]:{port}", o.host) };
        let keys = if o.keys == Some(false) { vec![] } else { files::keys(&o.key, o.verbose)? };
        let places = (o.host.as_str(), port).to_socket_addrs().map_err(|e| format!("{}: {e}", o.host))?;
        let mut made = Err(format!("{}: no address", o.host));
        for place in places.filter(|p| p.is_ipv4()) {
            if o.verbose {
                eprintln!("ssh: connecting to {place}");
            }
            made = TcpStream::connect_timeout(&place, Duration::from_secs(20)).map_err(|e| format!("{name}: {e}"));
            if made.is_ok() {
                break;
            }
        }
        let stream = made?;
        stream.set_nonblocking(true).map_err(|e| e.to_string())?;
        let _ = stream.set_nodelay(true);
        let state = State {
            user: o.user.clone().or_else(|| std::env::var("USER").ok()).unwrap_or_else(|| "mac".into()),
            o: o.clone(),
            name,
            had_keys: !keys.is_empty(),
            keys: keys.into_iter(),
            tries: 0,
            want,
            terminal: terminal.then(terminal::size),
            raw: None,
            logged_in: false,
            started: false,
            closed: false,
            status: None,
        };
        Ok(Self {
            s: state,
            stream,
            runner: Runner::new_client_owned(),
            channel: None,
            received: vec![],
            taken: 0,
            told_over: false,
            out: vec![],
            err: vec![],
            input: vec![],
            input_over: false,
        })
    }

    /// Does what can be done without waiting. Tells if there was anything.
    fn work(&mut self) -> Result<bool, String> {
        let mut moved = false;
        while self.taken < self.received.len() {
            let n = self.runner.input(&self.received[self.taken..]).map_err(error)?;
            self.taken += n;
            if n == 0 {
                break;
            }
            moved = true;
        }
        moved |= self.s.event(&mut self.runner)?;
        if self.s.logged_in && self.channel.is_none() {
            self.channel = Some(self.runner.open_client_session().map_err(error)?);
        }
        let Some(c) = self.channel.as_ref().filter(|_| self.s.started) else {
            return if self.s.closed { Err("the connection was closed".into()) } else { Ok(moved) };
        };
        if self.runner.is_channel_refused(c) && self.s.terminal.is_none() {
            return Err(match self.s.want {
                Want::Subsystem(n) => format!("{} has no {n} for you", self.s.name),
                _ => format!("{} does not run commands for you", self.s.name),
            });
        }
        // From the other computer
        while self.out.len().max(self.err.len()) < HELD && self.runner.read_channel_ready().is_some() {
            let mut part = [0; 8192];
            let (n, kind) = self.runner.read_channel_either(c, &mut part).map_err(error)?;
            if n == 0 {
                break;
            }
            if matches!(kind, ChanData::Stderr) { &mut self.err } else { &mut self.out }.extend_from_slice(&part[..n]);
            moved = true;
        }
        // To it
        let mut sent = 0;
        while sent < self.input.len() {
            let part = &self.input[sent..self.input.len().min(sent + PART)];
            let n = match self.runner.write_channel(c, ChanData::Normal, part) {
                Ok(n) => n,
                Err(sunset::Error::ChannelEOF) => {
                    self.input_over = true;
                    sent = self.input.len();
                    break;
                }
                Err(e) => return Err(error(e)),
            };
            if n == 0 {
                break;
            }
            sent += n;
        }
        if sent > 0 {
            self.input.drain(..sent);
            moved = true;
        }
        if self.input_over && self.input.is_empty() && !self.told_over && !self.runner.is_channel_eof(c) {
            self.told_over = self.runner.send_eof(c).map_err(error)?;
            moved |= self.told_over;
        }
        if let Some(was) = self.s.terminal {
            let now = terminal::size();
            if now != was {
                self.s.terminal = Some(now);
                self.runner.term_window_change(c, &WinChange { cols: now.0, rows: now.1, width: 0, height: 0 }).map_err(error)?;
                moved = true;
            }
        }
        Ok(moved)
    }

    /// Whether the session is over, and all that came was taken.
    pub fn is_over(&self) -> bool {
        self.channel.as_ref().is_some_and(|c| {
            self.s.started && self.out.is_empty() && self.err.is_empty() && self.runner.read_channel_ready().is_none() && self.taken == self.received.len()
                && (self.s.status.is_some() && self.runner.is_channel_eof(c) || self.runner.is_channel_closed(c) || self.s.closed)
        })
    }

    pub const fn is_started(&self) -> bool {
        self.s.started
    }

    pub const fn is_closed(&self) -> bool {
        self.s.closed
    }

    pub const fn status(&self) -> Option<u8> {
        self.s.status
    }

    /// Works, and waits until the connection or one of `others` (descriptors with what is wanted of them, 0 for nothing) can go on,
    /// for a second at the most. Tells which of the others can.
    pub fn turn(&mut self, others: [(RawFd, i16); 3]) -> Result<[bool; 3], String> {
        let moved = self.work()?;
        if self.is_over() {
            return Ok([false; 3]);
        }
        let reads = if self.taken == self.received.len() && !self.s.closed { libc::POLLIN } else { 0 };
        let writes = if self.runner.is_output_pending() { libc::POLLOUT } else { 0 };
        let ready = poll([(self.stream.as_raw_fd(), (reads | writes) as i16), others[0], others[1], others[2]], if moved { 0 } else { 1000 });
        if ready[0] {
            self.exchange()?;
        }
        Ok([ready[1], ready[2], ready[3]])
    }

    fn exchange(&mut self) -> Result<(), String> {
        while self.runner.is_output_pending() {
            match self.stream.write(self.runner.output_buf()) {
                Ok(n) => self.runner.consume_output(n),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => break,
                Err(e) => return Err(e.to_string()),
            }
        }
        if self.taken == self.received.len() && !self.s.closed {
            self.taken = 0;
            self.received.resize(16 * 1024, 0);
            let got = self.stream.read(&mut self.received);
            self.received.truncate(*got.as_ref().unwrap_or(&0));
            match got {
                Ok(0) => {
                    self.s.closed = true;
                    self.runner.close_input();
                }
                Ok(_) => {}
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        Ok(())
    }
}

fn poll(wants: [(RawFd, i16); 4], ms: i32) -> [bool; 4] {
    let mut fds = wants.map(|(fd, events)| libc::pollfd { fd: if events == 0 { -1 } else { fd }, events: events as _, revents: 0 });
    // SAFETY: a list with its length.
    unsafe { libc::poll(fds.as_mut_ptr(), 4, ms) };
    fds.map(|f| f.fd >= 0 && f.revents != 0)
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
            if o.batch == Some(true) || !terminal::ask(&question, true).is_some_and(|a| a.0.trim().eq_ignore_ascii_case("yes")) {
                return Err(format!("{name} is not trusted"));
            }
        }
    }
    files::remember(name, &text).map_err(|e| format!("can't write ~/.ssh/known_hosts: {e}"))
}
