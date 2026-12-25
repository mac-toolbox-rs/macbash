//! SFTP, version 3: the requests of a client over a connection.

use std::collections::VecDeque;

use crate::link::Link;

pub const EOF: u32 = 1;
const NO_SUCH_FILE: u32 = 2;
/// The connection is gone, or what came over it makes no sense. Every other fault is about one request.
const LOST: u32 = u32::MAX;

/// The bytes in one read or write, which every server takes, and how many of them are on their way at once.
pub const PART: usize = 32 * 1024;
pub const AHEAD: usize = 8;
const MOST_PACKET: usize = 512 * 1024;

#[derive(Debug)]
pub struct Fault {
    code: u32,
    pub text: String,
}

impl Fault {
    pub fn new(text: impl Into<String>) -> Self {
        Self { code: 4, text: text.into() }
    }
    fn lost(text: impl Into<String>) -> Self {
        Self { code: LOST, text: text.into() }
    }
    /// For a connection that went away
    pub fn gone(text: impl Into<String>) -> Self {
        Self::lost(text)
    }
    pub const fn is_lost(&self) -> bool {
        self.code == LOST
    }
    pub const fn is_end(&self) -> bool {
        self.code == EOF
    }
    /// Says what it was about, unless the connection is gone.
    pub fn about(self, name: &str) -> Self {
        if self.is_lost() { self } else { Self { text: format!("{name}: {}", self.text), ..self } }
    }
}

impl From<std::io::Error> for Fault {
    fn from(e: std::io::Error) -> Self {
        Self::new(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Fault>;

/// What a server says about a file. It may leave out any of it.
#[derive(Clone, Copy, Default, Debug)]
pub struct Attributes {
    pub size: Option<u64>,
    pub mode: Option<u32>,
    /// When it was last read and last changed
    pub times: Option<(u32, u32)>,
}

impl Attributes {
    fn is(&self, kind: u32) -> bool {
        self.mode.is_some_and(|m| m & 0o170_000 == kind)
    }
    pub fn is_folder(&self) -> bool {
        self.is(0o040_000)
    }
    pub fn is_link(&self) -> bool {
        self.is(0o120_000)
    }
    /// A server that does not say is taken to mean a file.
    pub fn is_file(&self) -> bool {
        self.is(0o100_000) || self.mode.is_none_or(|m| m & 0o170_000 == 0)
    }

    fn put(&self, out: &mut Vec<u8>) {
        let flags = u32::from(self.size.is_some()) | u32::from(self.mode.is_some()) << 2 | u32::from(self.times.is_some()) << 3;
        put(out, flags);
        if let Some(n) = self.size {
            out.extend(n.to_be_bytes());
        }
        if let Some(m) = self.mode {
            put(out, m);
        }
        if let Some((read, changed)) = self.times {
            put(out, read);
            put(out, changed);
        }
    }
}

/// A name in a folder
pub struct Entry {
    pub name: Vec<u8>,
    /// The server's line for "ls -l"
    pub line: Vec<u8>,
    pub about: Attributes,
}

/// Reads the parts of a packet.
struct Parts<'a>(&'a [u8]);

impl<'a> Parts<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (part, rest) = self.0.split_at_checked(n).ok_or_else(|| Fault::lost("the other computer sent a packet that is too short"))?;
        self.0 = rest;
        Ok(part)
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn string(&mut self) -> Result<&'a [u8]> {
        let n = self.u32()? as usize;
        self.take(n)
    }
    fn attributes(&mut self) -> Result<Attributes> {
        let flags = self.u32()?;
        let mut a = Attributes::default();
        if flags & 1 != 0 {
            a.size = Some(u64::from_be_bytes(self.take(8)?.try_into().unwrap()));
        }
        if flags & 2 != 0 {
            self.take(8)?; // the owner's numbers mean nothing here
        }
        if flags & 4 != 0 {
            a.mode = Some(self.u32()?);
        }
        if flags & 8 != 0 {
            a.times = Some((self.u32()?, self.u32()?));
        }
        if flags & 0x8000_0000 != 0 {
            for _ in 0..self.u32()? {
                (self.string()?, self.string()?);
            }
        }
        Ok(a)
    }
}

