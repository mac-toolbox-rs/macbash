//! `sshd setup`: copies MacBash from its disk to the Mac. The window of `Install MacBash` (installer/installer.c) starts it, and
//! sets up keys and the server afterwards with `ssh-keygen` and `sshd install`.
//!
//! FILES has `Unix` (the folder that is "/", docs/layout.md), `Terminal`, `version`, and `Packages/NAME`, each a folder with the layout
//! of `Unix`, and a file `about` for the window. A home in them is `home/mac`, and becomes the user's.
//!
//! What somebody changed or added is not lost (record.rs decides): homes stay, so do settings in `etc`, and what is in the place of
//! one of MacBash's files goes to `/var/backup`.
//!
//! It writes a line for each thing that it does, `@ DONE TOTAL` in kilobytes as it goes on, and `* TEXT` for what the user should know
//! at the end. The last line is `= restart` when a program ran and had to be put aside.

#[cfg(target_os = "macosclassic")]
use std::path::Path;
use std::ffi::OsString;
use std::path::PathBuf;

#[cfg_attr(not(target_os = "macosclassic"), allow(dead_code))]
struct Options {
    files: PathBuf,
    to: PathBuf,
    user: String,
    packages: Vec<String>,
}

fn options(args: &[OsString]) -> Result<Options, String> {
    let (mut files, mut to, mut user, mut packages) = (None, None, None, vec![]);
    let text = |a: &OsString| a.to_string_lossy().into_owned();
    let mut args = args.iter();
    while let Some(a) = args.next() {
        let mut value = || args.next().cloned().ok_or_else(|| format!("{} needs a value", text(a)));
        match &*text(a) {
            "--to" => to = Some(value()?),
            "--user" => user = Some(text(&value()?)),
            "--package" => packages.push(text(&value()?)),
            t if files.is_none() && !t.starts_with('-') => files = Some(a.clone()),
            t => return Err(format!("{t}?")),
        }
    }
    let user = user.ok_or("--user is missing")?;
    if !is_name(&user) {
        return Err(format!("\"{user}\" can't be a user name: small letters, digits, - and _, and a letter first"));
    }
    // Without it, the MacBash that this Mac has.
    let to = to.map(PathBuf::from).or_else(crate::system::unix_root).ok_or("--to is missing, and there is no MacBash on this Mac yet")?;
    let to = std::path::absolute(to).map_err(|e| e.to_string())?;
    let whole = |p: OsString| std::path::absolute(p).map_err(|e| e.to_string());
    Ok(Options { files: whole(files.ok_or("FILES is missing")?)?, to, user, packages })
}

/// As on Unix, and short enough for the name of a Mac's folder. installer.c has the same rule.
fn is_name(name: &str) -> bool {
    name.len() <= 31
        && name.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'))
}

/// The name in the first line of /etc/passwd.
fn owner(passwd: &str) -> Option<&str> {
    passwd.lines().next()?.split_once(':').map(|(name, _)| name).filter(|n| !n.is_empty())
}

/// The file with `user` as the owner: the first line. The others stay.
fn passwd(before: &str, user: &str) -> String {
    let rest: String = before.lines().skip(usize::from(owner(before).is_some())).map(|l| format!("{l}\n")).collect();
    format!("{user}:*:0:0:{user}:/home/{user}:/usr/bin/bash\n{rest}")
}

/// Where a file of a package goes: the home in it is that of `user`.
fn place(at: &str, user: &str) -> String {
    match at.strip_prefix("home/mac") {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("home/{user}{rest}"),
        _ => at.into(),
    }
}

#[cfg(not(target_os = "macosclassic"))]
pub fn run(args: &[OsString]) -> Result<(), String> {
    options(args).and_then(|_| Err("setup is for Mac OS 9".into()))
}

