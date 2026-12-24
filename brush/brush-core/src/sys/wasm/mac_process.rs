//! Programs on classic Mac OS, started with the C library's `posix_spawn`.

use std::ffi::{CString, c_char, c_void};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::task::Poll;

use super::pipes;
use crate::openfiles::OpenFile;
use crate::processes::{ChildProcess, LaunchRequest};
use crate::results::ExecutionResult;

pub(crate) type ProcessId = i32;

unsafe extern "C" {
    fn posix_spawn(pid: *mut i32, path: *const c_char, actions: *const *mut c_void, attr: *const c_void,
        argv: *const *const c_char, envp: *const *const c_char) -> i32;
    fn posix_spawn_file_actions_init(a: *mut *mut c_void) -> i32;
    fn posix_spawn_file_actions_destroy(a: *mut *mut c_void) -> i32;
    fn posix_spawn_file_actions_adddup2(a: *mut *mut c_void, fd: i32, to: i32) -> i32;
    fn posix_spawn_file_actions_addclose(a: *mut *mut c_void, fd: i32) -> i32;
    fn posix_spawn_file_actions_addchdir_np(a: *mut *mut c_void, path: *const c_char) -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn kill(pid: i32, sig: i32) -> i32;
    fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    fn mac_is_tool(path: *const c_char) -> i32;
    fn mac_spawn_kind(pid: i32, ms: i32) -> i32;
    fn mac_spawn_forget(pid: i32, front: i32) -> i32;
    fn mac_spawn_copies(on: i32);
    fn mac_open(app: *const c_char, docs: *const *const c_char) -> i32;
}

const WNOHANG: i32 = 1;
const KIND_TOOL: i32 = 1;
const KIND_ENDED: i32 = 3;

/// Returns the shell's process ID.
#[must_use]
pub fn id() -> u32 {
    std::process::id()
}

fn cstring(bytes: &[u8]) -> io::Result<CString> {
    CString::new(bytes).map_err(|_| io::ErrorKind::InvalidInput.into())
}

fn check(errno: i32) -> io::Result<()> {
    if errno == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(errno)) }
}

/// Opens documents, or a program that runs already, as a double click does.
///
/// # Arguments
///
/// * `app` - The program; `None` for the one that each document belongs to.
/// * `docs` - The documents.
pub fn open(app: Option<&std::path::Path>, docs: &[std::path::PathBuf]) -> io::Result<()> {
    let app = app.map(|a| cstring(a.as_os_str().as_bytes())).transpose()?;
    let docs = docs.iter().map(|d| cstring(d.as_os_str().as_bytes())).collect::<io::Result<Vec<_>>>()?;
    let mut list: Vec<_> = docs.iter().map(|d| d.as_ptr()).collect();
    list.push(std::ptr::null());
    // SAFETY: strings and a list that end with 0, alive during the call.
    check(unsafe { mac_open(app.as_ref().map_or(std::ptr::null(), |a| a.as_ptr()), list.as_ptr()) })
}

/// Tells whether a file is text, and not a script that names its program.
fn is_plain_script(path: &std::path::Path) -> bool {
    use std::io::Read;
    let mut start = [0; 128];
    // SAFETY: a string that ends with 0. Programs give 0 or 1, and scripts with a first line for the C library 1.
    if cstring(path.as_os_str().as_bytes()).map_or(true, |p| unsafe { mac_is_tool(p.as_ptr()) } != -1) {
        return false;
    }
    std::fs::File::open(path).and_then(|mut f| f.read(&mut start)).is_ok_and(|n| n > 0 && !start[..n].contains(&0))
}

