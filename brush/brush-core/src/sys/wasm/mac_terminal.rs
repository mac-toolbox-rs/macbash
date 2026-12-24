//! Terminals on classic Mac OS: the ones that the C library's `openpty` makes, for a shell that a
//! server or a terminal window started. The console window is not one: it has no raw mode.

pub use crate::sys::stubs::terminal::{
    get_foreground_pid, get_parent_process_id, get_process_group_id, move_self_to_foreground,
    move_to_foreground, try_get_terminal_device_path,
};

use std::io;
use std::os::fd::{AsRawFd, RawFd};

use crate::{error, openfiles::OpenFile, terminal};

unsafe extern "C" {
    fn cfmakeraw(t: *mut libc::termios);
}

/// The descriptor of a file; an error for one that the shell reads itself.
pub(super) fn descriptor(file: &OpenFile) -> io::Result<RawFd> {
    Ok(match file {
        OpenFile::Stdin(_) => 0,
        OpenFile::Stdout(_) => 1,
        OpenFile::Stderr(_) => 2,
        OpenFile::File(f) => f.as_raw_fd(),
        OpenFile::PipeReader(r) => r.as_raw_fd(),
        OpenFile::PipeWriter(w) => w.as_raw_fd(),
        OpenFile::Stream(s) => s.direct_fd().ok_or(io::ErrorKind::Unsupported)?,
    })
}

/// Terminal configuration.
#[derive(Clone)]
pub struct Config(libc::termios);

impl Config {
    /// Creates a new `Config` from the attributes of a terminal.
    ///
    /// # Arguments
    ///
    /// * `file` - A reference to the open terminal.
    pub fn from_term(file: &OpenFile) -> Result<Self, error::Error> {
        // SAFETY: a structure of numbers, which the call fills.
        let mut t = unsafe { std::mem::zeroed() };
        if unsafe { libc::tcgetattr(descriptor(file)?, &raw mut t) } < 0 {
            return Err(io::Error::last_os_error().into());
        }
        Ok(Self(t))
    }

    /// Applies the terminal settings to a terminal.
    ///
    /// # Arguments
    ///
    /// * `file` - A reference to the open terminal.
    pub fn apply_to_term(&self, file: &OpenFile) -> Result<(), error::Error> {
        // SAFETY: the call reads the structure.
        if unsafe { libc::tcsetattr(descriptor(file)?, libc::TCSANOW, &raw const self.0) } < 0 {
            return Err(io::Error::last_os_error().into());
        }
        Ok(())
    }

    /// Applies the given high-level terminal settings to this configuration. Does not modify any
    /// terminal itself.
    ///
    /// # Arguments
    ///
    /// * `settings` - The high-level terminal settings to apply to this configuration.
    pub fn update(&mut self, settings: &terminal::Settings) {
        if settings.raw_input {
            // SAFETY: the call changes the structure.
            unsafe { cfmakeraw(&raw mut self.0) };
        }
        let flags = [
            (settings.echo_input, libc::ECHO),
            (settings.line_input, libc::ICANON),
            (settings.interrupt_signals, libc::ISIG),
        ];
        for (on, flag) in flags {
            match on {
                Some(true) => self.0.c_lflag |= flag,
                Some(false) => self.0.c_lflag &= !flag,
                None => {}
            }
        }
        match settings.output_nl_as_nlcr {
            Some(true) => self.0.c_oflag |= libc::OPOST | libc::ONLCR,
            Some(false) => self.0.c_oflag &= !libc::ONLCR,
            None => {}
        }
    }
}

/// Tells whether keys can be read one at a time from standard input.
#[must_use]
pub fn is_controllable() -> bool {
    Config::from_term(&io::stdin().into()).is_ok()
}

/// Returns the width, in columns, of the terminal associated with the given file.
///
/// # Arguments
///
/// * `file` - A reference to the open terminal.
#[must_use]
pub fn get_columns(file: &OpenFile) -> Option<usize> {
    // SAFETY: a structure of numbers, which the call fills.
    let mut size: libc::winsize = unsafe { std::mem::zeroed() };
    let result = unsafe { libc::ioctl(descriptor(file).ok()?, libc::TIOCGWINSZ as _, &raw mut size) };
    (result >= 0 && size.ws_col > 0).then_some(size.ws_col.into())
}