#[cfg(target_os = "macosclassic")]
pub fn run(args: &[OsString]) -> Result<(), String> {
    use crate::install::{asides, make_alias, owner_only, preferences, remove_asides, system_folder, text_of, write};
    use std::fs;
    let o = options(args)?;
    owner_only()?;
    let error = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let to = o.to;      // the window has looked for an installation that is there already
    remove_asides(&to);
    let version = text_of(&o.files.join("version")).trim().to_string();
    let mut record = Record::default();
    for list in fs::read_dir(to.join(record::INSTALLED)).into_iter().flatten().flatten() {
        record.add(&text_of(&list.path()));
    }
    let ours = to.join("usr/lib/macbash/utils").is_file();
    let backup = free_folder(&to, &format!("var/backup/{}", record::version(&text_of(&to.join(record::VERSION))).map_or("before", |v| v.0)));

    let base = o.files.join("Unix");
    let packages: Vec<PathBuf> = o.packages.iter().map(|p| o.files.join("Packages").join(p)).collect();
    let mut work = Work { to: to.clone(), user: o.user.clone(), record, ours, backup, saved: vec![], beside: vec![], list: String::new(), done: 0, total: 0, said: 0 };
    let terminal = o.files.join("Terminal");
    for tree in std::iter::once(&base).chain(&packages).chain([&terminal]) {
        work.total += size(tree).map_err(|e| error(tree, e))?;
    }

    println!("Copying to {}", to.display());
    fs::create_dir_all(&to).map_err(|e| error(&to, e))?;
    let before = text_of(&to.join("etc/passwd"));
    let was = to.join("home").join(owner(&before).unwrap_or("mac"));
    let home = to.join("home").join(&o.user);
    if was != home && was.is_dir() && !home.exists() {
        println!("Your home folder becomes {}", home.display());
        fs::rename(&was, &home).map_err(|e| error(&was, e))?;
    }
    fs::create_dir_all(to.join(record::INSTALLED)).map_err(|e| error(&to, e))?;
    // Until the end: when this is stopped, or the power fails, the next installation knows
    say_version(&to, &format!("{version}\nincomplete\n"))?;
    work.package(&base, "MacBash")?;
    for folder in ["etc", "tmp", "var/log", "usr/local/bin", "usr/local/lib"] {
        let folder = to.join(folder);
        fs::create_dir_all(&folder).map_err(|e| error(&folder, e))?;
    }
    fs::create_dir_all(home.join("bin")).map_err(|e| error(&home, e))?;
    for (package, name) in packages.iter().zip(&o.packages) {
        println!("Copying {name}");
        work.package(package, name)?;
    }
    write(&to.join("etc/passwd"), &passwd(&before, &o.user))?;

    // Terminal is with the other applications. The one from before 2026-12-27 moves there, so that aliases of it still work.
    let applications = system_folder(b"apps")?;
    let ours = |p: &Path| kind(p) == Some(*b"APPLbTrm");
    let mut place = applications.join("Terminal");
    if place.exists() && !ours(&place) {
        place = applications.join("MacBash Terminal");
    }
    println!("Copying Terminal to {}", applications.display());
    let old = to.join("Terminal");
    if ours(&old) && !place.exists() {
        let _ = fs::rename(&old, &place);
    }
    work.file(&terminal, &place)?;
    if ours(&old) && fs::remove_file(&old).is_err() {
        let _ = fs::rename(&old, crate::install::aside(&old));
    }

    // For bash, when it is opened in the Finder (brush-shell's entry.rs).
    make_alias(&place, &to.join("usr/lib/macbash/Terminal"), b"adrpbTrm")?;
    make_alias(&to, &preferences()?.join("Unix Root"), b"fdrpMACS")?;
    crate::system::unix_root_again();
    println!("Terminal opens the text files");
    texts(&to);
    // the other users' homes, which are elsewhere (docs/layout.md)
    for user in fs::read_dir("/home").into_iter().flatten().flatten().filter(|u| u.file_name() != *o.user) {
        texts(&user.path());
    }
    say_version(&to, &format!("{version}\n"))?;
    if !work.saved.is_empty() {
        println!("* {} that you had changed or added {} in {}.", files(work.saved.len()), if work.saved.len() == 1 { "is" } else { "are" }, work.backup.display());
    }
    if !work.beside.is_empty() {
        println!("* Your settings stay. New versions of them: {}.", work.beside.join(", "));
    }
    println!("@ {0} {0}\n= {1}", work.total / 1024, if asides(&to).is_empty() { "done" } else { "restart" });
    Ok(())
}

/// Writes the file with the version, and brings everything that was written before to the disk: Mac OS keeps it in memory for a while.
#[cfg(target_os = "macosclassic")]
fn say_version(to: &Path, text: &str) -> Result<(), String> {
    let file = to.join(record::VERSION);
    crate::install::write(&file, text)?;
    let _ = std::fs::OpenOptions::new().write(true).open(&file).and_then(|f| f.sync_all());
    Ok(())
}

#[cfg(target_os = "macosclassic")]
fn files(n: usize) -> String {
    if n == 1 { "A file".into() } else { format!("{n} files") }
}

/// The folder `name` in `to`, or with a number behind it, so that no backup of before is written over.
#[cfg(target_os = "macosclassic")]
fn free_folder(to: &Path, name: &str) -> PathBuf {
    let first = to.join(name);
    if !first.exists() {
        return first;
    }
    (2..).map(|n| to.join(format!("{name}-{n}"))).find(|p| !p.exists()).unwrap_or(first)
}

