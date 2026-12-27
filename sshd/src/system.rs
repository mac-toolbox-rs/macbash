//! The system calls that `std` does not have.

use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::path::Path;
use std::process::{Child, Command};

#[cfg(not(target_os = "macosclassic"))]
use libc::openpty;

#[cfg(target_os = "macosclassic")]
unsafe extern "C" {
    fn openpty(master: *mut i32, slave: *mut i32, name: *mut libc::c_char, t: *const libc::termios,
        size: *const libc::winsize) -> i32;
    fn mac_spawn_copies(on: i32);
}

/// The log is made anew when it has this many bytes: the server may run for months.
const MOST_LOG: i64 = 256 * 1024;

static LOG_IS_FILE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Makes a file standard output and standard error, which the log is written to. When the Mac has just
/// started, the disk may not be there yet. A server without a log is better than none.
pub fn log_to(path: &Path) {
    for _ in 0..60 {
        if let Ok(file) = File::create(path) {
            for fd in 1..3 {
                // SAFETY: a plain call on an open descriptor.
                unsafe { libc::dup2(file.as_raw_fd(), fd) };
            }
            LOG_IS_FILE.store(true, std::sync::atomic::Ordering::Relaxed);
            return;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

/// Writes a line to the log. It is on the disk at once, so that it is there after a crash.
pub fn write_log(line: std::fmt::Arguments<'_>) {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let seconds = START.get_or_init(std::time::Instant::now).elapsed().as_secs_f32();
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "sshd {seconds:.2}: {line}");
    let _ = out.flush();
    // SAFETY: plain calls. Not every output can do them.
    unsafe {
        libc::fsync(1);
        if LOG_IS_FILE.load(std::sync::atomic::Ordering::Relaxed) && libc::lseek(1, 0, libc::SEEK_CUR) > MOST_LOG as _ {
            libc::ftruncate(1, 0);
            libc::lseek(1, 0, libc::SEEK_SET);
        }
    }
}

/// As `println!`, to the log.
#[macro_export]
macro_rules! log {
    ($($part:tt)*) => { $crate::system::write_log(format_args!($($part)*)) };
}

fn check(result: i32) -> io::Result<i32> {
    if result < 0 { Err(io::Error::last_os_error()) } else { Ok(result) }
}

/// To be called first. A write to a pipe that nobody reads gives an error then, instead of the end
/// of the server, and a shell can start that is open in a window too.
pub fn set_up() {
    // SAFETY: plain calls; SIG_IGN is a valid action.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
        #[cfg(target_os = "macosclassic")]
        mac_spawn_copies(1);
    }
}

/// What to wait for on a descriptor.
pub fn interest(fd: RawFd, read: bool, write: bool) -> libc::pollfd {
    let events = if read { libc::POLLIN } else { 0 } | if write { libc::POLLOUT } else { 0 };
    // A negative descriptor is skipped. Without it, the end of a closed one would wake poll at once.
    libc::pollfd { fd: if events == 0 { -1 } else { fd }, events, revents: 0 }
}

/// Waits until a descriptor is ready, at most `ms`. An error is as good as the time being up.
pub fn wait(fds: &mut [libc::pollfd], ms: i32) {
    // SAFETY: a list with its length.
    unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, ms) };
}

pub fn set_nonblocking(file: &impl AsRawFd) -> io::Result<()> {
    // SAFETY: plain calls on an open descriptor.
    unsafe {
        let flags = check(libc::fcntl(file.as_raw_fd(), libc::F_GETFL))?;
        check(libc::fcntl(file.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK))?;
    }
    Ok(())
}

fn window(columns: u32, rows: u32) -> libc::winsize {
    // SAFETY: a structure of numbers.
    let mut size: libc::winsize = unsafe { std::mem::zeroed() };
    size.ws_col = columns.min(u16::MAX.into()) as _;
    size.ws_row = rows.min(u16::MAX.into()) as _;
    size
}

/// Makes a terminal: the server's side, which does not block, and the program's.
pub fn terminal(columns: u32, rows: u32) -> io::Result<(File, OwnedFd)> {
    let (mut master, mut slave) = (-1, -1);
    #[allow(unused_mut, reason = "the parameter is not const everywhere")]
    let mut size = window(columns, rows);
    // SAFETY: the calls get valid addresses, and the new descriptors get their owners.
    let (master, slave) = unsafe {
        check(openpty(&raw mut master, &raw mut slave, std::ptr::null_mut(), std::ptr::null_mut(), &raw mut size))?;
        (File::from_raw_fd(master), OwnedFd::from_raw_fd(slave))
    };
    for fd in [master.as_raw_fd(), slave.as_raw_fd()] {
        // SAFETY: a plain call on an open descriptor.
        check(unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) })?;
    }
    set_nonblocking(&master)?;
    Ok((master, slave))
}

