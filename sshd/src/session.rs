//! A session: one program for one channel of a connection.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use sunset::{ChanData, ChanHandle, Runner, Server, SessionEnd};

use crate::accounts::Login;
use crate::config::Config;
use crate::system;

/// How often to ask whether a program has ended. The main thread has to ask Mac OS, and that takes so long that a copy
/// was four times slower when every pass asked.
const ASK: Duration = Duration::from_millis(50);

/// A program that has ended, but left its output open to one that runs on: how long to wait for
/// more of it.
const LINGER: Duration = Duration::from_secs(1);

/// What a session is for.
pub enum Run {
    Shell,
    Command(String),
    Sftp,
}

/// Where the program's bytes go and come from.
enum Io {
    Terminal(File),
    Pipes { input: Option<ChildStdin>, output: Option<ChildStdout>, errors: Option<ChildStderr> },
}

struct Program {
    child: Child,
    io: Io,
    status: Option<ExitStatus>,
    /// When it last ended, or its output moved.
    quiet_since: Instant,
    asked: Instant,
}

/// Output that the program wrote and the connection has not taken.
#[derive(Default)]
struct Pending {
    bytes: Vec<u8>,
    sent: usize,
}

pub struct Session {
    channel: ChanHandle,
    /// The terminal's type, columns and rows.
    terminal: Option<(String, u32, u32)>,
    program: Option<Program>,
    /// The program could not start. The client gets the reason and a status, and the connection lives.
    failed: bool,
    /// What the client typed or sent. The channel's window limits it.
    input: VecDeque<u8>,
    input_over: bool,
    output: Pending,
    errors: Pending,
}

fn would_block(e: &io::Error) -> bool {
    matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted)
}

impl Pending {
    fn is_empty(&self) -> bool {
        self.sent == self.bytes.len()
    }

    /// Sends what the channel takes. Gives whether something moved.
    fn send(&mut self, runner: &mut Runner<'static, Server>, channel: &ChanHandle, kind: ChanData) -> sunset::Result<bool> {
        if self.is_empty() {
            return Ok(false);
        }
        let n = runner.write_channel(channel, kind, &self.bytes[self.sent..])?;
        self.sent += n;
        Ok(n > 0)
    }

    /// Reads more from the program when all is sent. Gives whether something came, and whether
    /// this was the end.
    fn fill(&mut self, from: &mut impl Read) -> (bool, bool) {
        if !self.is_empty() {
            return (false, false);
        }
        self.sent = 0;
        self.bytes.resize(8192, 0);
        let got = from.read(&mut self.bytes);
        self.bytes.truncate(*got.as_ref().unwrap_or(&0));
        match got {
            Ok(0) => (false, true),
            Ok(_) => (true, false),
            Err(e) => (false, !would_block(&e)),
        }
    }
}

impl Session {
    pub fn new(channel: ChanHandle) -> Self {
        Self {
            channel,
            terminal: None,
            program: None,
            failed: false,
            input: VecDeque::new(),
            input_over: false,
            output: Pending::default(),
            errors: Pending::default(),
        }
    }

    pub fn channel(&self) -> &ChanHandle {
        &self.channel
    }

    pub fn into_channel(self) -> ChanHandle {
        self.channel
    }

    pub fn is_started(&self) -> bool {
        self.program.is_some() || self.failed
    }

    pub fn fail(&mut self, why: &str) {
        self.failed = true;
        // On a terminal there is one stream.
        let pending = if self.terminal.is_some() { &mut self.output } else { &mut self.errors };
        pending.bytes = format!("sshd: {why}\r\n").into_bytes();
    }

    pub fn set_terminal(&mut self, kind: String, columns: u32, rows: u32) {
        self.terminal = Some((kind, columns, rows));
    }