/// A file's type and creator.
#[cfg(target_os = "macosclassic")]
fn kind(file: &Path) -> Option<[u8; 8]> {
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn mac_get_finder_info(path: *const libc::c_char, info: *mut [u8; 16]) -> i32;
    }
    let path = std::ffi::CString::new(file.as_os_str().as_bytes()).ok()?;
    let mut info = [0; 16];
    // SAFETY: a path, and the 16 bytes that the call fills.
    (unsafe { mac_get_finder_info(path.as_ptr(), &raw mut info) } == 0).then(|| std::array::from_fn(|i| info[i]))
}

/// Gives the text files in a folder that are SimpleText's or nobody's to Terminal, which opens them in the editor. SimpleText shows a
/// box at the end of each line of a Unix text. What fails is left as it is.
#[cfg(target_os = "macosclassic")]
fn texts(folder: &Path) {
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn mac_get_finder_info(path: *const libc::c_char, info: *mut [u8; 16]) -> i32;
        fn mac_set_finder_info(path: *const libc::c_char, info: *const [u8; 16]) -> i32;
    }
    for item in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = item.path();
        if item.file_type().is_ok_and(|t| t.is_dir()) {
            texts(&path);
        } else if let Ok(name) = std::ffi::CString::new(path.as_os_str().as_bytes()) {
            let mut info = [0; 16];
            // SAFETY: a path, and the 16 bytes that the calls fill and read.
            unsafe {
                if mac_get_finder_info(name.as_ptr(), &raw mut info) == 0
                    && (info.starts_with(b"TEXTttxt") || (info.starts_with(&[0; 8]) && is_text(&path)))
                {
                    info[..8].copy_from_slice(b"TEXTbTrm");
                    mac_set_finder_info(name.as_ptr(), &raw const info);
                }
            }
        }
    }
}

/// Whether a file begins as a text does: it has something, and no zero byte.
#[cfg(target_os = "macosclassic")]
fn is_text(file: &Path) -> bool {
    use std::io::Read;
    let mut start = [0; 4096];
    std::fs::File::open(file).and_then(|mut f| f.read(&mut start)).is_ok_and(|n| n > 0 && !start[..n].contains(&0))
}

/// The bytes in a file or a folder.
#[cfg(target_os = "macosclassic")]
fn size(item: &Path) -> std::io::Result<u64> {
    let about = std::fs::metadata(item)?;
    if !about.is_dir() {
        return Ok(about.len());
    }
    std::fs::read_dir(item)?.map(|i| size(&i?.path())).sum()
}

#[cfg(target_os = "macosclassic")]
use crate::record::{self, Fate, Record};

#[cfg(target_os = "macosclassic")]
struct Work {
    to: PathBuf,
    user: String,
    record: Record,
    ours: bool,
    backup: PathBuf,
    /// The files that went to `backup`, and those that are beside a user's as NAME.new
    saved: Vec<String>,
    beside: Vec<String>,
    /// The record of the package that is being copied
    list: String,
    done: u64,
    total: u64,
    said: u64,
}

#[cfg(target_os = "macosclassic")]
impl Work {
    fn more(&mut self, bytes: u64) {
        self.done += bytes;
        if self.done >= self.said + 256 * 1024 {
            self.said = self.done;
            println!("@ {} {}", self.done / 1024, self.total / 1024);
        }
    }

    /// Copies a package, and records its files.
    fn package(&mut self, from: &Path, name: &str) -> Result<(), String> {
        self.list.clear();
        self.tree(from, "")?;
        crate::install::write(&self.to.join(record::INSTALLED).join(name), &self.list)
    }

    /// Copies one file of a package, if what is there may be replaced. `at` is its place in the folder Unix.
    fn item(&mut self, from: &Path, at: &str) -> Result<(), String> {
        use std::fmt::Write;
        let target = self.to.join(at);
        let error = |e: std::io::Error| format!("{}: {e}", target.display());
        let stamp = |p: &Path| record::stamp(p).map_err(|e| format!("{}: {e}", p.display()));
        let new = stamp(from)?;
        let now = if target.is_file() { Some(stamp(&target)?) } else { None };
        let _ = writeln!(self.list, "{new} {at}");
        match record::fate(at, &self.record, now.as_deref(), &new, self.ours) {
            Fate::Copy => self.file(from, &target),
            Fate::Keep => {
                self.more(size(from).unwrap_or(0));
                Ok(())
            }
            Fate::Save => {
                let place = self.backup.join(at);
                std::fs::create_dir_all(place.parent().unwrap_or(&place)).and_then(|()| std::fs::rename(&target, &place)).map_err(error)?;
                self.saved.push(at.into());
                self.file(from, &target)
            }
            Fate::Beside => {
                self.beside.push(format!("/{at}.new"));
                self.file(from, &self.to.join(format!("{at}.new")))
            }
        }
    }

