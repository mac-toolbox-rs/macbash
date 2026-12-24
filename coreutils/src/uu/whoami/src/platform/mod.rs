// This file is part of the uutils coreutils package.
//
// For the full copyright and license information, please view the LICENSE
// file that was distributed with this source code.

// spell-checker:ignore (ToDO) getusername

#[cfg(all(unix, not(target_os = "macosclassic")))]
pub use self::unix::get_username;

#[cfg(windows)]
pub use self::windows::get_username;

#[cfg(all(unix, not(target_os = "macosclassic")))]
mod unix;

#[cfg(windows)]
mod windows;
