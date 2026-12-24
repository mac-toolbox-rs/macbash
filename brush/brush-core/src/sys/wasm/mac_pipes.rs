//! Pipes for classic Mac OS.
//!
//! The shell's own commands run one after another, so a pipe between two of
//! them is a buffer in the shell (as on WASM). A program that the shell starts
//! runs beside it, and gets a real pipe: [`PipeWriter::child_fd`] and
//! [`PipeReader::child_fd`] make one, and [`pump`] moves bytes between it and
//! the buffer whenever the shell waits. Between two programs there is only the
//! real pipe.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::openfiles::{OpenFile, Stream};

mod c {
    unsafe extern "C" {
        pub fn pipe2(fds: *mut i32, flags: i32) -> i32;
        pub fn fcntl(fd: i32, cmd: i32, ...) -> i32;
        pub fn read(fd: i32, buf: *mut u8, n: usize) -> isize;
        pub fn write(fd: i32, buf: *const u8, n: usize) -> isize;
        pub fn __mac_idle() -> i32;
    }
}

/// With a program reading the pipe, the shell keeps at most this much of it.
const LIMIT: usize = 64 * 1024;

#[derive(Default)]
struct State {
    buffer: VecDeque<u8>,
    readers: usize,
    writers: usize,
    /// Real pipes that programs write to.
    from: Vec<OwnedFd>,
    /// The real pipe that programs read from.
    to: Option<OwnedFd>,
    /// Its read end, kept for a next program while a [`PipeReader`] is left.
    to_read: Option<OwnedFd>,
    /// Ends for the program that is being started.
    ends: Vec<OwnedFd>,
}

#[derive(Default)]
struct Pipe(Mutex<State>);

/// The pipes with a real pipe, which `pump` serves.
static LIVE: Mutex<Vec<Arc<Pipe>>> = Mutex::new(Vec::new());

fn set_nonblocking(fd: &OwnedFd, on: bool) {
    // SAFETY: plain calls on an open descriptor.
    unsafe {
        let flags = c::fcntl(fd.as_raw_fd(), libc::F_GETFL, 0);
        let flags = if on { flags | libc::O_NONBLOCK } else { flags & !libc::O_NONBLOCK };
        c::fcntl(fd.as_raw_fd(), libc::F_SETFL, flags);
    }
}

fn real_pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0; 2];
    // SAFETY: pipe2 gives two new descriptors.
    unsafe {
        if c::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])))
    }
}

/// Lets other programs run, for a tick at most.
pub(crate) fn idle() -> io::Result<()> {
    // SAFETY: a call without arguments, on the main thread.
    if unsafe { c::__mac_idle() } != 0 {
        return Err(io::Error::other("interrupted"));
    }
    Ok(())
}

impl State {
    /// Moves what can move now.
    fn pump(&mut self) {
        let mut chunk = [0u8; 4096];
        loop {
            let mut moved = false;
            if self.readers == 0 && self.to.is_none() {
                // Nobody will read it: the programs that write find that out.
                self.from.clear();
                self.buffer.clear();
            }
            if self.readers == 0 {
                self.to_read = None;
            }
            let mut i = 0;
            while i < self.from.len() && (self.to.is_none() || self.buffer.len() < LIMIT) {
                // SAFETY: reads into a buffer of that size.
                let n = unsafe { c::read(self.from[i].as_raw_fd(), chunk.as_mut_ptr(), chunk.len()) };
                if n > 0 {
                    self.buffer.extend(&chunk[..n as usize]);
                    moved = true;
                    i += 1;
                } else if n == 0 {
                    drop(self.from.remove(i));
                } else {
                    i += 1;
                }
            }
            if let Some(to) = &self.to {
                let part = self.buffer.as_slices().0;
                if !part.is_empty() {
                    // SAFETY: writes from a slice of that size.
                    let n = unsafe { c::write(to.as_raw_fd(), part.as_ptr(), part.len()) };
                    if n > 0 {
                        self.buffer.drain(..n as usize);
                        moved = true;
                    } else if io::Error::last_os_error().kind() != io::ErrorKind::WouldBlock {
                        self.to = None;
                        self.buffer.clear();
                        continue;
                    }
                } else if self.writers == 0 && self.from.is_empty() {
                    self.to = None;
                }
            }
            if !moved {
                return;
            }
        }
    }

    fn is_live(&self) -> bool {
        !self.from.is_empty() || self.to.is_some()
    }

    /// With one program as the only writer and nothing read yet, the real pipe
    /// itself is the read end.
    fn take_direct(&mut self) -> bool {
        if self.to_read.is_none() && self.buffer.is_empty() && self.writers == 0 && self.from.len() == 1 {
            self.to_read = self.from.pop();
            return true;
        }
        self.to_read.is_some() && self.to.is_none()
    }
}

/// Serves the pipes between the shell and the programs it started.
pub(crate) fn pump() {
    let mut live = LIVE.lock().unwrap_or_else(PoisonError::into_inner);
    live.retain(|p| {
        let mut state = p.lock();
        state.pump();
        state.is_live()
    });
}

/// Closes the ends that a program that was started has now.
pub(crate) fn started() {
    for p in LIVE.lock().unwrap_or_else(PoisonError::into_inner).iter() {
        p.lock().ends.clear();
    }
}