/// Starts a program. One that has windows of its own and not the C library is
/// brought to the front, and the shell does not wait for it.
///
/// # Arguments
///
/// * `command` - The program to start.
#[allow(clippy::needless_pass_by_value, reason = "matches the other platforms")]
pub(crate) fn spawn(command: LaunchRequest) -> io::Result<ChildProcess> {
    let mut program = command.working_dir.join(&command.program);
    // Text without a first line "#!..." is a script for this shell, as in other shells. (The C library starts the others.)
    let own_script = is_plain_script(&program).then(|| cstring(program.as_os_str().as_bytes())).transpose()?;
    if own_script.is_some() {
        let shell = std::path::Path::new("/usr/bin/bash");
        program = if shell.is_file() { shell.into() } else { std::env::current_exe()? };
    }
    let path = cstring(program.as_os_str().as_bytes())?;
    let folder = cstring(command.working_dir.as_os_str().as_bytes())?;
    let mut strings = vec![cstring(command.argv0.as_bytes())?];
    strings.extend(own_script);
    for a in &command.args {
        strings.push(cstring(a.as_bytes())?);
    }
    let count = strings.len();
    for (k, v) in &command.env {
        strings.push(cstring(format!("{k}={v}").as_bytes())?);
    }
    let mut argv: Vec<_> = strings[..count].iter().map(|s| s.as_ptr()).collect();
    argv.push(std::ptr::null());
    let mut envp: Vec<_> = strings[count..].iter().map(|s| s.as_ptr()).collect();
    envp.push(std::ptr::null());

    // The shell's own descriptor for each of the program's. 0 to 2 are copied
    // first, as the program's 0 to 2 are other files, maybe.
    let mut copies: Vec<OwnedFd> = vec![];
    let mut fds: Vec<(i32, RawFd)> = vec![];
    for (fd, file) in command.open_files.iter_fds() {
        let own = match file {
            OpenFile::Stdin(_) => 0,
            OpenFile::Stdout(_) => 1,
            OpenFile::Stderr(_) => 2,
            OpenFile::File(f) => f.as_raw_fd(),
            OpenFile::PipeReader(r) => r.as_raw_fd(),
            OpenFile::PipeWriter(w) => w.as_raw_fd(),
            OpenFile::Stream(s) => s.child_fd()?,
        };
        let own = if own < 3 {
            // SAFETY: a new descriptor, which copies closes.
            let copy = unsafe { fcntl(own, libc::F_DUPFD_CLOEXEC, 3) };
            if copy < 0 {
                return Err(io::Error::last_os_error());
            }
            copies.push(unsafe { OwnedFd::from_raw_fd(copy) });
            copy
        } else {
            own
        };
        fds.push((fd, own));
    }
    let _ = io::Write::flush(&mut io::stdout());
    let mut pid = 0;
    // SAFETY: the strings and lists above live until the call is over.
    let result = unsafe {
        let mut actions = std::ptr::null_mut();
        posix_spawn_file_actions_init(&raw mut actions);
        for (to, own) in &fds {
            posix_spawn_file_actions_adddup2(&raw mut actions, *own, *to);
        }
        for fd in 0..3 {
            if !fds.iter().any(|f| f.0 == fd) {
                posix_spawn_file_actions_addclose(&raw mut actions, fd);
            }
        }
        posix_spawn_file_actions_addchdir_np(&raw mut actions, folder.as_ptr());
        // The shell itself is a tool, though the Finder opens it in a window.
        let own = std::env::current_exe().is_ok_and(|exe| program.canonicalize().is_ok_and(|p| p == exe));
        mac_spawn_copies(own.into());
        let e = posix_spawn(&raw mut pid, path.as_ptr(), &raw const actions, std::ptr::null(), argv.as_ptr(), envp.as_ptr());
        posix_spawn_file_actions_destroy(&raw mut actions);
        e
    };
    drop(copies);
    pipes::started();
    let documents: Vec<_> = command.args.iter().map(|a| command.working_dir.join(a)).filter(|p| p.exists()).collect();
    if result == libc::EBUSY {
        open(Some(&program), &documents)?;
        return Ok(ChildProcess::from_future(std::future::ready(Ok(ExecutionResult::new(0)))));
    }
    check(result)?;
    drop(command);
    // SAFETY: pid is the program just started.
    let kind = unsafe {
        if mac_is_tool(path.as_ptr()) == 1 { KIND_TOOL } else { mac_spawn_kind(pid, 10_000) }
    };
    if kind != KIND_TOOL && kind != KIND_ENDED {
        unsafe { mac_spawn_forget(pid, 1) };
        if !documents.is_empty() {
            open(Some(&program), &documents)?;
        }
        return Ok(ChildProcess::from_future(std::future::ready(Ok(ExecutionResult::new(0)))));
    }
    Ok(ChildProcess::from_future(std::future::poll_fn(move |cx| {
        let mut status = 0;
        pipes::pump();
        // SAFETY: status is a local.
        let r = unsafe { waitpid(pid, &raw mut status, WNOHANG) };
        if r == 0 {
            cx.waker().wake_by_ref();
            return Poll::Pending;
        }
        pipes::pump();
        if r < 0 {
            return Poll::Ready(Err(io::Error::last_os_error()));
        }
        let code = if status & 0x7f == 0 { status >> 8 & 0xff } else { 128 + (status & 0x7f) };
        Poll::Ready(Ok(ExecutionResult::new(code as u8)))
    }))
    .native_child(Some(pid), None))
}

/// Sends a program a signal.
pub(crate) fn signal(pid: ProcessId, sig: i32) -> io::Result<()> {
    // SAFETY: a plain call.
    if unsafe { kill(pid, sig) } < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// Runs a program in place of the shell.
///
/// # Arguments
///
/// * `command` - The program to run.
#[allow(clippy::needless_pass_by_value, reason = "matches the other platforms")]
pub(crate) fn exec(command: LaunchRequest) -> io::Error {
    match spawn(command) {
        Ok(mut child) => loop {
            match child.poll() {
                Some(Ok(result)) => std::process::exit(i32::from(u8::from(result.exit_code))),
                Some(Err(e)) => return io::Error::other(e),
                None => {}
            }
        },
        Err(e) => e,
    }
}
