//! Signal processing utilities

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use crate::{error, sys, traps};

/// The signals that a program can get on classic Mac OS.
#[allow(missing_docs, clippy::upper_case_acronyms)]
#[repr(i32)]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Signal {
    SIGHUP = 1,
    SIGINT = 2,
    SIGQUIT = 3,
    SIGILL = 4,
    SIGTRAP = 5,
    SIGABRT = 6,
    SIGFPE = 8,
    SIGKILL = 9,
    SIGBUS = 10,
    SIGSEGV = 11,
    SIGSYS = 12,
    SIGPIPE = 13,
    SIGALRM = 14,
    SIGTERM = 15,
}

impl Signal {
    const ALL: &[Self] = &[Self::SIGHUP, Self::SIGINT, Self::SIGQUIT, Self::SIGILL, Self::SIGTRAP, Self::SIGABRT, Self::SIGFPE, Self::SIGKILL, Self::SIGBUS, Self::SIGSEGV, Self::SIGSYS, Self::SIGPIPE, Self::SIGALRM, Self::SIGTERM];

    /// Returns an iterator over all possible signals.
    pub fn iterator() -> impl Iterator<Item = Self> {
        Self::ALL.iter().copied()
    }

    /// Converts the signal into its corresponding name as a `&'static str`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SIGHUP => "SIGHUP",
            Self::SIGINT => "SIGINT",
            Self::SIGQUIT => "SIGQUIT",
            Self::SIGILL => "SIGILL",
            Self::SIGTRAP => "SIGTRAP",
            Self::SIGABRT => "SIGABRT",
            Self::SIGFPE => "SIGFPE",
            Self::SIGKILL => "SIGKILL",
            Self::SIGBUS => "SIGBUS",
            Self::SIGSEGV => "SIGSEGV",
            Self::SIGSYS => "SIGSYS",
            Self::SIGPIPE => "SIGPIPE",
            Self::SIGALRM => "SIGALRM",
            Self::SIGTERM => "SIGTERM",
        }
    }

    /// Creates a `Signal` from a string representation.
    pub fn from_str(s: &str) -> Result<Self, error::Error> {
        Self::iterator()
            .find(|v| v.as_str() == s)
            .ok_or_else(|| error::ErrorKind::InvalidSignal(s.into()).into())
    }
}

impl TryFrom<i32> for Signal {
    type Error = error::Error;

    fn try_from(value: i32) -> Result<Self, Self::Error> {
        Self::iterator()
            .find(|v| *v as i32 == value)
            .ok_or_else(|| error::ErrorKind::InvalidSignal(std::format!("{value}")).into())
    }
}

pub(crate) fn continue_process(_pid: sys::process::ProcessId) -> Result<(), error::Error> {
    Err(error::ErrorKind::NotSupportedOnThisPlatform("continuing process").into())
}

pub(crate) fn continue_process_group(_pgid: sys::process::ProcessId) -> Result<(), error::Error> {
    Err(error::ErrorKind::NotSupportedOnThisPlatform("continuing process group").into())
}

/// Checks whether a specific process exists and can be signaled.
///
/// Only the programs that this shell started can be.
pub fn check_signalable(pid: sys::process::ProcessId) -> Result<(), error::Error> {
    Ok(sys::process::signal(pid, 0)?)
}

/// Sends a signal to a specific process.
///
/// Only the programs that this shell started can get one.
pub fn kill_process(
    pid: sys::process::ProcessId,
    signal: traps::TrapSignal,
) -> Result<(), error::Error> {
    let signal = i32::try_from(signal)
        .map_err(|_| error::ErrorKind::InvalidSignal(signal.as_str().into()))?;
    Ok(sys::process::signal(pid, signal)?)
}

pub(crate) fn check_process_group_signalable(
    _pgid: sys::process::ProcessId,
) -> Result<(), error::Error> {
    Err(error::ErrorKind::NotSupportedOnThisPlatform("checking process group").into())
}

pub(crate) fn kill_process_group(
    _pgid: sys::process::ProcessId,
    _signal: traps::TrapSignal,
) -> Result<(), error::Error> {
    Err(error::ErrorKind::NotSupportedOnThisPlatform("killing process group").into())
}

