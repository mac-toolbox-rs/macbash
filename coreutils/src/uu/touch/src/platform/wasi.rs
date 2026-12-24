// Classic Mac OS: set the times by path with the filetime crate.
use std::path::PathBuf;
use uucore::translate;
use crate::error::TouchError;
pub use filetime::{set_file_times, set_symlink_file_times};
pub fn pathbuf_from_stdout() -> std::result::Result<PathBuf, TouchError> {
    Err(TouchError::UnsupportedPlatformFeature(translate!("touch-error-stdout-unsupported")))
}
