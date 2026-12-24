//! Waiting for input on classic Mac OS.

use std::io;
use std::time::Duration;

use super::terminal::descriptor;
use crate::openfiles::OpenFile;

/// Waits until a file has input, or its end. Returns whether it has.
///
/// # Arguments
///
/// * `file` - The file to wait for.
/// * `timeout` - How long to wait at most.
pub fn poll_for_input(file: &OpenFile, timeout: Duration) -> io::Result<bool> {
    let mut fd = libc::pollfd { fd: descriptor(file)?, events: libc::POLLIN, revents: 0 };
    let ms = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
    // SAFETY: a list of one.
    match unsafe { libc::poll(&raw mut fd, 1, ms) } {
        n if n < 0 => Err(io::Error::last_os_error()),
        n => Ok(n > 0),
    }
}
