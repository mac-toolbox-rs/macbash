//! sftp-server: SFTP (version 3, as OpenSSH has it) on standard input and output, for the files of a
//! Mac. The SSH server starts it.
//!
//! A Mac file has a type and often a resource fork, which SFTP does not know. They are the file
//! `._NAME` beside `NAME` (see `double`), as macOS puts them on a disk that cannot have them.

mod double;

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, FileTimes, Metadata, OpenOptions, Permissions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{FileExt, MetadataExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The most bytes in one read or write, and in one packet.
const MOST_DATA: usize = 64 * 1024;
const MOST_PACKET: usize = 256 * 1024;

const EOF: u32 = 1;
const NO_SUCH_FILE: u32 = 2;
const DENIED: u32 = 3;
const FAILURE: u32 = 4;
const BAD_MESSAGE: u32 = 5;
const UNSUPPORTED: u32 = 8;

enum Handle {
    /// Mac OS dates a file when one that wrote to it closes it, so `times` are for after that.
    File { file: File, path: PathBuf, append: bool, times: Option<(u32, u32)> },
    Folder { path: PathBuf, names: std::vec::IntoIter<OsString> },
    Side(double::Reader),
    NewSide(double::Writer),
}

/// What a request gets: the type of the packet and what is in it.
type Reply = Result<(u8, Vec<u8>), Fault>;

struct Fault(u32, String);

impl From<io::Error> for Fault {
    fn from(e: io::Error) -> Self {
        let code = match e.kind() {
            ErrorKind::NotFound => NO_SUCH_FILE,
            ErrorKind::PermissionDenied => DENIED,
            ErrorKind::UnexpectedEof => EOF,
            _ => FAILURE,
        };
        Self(code, e.to_string())
    }
}

/// Reads the parts of a packet.
struct Parts<'a>(&'a [u8]);

impl<'a> Parts<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Fault> {
        let (part, rest) = self.0.split_at_checked(n).ok_or_else(|| Fault(BAD_MESSAGE, "a short packet".into()))?;
        self.0 = rest;
        Ok(part)
    }
    fn u32(&mut self) -> Result<u32, Fault> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, Fault> {
        Ok(u64::from_be_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn string(&mut self) -> Result<&'a [u8], Fault> {
        let n = self.u32()? as usize;
        self.take(n)
    }
    fn path(&mut self) -> Result<PathBuf, Fault> {
        let name = self.string()?;
        Ok(PathBuf::from(OsStr::from_bytes(if name.is_empty() { b"." } else { name })))
    }
    fn attributes(&mut self) -> Result<Attributes, Fault> {
        let flags = self.u32()?;
        let mut a = Attributes::default();
        if flags & 1 != 0 {
            a.size = Some(self.u64()?);
        }
        if flags & 2 != 0 {
            self.take(8)?; // a Mac file has no owner
        }
        if flags & 4 != 0 {
            a.run = Some(self.u32()? & 0o100 != 0); // of the permissions, what makes a script one to run
        }
        if flags & 8 != 0 {
            a.times = Some((self.u32()?, self.u32()?));
        }
        Ok(a)
    }
}

#[derive(Default)]
struct Attributes {
    size: Option<u64>,
    run: Option<bool>,
    /// When it was last read and last changed.
    times: Option<(u32, u32)>,
}

impl Attributes {
    fn set(&self, file: &File) -> io::Result<()> {
        if let Some(n) = self.size {
            file.set_len(n)?;
        }
        if let Some(run) = self.run {
            let mode = file.metadata()?.permissions().mode();
            if (mode & 0o111 != 0) != run {
                file.set_permissions(Permissions::from_mode(if run { mode | 0o111 } else { mode & !0o111 }))?;
            }
        }
        if let Some((read, changed)) = self.times {
            let at = |t: u32| UNIX_EPOCH + Duration::from_secs(t.into());
            file.set_times(FileTimes::new().set_accessed(at(read)).set_modified(at(changed)))?;
        }
        Ok(())
    }
}

fn put_string(out: &mut Vec<u8>, s: &[u8]) {
    out.extend((s.len() as u32).to_be_bytes());
    out.extend(s);
}

/// The attributes of a file, for a reply. `size` is for a file `._NAME`: NAME's, but its own size.
fn put_attributes(out: &mut Vec<u8>, m: &Metadata, size: Option<u64>) {
    out.extend(13u32.to_be_bytes());
    out.extend(size.unwrap_or(m.len()).to_be_bytes());
    for n in [m.mode(), m.atime() as u32, m.mtime() as u32] {
        out.extend(n.to_be_bytes());
    }
}