pub(crate) const fn continue_stopped_on(_signal: traps::TrapSignal) -> bool {
    false
}

pub(crate) fn lead_new_process_group() -> Result<(), error::Error> {
    Ok(())
}

pub(crate) struct FakeSignal {}

impl FakeSignal {
    fn new() -> Self {
        Self {}
    }

    pub async fn recv(&self) {
        futures::future::pending::<()>().await;
    }
}

pub(crate) fn tstp_signal_listener() -> Result<FakeSignal, error::Error> {
    Ok(FakeSignal::new())
}

pub(crate) fn chld_signal_listener() -> Result<FakeSignal, error::Error> {
    Ok(FakeSignal::new())
}

/// How often Control-C (Command-period in the console window) came.
static INTERRUPTS: AtomicU32 = AtomicU32::new(0);

/// Whether a utility runs, which is a call in the shell.
static IN_TOOL: AtomicBool = AtomicBool::new(false);

unsafe extern "C" {
    fn mac_cancel_io(on: i32);
}

extern "C" fn on_interrupt(_signal: i32) {
    INTERRUPTS.fetch_add(1, Ordering::Relaxed);
    if IN_TOOL.load(Ordering::Relaxed) {
        // SAFETY: a plain call. The utility's reads, writes and sleeps fail, so it ends.
        unsafe { mac_cancel_io(1) };
    }
}

/// Runs a utility that is a call in the shell. Control-C ends it: that gives `None`.
///
/// # Arguments
///
/// * `tool` - The call.
pub fn run_tool<T>(tool: impl FnOnce() -> T) -> Option<T> {
    let before = INTERRUPTS.load(Ordering::Relaxed);
    IN_TOOL.store(true, Ordering::Relaxed);
    let result = tool();
    IN_TOOL.store(false, Ordering::Relaxed);
    // SAFETY: a plain call.
    unsafe { mac_cancel_io(0) };
    (INTERRUPTS.load(Ordering::Relaxed) == before).then_some(result)
}

/// Makes Control-C end what the shell runs, and not the shell, which gets it too. The programs
/// that it starts have the default action again.
pub fn survive_interrupts() {
    // SAFETY: the handler only adds to a number.
    unsafe { libc::signal(libc::SIGINT, on_interrupt as extern "C" fn(i32) as libc::sighandler_t) };
}

/// Waits for Ctrl-C.
pub async fn await_ctrl_c() -> std::io::Result<()> {
    let before = INTERRUPTS.load(Ordering::Relaxed);
    std::future::poll_fn(|cx| {
        if INTERRUPTS.load(Ordering::Relaxed) == before {
            // What it is waited for with looks again and again too, and gives other programs time.
            cx.waker().wake_by_ref();
            std::task::Poll::Pending
        } else {
            std::task::Poll::Ready(Ok(()))
        }
    })
    .await
}

/// A loop of the shell. Between its rounds other programs get their turn, or a loop that starts
/// none of them would stop the whole Mac, and Control-C ends it.
pub(crate) struct Loop {
    interrupts: u32,
    turn: Instant,
}

impl Loop {
    pub fn new() -> Self {
        Self { interrupts: INTERRUPTS.load(Ordering::Relaxed), turn: Instant::now() }
    }

    /// Call this after each round.
    pub fn next(&mut self) -> Result<(), error::Error> {
        if self.turn.elapsed() > Duration::from_millis(100) {
            let _ = sys::pipes::idle();
            self.turn = Instant::now();
        }
        if INTERRUPTS.load(Ordering::Relaxed) != self.interrupts {
            return Err(error::ErrorKind::Interrupted.into());
        }
        Ok(())
    }
}

pub(crate) fn mask_sigttou() -> Result<(), error::Error> {
    Ok(())
}

pub(crate) fn poll_for_stopped_children(
    _pid: sys::process::ProcessId,
) -> Result<bool, error::Error> {
    Ok(false)
}

pub(crate) fn poll_for_stopped_child(_pid: sys::process::ProcessId) -> Result<bool, error::Error> {
    Ok(false)
}
