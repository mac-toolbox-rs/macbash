pub mod async_pipe;
pub(crate) mod env;
pub use crate::sys::stubs::fd;
pub(crate) mod fs;
pub use crate::sys::stubs::input;
pub(crate) use crate::sys::stubs::network;
#[cfg(not(target_os = "macosclassic"))]
pub(crate) mod pipes;
#[cfg(target_os = "macosclassic")]
#[path = "mac_pipes.rs"]
pub(crate) mod pipes;
#[cfg(not(target_os = "macosclassic"))]
pub use crate::sys::stubs::poll;
#[cfg(target_os = "macosclassic")]
#[path = "mac_poll.rs"]
pub mod poll;
#[cfg(not(target_os = "macosclassic"))]
pub mod process;
#[cfg(target_os = "macosclassic")]
#[path = "mac_process.rs"]
pub mod process;
pub use crate::sys::stubs::resource;
#[cfg(not(target_os = "macosclassic"))]
pub use crate::sys::stubs::signal;
#[cfg(target_os = "macosclassic")]
#[path = "mac_signal.rs"]
pub mod signal;
pub(crate) mod tasks;
#[cfg(not(target_os = "macosclassic"))]
pub use crate::sys::stubs::terminal;
#[cfg(target_os = "macosclassic")]
#[path = "mac_terminal.rs"]
pub mod terminal;
pub(crate) use crate::sys::stubs::users;

/// Platform-specific errors.
#[derive(Debug, thiserror::Error)]
pub enum PlatformError {}
