//! A connection: the SSH protocol (the crate `sunset`) between a socket and its sessions.

use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

use sunset::{ChanFail, ChanNum, Event, Runner, ServEvent, Server};

use crate::accounts::Login;
use crate::config::Config;
use crate::session::{Ended, Run, Session};
use crate::system;

/// How long a client may take to log in, and how many keys it may offer.
const LOGIN_TIME: Duration = Duration::from_secs(60);
const LOGIN_TRIES: u32 = 20;
const LOGIN_PASSWORDS: u32 = 3;

pub struct Connection {
    stream: TcpStream,
    runner: Runner<'static, Server>,
    received: Vec<u8>,
    /// How much of `received` the protocol has taken.
    taken: usize,
    over: bool,
    sessions: Vec<Session>,
    since: Instant,
    tries: u32,
    /// Wrong ones.
    passwords: u32,
    who: Option<Login>,
    logged_in: bool,
    /// This side called, and nobody has answered yet.
    waiting: bool,
}

/// What an event asks for, once the event is answered.
enum Next {
    Nothing,
    Again,
    Start(ChanNum, Run),
}

fn find(sessions: &mut [Session], n: ChanNum) -> Option<&mut Session> {
    sessions.iter_mut().find(|s| s.channel().num() == n)
}

impl Connection {
    pub fn new(stream: TcpStream) -> std::io::Result<Self> {
        stream.set_nonblocking(true)?;
        let _ = stream.set_nodelay(true);
        Ok(Self {
            stream,
            runner: Runner::new_server_owned(),
            received: vec![],
            taken: 0,
            over: false,
            sessions: vec![],
            since: Instant::now(),
            tries: 0,
            passwords: 0,
            who: None,
            logged_in: false,
            waiting: false,
        })
    }

    /// A connection that this side made (config's `connect`): it waits for a client as long as it takes.
    pub fn called(stream: TcpStream) -> std::io::Result<Self> {
        Ok(Self { waiting: true, ..Self::new(stream)? })
    }

    pub fn is_waiting(&self) -> bool {
        self.waiting
    }

    pub fn has_sessions(&self) -> bool {
        self.sessions.iter().any(Session::is_started)
    }

    /// Does what can be done now, without waiting. Gives whether something moved; an error is the
    /// end of the connection.
    pub fn step(&mut self, config: &Config, ended: &mut Ended) -> Result<bool, String> {
        if !self.logged_in && !self.waiting && self.since.elapsed() > LOGIN_TIME {
            return Err("nobody logged in".into());
        }
        let mut any = false;
        // A few rounds, then the other connections have their turn.
        for _ in 0..8 {
            let mut moved = self.receive()?;
            moved |= self.protocol(config)?;
            let mut i = 0;
            while i < self.sessions.len() {
                let (did, over) = self.sessions[i].step(&mut self.runner).map_err(|e| e.to_string())?;
                moved |= did;
                if over {
                    let mut session = self.sessions.remove(i);
                    // When the client closed the channel first, its program still runs.
                    session.hang_up(ended);
                    self.runner.channel_done(session.into_channel()).map_err(|e| e.to_string())?;
                    moved = true;
                } else {
                    i += 1;
                }
            }
            moved |= self.send()?;
            any |= moved;
            if !moved {
                break;
            }
        }
        if self.over && !self.runner.is_output_pending() {
            return Err("closed by the client".into());
        }
        Ok(any)
    }

