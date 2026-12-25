//! The user's terminal: its modes and size, and questions on it.

use std::fs::File;
use std::io::{IsTerminal, Read, Write};
use std::os::fd::{AsFd, AsRawFd, RawFd};

/// Another mode of a terminal, until this goes.
pub struct Mode(RawFd, libc::termios);

impl Mode {
    /// Every key at once, and nothing shown by itself.
    pub fn raw(fd: RawFd) -> Option<Self> {
        Self::new(fd, |t| {
            // SAFETY: a record of the caller's.
            unsafe { libc::cfmakeraw(t) }
        })
    }

    fn new(fd: RawFd, change: impl Fn(&mut libc::termios)) -> Option<Self> {
        // SAFETY: calls on a descriptor, with a record of their own.
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(fd, &raw mut t) != 0 {
                return None;
            }
            let was = Self(fd, t);
            change(&mut t);
            libc::tcsetattr(fd, libc::TCSANOW, &raw const t);
            Some(was)
        }
    }
}

impl Drop for Mode {
    fn drop(&mut self) {
        // SAFETY: as above.
        unsafe { libc::tcsetattr(self.0, libc::TCSANOW, &raw const self.1) };
    }
}

/// Columns and rows
pub fn size() -> (u32, u32) {
    // SAFETY: a record of the call's own.
    unsafe {
        let mut w: libc::winsize = std::mem::zeroed();
        if libc::ioctl(0, libc::TIOCGWINSZ as _, &raw mut w) == 0 && w.ws_col > 0 { (w.ws_col.into(), w.ws_row.into()) } else { (80, 24) }
    }
}

/// Text of the other computer, without what could play tricks with the terminal.
pub fn harmless(text: &str) -> String {
    text.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect()
}

/// An answer, which may be a password: it does not stay in memory.
pub struct Answer(pub String);

impl Drop for Answer {
    fn drop(&mut self) {
        let mut bytes = std::mem::take(&mut self.0).into_bytes();
        bytes.fill(0);
        std::hint::black_box(&bytes);
    }
}

/// The terminal, also when standard input is something else: git's, or a file. On the Mac /dev/tty is there only when
/// standard input is the terminal, but standard error is one for both ways.
fn open() -> Option<File> {
    if let Ok(tty) = std::fs::OpenOptions::new().read(true).write(true).open("/dev/tty") {
        return Some(tty);
    }
    let error = std::io::stderr();
    error.is_terminal().then(|| error.as_fd().try_clone_to_owned().ok().map(File::from))?
}

/// Asks on the terminal. `None` if there is none, or the user gave up (Control-C, or Control-D at once).
pub fn ask(question: &str, show: bool) -> Option<Answer> {
    let mut tty = open()?;
    // The keys are read one by one, so that Control-C can put the mode back.
    let _mode = Mode::raw(tty.as_raw_fd());
    let _ = write!(tty, "{}", question.replace('\n', "\r\n"));
    let (mut line, mut key) = (Vec::with_capacity(256), [0]);
    let end = loop {
        if !matches!(tty.read(&mut key), Ok(1)) {
            break false;
        }
        match key[0] {
            b'\r' | b'\n' => break true,
            3 => break false,
            4 if line.is_empty() => break false,
            8 | 127 => {
                // A character of UTF-8 may have several bytes.
                let mut gone = false;
                while let Some(b) = line.pop() {
                    gone = true;
                    if b & 0xc0 != 0x80 {
                        break;
                    }
                }
                if show && gone {
                    let _ = tty.write_all(b"\x08 \x08");
                }
            }
            21 => {
                let shown = String::from_utf8_lossy(&line).chars().count();
                line.clear();
                if show {
                    let _ = tty.write_all("\x08 \x08".repeat(shown).as_bytes());
                }
            }
            c if c < 32 => {}
            c => {
                line.push(c);
                if show {
                    let _ = tty.write_all(&key);
                }
            }
        }
    };
    let _ = tty.write_all(b"\r\n");
    let answer = match String::from_utf8(line) {
        Ok(s) => Answer(s),
        Err(e) => Answer(String::from_utf8_lossy(e.as_bytes()).into_owned()),
    };
    end.then_some(answer)
}
