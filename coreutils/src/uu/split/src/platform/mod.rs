// This file is part of the uutils coreutils package.
//
// For the full copyright and license information, please view the LICENSE
// file that was distributed with this source code.

#[cfg(all(unix, not(target_os = "macosclassic")))]
pub use self::unix::{FilterWriter, instantiate_current_writer, paths_refer_to_same_file};

#[cfg(windows)]
pub use self::windows::{instantiate_current_writer, paths_refer_to_same_file};

#[cfg(any(target_os = "wasi", target_os = "macosclassic"))]
pub use self::wasi::{instantiate_current_writer, paths_refer_to_same_file};

#[cfg(any(all(unix, not(target_os = "macosclassic")), windows))]
mod output_file;

#[cfg(all(unix, not(target_os = "macosclassic")))]
mod unix;

#[cfg(windows)]
mod windows;

#[cfg(any(target_os = "wasi", target_os = "macosclassic"))]
mod wasi;

fn open_file_error(filename: &std::ffi::OsStr, e: std::io::Error) -> std::io::Error {
    use uucore::display::Quotable;
    let e = uucore::error::strip_errno(&e);
    std::io::Error::other(format!("{}: {e}", filename.quote()))
}

// todo: add .as_fd for std::io::copy's specialization for --bytes
pub enum Writer {
    File(std::fs::File),
    #[cfg(all(unix, not(target_os = "macosclassic")))]
    Filter(FilterWriter),
}

impl std::io::Write for Writer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Self::File(w) => w.write(buf),
            #[cfg(all(unix, not(target_os = "macosclassic")))]
            Self::Filter(w) => w.write(buf),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Self::File(w) => w.flush(),
            #[cfg(all(unix, not(target_os = "macosclassic")))]
            Self::Filter(w) => w.flush(),
        }
    }
}
