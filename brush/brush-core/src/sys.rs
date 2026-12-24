//! Platform abstraction facilities

#![allow(unused)]

#[cfg(all(unix, not(target_os = "macosclassic")))]
pub(crate) mod unix;
#[cfg(all(unix, not(target_os = "macosclassic")))]
pub(crate) use unix as platform;

#[cfg(windows)]
pub(crate) mod windows;
#[cfg(windows)]
pub(crate) use windows as platform;

#[cfg(any(target_family = "wasm", target_os = "macosclassic"))]
pub(crate) mod wasm;
#[cfg(any(target_family = "wasm", target_os = "macosclassic"))]
pub(crate) use wasm as platform;

#[cfg(not(all(unix, not(target_os = "macosclassic"))))]
pub(crate) mod stubs;

#[cfg(any(all(unix, not(target_os = "macosclassic")), windows))]
pub(crate) mod hostname;
#[cfg(any(all(unix, not(target_os = "macosclassic")), windows))]
pub(crate) mod os_pipes;
#[cfg(any(all(unix, not(target_os = "macosclassic")), windows))]
pub mod tokio_process;
#[cfg(any(all(unix, not(target_os = "macosclassic")), windows))]
pub(crate) mod tokio_tasks;

pub mod fs;

pub use platform::async_pipe;
#[cfg(any(all(unix, not(target_os = "macosclassic")), windows))]
pub(crate) use platform::commands;
pub(crate) use platform::env;
pub use platform::fd;
pub use platform::input;
pub(crate) use platform::network;
pub(crate) use platform::pipes;
pub use platform::poll;
pub use platform::process;
pub use platform::resource;
pub use platform::signal;
pub(crate) use platform::tasks;
pub use platform::terminal;
pub(crate) use platform::users;

pub use platform::PlatformError;