    /// Copies what is in the folder `from`, whose place in its package is `at` ("" or with a / at its end).
    fn tree(&mut self, from: &Path, at: &str) -> Result<(), String> {
        let error = |e: std::io::Error| format!("{}: {e}", from.display());
        let folder = self.to.join(place(at.trim_end_matches('/'), &self.user));
        std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        for item in std::fs::read_dir(from).map_err(error)? {
            let item = item.map_err(error)?.path();
            let name = format!("{at}{}", item.file_name().unwrap_or_default().to_string_lossy());
            if item.is_dir() {
                self.tree(&item, &format!("{name}/"))?;
                continue;
            }
            if name == "about" {
                self.more(size(&item).unwrap_or(0));
            } else {
                self.item(&item, &place(&name, &self.user))?;
            }
        }
        Ok(())
    }

    fn file(&mut self, from: &Path, to: &Path) -> Result<(), String> {
        const LARGE: u64 = 2 * 1024 * 1024;
        let bytes = size(from).map_err(|e| format!("{}: {e}", from.display()))?;
        if bytes < LARGE {
            crate::install::copy(from, to)?;
            self.more(bytes);
            return Ok(());
        }
        // In parts, so that the bar in the window moves. An empty file with its resource fork and its kind is there first.
        self.large(from, to).map_err(|e| format!("{} to {}: {e}", from.display(), to.display()))
    }

    fn large(&mut self, from: &Path, to: &Path) -> std::io::Result<()> {
        use std::io::{Read, Write};
        use std::os::unix::ffi::OsStrExt;
        unsafe extern "C" {
            fn mac_get_finder_info(path: *const libc::c_char, info: *mut [u8; 16]) -> i32;
            fn mac_set_finder_info(path: *const libc::c_char, info: *const [u8; 16]) -> i32;
        }
        if to.exists() {
            // A program that runs can't be written to, but it can go aside.
            let aside = crate::install::aside(to);
            let _ = std::fs::remove_file(&aside);
            if std::fs::remove_file(to).is_err() {
                std::fs::rename(to, aside)?;
            }
        }
        let mut old = std::fs::File::open(from)?;
        let mut new = std::fs::File::create(to)?;
        let mut part = vec![0; 256 * 1024];
        loop {
            let n = old.read(&mut part)?;
            if n == 0 {
                break;
            }
            new.write_all(&part[..n])?;
            self.more(n as u64);
        }
        drop(new);
        let resources = |p: &Path| p.join("..namedfork/rsrc");
        let fork = std::fs::read(resources(from)).unwrap_or_default();
        if !fork.is_empty() {
            std::fs::OpenOptions::new().write(true).open(resources(to))?.write_all(&fork)?;
        }
        let path = |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes()).unwrap_or_default();
        let mut info = [0; 16];
        // SAFETY: paths, and the 16 bytes that the calls fill and read.
        let done = unsafe { mac_get_finder_info(path(from).as_ptr(), &raw mut info) == 0 && mac_set_finder_info(path(to).as_ptr(), &raw const info) == 0 };
        if done { Ok(()) } else { Err(std::io::Error::last_os_error()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        for good in ["sam", "_a", "a-b_9", "a234567890123456789012345678901"] {
            assert!(is_name(good), "{good}");
        }
        for bad in ["", "Sam", "9a", "-a", "a b", "a/b", "a:b", "é", "a2345678901234567890123456789012"] {
            assert!(!is_name(bad), "{bad}");
        }
    }

    #[test]
    fn owners() {
        assert_eq!(owner(""), None);
        assert_eq!(passwd("", "ann"), "ann:*:0:0:ann:/home/ann:/usr/bin/bash\n");
        let two = format!("{}bob:*:1:1::/home/bob:\n", passwd("", "mac"));
        let new = passwd(&two, "ann");
        assert_eq!((owner(&new), new.lines().count(), new.lines().nth(1)), (Some("ann"), 2, Some("bob:*:1:1::/home/bob:")));
        assert_eq!(passwd(&new, "ann"), new);
    }

    #[test]
    fn places() {
        assert_eq!(place("home/mac/window", "ann"), "home/ann/window");
        assert_eq!(place("home/mac", "ann"), "home/ann");
        assert_eq!(place("home/machine", "ann"), "home/machine");
        assert_eq!(place("usr/bin/bash", "ann"), "usr/bin/bash");
    }

    #[test]
    fn words() {
        let words = |t: &str| t.split(' ').map(OsString::from).collect::<Vec<_>>();
        let o = options(&words("--to /A/Unix --user ann --package git --package rust /CD/Files")).unwrap();
        assert_eq!((o.to, o.user.as_str(), o.packages, o.files), ("/A/Unix".into(), "ann", vec!["git".to_string(), "rust".into()], "/CD/Files".into()));
        for bad in ["--to /A --user ann", "--user ann /F", "--to /A /F", "--to /A --user Ann /F", "--to /A --user ann /F /G"] {
            assert!(options(&words(bad)).is_err(), "{bad}");
        }
    }
}