/// The line that `ls -l` in a client shows.
fn long_name(m: &Metadata, size: Option<u64>, name: &[u8]) -> Vec<u8> {
    let kind = if m.is_dir() { 'd' } else if m.is_symlink() { 'l' } else { '-' };
    let mode: String = (0..9).map(|i| if m.mode() >> (8 - i) & 1 != 0 { ['r', 'w', 'x'][i % 3] } else { '-' }).collect();
    let mut line = format!("{kind}{mode} {:4} mac      mac      {:8} {} ", m.nlink(), size.unwrap_or(m.len()), date(m.mtime())).into_bytes();
    line.extend(name);
    line
}

/// "Dec 23 21:56", or with the year when that is not this half year.
fn date(time: i64) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (days, seconds) = (time.div_euclid(86400), time.rem_euclid(86400));
    // The days since 1 March of the year 0, in years that begin in March.
    let z = days + 719_468;
    let (era, of_era) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let year = (of_era - of_era / 1460 + of_era / 36524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 2 } else { month - 10 };
    let year = year + era * 400 + i64::from(month < 2);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let name = MONTHS[month as usize];
    if (time - now).abs() < 182 * 86400 {
        format!("{name} {day:2} {:02}:{:02}", seconds / 3600, seconds / 60 % 60)
    } else {
        format!("{name} {day:2}  {year}")
    }
}

/// The whole path, without "." and "..". The file need not be there.
fn whole(path: &Path) -> io::Result<PathBuf> {
    let mut out = PathBuf::from("/");
    for part in std::env::current_dir()?.join(path).components() {
        match part {
            Component::Normal(name) => out.push(name),
            Component::ParentDir => {
                out.pop();
            }
            _ => {}
        }
    }
    Ok(out)
}

/// Metadata of a file, and the size of a `._NAME` that only this server shows.
fn look(path: &Path, follow: bool) -> io::Result<(Metadata, Option<u64>)> {
    let found = if follow { fs::metadata(path) } else { fs::symlink_metadata(path) };
    if let Err(e) = &found
        && e.kind() == ErrorKind::NotFound
        && let Some(target) = double::target(path)
        && let Ok(m) = fs::metadata(&target)
        && m.is_file()
    {
        let size = double::Reader::open(&target)?.size();
        return Ok((m, Some(size)));
    }
    Ok((found?, None))
}

#[derive(Default)]
struct Server {
    handles: HashMap<u32, Handle>,
    next: u32,
    /// Types that came before their files.
    early: double::Early,
}

impl Server {
    fn give(&mut self, handle: Handle) -> Reply {
        let n = self.next;
        self.next = n.wrapping_add(1);
        self.handles.insert(n, handle);
        let mut out = vec![];
        put_string(&mut out, &n.to_be_bytes());
        Ok((102, out))
    }

    fn handle(&mut self, p: &mut Parts) -> Result<&mut Handle, Fault> {
        p.string()?.try_into().ok()
            .and_then(|n| self.handles.get_mut(&u32::from_be_bytes(n)))
            .ok_or_else(|| Fault(FAILURE, "no such handle".into()))
    }

    fn open(&mut self, p: &mut Parts) -> Reply {
        let path = p.path()?;
        let flags = p.u32()?;
        let has = |bit: u32| flags & bit != 0;
        if let Some(target) = double::target(&path)
            && fs::symlink_metadata(&path).is_err()
        {
            if has(2) {
                return self.give(Handle::NewSide(double::Writer::new(target)));
            }
            return self.give(Handle::Side(double::Reader::open(&target)?));
        }
        let append = has(4);
        let file = OpenOptions::new()
            .read(has(1) || !has(2)).write(has(2) && !append).append(append)
            .create(has(8) && has(2)).truncate(has(16) && has(2) && !append).create_new(has(32) && has(8) && has(2))
            .open(&path)?;
        if file.metadata()?.is_dir() {
            return Err(Fault(FAILURE, "a folder".into()));
        }
        if has(2) {
            self.early.apply(&path)?;
        }
        if has(2) && has(8) {
            Attributes { run: p.attributes()?.run, ..Attributes::default() }.set(&file)?;
        }
        self.give(Handle::File { file, path, append, times: None })
    }

