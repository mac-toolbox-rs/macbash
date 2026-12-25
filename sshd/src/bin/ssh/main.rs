//! ssh, scp, sftp and ssh-keygen for Mac OS 9, one program under several names: a session or a command on another computer,
//! git's connections, and files. An ed25519 key without a passphrase logs in, or a password; there are no agent and no
//! forwarding.

mod copy;
#[path = "../sftp-server/date.rs"]
mod date;
#[allow(dead_code, reason = "sftp-server uses all of it")]
#[path = "../sftp-server/double.rs"]
mod double;
mod files;
mod link;
mod protocol;
mod scp;
mod sftp;
mod terminal;

use std::ffi::OsString;
use std::io::{ErrorKind, IsTerminal};
use std::process::ExitCode;

use link::{Link, Options, Want};

const USAGE: &str = "usage: ssh [-p PORT] [-l USER] [-i KEY] [-T] [-t] [-s] [-v] [-o NAME=VALUE] [USER@]HOST [COMMAND]
Without -i, the key is ~/.ssh/id_ed25519; ssh-keygen makes one. Without a key, ssh asks for a password.
~/.ssh/config may have Host, HostName, Port, User, IdentityFile, StrictHostKeyChecking and BatchMode.
~/.ssh/known_hosts has the keys of the computers that you have trusted.
Return, ~ and . end a session that hangs. scp and sftp copy files.";

/// Reads options of one letter: `flags` stand alone, `valued` have a value, in the same word or the next. Gives the rest.
fn letters(args: Vec<OsString>, flags: &str, valued: &str, usage: &str, take: &mut dyn FnMut(char, &str) -> Result<(), String>) -> Result<Vec<OsString>, String> {
    let mut args = args.into_iter();
    let mut rest = vec![];
    while let Some(a) = args.next() {
        if a == "--" {
            break;
        }
        let word = a.to_string_lossy();
        let Some(letters) = word.strip_prefix('-').filter(|f| !f.is_empty()) else {
            drop(word);
            rest.push(a);
            break;
        };
        for (i, c) in letters.char_indices() {
            if flags.contains(c) {
                take(c, "")?;
            } else if valued.contains(c) {
                let value = &letters[i + 1..];
                let value = if value.is_empty() { args.next().ok_or(usage)?.to_string_lossy().into_owned() } else { value.into() };
                take(c, &value)?;
                break;
            } else {
                return Err(format!("no option -{c}\n{usage}"));
            }
        }
    }
    rest.extend(args);
    Ok(rest)
}

/// What a write that poll allows takes for sure
const PART: usize = 512;