fn put(out: &mut Vec<u8>, n: u32) {
    out.extend(n.to_be_bytes());
}

fn put_string(out: &mut Vec<u8>, s: &[u8]) {
    put(out, s.len() as u32);
    out.extend(s);
}

pub struct Sftp {
    pub link: Link,
    next: u32,
    replaces: bool,
    /// Requests whose answers have not come, with what they were for
    waiting: VecDeque<(u32, u64, usize)>,
}

pub type Handle = Vec<u8>;

impl Sftp {
    pub fn new(link: Link) -> std::result::Result<Self, String> {
        let mut s = Self { link, next: 0, replaces: false, waiting: VecDeque::new() };
        s.link.input.extend([0, 0, 0, 5, 1, 0, 0, 0, 3]);
        let (kind, body) = s.packet().map_err(|f| f.text)?;
        let mut p = Parts(&body);
        if kind != 2 || p.u32().map_err(|f| f.text)? < 3 {
            return Err("the other computer has another kind of SFTP".into());
        }
        while let (Ok(name), Ok(_)) = (p.string(), p.string()) {
            s.replaces |= name == b"posix-rename@openssh.com";
        }
        Ok(s)
    }

    /// Lets the connection go on. What the other computer says on its standard error is shown.
    fn turn(&mut self) -> Result<()> {
        self.link.turn([(0, 0); 3]).map_err(Fault::lost)?;
        self.show_errors();
        if self.link.is_over() || self.link.is_closed() && self.link.out.is_empty() {
            return Err(Fault::lost("the connection was closed"));
        }
        Ok(())
    }

    pub fn show_errors(&mut self) {
        if !self.link.err.is_empty() {
            eprint!("{}", crate::terminal::harmless(&String::from_utf8_lossy(&self.link.err)));
            self.link.err.clear();
        }
    }

    fn packet(&mut self) -> Result<(u8, Vec<u8>)> {
        while self.link.out.len() < 5 {
            self.turn()?;
        }
        let n = u32::from_be_bytes(self.link.out[..4].try_into().unwrap()) as usize;
        if n == 0 || n > MOST_PACKET {
            // Usually what a login script of the other computer prints
            let text = String::from_utf8_lossy(&self.link.out[..self.link.out.len().min(200)]).into_owned();
            return Err(Fault::lost(format!("the other computer sent something that is not SFTP: {}", crate::terminal::harmless(&text))));
        }
        let kind = self.link.out[4];
        self.link.out.drain(..5);
        let mut body = Vec::with_capacity(n - 1);
        loop {
            let more = (n - 1 - body.len()).min(self.link.out.len());
            body.extend(self.link.out.drain(..more));
            if body.len() == n - 1 {
                return Ok((kind, body));
            }
            self.turn()?;
        }
    }

    /// Sends a request, and gives its number.
    fn send(&mut self, kind: u8, body: &[&[u8]]) -> Result<u32> {
        // No more than this waits in memory.
        while self.link.input.len() > 2 * PART {
            self.turn()?;
        }
        let id = self.next;
        self.next = id.wrapping_add(1);
        let input = &mut self.link.input;
        put(input, 5 + body.iter().map(|b| b.len()).sum::<usize>() as u32);
        input.push(kind);
        put(input, id);
        body.iter().for_each(|b| input.extend(*b));
        Ok(id)
    }