    /// Starts the shell, a command in it, or the server for files.
    pub fn start(&mut self, config: &Config, who: &Login, run: &Run) -> io::Result<()> {
        let mut command = match run {
            Run::Shell => system::shell(&config.shell, who, None),
            Run::Command(text) => system::shell(&config.shell, who, Some(text)),
            Run::Sftp => system::sftp(&config.sftp, who),
        };
        let (child, io) = if let Some((kind, columns, rows)) = &self.terminal {
            let (master, slave) = system::terminal(*columns, *rows)?;
            let copy = |fd: &OwnedFd| fd.try_clone().map(Stdio::from);
            command.env("TERM", kind).stdin(copy(&slave)?).stdout(copy(&slave)?).stderr(slave);
            system::on_terminal(&mut command);
            (system::spawn(&mut command, who)?, Io::Terminal(master))
        } else {
            command.env("TERM", "dumb").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
            let mut child = system::spawn(&mut command, who)?;
            let (input, output, errors) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
            if let Some(p) = &input {
                system::set_nonblocking(p)?;
            }
            if let Some(p) = &output {
                system::set_nonblocking(p)?;
            }
            if let Some(p) = &errors {
                system::set_nonblocking(p)?;
            }
            (child, Io::Pipes { input, output, errors })
        };
        crate::log!("started program {}", child.id());
        self.program = Some(Program { child, io, status: None, quiet_since: Instant::now(), asked: Instant::now() });
        Ok(())
    }

    pub fn receive(&mut self, bytes: &[u8]) {
        self.input.extend(bytes);
    }

    /// Moves bytes between the channel and the program. Gives whether something moved, and whether
    /// the session is over.
    pub fn step(&mut self, runner: &mut Runner<'static, Server>) -> sunset::Result<(bool, bool)> {
        let Some(program) = &mut self.program else {
            if runner.is_channel_closed(&self.channel) {
                return Ok((true, true));
            }
            let mut moved = false;
            if self.failed {
                moved |= self.output.send(runner, &self.channel, ChanData::Normal)?;
                moved |= self.errors.send(runner, &self.channel, ChanData::Stderr)?;
                if self.output.is_empty() && self.errors.is_empty() {
                    return Ok((moved, runner.finish_session(&self.channel, SessionEnd::Status(126))?));
                }
            }
            return Ok((moved, false));
        };
        let mut moved = false;
        if runner.is_channel_closed(&self.channel) {
            return Ok((true, true));
        }
        if let (Some((columns, rows)), Io::Terminal(master)) = (runner.take_window_change(&self.channel), &program.io) {
            system::resize(master, columns, rows);
        }
        if !self.input_over && runner.is_channel_eof(&self.channel) {
            self.input_over = true;
            if matches!(program.io, Io::Terminal(_)) {
                self.input.push_back(4); // Control-D, which is how a terminal says it
            }
        }

        // To the program.
        while !self.input.is_empty() {
            let part = self.input.as_slices().0;
            let put = match &mut program.io {
                Io::Terminal(master) => master.write(part),
                Io::Pipes { input: Some(pipe), .. } => pipe.write(part),
                Io::Pipes { input: None, .. } => Ok(part.len()), // it reads no more
            };
            match put {
                Ok(n) => {
                    self.input.drain(..n);
                    if !self.input_over {
                        runner.consumed(&self.channel, n)?;
                    }
                    moved = true;
                    if n == 0 {
                        break;
                    }
                }
                Err(e) if would_block(&e) => break,
                Err(_) => {
                    if let Io::Pipes { input, .. } = &mut program.io {
                        *input = None;
                    } else {
                        self.input.clear();
                    }
                }
            }
        }
        if self.input_over && self.input.is_empty()
            && let Io::Pipes { input, .. } = &mut program.io
        {
            *input = None;
        }

        // From the program. Its status is asked for before the last look at its output.
        let closed = matches!(program.io, Io::Pipes { output: None, errors: None, .. });
        if program.status.is_none() && (closed || program.asked.elapsed() >= ASK) {
            program.asked = Instant::now();
            program.status = program.child.try_wait().unwrap_or_else(|_| Some(ExitStatus::from_raw(0xff00)));
            if let Some(status) = program.status {
                crate::log!("program {}: {status}", program.child.id());
                program.quiet_since = Instant::now();
            }
        }
        let mut open = false;
        for _ in 0..4 {
            let mut now = self.output.send(runner, &self.channel, ChanData::Normal)?;
            now |= self.errors.send(runner, &self.channel, ChanData::Stderr)?;
            let mut take = |pending: &mut Pending, from: &mut dyn Read| {
                let (more, end) = pending.fill(&mut &mut *from);
                now |= more;
                end
            };
            match &mut program.io {
                Io::Terminal(master) => {
                    // The end of a terminal is the end of its program: status says when.
                    let end = take(&mut self.output, master);
                    open = !end && now;
                }
                Io::Pipes { output, errors, .. } => {
                    if output.as_mut().is_some_and(|p| take(&mut self.output, p)) {
                        *output = None;
                    }
                    if errors.as_mut().is_some_and(|p| take(&mut self.errors, p)) {
                        *errors = None;
                    }
                    open = output.is_some() || errors.is_some();
                }
            }
            if now {
                program.quiet_since = Instant::now();
            }
            moved |= now;
            if !now {
                break;
            }
        }
        if !self.output.is_empty() || !self.errors.is_empty() {
            return Ok((moved, false));
        }
        let Some(status) = program.status else { return Ok((moved, false)) };
        if open && program.quiet_since.elapsed() < LINGER {
            return Ok((moved, false));
        }
        let end = match (status.code(), status.signal()) {
            (Some(code), _) => SessionEnd::Status(code as u32),
            (None, Some(libc::SIGHUP)) => SessionEnd::Signal("HUP"),
            (None, Some(libc::SIGINT)) => SessionEnd::Signal("INT"),
            (None, Some(libc::SIGQUIT)) => SessionEnd::Signal("QUIT"),
            (None, Some(libc::SIGABRT)) => SessionEnd::Signal("ABRT"),
            (None, Some(libc::SIGKILL)) => SessionEnd::Signal("KILL"),
            (None, Some(libc::SIGPIPE)) => SessionEnd::Signal("PIPE"),
            (None, Some(libc::SIGSEGV)) => SessionEnd::Signal("SEGV"),
            (None, _) => SessionEnd::Signal("TERM"),
        };
        Ok((moved, runner.finish_session(&self.channel, end)?))
    }

