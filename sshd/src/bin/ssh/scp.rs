//! scp: copies files to or from another computer, over SFTP as OpenSSH's does now.

use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use crate::copy::{self, Copier};
use crate::link::{Link, Options, Want};
use crate::protocol::{Result, Sftp};

const USAGE: &str = "usage: scp [-r] [-p] [-q] [-v] [-B] [-P PORT] [-i KEY] [-o NAME=VALUE] SOURCE... TARGET
Either the target or every source is on the other computer: [USER@]HOST:PATH, from your folder there.
-r copies folders, -p keeps dates and permissions.
Types and resource forks of Mac files go as files ._NAME; with COPYFILE_DISABLE=1 they stay here.";

/// The computer and the path in "[USER@]HOST:PATH", or in scp://[USER@]HOST[:PORT]/PATH. A name with a colon has a / before it.
pub fn remote(place: &[u8]) -> Option<(String, Option<String>, Vec<u8>)> {
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    if let Some(rest) = place.strip_prefix(b"scp://") {
        let end = rest.iter().position(|b| *b == b'/').unwrap_or(rest.len());
        let (host, path) = (text(&rest[..end]), rest[(end + 1).min(rest.len())..].to_vec());
        let (host, port) = host.rsplit_once(':').map_or((host.clone(), None), |(h, p)| (h.into(), Some(p.into())));
        return Some((host, port, path));
    }
    let colon = place.iter().position(|b| matches!(b, b':' | b'/')).filter(|i| place[*i] == b':' && *i > 0)?;
    Some((text(&place[..colon]), None, place[colon + 1..].to_vec()))
}

/// A path there: "~" is where SFTP begins, and so is nothing.
pub fn from_home(path: &[u8]) -> Vec<u8> {
    match path.strip_prefix(b"~").map(|p| p.strip_prefix(b"/").unwrap_or(p)) {
        _ if path.is_empty() || path == b"~" || path == b"~/" => b".".to_vec(),
        Some(rest) if path.starts_with(b"~/") => rest.to_vec(),
        _ => path.to_vec(),
    }
}

pub fn connect(o: &Options, host: &str, port: Option<&str>) -> std::result::Result<Sftp, String> {
    let mut o = o.clone();
    if let Some(port) = port {
        o.port = Some(port.parse().map_err(|_| format!("bad port {port}"))?);
    }
    o.place(host)?;
    Sftp::new(Link::open(&o, Want::Subsystem("sftp"), false)?)
}

pub fn main(args: Vec<OsString>) -> std::result::Result<u8, String> {
    let (mut o, mut copier) = (Options::new(), Copier::new());
    let mut places = crate::letters(args, "rpqvBCT346s", "Piol", USAGE, &mut |c, v| {
        match c {
            'r' => copier.recursive = true,
            'p' => copier.preserve = true,
            'q' => copier.meter = false,
            'v' => o.verbose = true,
            'B' => o.set("batchmode", "yes")?,
            'P' => o.set("port", v)?,
            'i' => o.set("identityfile", v)?,
            'o' => o.set_line(v)?,
            _ => {}
        }
        Ok(())
    })?;
    let target = places.pop().filter(|_| !places.is_empty()).ok_or(USAGE)?;
    let many = places.len() > 1;
    let there: Vec<_> = places.iter().map(|p| remote(p.as_bytes())).collect();
    match remote(target.as_bytes()) {
        Some(_) if there.iter().any(Option::is_some) => Err("both are on other computers. Copy to this one first, and from here to the other".into()),
        Some((host, port, path)) => {
            let mut sftp = connect(&o, &host, port.as_deref())?;
            let path = from_home(&path);
            let done = put_all(&mut copier, &mut sftp, &places, &path, many);
            finish(copier, done)
        }
        None if there.iter().any(Option::is_none) => Err("neither is on another computer (HOST:PATH). cp copies files here".into()),
        None => {
            let target = Path::new(&target);
            if many && !target.is_dir() {
                return Err(format!("{}: not a folder, and there are several files for it", target.display()));
            }
            let mut last: Option<(String, Option<String>, Sftp)> = None;
            for (host, port, path) in there.into_iter().flatten() {
                if !last.as_ref().is_some_and(|l| l.0 == host && l.1 == port) {
                    let sftp = connect(&o, &host, port.as_deref())?;
                    last = Some((host, port, sftp));
                }
                let Some((.., sftp)) = &mut last else { continue };
                let done = get_all(&mut copier, sftp, &from_home(&path), target);
                copier.note(done).map_err(|f| f.text)?;
            }
            finish(copier, Ok(()))
        }
    }
}

fn finish(mut copier: Copier, done: Result<()>) -> std::result::Result<u8, String> {
    copier.note(done).map_err(|f| f.text)?;
    Ok(copier.failed.into())
}

fn put_all(copier: &mut Copier, sftp: &mut Sftp, from: &[OsString], to: &[u8], many: bool) -> Result<()> {
    let folder = match sftp.look(to) {
        Ok(a) => a.is_folder(),
        Err(f) if f.is_lost() => return Err(f),
        Err(_) => false,
    };
    if !folder && (many || to.ends_with(b"/")) {
        return Err(crate::protocol::Fault::new(format!("{}: no such folder there", copy::shown(to))));
    }
    for from in from {
        let to = if folder { copy::join(to, copy::base(from.as_bytes())) } else { to.to_vec() };
        let done = copier.put(sftp, Path::new(from), if to.is_empty() { b"." } else { &to });
        copier.note(done)?;
    }
    Ok(())
}

/// Copies what fits a pattern to a folder here, or one file to a file.
pub fn get_all(copier: &mut Copier, sftp: &mut Sftp, from: &[u8], to: &Path) -> Result<()> {
    let found = copy::expand_remote(sftp, from)?;
    let folder = to.is_dir();
    if found.len() > 1 && !folder {
        return Err(crate::protocol::Fault::new(format!("{}: not a folder, and there are several files for it", to.display())));
    }
    for from in found {
        // "x:." has no name here: its files go into the folder itself.
        let name = copy::base(&from);
        let to = if folder && !name.is_empty() { to.join(copy::local(name)) } else { to.into() };
        let done = copier.get(sftp, &from, &to);
        copier.note(done)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places() {
        let at = |p: &str| remote(p.as_bytes()).map(|(h, port, path)| (h, port, String::from_utf8(path).unwrap()));
        assert_eq!(at("me@host:a b"), Some(("me@host".into(), None, "a b".into())));
        assert_eq!(at("host:/x:y"), Some(("host".into(), None, "/x:y".into())));
        assert_eq!(at("./a:b"), None);
        assert_eq!(at(":a"), None);
        assert_eq!(at("scp://me@h:22/x/y"), Some(("me@h".into(), Some("22".into()), "x/y".into())));
        assert_eq!(from_home(b"~/a"), b"a");
        assert_eq!(from_home(b""), b".");
        assert_eq!(from_home(b"~x"), b"~x");
    }
}
