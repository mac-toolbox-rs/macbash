//! Copies of files and folders to and from the other computer, for scp and sftp.
//!
//! A Mac file has a type and often a resource fork, which SFTP does not know. As macOS does, and our SFTP server, they go
//! as a file `._NAME` beside `NAME` (see `double`). So whole programs come through between two Macs, and also there and back
//! over another computer. With COPYFILE_DISABLE set, which macOS knows too, only the data is copied.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs::{self, File, FileTimes, OpenOptions, Permissions};
use std::io::{self, IsTerminal, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

use crate::protocol::{AHEAD, Attributes, Fault, PART, Result, Sftp};
use crate::{double, terminal};

/// Folders in folders in folders: a loop of links has no end.
const DEEPEST: u32 = 64;

/// What a name of the other computer looks like on the screen
pub fn shown(name: &[u8]) -> String {
    terminal::harmless(&String::from_utf8_lossy(name)).replace(['\n', '\t'], "?")
}

pub fn join(folder: &[u8], name: &[u8]) -> Vec<u8> {
    match folder {
        b"" | b"." => name.to_vec(),
        _ if name.starts_with(b"/") => name.to_vec(),
        _ if folder.ends_with(b"/") => [folder, name].concat(),
        _ => [folder, b"/", name].concat(),
    }
}

/// The last part of a path; nothing for "/", "." and "..", which have no name of their own.
pub fn base(path: &[u8]) -> &[u8] {
    let end = path.iter().rposition(|b| *b != b'/').map_or(0, |i| i + 1);
    match path[..end].rsplit(|b| *b == b'/').next().unwrap_or_default() {
        b"." | b".." => b"",
        name => name,
    }
}

pub fn local(name: &[u8]) -> &OsStr {
    OsStr::from_bytes(name)
}

/// The line that shows how far a copy is.
struct Meter {
    name: String,
    total: Option<u64>,
    done: u64,
    start: Instant,
    last: Option<Instant>,
}

impl Meter {
    fn new(name: &[u8], total: Option<u64>) -> Self {
        Self { name: shown(name), total, done: 0, start: Instant::now(), last: None }
    }

    fn add(&mut self, n: usize) {
        self.done += n as u64;
        if self.last.unwrap_or(self.start).elapsed() >= Duration::from_millis(500) {
            self.last = Some(Instant::now());
            self.line(false);
        }
    }

    fn line(&self, end: bool) {
        let time = self.start.elapsed().as_secs_f64();
        let speed = self.done as f64 / time.max(0.001);
        let clock = |s: f64| format!("{:02}:{:02}", s as u64 / 60, s as u64 % 60);
        let percent = self.total.map_or_else(|| "  -".into(), |t| format!("{:3}", if t == 0 { 100 } else { (self.done * 100 / t).min(100) }));
        let when = match self.total {
            _ if end => format!("{}    ", clock(time)),
            Some(t) => format!("{} ETA", clock(t.saturating_sub(self.done) as f64 / speed.max(1.0))),
            None => "--:-- ETA".into(),
        };
        let numbers = format!(" {percent}% {:>7} {:>7}/s {when}", amount(self.done as f64), amount(speed));
        let room = (terminal::size().0 as usize).saturating_sub(numbers.len() + 1).max(8);
        let name: String = self.name.chars().take(room).collect();
        print!("\r{name:room$}{numbers}{}", if end { "\n" } else { "" });
        let _ = io::stdout().flush();
    }
}

fn amount(n: f64) -> String {
    match n {
        n if n < 10_240.0 => format!("{n:.0}B"),
        n if n < 10_240.0 * 1024.0 => format!("{:.0}KB", n / 1024.0),
        n => format!("{:.1}MB", n / 1_048_576.0),
    }
}

/// How the files are copied
pub struct Copier {
    pub recursive: bool,
    /// Keep the dates and the permissions
    pub preserve: bool,
    pub meter: bool,
    sides: bool,
    /// Something that did not work, but did not end the rest
    pub failed: bool,
    early: double::Early,
}

/// Where the data of a file goes: into it, or into the type and the resource fork of another.
enum Sink {
    File(File),
    Side(double::Writer),
}

impl Sink {
    fn write_at(&mut self, data: &[u8], at: u64) -> io::Result<()> {
        match self {
            Self::File(f) => f.write_all_at(data, at),
            Self::Side(w) => w.write_at(data, at),
        }
    }
}

enum Source {
    File(File),
    Side(double::Reader),
}

impl Source {
    fn read_at(&self, to: &mut [u8], at: u64) -> io::Result<usize> {
        let mut have = 0;
        while have < to.len() {
            let more = &mut to[have..];
            let got = match self {
                Self::File(f) => f.read_at(more, at + have as u64),
                Self::Side(r) => r.read_at(more, at + have as u64),
            };
            match got {
                Ok(0) => break,
                Ok(n) => have += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(have)
    }
}

fn set_times(path: &Path, (read, changed): (u32, u32)) -> io::Result<()> {
    let at = |t: u32| UNIX_EPOCH + Duration::from_secs(t.into());
    File::open(path)?.set_times(FileTimes::new().set_accessed(at(read)).set_modified(at(changed)))
}

impl Copier {
    pub fn new() -> Self {
        Self {
            recursive: false,
            preserve: false,
            meter: io::stdout().is_terminal(),
            sides: std::env::var_os("COPYFILE_DISABLE").is_none(),
            failed: false,
            early: double::Early::default(),
        }
    }

    /// Says what did not work, and goes on, unless the connection is gone.
    pub fn note(&mut self, done: Result<()>) -> Result<()> {
        match done {
            Err(f) if f.is_lost() => Err(f),
            Err(f) => {
                eprintln!("{}", f.text);
                self.failed = true;
                Ok(())
            }
            Ok(()) => Ok(()),
        }
    }

    /// Copies a file or a folder here, as `to`.
    pub fn get(&mut self, sftp: &mut Sftp, from: &[u8], to: &Path) -> Result<()> {
        let about = sftp.look(from).map_err(|f| f.about(&shown(from)))?;
        if about.is_folder() {
            if !self.recursive {
                return Err(Fault::new(format!("{}: a folder; -r copies folders", shown(from))));
            }
            return self.get_folder(sftp, from, to, &about, 0);
        }
        let done = self.get_file(sftp, from, to, &about);
        self.note(done)?;
        // A folder's list has the ._ files, but here they must be asked for.
        let name = base(from);
        if self.sides && !name.starts_with(b"._") {
            let side = [&from[..from.len() - name.len()], b"._", name].concat();
            match sftp.look_at_link(&side) {
                Ok(a) if a.is_file() => self.get_side(sftp, &side, to, &a, true)?,
                Err(f) if f.is_lost() => return Err(f),
                _ => {}
            }
        }
        Ok(())
    }

    fn get_folder(&mut self, sftp: &mut Sftp, from: &[u8], to: &Path, about: &Attributes, depth: u32) -> Result<()> {
        if depth > DEEPEST {
            return Err(Fault::new(format!("{}: too many folders in folders", shown(from))));
        }
        match fs::create_dir(to) {
            Err(_) if to.is_dir() => {}
            r => r.map_err(|e| Fault::from(e).about(&to.display().to_string()))?,
        }
        self.early.forget(to);
        let list = sftp.list(from).map_err(|f| f.about(&shown(from)))?;
        let names: HashSet<Vec<u8>> = list.iter().map(|e| e.name.clone()).collect();
        // A ._ file comes after the one that it is about.
        let (sides, plain): (Vec<_>, Vec<_>) = list.into_iter().partition(|e| self.sides && e.name.strip_prefix(b"._").is_some_and(|n| names.contains(n)));
        for mut e in plain {
            let path = join(from, &e.name);
            let here = to.join(local(&e.name));
            if e.about.is_link() || e.about.mode.is_none() {
                match sftp.look(&path) {
                    Ok(a) => e.about = a,
                    Err(f) => {
                        self.note(Err(f.about(&shown(&path))))?;
                        continue;
                    }
                }
            }
            let done = if e.about.is_folder() {
                self.get_folder(sftp, &path, &here, &e.about, depth + 1)
            } else if e.about.is_file() {
                self.get_file(sftp, &path, &here, &e.about)
            } else {
                Err(Fault::new(format!("{}: neither a file nor a folder", shown(&path))))
            };
            self.note(done)?;
        }
        for e in sides {
            let target = to.join(local(&e.name[2..]));
            self.get_side(sftp, &join(from, &e.name), &target, &e.about, false)?;
        }
        if self.preserve
            && let Some(times) = about.times
        {
            let _ = set_times(to, times);
        }
        Ok(())
    }

    /// Gives `target` the type and the resource fork in a ._ file. One that is something else is a file like any other; `quiet` leaves it.
    fn get_side(&mut self, sftp: &mut Sftp, from: &[u8], target: &Path, about: &Attributes, quiet: bool) -> Result<()> {
        let size = about.size;
        let done = (|| {
            let handle = sftp.open(from, false, None)?;
            sftp.ask_part(&handle, 0, PART)?;
            let first = sftp.part();
            let first = match first {
                Ok((.., data)) => data.unwrap_or_default(),
                Err(f) => {
                    sftp.close(handle)?;
                    return Err(f);
                }
            };
            if !first.starts_with(&[0, 5, 0x16, 7]) {
                sftp.close(handle)?;
                return Ok(false);
            }
            let mut sink = Sink::Side(double::Writer::new(target.into()));
            let done = sink.write_at(&first, 0).map_err(Fault::from).and_then(|()| Self::receive(sftp, &handle, &mut sink, first.len() as u64, size, None));
            sftp.close(handle)?;
            done?;
            if let Sink::Side(w) = sink {
                w.finish(&mut self.early)?;
            }
            Ok(true)
        })()
        .map_err(|f: Fault| f.about(&shown(from)));
        match done {
            Ok(true) => {
                // The fork was written after the file got its date.
                if self.preserve && let Some(times) = about.times {
                    let _ = set_times(target, times);
                }
                Ok(())
            }
            Ok(false) if quiet => Ok(()),
            Ok(false) => {
                let done = self.get_file(sftp, from, &double::side_of(target), about);
                self.note(done)
            }
            Err(f) => self.note(Err(f)),
        }
    }

    fn get_file(&mut self, sftp: &mut Sftp, from: &[u8], to: &Path, about: &Attributes) -> Result<()> {
        let mode = about.mode.map_or(0o644, |m| m & 0o777);
        let handle = sftp.open(from, false, None).map_err(|f| f.about(&shown(from)))?;
        let mut meter = self.meter.then(|| Meter::new(base(from), about.size));
        let done = OpenOptions::new().write(true).create(true).truncate(true).mode(mode | 0o200).open(to)
            .map_err(|e| Fault::from(e).about(&to.display().to_string()))
            .and_then(|f| {
                let mut sink = Sink::File(f);
                Self::receive(sftp, &handle, &mut sink, 0, about.size, meter.as_mut()).map_err(|f| f.about(&shown(from)))
            });
        if !matches!(&done, Err(f) if f.is_lost()) {
            sftp.close(handle)?;
        }
        if let Some(m) = meter {
            m.line(true);
        }
        done?;
        self.early.apply(to)?;
        if self.preserve {
            fs::set_permissions(to, Permissions::from_mode(mode))?;
            if let Some(times) = about.times {
                set_times(to, times)?;
            }
        }
        Ok(())
    }

    /// Reads a file from `at` to its end, several parts at a time. `size` is what the server said, which may be wrong.
    fn receive(sftp: &mut Sftp, handle: &Vec<u8>, to: &mut Sink, mut at: u64, size: Option<u64>, mut meter: Option<&mut Meter>) -> Result<()> {
        let mut end = false;
        let mut failed = None;
        loop {
            // Past the size, one at a time: usually the end.
            while !end && failed.is_none() && sftp.on_the_way() < AHEAD && (sftp.on_the_way() == 0 || size.is_none_or(|s| at < s)) {
                sftp.ask_part(handle, at, PART)?;
                at += PART as u64;
            }
            if sftp.on_the_way() == 0 {
                return failed.map_or(Ok(()), Err);
            }
            match sftp.part() {
                Ok((_, _, None)) => end = true,
                Ok((from, wanted, Some(data))) => {
                    if data.is_empty() {
                        end = true;
                    } else if data.len() < wanted {
                        // The server gives less at a time, or this is the end.
                        sftp.ask_part(handle, from + data.len() as u64, wanted - data.len())?;
                    }
                    if failed.is_none() {
                        failed = to.write_at(&data, from).err().map(Fault::from);
                    }
                    if let Some(m) = &mut meter {
                        m.add(data.len());
                    }
                }
                Err(f) if f.is_lost() => return Err(f),
                Err(f) => failed = failed.or(Some(f)),
            }
        }
    }

    /// Copies a file or a folder there, as `to`.
    pub fn put(&mut self, sftp: &mut Sftp, from: &Path, to: &[u8]) -> Result<()> {
        self.put_at(sftp, from, to, 0)
    }

    fn put_at(&mut self, sftp: &mut Sftp, from: &Path, to: &[u8], depth: u32) -> Result<()> {
        let here = |e: io::Error| Fault::from(e).about(&from.display().to_string());
        let about = fs::metadata(from).map_err(here)?;
        if !about.is_dir() {
            if !about.is_file() {
                return Err(Fault::new(format!("{}: neither a file nor a folder", from.display())));
            }
            return self.put_file(sftp, from, to, &about);
        }
        if !self.recursive {
            return Err(Fault::new(format!("{}: a folder; -r copies folders", from.display())));
        }
        if depth > DEEPEST {
            return Err(Fault::new(format!("{}: too many folders in folders", from.display())));
        }
        if let Err(f) = sftp.make_folder(to) {
            // Most servers do not say that it is there already.
            if f.is_lost() || !sftp.look(to).is_ok_and(|a| a.is_folder()) {
                return Err(f.about(&shown(to)));
            }
        }
        let mut names: Vec<_> = fs::read_dir(from).map_err(here)?.map(|e| e.map(|e| e.file_name())).collect::<io::Result<_>>().map_err(here)?;
        names.sort();
        for name in names {
            let done = self.put_at(sftp, &from.join(&name), &join(to, name.as_bytes()), depth + 1);
            self.note(done)?;
        }
        if self.preserve {
            let done = sftp.set(to, &Attributes { times: Some((about.atime() as u32, about.mtime() as u32)), ..Attributes::default() });
            self.note(done.map_err(|f| f.about(&shown(to))))?;
        }
        Ok(())
    }

    fn put_file(&mut self, sftp: &mut Sftp, from: &Path, to: &[u8], about: &fs::Metadata) -> Result<()> {
        let here = |e: io::Error| Fault::from(e).about(&from.display().to_string());
        let source = Source::File(File::open(from).map_err(here)?);
        let mode = about.mode() & 0o777;
        let times = (about.atime() as u32, about.mtime() as u32);
        let mut meter = self.meter.then(|| Meter::new(from.file_name().unwrap_or_default().as_bytes(), Some(about.len())));
        let done = self.send(sftp, &source, to, mode, times, meter.as_mut());
        if let Some(m) = meter {
            m.line(true);
        }
        done?;
        let name = base(to);
        if self.sides && !name.starts_with(b"._") && double::shown(from).is_some() {
            let side = [&to[..to.len() - name.len()], b"._", name].concat();
            let source = Source::Side(double::Reader::open(from).map_err(here)?);
            self.send(sftp, &source, &side, 0o644, times, None)?;
        }
        Ok(())
    }

    fn send(&self, sftp: &mut Sftp, from: &Source, to: &[u8], mode: u32, times: (u32, u32), mut meter: Option<&mut Meter>) -> Result<()> {
        let handle = sftp.open(to, true, Some(mode)).map_err(|f| f.about(&shown(to)))?;
        let (mut at, mut end, mut failed) = (0u64, false, None);
        let mut data = vec![0; PART];
        loop {
            while !end && failed.is_none() && sftp.on_the_way() < AHEAD {
                match from.read_at(&mut data, at) {
                    Ok(0) => end = true,
                    Ok(n) => {
                        sftp.write_part(&handle, at, &data[..n])?;
                        at += n as u64;
                    }
                    Err(e) => failed = Some(Fault::from(e)),
                }
            }
            if sftp.on_the_way() == 0 {
                break;
            }
            match sftp.written() {
                Ok(n) => {
                    if let Some(m) = &mut meter {
                        m.add(n);
                    }
                }
                Err(f) if f.is_lost() => return Err(f),
                Err(f) => failed = failed.or(Some(f)),
            }
        }
        if failed.is_none() && self.preserve {
            failed = sftp.set_open(&handle, &Attributes { mode: Some(mode), times: Some(times), size: None }).err();
        }
        // A full disk may show only here.
        let closed = sftp.close(handle);
        failed.map_or(closed, Err).map_err(|f| f.about(&shown(to)))
    }
}

/// Whether a name fits a pattern with *, ?, [a-z] and \ before a letter that stands for itself.
pub fn fits(pattern: &[u8], name: &[u8]) -> bool {
    match pattern {
        [] => name.is_empty(),
        [b'*', rest @ ..] => (0..=name.len()).any(|i| fits(rest, &name[i..])),
        [b'?', rest @ ..] => !name.is_empty() && fits(rest, &name[1..]),
        [b'[', rest @ ..] => {
            let Some(end) = rest.iter().skip(1).position(|b| *b == b']').map(|i| i + 1) else {
                return name.first() == Some(&b'[') && fits(rest, &name[1..]);
            };
            let (mut set, not) = match &rest[..end] {
                [b'!' | b'^', set @ ..] if !set.is_empty() => (set, true),
                set => (set, false),
            };
            let Some((&c, after)) = name.split_first() else { return false };
            let mut has = false;
            while let Some((&a, more)) = set.split_first() {
                (has, set) = match more {
                    [b'-', b, more @ ..] => (has || (a..=*b).contains(&c), more),
                    _ => (has || a == c, more),
                };
            }
            has != not && fits(&rest[end + 1..], after)
        }
        [b'\\', c, rest @ ..] | [c, rest @ ..] => name.first() == Some(c) && fits(rest, &name[1..]),
    }
}

fn is_pattern(part: &[u8]) -> bool {
    let mut quoted = false;
    part.iter().any(|b| {
        let special = !quoted && matches!(b, b'*' | b'?' | b'[');
        quoted = !quoted && *b == b'\\';
        special
    })
}

pub fn unquoted(part: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    let mut bytes = part.iter();
    while let Some(&b) = bytes.next() {
        out.push(if b == b'\\' { *bytes.next().unwrap_or(&b) } else { b });
    }
    out
}

/// The paths that fit a pattern. `list` gives the names in a folder. One without *, ? and [ stands for itself.
pub fn expand(pattern: &[u8], list: &mut dyn FnMut(&[u8]) -> Result<Vec<Vec<u8>>>) -> Result<Vec<Vec<u8>>> {
    if !is_pattern(pattern) {
        return Ok(vec![unquoted(pattern)]);
    }
    let mut found = vec![if pattern.starts_with(b"/") { b"/".to_vec() } else { vec![] }];
    for part in pattern.split(|b| *b == b'/').filter(|p| !p.is_empty()) {
        if !is_pattern(part) {
            let part = unquoted(part);
            found.iter_mut().for_each(|f| *f = join(f, &part));
            continue;
        }
        let mut next = vec![];
        for folder in found {
            let names = match list(if folder.is_empty() { b"." } else { &folder }) {
                Err(f) if f.is_lost() => return Err(f),
                names => names.unwrap_or_default(),
            };
            next.extend(names.iter().filter(|n| (part[0] == b'.' || n[0] != b'.') && fits(part, n)).map(|n| join(&folder, n)));
        }
        found = next;
    }
    if found.is_empty() { Err(Fault::new(format!("{}: no such file or folder", shown(pattern)))) } else { Ok(found) }
}

pub fn expand_remote(sftp: &mut Sftp, pattern: &[u8]) -> Result<Vec<Vec<u8>>> {
    match expand(pattern, &mut |folder| Ok(sftp.list(folder)?.into_iter().map(|e| e.name).collect())) {
        // A file may be named "a[1]".
        Err(f) if !f.is_lost() && sftp.look(pattern).is_ok() => Ok(vec![pattern.to_vec()]),
        found => found,
    }
}

pub fn expand_local(pattern: &[u8]) -> Result<Vec<PathBuf>> {
    let found = expand(pattern, &mut |folder| {
        let mut names: Vec<_> = fs::read_dir(local(folder))?.filter_map(|e| Some(e.ok()?.file_name().as_bytes().to_vec())).collect();
        names.sort();
        Ok(names)
    })?;
    Ok(found.iter().map(|f| local(f).into()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns() {
        for (p, n, want) in [
            ("*.txt", "a.txt", true), ("*.txt", "a.txt2", false), ("?", "", false), ("[a-c]x", "bx", true), ("[!a-c]x", "bx", false),
            ("[]]", "]", true), ("[a", "[a", true), ("a\\*", "a*", true), ("a\\*", "ab", false), ("*a*b", "xaxxb", true),
        ] {
            assert_eq!(fits(p.as_bytes(), n.as_bytes()), want, "{p} {n}");
        }
    }

    #[test]
    fn paths() {
        assert_eq!(base(b"/a/b/"), b"b");
        assert_eq!(base(b"/"), b"");
        assert_eq!(base(b"a/.."), b"");
        assert_eq!(join(b"", b"x"), b"x");
        assert_eq!(join(b"/", b"x"), b"/x");
        let mut list = |f: &[u8]| Ok(if f == b"d" { vec![b"a.c".to_vec(), b".b.c".to_vec(), b"e.h".to_vec()] } else { vec![] });
        assert_eq!(expand(b"d/*.c", &mut list).unwrap(), [b"d/a.c".to_vec()]);
        assert_eq!(expand(b"d/a\\*", &mut list).unwrap(), [b"d/a*".to_vec()]);
        assert!(expand(b"d/*.z", &mut list).is_err());
    }
}
