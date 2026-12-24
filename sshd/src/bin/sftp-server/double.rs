//! `._NAME`: the type and the resource fork of the file NAME, as an AppleDouble file.
//!
//! No such file is on the disk. Reading it makes it from NAME, and writing it changes NAME. So
//! a client that copies a folder copies whole Mac files, there and back. macOS makes such files on
//! disks that can't have forks, and its `copyfile` packs and unpacks them (`tools/copy_mac.py`). A `._NAME` that is on the disk
//! is a file like any other.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

const MAGIC: [u8; 8] = [0, 5, 0x16, 7, 0, 2, 0, 0];
const FINDER_INFO: u32 = 9;
const RESOURCE_FORK: u32 = 2;
/// The size of what is before the resource fork: the header, two entries, and the Finder's 32 bytes.
const HEAD: usize = 26 + 2 * 12 + 32;
/// The Finder has looked at the file. When a copy says so, the Finder does not look for its icons.
const INITED: u8 = 1;

/// The file that `path` is about, when it is named `._NAME`.
pub fn target(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?.strip_prefix("._")?;
    (!name.is_empty()).then(|| path.with_file_name(name))
}

pub fn side_of(path: &Path) -> PathBuf {
    let mut name = std::ffi::OsString::from("._");
    name.push(path.file_name().unwrap_or_default());
    path.with_file_name(name)
}

fn fork(path: &Path) -> PathBuf {
    path.join("..namedfork/rsrc")
}

fn fork_size(path: &Path) -> u64 {
    File::open(fork(path)).and_then(|f| f.metadata()).map_or(0, |m| m.len())
}

/// The size of a file's `._NAME` if a folder shows it: only when there is a resource fork.
pub fn shown(path: &Path) -> Option<u64> {
    Some(fork_size(path)).filter(|n| *n > 0).map(|n| n + HEAD as u64)
}

pub struct Reader {
    target: PathBuf,
    head: [u8; HEAD],
    fork: Option<File>,
    size: u64,
}

impl Reader {
    pub fn open(target: &Path) -> io::Result<Self> {
        let info = finder_info(target)?;
        let fork = File::open(fork(target)).ok();
        let length = match &fork {
            Some(f) => f.metadata()?.len(),
            None => 0,
        };
        let mut head = [0; HEAD];
        head[..8].copy_from_slice(&MAGIC);
        head[8..24].copy_from_slice(b"Mac OS X        ");
        head[25] = 2;
        let entries = [FINDER_INFO, HEAD as u32 - 32, 32, RESOURCE_FORK, HEAD as u32, length as u32];
        for (to, n) in head[26..].chunks_exact_mut(4).zip(entries) {
            to.copy_from_slice(&n.to_be_bytes());
        }
        head[HEAD - 32..HEAD - 16].copy_from_slice(&info);
        Ok(Self { target: target.into(), head, fork, size: HEAD as u64 + length })
    }

    pub fn target(&self) -> &Path {
        &self.target
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn read_at(&self, to: &mut [u8], at: u64) -> io::Result<usize> {
        if let Some(rest) = usize::try_from(at).ok().and_then(|at| self.head.get(at..)).filter(|r| !r.is_empty()) {
            let n = rest.len().min(to.len());
            to[..n].copy_from_slice(&rest[..n]);
            return Ok(n);
        }
        match &self.fork {
            Some(f) => f.read_at(to, at - HEAD as u64),
            None => Ok(0),
        }
    }
}

/// Where a part is in the file: its offset and its length.
type Place = (u64, u64);

pub struct Writer {
    target: PathBuf,
    /// The Finder's information and the resource fork, once the first bytes have said it.
    places: Option<(Place, Place)>,
    info: [u8; 16],
    fork: Option<File>,
}

fn word(data: &[u8], at: usize) -> u32 {
    data.get(at..at + 4).map_or(0, |b| u32::from_be_bytes(b.try_into().unwrap()))
}

/// The bytes of `data`, which is at `at` in a file, that are in a part of the file, and where in
/// the part they begin.
fn overlap(data: &[u8], at: u64, (start, length): Place) -> Option<(&[u8], u64)> {
    let from = at.max(start);
    let to = (at + data.len() as u64).min(start + length);
    (from < to).then(|| (&data[(from - at) as usize..(to - at) as usize], from - start))
}

impl Writer {
    pub fn new(target: PathBuf) -> Self {
        Self { target, places: None, info: [0; 16], fork: None }
    }

    /// The first call must be for the beginning, with the list of parts whole. Every client does it so.
    pub fn write_at(&mut self, data: &[u8], at: u64) -> io::Result<()> {
        if self.places.is_none() {
            self.begin(data, at)?;
        }
        let Some((info, fork)) = self.places else { return Ok(()) };
        if let Some((part, from)) = overlap(data, at, (info.0, info.1.min(16))) {
            self.info[from as usize..][..part.len()].copy_from_slice(part);
        }
        if let (Some(f), Some((part, from))) = (&self.fork, overlap(data, at, fork)) {
            f.write_all_at(part, from)?;
        }
        Ok(())
    }