    fn receive(&mut self) -> Result<bool, String> {
        if self.taken < self.received.len() || self.over {
            return Ok(false);
        }
        self.taken = 0;
        self.received.resize(16 * 1024, 0);
        let got = self.stream.read(&mut self.received);
        self.received.truncate(*got.as_ref().unwrap_or(&0));
        match got {
            Ok(0) => {
                self.over = true;
                Ok(true)
            }
            Ok(_) => {
                if std::mem::take(&mut self.waiting) {
                    self.since = Instant::now();
                    crate::log!("the call is answered");
                }
                Ok(true)
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => Ok(false),
            Err(e) => Err(e.to_string()),
        }
    }

    fn send(&mut self) -> Result<bool, String> {
        let mut moved = false;
        while self.runner.is_output_pending() {
            match self.stream.write(self.runner.output_buf()) {
                Ok(0) => return Err("closed".into()),
                Ok(n) => {
                    self.runner.consume_output(n);
                    moved = true;
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => break,
                Err(e) => return Err(e.to_string()),
            }
        }
        Ok(moved)
    }

    /// Gives the protocol what came, and answers its events.
    fn protocol(&mut self, config: &Config) -> Result<bool, String> {
        let mut moved = false;
        loop {
            let mut now = false;
            if self.taken < self.received.len() {
                let n = self.runner.input(&self.received[self.taken..]).map_err(|e| match e {
                    sunset::Error::NotSSH => {
                        let start = &self.received[..self.received.len().min(64)];
                        format!("{e}: \"{}\"", start.escape_ascii())
                    }
                    e => e.to_string(),
                })?;
                self.taken += n;
                now |= n > 0;
            }
            match self.event(config).map_err(|e| e.to_string())? {
                Next::Nothing => {}
                Next::Again => now = true,
                Next::Start(n, run) => {
                    now = true;
                    if let Some(s) = find(&mut self.sessions, n)
                        && let Some(who) = &self.who
                        && let Err(e) = s.start(config, who, &run)
                    {
                        let program = if matches!(run, Run::Sftp) { &config.sftp } else { &config.shell };
                        let why = format!("can't start {}: {e}", program.display());
                        crate::log!("{why}");
                        s.fail(&why);
                    }
                }
            }
            while let Some((n, _, _)) = self.runner.read_channel_ready() {
                let mut part = [0; 4096];
                let Some(s) = find(&mut self.sessions, n) else { return Err("data for no session".into()) };
                let got = self.runner.read_channel_held(s.channel(), &mut part);
                if got == 0 {
                    break;
                }
                s.receive(&part[..got]);
                now = true;
            }
            moved |= now;
            if !now {
                return Ok(moved);
            }
        }
    }

    fn event(&mut self, config: &Config) -> sunset::Result<Next> {
        let event = match self.runner.progress()? {
            Event::Serv(e) => e,
            _ => return Ok(Next::Nothing),
        };
        match event {
            ServEvent::Hostkeys(h) => h.hostkeys(&[&config.host_key])?,
            ServEvent::FirstAuth(mut a) => {
                a.set_auth_methods(cfg!(feature = "test-password") || config.takes_passwords(), true)?;
                a.reject()?;
            }
            ServEvent::PasswordAuth(a) => {
                // Not right after the last wrong one: the client is to hear that it was wrong.
                if self.passwords >= LOGIN_PASSWORDS {
                    return Err(sunset::Error::msg("too many passwords"));
                }
                self.tries += 1;
                let who = config.login(a.username()?);
                // "a test" is for the tests of the client (tests/client.py).
                let right = cfg!(feature = "test-password") && a.password()? == "a test" || config.password_is(who.as_ref(), a.password()?);
                self.passwords += u32::from(!right);
                if right {
                    self.who = who;
                    a.allow()?;
                } else {
                    a.reject()?;
                }
            }
            ServEvent::PubkeyAuth(a) => {
                self.tries += 1;
                let who = config.login(a.username()?);
                if let Some(w) = &who
                    && config.may_log_in(w, &a.pubkey()?)
                {
                    self.who = who;
                    a.allow()?;
                } else {
                    a.reject()?;
                    if self.tries >= LOGIN_TRIES {
                        return Err(sunset::Error::msg("too many keys"));
                    }
                }
            }
            ServEvent::Authenticated => {
                crate::log!("{} logged in", self.who.as_ref().map_or("nobody", |w| &w.name));
                self.logged_in = self.who.is_some();
            }
            ServEvent::OpenSession(o) => {
                if self.logged_in {
                    self.sessions.push(Session::new(o.accept()?));
                } else {
                    o.reject(ChanFail::SSH_OPEN_ADMINISTRATIVELY_PROHIBITED)?;
                }
            }
            ServEvent::SessionPty(p) => {
                let (kind, columns, rows) = p.terminal()?;
                let kind = kind.to_str().unwrap_or("dumb").to_string();
                match find(&mut self.sessions, p.channel()) {
                    Some(s) if !s.is_started() => {
                        s.set_terminal(kind, columns, rows);
                        p.succeed()?;
                    }
                    _ => p.fail()?,
                }
            }
            ServEvent::SessionShell(r) => {
                let n = r.channel();
                if find(&mut self.sessions, n).is_none_or(|s| s.is_started()) {
                    r.fail()?;
                } else {
                    r.succeed()?;
                    return Ok(Next::Start(n, Run::Shell));
                }
            }
            ServEvent::SessionExec(r) => {
                let (n, run) = (r.channel(), r.command()?.to_string());
                if find(&mut self.sessions, n).is_none_or(|s| s.is_started()) {
                    r.fail()?;
                } else {
                    r.succeed()?;
                    return Ok(Next::Start(n, Run::Command(run)));
                }
            }
            ServEvent::SessionSubsystem(r) => {
                let n = r.channel();
                if r.command()? != "sftp" || find(&mut self.sessions, n).is_none_or(|s| s.is_started()) {
                    r.fail()?;
                } else {
                    r.succeed()?;
                    return Ok(Next::Start(n, Run::Sftp));
                }
            }
            // The client's variables could change what the shell does before it starts.
            ServEvent::SessionEnv(e) => e.fail()?,
            ServEvent::Defunct => return Err(sunset::Error::msg("closed")),
            ServEvent::PollAgain => {}
        }
        Ok(Next::Again)
    }

    pub fn interests(&self, fds: &mut Vec<libc::pollfd>) {
        fds.push(system::interest(
            self.stream.as_raw_fd(),
            self.taken == self.received.len() && !self.over,
            self.runner.is_output_pending(),
        ));
        for s in &self.sessions {
            s.interests(fds);
        }
    }

    pub fn hang_up(&mut self, ended: &mut Ended) {
        for s in &mut self.sessions {
            s.hang_up(ended);
        }
    }
}