fn ssh(args: Vec<OsString>) -> Result<u8, String> {
    let (mut o, mut terminal, mut subsystem) = (Options::new(), None, false);
    let mut rest = letters(args, "TtsvxaqnC46", "plio", USAGE, &mut |c, v| {
        match c {
            'T' => terminal = Some(false),
            't' => terminal = Some(true),
            's' => subsystem = true,
            'v' => o.verbose = true,
            'p' => o.set("port", v)?,
            'l' => o.set("user", v)?,
            'i' => o.set("identityfile", v)?,
            'o' => o.set_line(v)?,
            _ => {}
        }
        Ok(())
    })?
    .into_iter()
    .map(|a| a.to_string_lossy().into_owned());
    o.place(&rest.next().ok_or(USAGE)?)?;
    let command = rest.collect::<Vec<_>>().join(" ");
    let terminal = terminal.unwrap_or(command.is_empty()) && std::io::stdin().is_terminal() && !subsystem;
    let want = match command.as_str() {
        "sftp" if subsystem => Want::Subsystem("sftp"),
        _ if subsystem => return Err("-s: the only subsystem is sftp".into()),
        "" => Want::Shell,
        _ => Want::Command(command),
    };
    let mut link = Link::open(&o, want, terminal)?;
    let mut escape = Escape::Line;
    loop {
        // Input is wanted once the last went, and output is taken as fast as the reader can.
        let ready = link.turn([
            (0, if link.is_started() && !link.input_over && link.input.is_empty() { libc::POLLIN as i16 } else { 0 }),
            (1, if link.out.is_empty() { 0 } else { libc::POLLOUT as i16 }),
            (2, if link.err.is_empty() { 0 } else { libc::POLLOUT as i16 }),
        ])?;
        if link.is_over() {
            let status = link.status();
            drop(link);
            return status.ok_or_else(|| "the connection was closed".into());
        }
        if ready[0] {
            let mut part = [0u8; 16 * 1024];
            // SAFETY: a buffer with its length.
            match usize::try_from(unsafe { libc::read(0, part.as_mut_ptr().cast(), part.len() as _) }) {
                Ok(0) => link.input_over = true,
                Ok(n) if terminal => {
                    if escape.filter(&part[..n], &mut link.input) {
                        drop(link);
                        eprintln!("\nssh: the connection is cut");
                        return Ok(255);
                    }
                }
                Ok(n) => link.input.extend_from_slice(&part[..n]),
                Err(_) if matches!(std::io::Error::last_os_error().kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                Err(_) => link.input_over = true,
            }
        }
        for (i, fd) in [(1, 1), (2, 2)] {
            if ready[i] {
                let data = if fd == 1 { &mut link.out } else { &mut link.err };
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

/// "~." at the beginning of a line ends a session, which may hang and takes every other key itself. "~~" is "~".
#[derive(Clone, Copy, PartialEq)]
enum Escape {
    Line,
    Tilde,
    Other,
}

impl Escape {
    /// Passes the keys on. Tells if the session is to end.
    fn filter(&mut self, keys: &[u8], to: &mut Vec<u8>) -> bool {
        for &k in keys {
            *self = match (*self, k) {
                (Self::Line, b'~') => {
                    *self = Self::Tilde;
                    continue;
                }
                (Self::Tilde, b'.') => return true,
                (Self::Tilde, _) => {
                    if k != b'~' {
                        to.push(b'~');
                    }
                    if k == b'\r' { Self::Line } else { Self::Other }
                }
                (_, b'\r' | b'\n') => Self::Line,
                _ => Self::Other,
            };
            to.push(k);
        }
        false
    }
}

fn main() -> ExitCode {
    // Of a pipe whose reader has gone, the write tells.
    // SAFETY: a plain call.
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) };
    let mut args: Vec<OsString> = std::env::args_os().collect();
    let mut name = args.first().and_then(|a| a.to_str()?.rsplit('/').next()).unwrap_or_default().to_string();
    args.drain(..args.len().min(1));
    // /usr/bin/scp and sftp are scripts of one line, "#!/usr/bin/ssh --as-scp": what follows is the script's own path.
    if let Some(other) = args.first().and_then(|a| a.to_str()?.strip_prefix("--as-")) {
        name = other.into();
        args.drain(..args.len().min(2));
    }
    let (name, done) = match name.trim_end_matches(".bin") {
        "ssh-keygen" => ("ssh-keygen", files::keygen().map(|()| 0)),
        "scp" => ("scp", scp::main(args)),
        "sftp" => ("sftp", sftp::main(args)),
        _ => ("ssh", ssh(args)),
    };
    match done {
        Ok(status) => ExitCode::from(status),
        Err(e) => {
            eprintln!("{name}: {e}");
            ExitCode::from(255)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Escape;

    fn pass(keys: &str) -> (String, bool) {
        let mut to = vec![];
        let end = keys.bytes().fold((Escape::Line, false), |(mut e, end), k| {
            let end = end || e.filter(&[k], &mut to);
            (e, end)
        });
        (String::from_utf8(to).unwrap(), end.1)
    }

    #[test]
    fn escapes() {
        assert_eq!(pass("ls ~/x\r~a\r~~\r"), ("ls ~/x\r~a\r~\r".into(), false));
        assert!(pass("sleep\r~.").1);
        assert!(!pass("a~.").1);
    }
}