impl Pipe {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether bytes of another pipe move only when the shell moves them, so
    /// that it must not wait in a read of this one.
    fn others_need_pump(self: &Arc<Self>) -> bool {
        let live = LIVE.lock().unwrap_or_else(PoisonError::into_inner);
        live.iter().any(|p| !Arc::ptr_eq(p, self) && p.lock().is_live())
    }

    fn make_live(self: &Arc<Self>) {
        let mut live = LIVE.lock().unwrap_or_else(PoisonError::into_inner);
        if !live.iter().any(|p| Arc::ptr_eq(p, self)) {
            live.push(self.clone());
        }
    }
}

/// The read end of a pipe.
pub(crate) struct PipeReader(Arc<Pipe>);

impl PipeReader {
    fn new(pipe: Arc<Pipe>) -> Self {
        pipe.lock().readers += 1;
        Self(pipe)
    }
}

impl Clone for PipeReader {
    fn clone(&self) -> Self {
        Self::new(self.0.clone())
    }
}

impl Drop for PipeReader {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.readers -= 1;
        if state.readers == 0 {
            state.to_read = None;
            if state.to.is_none() {
                state.from.clear();
            }
        }
    }
}

impl Read for PipeReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            let busy = self.0.others_need_pump();
            let mut state = self.0.lock();
            if let Some(fd) = &state.to_read {
                set_nonblocking(fd, busy);
                let fd = fd.as_raw_fd();
                let direct = state.to.is_none();
                drop(state);
                // SAFETY: reads into a buffer of that size.
                let n = unsafe { c::read(fd, buf.as_mut_ptr(), buf.len()) };
                if n >= 0 && (n > 0 || direct) {
                    return Ok(n as usize);
                }
            } else {
                state.pump();
                if !state.buffer.is_empty() {
                    let count = buf.len().min(state.buffer.len());
                    for (dest, src) in buf.iter_mut().zip(state.buffer.drain(..count)) {
                        *dest = src;
                    }
                    return Ok(count);
                }
                if state.from.is_empty() {
                    if state.writers == 0 {
                        return Ok(0);
                    }
                    return Err(io::Error::new(
                        io::ErrorKind::WouldBlock,
                        "the pipe is empty, and nothing can write to it until this command finishes",
                    ));
                }
                drop(state);
            }
            idle()?;
            pump();
        }
    }
}

impl Write for PipeReader {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("cannot write to read end of pipe"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Stream for PipeReader {
    fn clone_box(&self) -> Box<dyn Stream> {
        Box::new(self.clone())
    }

    fn child_fd(&self) -> io::Result<RawFd> {
        let mut state = self.0.lock();
        if !state.take_direct() && state.to_read.is_none() {
            let (r, w) = real_pipe()?;
            set_nonblocking(&w, true);
            state.to = Some(w);
            state.to_read = Some(r);
            state.pump();
            drop(state);
            self.0.make_live();
            state = self.0.lock();
        }
        let fd = state.to_read.as_ref().ok_or(io::ErrorKind::BrokenPipe)?;
        set_nonblocking(fd, false);
        Ok(fd.as_raw_fd())
    }

    fn direct_fd(&self) -> Option<RawFd> {
        if self.0.others_need_pump() {
            return None;
        }
        let mut state = self.0.lock();
        if !state.take_direct() {
            return None;
        }
        let fd = state.to_read.as_ref()?;
        set_nonblocking(fd, false);
        Some(fd.as_raw_fd())
    }
}

impl From<PipeReader> for OpenFile {
    fn from(reader: PipeReader) -> Self {
        Self::Stream(Box::new(reader))
    }
}

/// The write end of a pipe.
pub(crate) struct PipeWriter(Arc<Pipe>);

impl PipeWriter {
    fn new(pipe: Arc<Pipe>) -> Self {
        pipe.lock().writers += 1;
        Self(pipe)
    }
}

impl Clone for PipeWriter {
    fn clone(&self) -> Self {
        Self::new(self.0.clone())
    }
}

impl Drop for PipeWriter {
    fn drop(&mut self) {
        self.0.lock().writers -= 1;
    }
}

impl Read for PipeWriter {
    fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("cannot read from write end of pipe"))
    }
}

impl Write for PipeWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut state = self.0.lock();
        if state.readers == 0 && state.to.is_none() {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        state.buffer.extend(buf);
        if state.to.is_some() {
            state.pump();
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Stream for PipeWriter {
    fn clone_box(&self) -> Box<dyn Stream> {
        Box::new(self.clone())
    }

    fn child_fd(&self) -> io::Result<RawFd> {
        let mut state = self.0.lock();
        if let Some(w) = state.ends.last() {
            // The program has this pipe already: `2>&1`. With a pipe for each,
            // the order of what it writes would be lost.
            return Ok(w.as_raw_fd());
        }
        let (r, w) = real_pipe()?;
        set_nonblocking(&r, true);
        let fd = w.as_raw_fd();
        state.from.push(r);
        state.ends.push(w);
        drop(state);
        self.0.make_live();
        Ok(fd)
    }
}

impl From<PipeWriter> for OpenFile {
    fn from(writer: PipeWriter) -> Self {
        Self::Stream(Box::new(writer))
    }
}

/// Creates a new pipe, returning its read and write ends.
#[allow(clippy::unnecessary_wraps, reason = "matches the signature on other platforms")]
pub(crate) fn pipe() -> io::Result<(PipeReader, PipeWriter)> {
    let pipe = Arc::new(Pipe::default());
    Ok((PipeReader::new(pipe.clone()), PipeWriter::new(pipe)))
}