    fn begin(&mut self, data: &[u8], at: u64) -> io::Result<()> {
        let wrong = || io::Error::new(io::ErrorKind::InvalidData, "a ._ file must be AppleDouble, written from its beginning");
        if at != 0 || data.len() < 26 || data[..4] != MAGIC[..4] {
            return Err(wrong());
        }
        let entries = usize::from(data[24]) << 8 | usize::from(data[25]);
        let list = data.get(26..26 + entries * 12).ok_or_else(wrong)?;
        let (mut info, mut fork) = ((0, 0), (0, 0));
        for e in list.chunks_exact(12) {
            let place = (word(e, 4).into(), word(e, 8).into());
            match word(e, 0) {
                FINDER_INFO => info = place,
                RESOURCE_FORK => fork = place,
                _ => {}
            }
        }
        // macOS writes a fork without resources, with this text in it, for a file that has none.
        let blank = b"This resource fork intentionally left blank";
        if fork.1 <= 286 && overlap(data, 0, fork).is_some_and(|(d, _)| d.windows(blank.len()).any(|w| w == blank)) {
            fork.1 = 0;
        }
        if self.target.is_dir() {
            (info.1, fork.1) = (0, 0);
        }
        if fork.1 > 0 {
            OpenOptions::new().create(true).append(true).open(&self.target)?;
            self.fork = Some(OpenOptions::new().write(true).create(true).truncate(true).open(self::fork(&self.target))?);
        }
        self.places = Some((info, fork));
        Ok(())
    }

    pub fn finish(self, early: &mut Early) -> io::Result<()> {
        drop(self.fork);
        if self.info[..8] == [0; 8] {
            return Ok(());
        }
        let mut info = self.info;
        info[8] &= !INITED;
        early.0.insert(self.target.clone(), info);
        if self.target.is_file() { early.apply(&self.target) } else { Ok(()) }
    }
}

/// The types of files that are not there yet: `._NAME` may come before NAME, and says not whether that is
/// a file or a folder.
#[derive(Default)]
pub struct Early(HashMap<PathBuf, [u8; 16]>);

impl Early {
    pub fn apply(&mut self, path: &Path) -> io::Result<()> {
        match self.0.remove(path) {
            Some(info) => set_finder_info(path, &info),
            None => Ok(()),
        }
    }

    pub fn forget(&mut self, path: &Path) {
        self.0.remove(path);
    }
}

/// The type, the creator, the Finder's flags and the place of the icon.
#[cfg(any(target_os = "macosclassic", target_os = "macos"))]
fn finder_info(path: &Path) -> io::Result<[u8; 16]> {
    let path = std::ffi::CString::new(path.as_os_str().as_encoded_bytes())?;
    #[allow(unused_mut, reason = "one of the two systems changes it")]
    let mut info = [0u8; 32];
    // SAFETY: a C string, and room for what the calls write.
    #[cfg(target_os = "macosclassic")]
    if unsafe { mac_get_finder_info(path.as_ptr(), info.as_mut_ptr().cast()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: as above. A file without the attribute has no type.
    #[cfg(target_os = "macos")]
    unsafe {
        libc::getxattr(path.as_ptr(), c"com.apple.FinderInfo".as_ptr(), info.as_mut_ptr().cast(), 32, 0, 0)
    };
    Ok(info[..16].try_into().unwrap())
}

#[cfg(any(target_os = "macosclassic", target_os = "macos"))]
fn set_finder_info(path: &Path, info: &[u8; 16]) -> io::Result<()> {
    let path = std::ffi::CString::new(path.as_os_str().as_encoded_bytes())?;
    let mut all = [0u8; 32];
    all[..16].copy_from_slice(info);
    // SAFETY: a C string, and as many bytes as the calls read.
    let r = unsafe {
        #[cfg(target_os = "macosclassic")]
        { mac_set_finder_info(path.as_ptr(), all.as_ptr().cast()) }
        #[cfg(target_os = "macos")]
        { libc::setxattr(path.as_ptr(), c"com.apple.FinderInfo".as_ptr(), all.as_ptr().cast(), 32, 0, 0) }
    };
    if r != 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

#[cfg(not(any(target_os = "macosclassic", target_os = "macos")))]
fn finder_info(_: &Path) -> io::Result<[u8; 16]> {
    Ok([0; 16])
}

#[cfg(not(any(target_os = "macosclassic", target_os = "macos")))]
fn set_finder_info(_: &Path, _: &[u8; 16]) -> io::Result<()> {
    Ok(())
}

#[cfg(target_os = "macosclassic")]
unsafe extern "C" {
    fn mac_get_finder_info(path: *const libc::c_char, info: *mut std::ffi::c_void) -> i32;
    fn mac_set_finder_info(path: *const libc::c_char, info: *const std::ffi::c_void) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts() {
        assert_eq!(overlap(b"abcdef", 10, (12, 3)), Some((&b"cde"[..], 0)));
        assert_eq!(overlap(b"abcdef", 10, (4, 8)), Some((&b"ab"[..], 6)));
        assert_eq!(overlap(b"abc", 0, (3, 9)), None);
        assert_eq!(target(Path::new("/a/._b")), Some("/a/b".into()));
        assert_eq!(target(Path::new("/a/b")), None);
        assert_eq!(side_of(Path::new("/a/b")), Path::new("/a/._b"));
    }
}
