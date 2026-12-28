//! What an installation has put on the Mac, so that the next one can tell MacBash's own files from those that somebody changed or added.
//!
//! `/usr/lib/macbash/version` has the version, and the word `incomplete` while an installation is going on. `/usr/lib/macbash/installed/NAME`
//! has a line for each file of a package: its stamp, a space and its path in the folder Unix. `MacBash` is the one for what is always there.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

pub const VERSION: &str = "usr/lib/macbash/version";
pub const INSTALLED: &str = "usr/lib/macbash/installed";

/// A file's length and a checksum. Of a large file, a program, it is one of three pieces: reading 60 MB again would double the time.
pub fn stamp(file: &Path) -> std::io::Result<String> {
    const WHOLE: u64 = 256 * 1024;
    const PIECE: u64 = 64 * 1024;
    let mut f = std::fs::File::open(file)?;
    let length = f.metadata()?.len();
    let mut sum = 0xcbf2_9ce4_8422_2325_u64;
    let mut part = vec![0; 32 * 1024];
    let pieces = if length <= WHOLE { vec![(0, length)] } else { vec![(0, PIECE), (length / 2, PIECE), (length - PIECE, PIECE)] };
    for (at, mut left) in pieces {
        f.seek(SeekFrom::Start(at))?;
        while left > 0 {
            let most = usize::try_from(left).map_or(part.len(), |l| l.min(part.len()));
            let n = f.read(&mut part[..most])?;
            if n == 0 {
                break;
            }
            for b in &part[..n] {
                sum = (sum ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3);
            }
            left -= n as u64;
        }
    }
    Ok(format!("{length}-{sum:016x}"))
}

/// The files that were installed, with their stamps. Two packages can have the same file, such as a license, in two versions.
#[derive(Default)]
pub struct Record(HashMap<String, Vec<String>>);

impl Record {
    pub fn add(&mut self, list: &str) {
        for (stamp, path) in list.lines().filter_map(|l| l.split_once(' ')) {
            self.0.entry(path.into()).or_default().push(stamp.into());
        }
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    fn stamps(&self, path: &str) -> &[String] {
        self.0.get(path).map_or(&[], Vec::as_slice)
    }
}

/// What becomes of a file of a package.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Fate {
    /// It takes the place of what is there, which is MacBash's own or nothing.
    Copy,
    /// The same, but what is there is somebody's, and is put aside first.
    Save,
    /// What is there stays, also when that is nothing: somebody has taken the file away.
    Keep,
    /// What is there stays, and the new one goes beside it as NAME.new.
    Beside,
}

/// `now` is the stamp of the file that is there, and `new` that of the package's. `ours` says that the folder has a MacBash of before
/// there were records: what is in the place of one of its files is most likely that file.
pub fn fate(path: &str, record: &Record, now: Option<&str>, new: &str, ours: bool) -> Fate {
    let was = record.stamps(path);
    let known = |s: &str| was.iter().any(|w| w == s);
    let home = path.starts_with("home/");
    if home || path.starts_with("etc/") {
        return match now {
            None if was.is_empty() => Fate::Copy,
            None => Fate::Keep,
            Some(_) if home => Fate::Keep,
            Some(now) if now == new => Fate::Copy,
            Some(now) if known(now) => Fate::Copy,
            Some(_) if was.is_empty() || known(new) => Fate::Keep,
            Some(_) => Fate::Beside,
        };
    }
    match now {
        None => Fate::Copy,
        Some(now) if now == new || known(now) => Fate::Copy,
        Some(_) if ours && record.is_empty() => Fate::Copy,
        Some(_) => Fate::Save,
    }
}

/// The version in the text of the file `version`, and whether that installation was completed.
pub fn version(text: &str) -> Option<(&str, bool)> {
    let mut lines = text.lines();
    let first = lines.next().map(str::trim).filter(|v| !v.is_empty())?;
    Some((first, !lines.any(|l| l.trim() == "incomplete")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fates() {
        let mut r = Record::default();
        r.add("1-a usr/bin/x\n1-b etc/profile\n1-c home/ann/.bashrc\n2-a usr/share/licenses/n\n2-b usr/share/licenses/n\n");
        let f = |path, now, new| fate(path, &r, now, new, true);
        // MacBash's own files: replaced, and saved first when they are not what was installed
        assert_eq!(f("usr/bin/x", Some("1-a"), "9"), Fate::Copy);
        assert_eq!(f("usr/bin/x", Some("mine"), "9"), Fate::Save);
        assert_eq!(f("usr/bin/x", Some("9"), "9"), Fate::Copy);
        assert_eq!(f("usr/bin/x", None, "9"), Fate::Copy);
        // a file of the user's in the place of a new one
        assert_eq!(f("usr/bin/new", Some("mine"), "9"), Fate::Save);
        assert_eq!(f("usr/share/licenses/n", Some("2-a"), "9"), Fate::Copy);
        // settings: a change stays, a file that was taken away stays away
        assert_eq!(f("etc/profile", Some("1-b"), "9"), Fate::Copy);
        assert_eq!(f("etc/profile", Some("mine"), "1-b"), Fate::Keep);
        assert_eq!(f("etc/profile", Some("mine"), "9"), Fate::Beside);
        assert_eq!(f("etc/profile", None, "9"), Fate::Keep);
        assert_eq!(f("etc/new", None, "9"), Fate::Copy);
        assert_eq!(f("etc/new", Some("mine"), "9"), Fate::Keep);
        // a home is the user's
        assert_eq!(f("home/ann/.bashrc", Some("1-c"), "9"), Fate::Keep);
        assert_eq!(f("home/ann/.bashrc", None, "9"), Fate::Keep);
        assert_eq!(f("home/ann/new", None, "9"), Fate::Copy);
    }

    #[test]
    fn without_a_record() {
        let r = Record::default();
        // an installation of before there were records, and a folder Unix that is something else
        assert_eq!(fate("usr/bin/x", &r, Some("?"), "9", true), Fate::Copy);
        assert_eq!(fate("usr/bin/x", &r, Some("?"), "9", false), Fate::Save);
        assert_eq!(fate("etc/profile", &r, Some("?"), "9", true), Fate::Keep);
    }

    #[test]
    fn versions() {
        assert_eq!(version("1.0\n"), Some(("1.0", true)));
        assert_eq!(version("1.1\nincomplete\n"), Some(("1.1", false)));
        assert_eq!(version("\n"), None);
    }

    #[test]
    fn stamps() {
        let file = std::env::temp_dir().join(format!("macbash-stamp-{}", std::process::id()));
        let of = |b: &[u8]| {
            std::fs::write(&file, b).unwrap();
            stamp(&file).unwrap()
        };
        let mut large = vec![7; 1_000_000];
        let (empty, a, b, whole) = (of(b""), of(b"a"), of(b"b"), of(&large));
        assert!(empty.starts_with("0-") && a != b && a.len() == 18);
        large[999_999] = 8;
        assert_ne!(of(&large), whole);
        std::fs::remove_file(&file).unwrap();
    }
}