    fn read(&mut self, p: &mut Parts) -> Reply {
        let handle = self.handle(p)?;
        let (at, n) = (p.u64()?, p.u32()? as usize);
        let mut data = vec![0; 4 + n.min(MOST_DATA)];
        let mut have = 4;
        while have < data.len() {
            let more = &mut data[have..];
            let at = at + have as u64 - 4;
            let got = match handle {
                Handle::File { file, .. } => file.read_at(more, at),
                Handle::Side(side) => side.read_at(more, at),
                _ => return Err(Fault(FAILURE, "not open for reading".into())),
            };
            match got {
                Ok(0) => break,
                Ok(n) => have += n,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e.into()),
            }
        }
        if have == 4 && n > 0 {
            return Err(Fault(EOF, "the end".into()));
        }
        data.truncate(have);
        data[..4].copy_from_slice(&(have as u32 - 4).to_be_bytes());
        Ok((103, data))
    }

    fn write(&mut self, p: &mut Parts) -> Result<(), Fault> {
        let handle = self.handle(p)?;
        let (at, data) = (p.u64()?, p.string()?);
        match handle {
            Handle::File { file, append: true, .. } => file.write_all(data)?,
            Handle::File { file, .. } => file.write_all_at(data, at)?,
            Handle::NewSide(side) => side.write_at(data, at)?,
            _ => return Err(Fault(FAILURE, "not open for writing".into())),
        }
        Ok(())
    }

    fn close(&mut self, p: &mut Parts) -> Result<(), Fault> {
        let n = p.string()?.try_into().ok().map(u32::from_be_bytes);
        match n.and_then(|n| self.handles.remove(&n)) {
            Some(Handle::NewSide(side)) => Ok(side.finish(&mut self.early)?),
            Some(Handle::File { file, path, times: times @ Some(_), .. }) => {
                drop(file);
                Ok(Attributes { times, ..Attributes::default() }.set(&File::open(path)?)?)
            }
            Some(_) => Ok(()),
            None => Err(Fault(FAILURE, "no such handle".into())),
        }
    }

    /// The next names in a folder, about a packet of 32 KB.
    fn names(&mut self, p: &mut Parts) -> Reply {
        let Handle::Folder { path, names } = self.handle(p)? else {
            return Err(Fault(FAILURE, "not a folder".into()));
        };
        let (mut out, mut count) = (vec![0; 4], 0u32);
        let mut add = |name: &[u8], m: &Metadata, size| {
            put_string(&mut out, name);
            put_string(&mut out, &long_name(m, size, name));
            put_attributes(&mut out, m, size);
            count += 1;
            out.len()
        };
        for name in names {
            let full = path.join(&name);
            // One that went away meanwhile, or that can't be looked at, is not shown.
            let Ok(m) = fs::symlink_metadata(&full) else { continue };
            let mut length = add(name.as_bytes(), &m, None);
            if m.is_file()
                && let Some(size) = double::shown(&full)
            {
                let side = double::side_of(&full);
                if fs::symlink_metadata(&side).is_err()
                    && let Some(name) = side.file_name()
                {
                    length = add(name.as_bytes(), &m, Some(size));
                }
            }
            if length > 32 * 1024 {
                break;
            }
        }
        if count == 0 {
            return Err(Fault(EOF, "the end".into()));
        }
        out[..4].copy_from_slice(&count.to_be_bytes());
        Ok((104, out))
    }

    fn set(&mut self, path: &Path, a: &Attributes) -> Result<(), Fault> {
        if fs::symlink_metadata(path).is_err() && double::target(path).is_some() {
            return Ok(());
        }
        if fs::metadata(path)?.is_file() && (a.size.is_some() || a.times.is_some() || a.run.is_some()) {
            a.set(&OpenOptions::new().write(true).open(path)?)?;
        }
        Ok(())
    }

    fn remove(&mut self, path: &Path) -> Result<(), Fault> {
        match fs::remove_file(path) {
            // It goes with its file.
            Err(e) if e.kind() == ErrorKind::NotFound && double::target(path).is_some() => Ok(()),
            r => Ok(r?),
        }
    }

    fn rename(&mut self, p: &mut Parts, replace: bool) -> Result<(), Fault> {
        let (from, to) = (p.path()?, p.path()?);
        if fs::symlink_metadata(&from).is_err() && double::target(&from).is_some() {
            return Ok(());
        }
        if !replace && fs::symlink_metadata(&to).is_ok() {
            return Err(Fault(FAILURE, "a file has that name".into()));
        }
        Ok(fs::rename(from, to)?)
    }

    fn answer(&mut self, kind: u8, p: &mut Parts) -> Reply {
        let attributes = |(m, size): (Metadata, Option<u64>)| {
            let mut out = vec![];
            put_attributes(&mut out, &m, size);
            Ok((105, out))
        };
        let one_name = |name: &[u8]| {
            let mut out = 1u32.to_be_bytes().to_vec();
            put_string(&mut out, name);
            put_string(&mut out, name);
            out.extend([0; 4]);
            Ok((104, out))
        };
        match kind {
            3 => return self.open(p),
            4 => self.close(p)?,
            5 => return self.read(p),
            6 => self.write(p)?,
            7 => return attributes(look(&p.path()?, false)?),
            17 => return attributes(look(&p.path()?, true)?),
            8 => {
                let found = match self.handle(p)? {
                    Handle::File { file, .. } => (file.metadata()?, None),
                    Handle::Folder { path, .. } => (fs::metadata(path)?, None),
                    Handle::Side(side) => (fs::metadata(side.target())?, Some(side.size())),
                    Handle::NewSide(_) => return Err(Fault(UNSUPPORTED, "it is not written yet".into())),
                };
                return attributes(found);
            }
            9 => {
                let path = p.path()?;
                let a = p.attributes()?;
                self.set(&path, &a)?;
            }
            10 => {
                let handle = self.handle(p)?;
                let a = p.attributes()?;
                if let Handle::File { file, times, .. } = handle {
                    a.set(file)?;
                    *times = a.times.or(*times);
                }
            }
            11 => {
                let path = p.path()?;
                let mut names = vec![];
                for e in fs::read_dir(&path)? {
                    names.push(e?.file_name());
                }
                return self.give(Handle::Folder { path, names: names.into_iter() });
            }
            12 => return self.names(p),
            13 => self.remove(&p.path()?)?,
            14 => {
                let path = p.path()?;
                fs::create_dir(&path)?;
                self.early.forget(&path);
            }
            15 => fs::remove_dir(p.path()?)?,
            16 => return one_name(whole(&p.path()?)?.as_os_str().as_bytes()),
            18 => self.rename(p, false)?,
            19 => return one_name(fs::read_link(p.path()?)?.into_os_string().into_vec().as_slice()),
            20 => {
                // OpenSSH has the two the other way round than the draft says, and so has everybody.
                let (to, link) = (p.path()?, p.path()?);
                std::os::unix::fs::symlink(to, link)?;
            }
            200 => match p.string()? {
                b"posix-rename@openssh.com" => self.rename(p, true)?,
                b"fsync@openssh.com" => {
                    if let Handle::File { file, .. } = self.handle(p)? {
                        file.sync_all()?;
                    }
                }
                b"limits@openssh.com" => {
                    let limits = [MOST_PACKET, MOST_DATA, MOST_DATA, 0];
                    return Ok((201, limits.iter().flat_map(|n| (*n as u64).to_be_bytes()).collect()));
                }
                _ => return Err(Fault(UNSUPPORTED, "not known here".into())),
            },
            _ => return Err(Fault(UNSUPPORTED, "not known here".into())),
        }
        Err(Fault(0, String::new()))
    }
}

