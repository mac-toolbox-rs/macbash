// This file is part of the uutils coreutils package.
//
// For the full copyright and license information, please view the LICENSE
// file that was distributed with this source code.

//! Classic Mac OS backend of `df`: the File Manager knows every volume, and a file's device
//! number is its volume's.

use std::ffi::OsString;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use clap::ArgMatches;
use uucore::error::UResult;
use uucore::fsext::{MountInfo, volume_usage};

use crate::filesystem::{Filesystem, FsError};

/// The File Manager writes its caches by itself.
pub(crate) fn sync() {}

pub(crate) fn filesystem_from_mount(
    _mounts: &[MountInfo],
    mount: &MountInfo,
    file: Option<OsString>,
) -> Result<Filesystem, FsError> {
    let usage = volume_usage(mount).map_err(|error| FsError::StatFailed {
        path: mount.mount_dir.clone(),
        error,
    })?;
    Ok(Filesystem {
        file,
        mount_info: mount.clone(),
        usage,
    })
}

pub(crate) fn filesystem_for_path<P>(
    mounts: &[MountInfo],
    _use_fallback: bool,
    path: P,
) -> Result<Filesystem, FsError>
where
    P: AsRef<Path>,
{
    let path = path.as_ref();
    let device = std::fs::metadata(path).map_err(FsError::InvalidPath)?.dev();
    // "/" is no volume: the startup disk, which is the first, stands for it.
    let mount = mounts
        .iter()
        .find(|mount| mount.dev_id == device.to_string())
        .or_else(|| mounts.first().filter(|_| device == 0))
        .ok_or(FsError::MountMissing)?;
    filesystem_from_mount(mounts, mount, Some(path.as_os_str().to_owned()))
}

pub(crate) fn maybe_unsupported_options(_matches: &ArgMatches) -> Option<UResult<()>> {
    None
}