    fn reply(&mut self) -> Result<(u8, u32, Vec<u8>)> {
        let (kind, mut body) = self.packet()?;
        let id = Parts(&body).u32()?;
        body.drain(..4);
        if kind == 101 {
            let mut p = Parts(&body);
            let code = p.u32()?;
            // A message is not always there, and it says less than ours.
            let text = match (code, p.string().unwrap_or_default()) {
                (NO_SUCH_FILE, _) => "no such file or folder".into(),
                (3, _) => "permission denied".into(),
                (8, _) => "the other computer can't do that".into(),
                (_, b"") => "the other computer refused".into(),
                (_, t) => crate::terminal::harmless(&String::from_utf8_lossy(t)),
            };
            let mut out = code.to_be_bytes().to_vec();
            out.extend(text.as_bytes());
            body = out;
        }
        Ok((kind, id, body))
    }

    fn status(body: &[u8]) -> Result<()> {
        match u32::from_be_bytes(body[..4].try_into().unwrap()) {
            0 => Ok(()),
            code => Err(Fault { code, text: String::from_utf8_lossy(&body[4..]).into_owned() }),
        }
    }

    /// One request and its answer, which must be of the type `want`.
    fn call(&mut self, kind: u8, want: u8, body: &[&[u8]]) -> Result<Vec<u8>> {
        let id = self.send(kind, body)?;
        let (got, its, body) = self.reply()?;
        if its != id {
            return Err(Fault::lost("the other computer answered something else"));
        }
        if got == 101 {
            Self::status(&body)?;
        }
        if got == want { Ok(body) } else { Err(Fault::lost("the other computer gave a wrong answer")) }
    }

    fn call_path(&mut self, kind: u8, want: u8, path: &[u8], rest: &[u8]) -> Result<Vec<u8>> {
        self.call(kind, want, &[&(path.len() as u32).to_be_bytes(), path, rest])
    }

    /// The whole path of a file
    pub fn whole(&mut self, path: &[u8]) -> Result<Vec<u8>> {
        let body = self.call_path(16, 104, path, &[])?;
        let mut p = Parts(&body);
        p.u32()?;
        Ok(p.string()?.to_vec())
    }

    pub fn look(&mut self, path: &[u8]) -> Result<Attributes> {
        let body = self.call_path(17, 105, path, &[])?;
        Parts(&body).attributes()
    }

    /// As `look`, but of a link itself
    pub fn look_at_link(&mut self, path: &[u8]) -> Result<Attributes> {
        let body = self.call_path(7, 105, path, &[])?;
        Parts(&body).attributes()
    }

    pub fn set(&mut self, path: &[u8], a: &Attributes) -> Result<()> {
        let mut rest = vec![];
        a.put(&mut rest);
        self.call_path(9, 101, path, &rest).map(drop)
    }

    pub fn make_folder(&mut self, path: &[u8]) -> Result<()> {
        self.call_path(14, 101, path, &[0; 4]).map(drop)
    }

    pub fn remove_folder(&mut self, path: &[u8]) -> Result<()> {
        self.call_path(15, 101, path, &[]).map(drop)
    }

    pub fn remove(&mut self, path: &[u8]) -> Result<()> {
        self.call_path(13, 101, path, &[]).map(drop)
    }

    pub fn rename(&mut self, from: &[u8], to: &[u8]) -> Result<()> {
        let mut rest = vec![];
        if self.replaces {
            for s in [&b"posix-rename@openssh.com"[..], from, to] {
                put_string(&mut rest, s);
            }
            return self.call(200, 101, &[&rest]).map(drop);
        }
        put_string(&mut rest, to);
        self.call_path(18, 101, from, &rest).map(drop)
    }

    pub fn make_link(&mut self, target: &[u8], name: &[u8]) -> Result<()> {
        // OpenSSH has the two the other way round than the draft says, and so has everybody.
        let mut rest = vec![];
        put_string(&mut rest, name);
        self.call_path(20, 101, target, &rest).map(drop)
    }