pub fn resize(master: &File, columns: u32, rows: u32) {
    let size = window(columns, rows);
    // SAFETY: TIOCSWINSZ reads a winsize. A terminal without a size is no reason to stop.
    unsafe { libc::ioctl(master.as_raw_fd(), libc::TIOCSWINSZ as _, &raw const size) };
}

/// Tells a program that the connection is gone.
pub fn hang_up(child: &Child) {
    // SAFETY: the child has not been waited for, so the ID is still its own.
    unsafe { libc::kill(child.id() as _, libc::SIGHUP) };
}

/// Makes the program that `command` starts lead a session of its own on its terminal (descriptor
/// 0), so that the terminal's Control-C is for it. On Mac OS every program on a terminal gets it.
#[cfg_attr(target_os = "macosclassic", allow(unused_variables))]
pub fn on_terminal(command: &mut Command) {
    #[cfg(not(target_os = "macosclassic"))]
    // SAFETY: only system calls between fork and exec.
    unsafe {
        use std::os::unix::process::CommandExt;
        command.pre_exec(|| {
            check(libc::setsid())?;
            check(libc::ioctl(0, libc::TIOCSCTTY as _, 0))?;
            // A server that a script started in the background has these ignored, and so would the shell's programs.
            for signal in [libc::SIGINT, libc::SIGQUIT] {
                libc::signal(signal, libc::SIG_DFL);
            }
            Ok(())
        });
    }
}

/// The folder that is "/" for the programs of this Mac (docs/layout.md), by its place on the disk.
#[cfg(target_os = "macosclassic")]
pub fn unix_root() -> Option<std::path::PathBuf> {
    unsafe extern "C" {
        fn mac_unix_root() -> *const libc::c_char;
    }
    // SAFETY: a string of the C library, or null.
    let path = unsafe { mac_unix_root().as_ref().map(|p| std::ffi::CStr::from_ptr(p)) }?;
    Some(OsStr::from_bytes(path.to_bytes()).into())
}
#[cfg(not(target_os = "macosclassic"))]
pub fn unix_root() -> Option<std::path::PathBuf> {
    None
}

/// Looks for that folder again.
#[cfg(target_os = "macosclassic")]
pub fn unix_root_again() {
    unsafe extern "C" {
        fn mac_unix_root_again();
    }
    // SAFETY: a plain call.
    unsafe { mac_unix_root_again() };
}

/// Names that folder, for this program and those that it starts.
pub fn set_unix_root(path: &str) {
    // SAFETY: called while the settings are read, before there are threads.
    unsafe { std::env::set_var("UNIX_ROOT", path) };
    #[cfg(target_os = "macosclassic")]
    unix_root_again();
}

/// The name and the home folder of who uses the Mac (docs/layout.md).
pub fn user() -> (String, std::path::PathBuf) {
    // SAFETY: the C library keeps the record, and its strings, until the next call.
    unsafe {
        let user = libc::getpwuid(libc::getuid());
        let text = |t: *const libc::c_char| OsStr::from_bytes(std::ffi::CStr::from_ptr(t).to_bytes()).to_owned();
        match user.as_ref() {
            Some(u) => (text(u.pw_name).to_string_lossy().into_owned(), text(u.pw_dir).into()),
            None => ("mac".into(), "/home/mac".into()),
        }
    }
}

fn for_home(c: &mut Command, home: &Path) {
    c.current_dir(home).env("HOME", home);
    if cfg!(target_os = "macosclassic") {
        let _ = std::fs::create_dir_all(home);
        // /etc/profile sets the rest
        c.env("TMPDIR", "/tmp").env("PATH", "/usr/bin").env("USER", user().0).env("TERM_PROGRAM", "ssh");
    }
}

/// The server for files.
pub fn sftp(program: &Path, home: &Path) -> Command {
    let mut c = Command::new(program);
    for_home(&mut c, home);
    c
}

/// The shell, for typing at (`run` is `None`) or for one command.
pub fn shell(shell: &Path, home: &Path, run: Option<&str>) -> Command {
    let mut c = Command::new(shell);
    for_home(&mut c, home);
    if cfg!(target_os = "macosclassic") {
        // A command gets the settings of a login too: it finds the programs that a prompt finds.
        c.args(["--login", "--no-config"]);
        match run {
            None => c.arg("-i"),
            Some(text) => c.arg("-c").arg(text),
        };
    } else {
        match run {
            None => c.arg(OsStr::new("-i")),
            Some(text) => c.arg("-c").arg(text),
        };
    }
    c
}