    /// What to wait for. Output is asked for only when there is room for it.
    pub fn interests(&self, fds: &mut Vec<libc::pollfd>) {
        let Some(program) = &self.program else { return };
        let typed = !self.input.is_empty();
        let (output, errors) = (self.output.is_empty(), self.errors.is_empty());
        match &program.io {
            // After the end a terminal is always ready: the look every 50 ms is enough.
            Io::Terminal(master) => fds.push(system::interest(master.as_raw_fd(), output && program.status.is_none(), typed)),
            Io::Pipes { input, output: o, errors: e } => {
                fds.extend(input.as_ref().map(|p| system::interest(p.as_raw_fd(), false, typed)));
                fds.extend(o.as_ref().map(|p| system::interest(p.as_raw_fd(), output, false)));
                fds.extend(e.as_ref().map(|p| system::interest(p.as_raw_fd(), errors, false)));
            }
        }
    }

    /// The connection is gone: the program gets SIGHUP, and the end of its terminal or pipes.
    pub fn hang_up(&mut self, ended: &mut Ended) {
        if let Some(p) = self.program.take()
            && p.status.is_none()
        {
            system::hang_up(&p.child);
            ended.0.push(p.child);
        }
    }
}

/// Programs that were told to end, and that nobody waits for.
#[derive(Default)]
pub struct Ended(Vec<Child>, Option<Instant>);

impl Ended {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn collect(&mut self) {
        if self.0.is_empty() || self.1.is_some_and(|asked| asked.elapsed() < ASK) {
            return;
        }
        self.1 = Some(Instant::now());
        self.0.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
    }
}
