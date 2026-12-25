//! sftp: a prompt for the files of another computer, or one copy from it.

use std::ffi::OsString;
use std::fs;
use std::io::{IsTerminal, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use crate::copy::{self, Copier, join, shown};
use crate::link::Options;
use crate::protocol::{Attributes, Entry, Fault, Result, Sftp};
use crate::{date, scp, terminal};

const USAGE: &str = "usage: sftp [-r] [-p] [-q] [-v] [-b FILE] [-P PORT] [-i KEY] [-o NAME=VALUE] [USER@]HOST[:PATH]
A PATH that is a folder is where it begins; a file is copied here. -b takes the commands from a file, or with - from
standard input, and ends at the first that fails. \"help\" lists the commands.";

const HELP: &str = "get [-r] [-p] THERE [HERE]    copy to this Mac; -r copies folders, -p keeps the dates
put [-r] [-p] HERE [THERE]    copy to the other computer (mget and mput are the same)
ls [-l] [-a] [-1] [THERE]     cd [THERE]       pwd
lls [-l] [HERE]               lcd [HERE]       lpwd
mkdir THERE                   rmdir THERE      rm THERE
rename OLD NEW                chmod MODE THERE ln -s TARGET THERE
lmkdir HERE                   ! COMMAND        run a command on this Mac
progress                      show how far copies are, or not
bye                           (exit, quit, or Control-D)
Names may have *, ? and [a-z]. One with spaces needs quotes, or \\ before each space.";

struct Shell {
    sftp: Sftp,
    copier: Copier,
    home: Vec<u8>,
    folder: Vec<u8>,
    /// What was read of the commands and not used yet
    read: Vec<u8>,
    ended: bool,
}

/// The words of a command. What was quoted keeps a \ before *, ? and [, so that it is no pattern.
fn words(line: &[u8]) -> Result<Vec<Vec<u8>>> {
    let (mut all, mut word) = (vec![], None::<Vec<u8>>);
    let mut quote = None;
    let mut bytes = line.iter().copied().peekable();
    while let Some(b) = bytes.next() {
        match (quote, b) {
            (Some(q), b) if b == q => quote = None,
            (None, b'"' | b'\'') => {
                quote = Some(b);
                word.get_or_insert_default();
            }
            (q, b'\\') if q != Some(b'\'') => {
                let next = bytes.next().ok_or_else(|| Fault::new("nothing after the \\"))?;
                word.get_or_insert_default().extend([b'\\', next]);
            }
            (Some(_), b) => {
                let word = word.get_or_insert_default();
                if matches!(b, b'*' | b'?' | b'[' | b'\\') {
                    word.push(b'\\');
                }
                word.push(b);
            }
            (None, b' ' | b'\t') => all.extend(word.take()),
            (None, b'#') if word.is_none() => break,
            (None, b) => word.get_or_insert_default().push(b),
        }
    }
    if quote.is_some() {
        return Err(Fault::new("a quote has no end"));
    }
    all.extend(word);
    Ok(all)
}

impl Shell {
    /// The next command. The connection goes on meanwhile: the server may ask whether we are still there.
    fn line(&mut self) -> Result<Option<Vec<u8>>> {
        loop {
            if let Some(end) = self.read.iter().position(|b| matches!(b, b'\n' | b'\r')) {
                let mut line: Vec<u8> = self.read.drain(..=end).collect();
                line.pop();
                return Ok(Some(line));
            }
            if self.ended {
                return Ok(Some(std::mem::take(&mut self.read)).filter(|l| !l.is_empty()));
            }
            let ready = self.sftp.link.turn([(0, libc::POLLIN as i16), (0, 0), (0, 0)]).map_err(|e| {
                // The user is at the prompt.
                println!();
                Fault::gone(e)
            })?;
            self.sftp.show_errors();
            if self.sftp.link.is_over() || self.sftp.link.is_closed() {
                println!();
                return Err(Fault::gone("the connection was closed"));
            }
            if ready[0] {
                let mut part = [0u8; 4096];
                // SAFETY: a buffer with its length.
                match usize::try_from(unsafe { libc::read(0, part.as_mut_ptr().cast(), part.len() as _) }) {
                    Ok(n) if n > 0 => self.read.extend_from_slice(&part[..n]),
                    _ => self.ended = true,
                }
            }
        }
    }

    fn there(&self, path: &[u8]) -> Vec<u8> {
        match path {
            b"~" => self.home.clone(),
            [b'~', b'/', rest @ ..] => join(&self.home, rest),
            _ => join(&self.folder, path),
        }
    }

    fn found(&mut self, pattern: &[u8]) -> Result<Vec<Vec<u8>>> {
        // The folder may have a letter that would be a pattern.
        let folder: Vec<u8> = self.folder.iter().flat_map(|b| if matches!(b, b'*' | b'?' | b'[' | b'\\') { vec![b'\\', *b] } else { vec![*b] }).collect();
        let pattern = match pattern {
            [b'~', b'/', ..] | b"~" => self.there(pattern),
            _ => join(&folder, pattern),
        };
        copy::expand_remote(&mut self.sftp, &pattern)
    }

    fn change_folder(&mut self, to: &[u8]) -> Result<()> {
        let whole = self.sftp.whole(to).map_err(|f| f.about(&shown(to)))?;
        let about = self.sftp.look(&whole).map_err(|f| f.about(&shown(to)))?;
        if about.mode.is_some() && !about.is_folder() {
            return Err(Fault::new(format!("{}: not a folder", shown(to))));
        }
        self.folder = whole;
        Ok(())
    }

    fn get(&mut self, what: &[Vec<u8>], to: Option<&[u8]>) -> Result<()> {
        let to = copy::unquoted(to.unwrap_or(b"."));
        let to = Path::new(copy::local(&to));
        for what in what {
            let found = self.found(what)?;
            if found.len() > 1 && !to.is_dir() {
                return Err(Fault::new(format!("{}: not a folder, and there are several files for it", to.display())));
            }
            for from in found {
                let name = copy::base(&from);
                let to = if to.is_dir() && !name.is_empty() { to.join(copy::local(name)) } else { to.into() };
                self.copier.get(&mut self.sftp, &from, &to)?;
            }
        }
        Ok(())
    }

    fn put(&mut self, what: &[Vec<u8>], to: Option<&[u8]>) -> Result<()> {
        let to = to.map_or_else(|| self.folder.clone(), |t| self.there(&copy::unquoted(t)));
        let folder = match self.sftp.look(&to) {
            Ok(a) => a.is_folder(),
            Err(f) if f.is_lost() => return Err(f),
            Err(_) => false,
        };
        for what in what {
            let found = copy::expand_local(what)?;
            if !folder && found.len() > 1 {
                return Err(Fault::new(format!("{}: no such folder there, and there are several files for it", shown(&to))));
            }
            for from in found {
                let to = if folder { join(&to, copy::base(from.as_os_str().as_bytes())) } else { to.clone() };
                self.copier.put(&mut self.sftp, &from, &to)?;
            }
        }
        Ok(())
    }

    fn list(&mut self, options: &str, what: Option<&[u8]>) -> Result<()> {
        let mut entries = vec![];
        match what {
            None => entries = self.sftp.list(&self.folder.clone())?,
            Some(what) => {
                let found = self.found(what)?;
                let one = found.len() == 1;
                for path in found {
                    let about = self.sftp.look(&path).map_err(|f| f.about(&shown(&path)))?;
                    if one && about.is_folder() {
                        entries = self.sftp.list(&path).map_err(|f| f.about(&shown(&path)))?;
                    } else {
                        // As it was typed, from the folder that this is in
                        let name = path.strip_prefix(&self.folder[..]).map_or(&path[..], |p| p.strip_prefix(b"/").unwrap_or(p)).to_vec();
                        entries.push(Entry { line: plain_line(&name, &about), name, about });
                    }
                }
            }
        }
        entries.retain(|e| options.contains('a') || what.is_some_and(|w| copy::base(w).starts_with(b".")) || !e.name.starts_with(b"."));
        let names: Vec<String> = entries.iter().map(|e| shown(if options.contains('l') { &e.line } else { &e.name })).collect();
        let width = names.iter().map(|n| n.chars().count()).max().unwrap_or(0) + 2;
        let columns = if options.contains(['l', '1']) || !std::io::stdout().is_terminal() { 1 } else { (terminal::size().0 as usize / width).max(1) };
        let rows = names.len().div_ceil(columns);
        let mut out = String::new();
        for row in 0..rows {
            let line: Vec<_> = names.iter().skip(row).step_by(rows).map(|n| format!("{n:width$}")).collect();
            out += line.concat().trim_end();
            out.push('\n');
        }
        print!("{out}");
        Ok(())
    }

    /// Runs a command. Tells whether to go on.
    fn command(&mut self, line: &[u8]) -> Result<bool> {
        if let Some(command) = line.strip_prefix(b"!") {
            return on_this_mac(command).map(|()| true);
        }
        let mut all = words(line)?;
        if all.is_empty() {
            return Ok(true);
        }
        let name = String::from_utf8_lossy(&all.remove(0)).into_owned();
        let mut options = String::new();
        while all.first().is_some_and(|w| w.len() > 1 && w[0] == b'-') {
            options += &String::from_utf8_lossy(&all.remove(0)[1..]);
        }
        let (recursive, preserve) = (self.copier.recursive, self.copier.preserve);
        let count = all.len();
        let one = |i: usize| all.get(i).map(|w| copy::unquoted(w));
        let need = |least: usize, most: usize| if (least..=most).contains(&count) { Ok(()) } else { Err(Fault::new(format!("{name}: see \"help\" for what it needs"))) };
        match name.as_str() {
            "bye" | "exit" | "quit" => return Ok(false),
            "help" | "?" => println!("{HELP}"),
            "pwd" => println!("{}", shown(&self.folder)),
            "lpwd" => println!("{}", std::env::current_dir()?.display()),
            "cd" => {
                need(0, 1)?;
                let to = match all.first() {
                    None => self.home.clone(),
                    Some(w) => self.found(w)?.swap_remove(0),
                };
                self.change_folder(&to)?;
            }
            "lcd" => {
                need(0, 1)?;
                let to = one(0).unwrap_or_else(|| std::env::home_dir().unwrap_or_else(|| "/".into()).into_os_string().as_bytes().to_vec());
                std::env::set_current_dir(copy::local(&to)).map_err(|e| Fault::from(e).about(&shown(&to)))?;
            }
            "ls" | "dir" => {
                need(0, 1)?;
                self.list(&options, all.first().map(Vec::as_slice))?;
            }
            "lls" => on_this_mac(&[b"ls ", line.strip_prefix(b"lls").unwrap_or_default()].concat())?,
            "get" | "mget" | "put" | "mput" => {
                need(1, usize::MAX)?;
                self.copier.recursive |= options.contains(['r', 'R']);
                self.copier.preserve |= options.contains(['p', 'P']);
                // With "m" every word is a file, and so without it none but the last of two.
                let (what, to) = if name.starts_with('m') || count == 1 { (&all[..], None) } else { (&all[..count - 1], all.last().map(Vec::as_slice)) };
                let done = if name.ends_with("get") { self.get(what, to) } else { self.put(what, to) };
                (self.copier.recursive, self.copier.preserve) = (recursive, preserve);
                done?;
            }
            "mkdir" => {
                need(1, 1)?;
                let path = self.there(&one(0).unwrap_or_default());
                self.sftp.make_folder(&path).map_err(|f| f.about(&shown(&path)))?;
            }
            "lmkdir" => {
                need(1, 1)?;
                fs::create_dir(copy::local(&one(0).unwrap_or_default()))?;
            }
            "rm" | "rmdir" | "delete" => {
                need(1, usize::MAX)?;
                for w in &all {
                    for path in self.found(w)? {
                        if name == "rmdir" { self.sftp.remove_folder(&path) } else { self.sftp.remove(&path) }.map_err(|f| f.about(&shown(&path)))?;
                    }
                }
            }
            "rename" | "mv" => {
                need(2, 2)?;
                let (from, to) = (self.there(&one(0).unwrap_or_default()), self.there(&one(1).unwrap_or_default()));
                self.sftp.rename(&from, &to).map_err(|f| f.about(&shown(&from)))?;
            }
            "chmod" => {
                need(2, usize::MAX)?;
                let mode = std::str::from_utf8(&all[0]).ok().and_then(|m| u32::from_str_radix(m, 8).ok()).filter(|m| *m <= 0o7777).ok_or_else(|| Fault::new("chmod: MODE is a number such as 644"))?;
                for w in &all[1..] {
                    for path in self.found(w)? {
                        self.sftp.set(&path, &Attributes { mode: Some(mode), ..Attributes::default() }).map_err(|f| f.about(&shown(&path)))?;
                    }
                }
            }
            "ln" | "symlink" => {
                need(2, 2)?;
                if name == "ln" && !options.contains('s') {
                    return Err(Fault::new("ln: only -s"));
                }
                let path = self.there(&one(1).unwrap_or_default());
                self.sftp.make_link(&one(0).unwrap_or_default(), &path).map_err(|f| f.about(&shown(&path)))?;
            }
            "progress" => {
                self.copier.meter = !self.copier.meter;
                println!("Progress is {}.", if self.copier.meter { "shown" } else { "not shown" });
            }
            _ => return Err(Fault::new(format!("{}: no such command; \"help\" lists them", shown(name.as_bytes())))),
        }
        Ok(true)
    }
}

/// A line for "ls -l FILE", for which there is no line of the server's.
fn plain_line(name: &[u8], a: &Attributes) -> Vec<u8> {
    let mode = a.mode.unwrap_or(0);
    let kind = if a.is_folder() { 'd' } else { '-' };
    let bits: String = (0..9).map(|i| if mode >> (8 - i) & 1 != 0 { ['r', 'w', 'x'][i % 3] } else { '-' }).collect();
    [format!("{kind}{bits} {:10} {} ", a.size.unwrap_or(0), a.times.map_or_else(String::new, |t| date::date(t.1.into()))).as_bytes(), name].concat()
}

fn on_this_mac(command: &[u8]) -> Result<()> {
    // Without a command, a shell
    let mut run = std::process::Command::new(if command.trim_ascii().is_empty() { "bash" } else { "sh" });
    if !command.trim_ascii().is_empty() {
        run.arg("-c").arg(copy::local(command));
    }
    let status = run.status()?;
    if status.success() { Ok(()) } else { Err(Fault::new(status.to_string())) }
}

pub fn main(args: Vec<OsString>) -> std::result::Result<u8, String> {
    let (mut o, mut copier, mut batch) = (Options::new(), Copier::new(), None);
    let places = crate::letters(args, "rpqvCNaf46", "PiobBRl", USAGE, &mut |c, v| {
        match c {
            'r' => copier.recursive = true,
            'p' => copier.preserve = true,
            'q' => copier.meter = false,
            'v' => o.verbose = true,
            'P' => o.set("port", v)?,
            'i' => o.set("identityfile", v)?,
            'o' => o.set_line(v)?,
            'b' => {
                batch = Some(v.to_string());
                o.set("batchmode", "yes")?;
            }
            _ => {}
        }
        Ok(())
    })?;
    let ([place] | [place, _]) = &places[..] else { return Err(USAGE.into()) };
    let (host, port, path) = scp::remote(place.as_bytes()).unwrap_or_else(|| (place.to_string_lossy().into_owned(), None, vec![]));
    let read = match batch.as_deref() {
        None | Some("-") => vec![],
        Some(file) => fs::read(file).map_err(|e| format!("{file}: {e}"))?,
    };
    let ended = batch.as_ref().is_some_and(|b| b != "-");
    let mut sftp = scp::connect(&o, &host, port.as_deref())?;
    let home = sftp.whole(b".").map_err(|f| f.text)?;
    let mut shell = Shell { sftp, copier, folder: home.clone(), home, read, ended };
    if !path.is_empty() {
        let there = shell.there(&scp::from_home(&path));
        let folder = shell.sftp.look(&there).is_ok_and(|a| a.is_folder());
        if !folder {
            let to = places.get(1).map_or(Path::new("."), Path::new);
            let done = scp::get_all(&mut shell.copier, &mut shell.sftp, &there, to);
            shell.copier.note(done).map_err(|f| f.text)?;
            return Ok(shell.copier.failed.into());
        }
        shell.change_folder(&there).map_err(|f| f.text)?;
    }
    let person = batch.is_none() && std::io::stdin().is_terminal();
    loop {
        if person {
            print!("sftp> ");
            let _ = std::io::stdout().flush();
        }
        let Some(line) = shell.line().map_err(|f| f.text)? else {
            if person {
                println!();
            }
            break;
        };
        let line = line.trim_ascii();
        if batch.is_some() {
            println!("sftp> {}", shown(line));
        }
        // In a file of commands, one with - before it may fail.
        let (line, may_fail) = line.strip_prefix(b"-").map_or((line, false), |l| (l, true));
        let done = shell.command(line);
        let _ = std::io::stdout().flush();
        let failed = done.is_err() || std::mem::take(&mut shell.copier.failed);
        match done {
            Ok(true) => {}
            Ok(false) => break,
            Err(f) if f.is_lost() => return Err(f.text),
            Err(f) => eprintln!("{}", f.text),
        }
        if failed && batch.is_some() && !may_fail {
            return Ok(1);
        }
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands() {
        let split = |l: &str| words(l.as_bytes()).map(|w| w.iter().map(|w| String::from_utf8_lossy(w).into_owned()).collect::<Vec<_>>()).ok();
        assert_eq!(split("get  a\\ b 'c d*' \"e'f\" *.c # x").unwrap(), ["get", "a\\ b", "c d\\*", "e'f", "*.c"]);
        assert_eq!(split("rm ''").unwrap(), ["rm", ""]);
        assert!(split("get 'a").is_none());
        assert_eq!(copy::unquoted(b"c d\\*"), b"c d*");
    }
}