    /// All that is in a folder, sorted, without "." and "..". A name that could lead out of a folder is an attack.
    pub fn list(&mut self, path: &[u8]) -> Result<Vec<Entry>> {
        let handle = self.call_path(11, 102, path, &[])?;
        let mut all = vec![];
        let end = loop {
            let body = match self.call(12, 104, &[&handle]) {
                Ok(body) => body,
                Err(f) if f.is_end() => break Ok(()),
                Err(f) => break Err(f),
            };
            let mut p = Parts(&body);
            for _ in 0..p.u32()? {
                let entry = Entry { name: p.string()?.to_vec(), line: p.string()?.to_vec(), about: p.attributes()? };
                if entry.name.is_empty() || entry.name.iter().any(|b| matches!(b, b'/' | 0)) {
                    return Err(Fault::lost("the other computer gave a file name with a / in it"));
                }
                if entry.name != b"." && entry.name != b".." {
                    all.push(entry);
                }
            }
        };
        if !matches!(&end, Err(f) if f.is_lost()) {
            self.close(handle)?;
        }
        all.sort_by(|a, b| a.name.cmp(&b.name));
        end.map(|()| all)
    }

    /// A handle has its length before it, as every request wants it.
    pub fn open(&mut self, path: &[u8], write: bool, mode: Option<u32>) -> Result<Handle> {
        // Write, make and empty it; or read
        let mut rest = if write { 0x1au32 } else { 1 }.to_be_bytes().to_vec();
        Attributes { mode, ..Attributes::default() }.put(&mut rest);
        self.call_path(3, 102, path, &rest)
    }

    pub fn close(&mut self, handle: Handle) -> Result<()> {
        self.call(4, 101, &[&handle]).map(drop)
    }

    pub fn set_open(&mut self, handle: &Handle, a: &Attributes) -> Result<()> {
        let mut rest = vec![];
        a.put(&mut rest);
        self.call(10, 101, &[handle, &rest]).map(drop)
    }

    pub fn on_the_way(&self) -> usize {
        self.waiting.len()
    }

    pub fn ask_part(&mut self, handle: &Handle, at: u64, n: usize) -> Result<()> {
        let id = self.send(5, &[handle, &at.to_be_bytes(), &(n as u32).to_be_bytes()])?;
        self.waiting.push_back((id, at, n));
        Ok(())
    }

    fn waited(&mut self) -> Result<(u8, u64, usize, Vec<u8>)> {
        let (kind, id, body) = self.reply()?;
        let i = self.waiting.iter().position(|w| w.0 == id).ok_or_else(|| Fault::lost("the other computer answered something else"))?;
        let (_, at, n) = self.waiting.remove(i).unwrap();
        Ok((kind, at, n, body))
    }

    /// The answer to one of `ask_part`: where it is, how much was asked for, and the data. `None` is the end of the file.
    pub fn part(&mut self) -> Result<(u64, usize, Option<Vec<u8>>)> {
        let (kind, at, n, mut body) = self.waited()?;
        if kind == 101 {
            return match Self::status(&body) {
                Err(f) if f.is_end() => Ok((at, n, None)),
                Err(f) => Err(f),
                Ok(()) => Err(Fault::lost("the other computer sent no data")),
            };
        }
        let length = Parts(&body).u32()? as usize;
        if kind != 103 || length != body.len() - 4 || length > n {
            return Err(Fault::lost("the other computer gave a wrong answer"));
        }
        body.drain(..4);
        Ok((at, n, Some(body)))
    }

    pub fn write_part(&mut self, handle: &Handle, at: u64, data: &[u8]) -> Result<()> {
        let id = self.send(6, &[handle, &at.to_be_bytes(), &(data.len() as u32).to_be_bytes(), data])?;
        self.waiting.push_back((id, at, data.len()));
        Ok(())
    }

    /// The answer to one of `write_part`: how much was written.
    pub fn written(&mut self) -> Result<usize> {
        let (_, _, n, body) = self.waited()?;
        Self::status(&body).map(|()| n)
    }
}
