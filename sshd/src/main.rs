//! sshd: a small SSH server, for a shell on Mac OS 9.
//!
//! One thread serves every connection. On Mac OS it is a preemptive task, so what it computes holds up no other program. The owner logs in with a public
//! key only (ssh-ed25519), the other users of Multiple Users with a key or with their password on the Mac. It gives
//! each session a program of its own: the shell on a terminal (`openpty`), or a command with pipes
//! for its input, output and errors. SFTP is a program too (`sftp-server`). There is no forwarding and
//! no agent.
//!
//! A Mac that nobody can connect to (behind an emulator's network, for one) calls instead: see `Caller`.
//!
//! It also runs on Unix, where the tests start it.

mod accounts;
mod config;
mod connection;
mod install;
mod main_thread;
#[cfg_attr(not(target_os = "macosclassic"), allow(dead_code))]
mod record;
mod session;
mod setup;
mod system;

use std::io::ErrorKind;
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::os::fd::AsRawFd;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use connection::Connection;

/// Connections at a time.
const MOST: usize = 8;

/// Waits for the network when there is none: the Mac may have just started, or its cable is out.
fn listen(config: &config::Config) -> TcpListener {
    let mut said = String::new();
    loop {
        match TcpListener::bind((config.address.as_str(), config.port)) {
            Ok(l) => return l,
            Err(e) => {
                let why = e.to_string();
                if why != said {
                    crate::log!("can't listen on port {}, and tries again: {why}", config.port);
                    said = why;
                }
                std::thread::sleep(Duration::from_secs(5));
            }
        }
    }
}

/// Keeps one connection open to a computer that is to reach this Mac, for the client there to use. When it
/// is used, the next one is made. The client logs in as on any other connection.
struct Caller {
    next: Instant,
    which: usize,
    said: String,
}

impl Caller {
    fn call(&mut self, to: &[String]) -> Option<Connection> {
        if to.is_empty() || Instant::now() < self.next {
            return None;
        }
        let place = &to[self.which % to.len()];
        let made = place
            .to_socket_addrs()
            .and_then(|mut a| a.next().ok_or_else(|| ErrorKind::NotFound.into()))
            // Everybody waits meanwhile, so not for long.
            .and_then(|a| TcpStream::connect_timeout(&a, Duration::from_secs(1)))
            .and_then(Connection::called);
        let (wait, said) = match &made {
            Ok(_) => (250, format!("calls {place}")),
            // Nobody waits there now, which is usual. Mac OS calls it a reset.
            Err(e) if matches!(e.kind(), ErrorKind::ConnectionRefused | ErrorKind::ConnectionReset) => (250, String::new()),
            Err(e) => (5000, format!("can't call {place}: {e}")),
        };
        if made.is_err() {
            self.which += 1;
        }
        self.next = Instant::now() + Duration::from_millis(wait);
        if !said.is_empty() && said != self.said {
            crate::log!("{said}");
            self.said = said;
        }
        made.ok()
    }
}

fn run() -> Result<(), String> {
    // A disk's name may have letters that are not UTF-8.
    if std::env::args_os().nth(1).is_some_and(|a| a == "setup") {
        return setup::run(&std::env::args_os().skip(2).collect::<Vec<_>>());
    }
    let mut args = std::env::args().skip(1);
    let first = args.next();
    if matches!(first.as_deref(), Some("on" | "off" | "status" | "install" | "passwords")) {
        system::for_owner();
    }
    match first.as_deref() {
        Some("on") => return install::turn_on(),
        Some("off") => return install::turn_off(),
        Some("status") => return install::status(),
        Some("passwords") => return config::passwords(args.next().as_deref()),
        _ => {}
    }
    if first.as_deref() == Some("install") {
        let mut rest: Vec<String> = args.collect();
        let start = rest.iter().position(|a| a == "--start").map(|at| rest.remove(at)).is_some();
        install::install(rest.first().map_or("ssh", String::as_str))?;
        return if start { install::turn_on() } else { Ok(()) };
    }
    let config = config::Config::read(first)?;
    let listener = listen(&config);
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    crate::log!("port {}, {} key(s) may log in", config.port, config.keys.len());

    let mut connections: Vec<Connection> = vec![];
    let mut ended = session::Ended::default();
    let mut caller = Caller { next: Instant::now(), which: 0, said: String::new() };
    loop {
        while connections.len() < MOST {
            match listener.accept() {
                Ok((stream, from)) => {
                    crate::log!("{from} connects");
                    match Connection::new(stream) {
                        Ok(c) => connections.push(c),
                        Err(e) => crate::log!("{e}"),
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) => {
                    crate::log!("accept: {e}");
                    break;
                }
            }
        }

        if connections.len() < MOST && !connections.iter().any(Connection::is_waiting) {
            connections.extend(caller.call(&config.connect));
        }

        let mut busy = false;
        connections.retain_mut(|c| match c.step(&config, &mut ended) {
            Ok(moved) => {
                busy |= moved;
                true
            }
            Err(why) => {
                // A call that nobody answered is no news.
                if !c.is_waiting() {
                    crate::log!("connection over: {why}");
                }
                c.hang_up(&mut ended);
                false
            }
        });
        ended.collect();

        let mut fds = vec![system::interest(listener.as_raw_fd(), connections.len() < MOST, false)];
        for c in &connections {
            c.interests(&mut fds);
        }
        // Nothing tells that a program has ended, so look now and then.
        let sessions = connections.iter().any(Connection::has_sessions) || !ended.is_empty();
        system::wait(&mut fds, if busy { 0 } else if sessions { 50 } else { 1000 });
    }
}

fn main() -> ExitCode {
    system::set_up();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            // In the log, when that is a file. Nobody sees an error of a server that starts with the Mac.
            eprintln!("sshd: {e}");
            ExitCode::FAILURE
        }
    }
}