/// Reads one packet. `None` is the end.
fn packet(from: &mut impl Read, data: &mut Vec<u8>) -> io::Result<Option<u8>> {
    let mut head = [0; 5];
    match from.read_exact(&mut head) {
        Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Ok(None),
        r => r?,
    }
    let n = u32::from_be_bytes(head[..4].try_into().unwrap()) as usize;
    if n == 0 || n > MOST_PACKET {
        return Err(io::Error::other("a packet of a wrong size"));
    }
    data.resize(n - 1, 0);
    from.read_exact(data)?;
    Ok(Some(head[4]))
}

fn send(to: &mut impl Write, kind: u8, id: &[u8], body: &[u8]) -> io::Result<()> {
    let mut out = Vec::with_capacity(5 + id.len() + body.len());
    out.extend(((1 + id.len() + body.len()) as u32).to_be_bytes());
    out.push(kind);
    out.extend(id);
    out.extend(body);
    to.write_all(&out)
}

fn main() -> io::Result<()> {
    let mut input = io::BufReader::with_capacity(MOST_DATA, io::stdin().lock());
    // Not `stdout()`, which looks for lines.
    let output = std::os::fd::AsFd::as_fd(&io::stdout()).try_clone_to_owned()?;
    let mut output = io::BufWriter::with_capacity(MOST_DATA, File::from(output));
    let mut server = Server::default();
    let mut data = vec![];
    while let Some(kind) = packet(&mut input, &mut data)? {
        if kind == 1 {
            let mut body = 3u32.to_be_bytes().to_vec();
            for name in ["posix-rename@openssh.com", "fsync@openssh.com", "limits@openssh.com"] {
                put_string(&mut body, name.as_bytes());
                put_string(&mut body, b"1");
            }
            send(&mut output, 2, &[], &body)?;
        } else {
            let Some((id, rest)) = data.split_at_checked(4) else { break };
            match server.answer(kind, &mut Parts(rest)) {
                Ok((kind, body)) => send(&mut output, kind, id, &body)?,
                Err(Fault(code, text)) => {
                    let mut body = code.to_be_bytes().to_vec();
                    put_string(&mut body, text.as_bytes());
                    put_string(&mut body, b"en");
                    send(&mut output, 101, id, &body)?;
                }
            }
        }
        // The client may wait for this before it sends more.
        if input.buffer().is_empty() {
            output.flush()?;
        }
    }
    output.flush()
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates() {
        assert_eq!(super::date(951_782_400), "Feb 29  2000");
        assert_eq!(super::date(-1), "Dec 31  1969");
        assert_eq!(super::date(946_684_800), "Jan  1  2000");
    }
}
