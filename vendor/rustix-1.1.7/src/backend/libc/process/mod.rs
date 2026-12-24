#[cfg(not(windows))]
pub(crate) mod syscalls;
pub(crate) mod types;
#[cfg(not(any(any(target_os = "espidf", target_os = "macosclassic"), target_os = "vita", target_os = "wasi")))]
pub(crate) mod wait;
