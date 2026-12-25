//! `zip` and `unzip`, with the options of Info-ZIP's that people use, over the crate `zip`.
//!
//! A Mac file's type and resource fork go into the archive as macOS puts them there: `__MACOSX/FOLDER/._NAME` (AppleDouble).
//! `unzip` and macOS put them back, and other systems leave a folder that can be deleted.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

#[path = "../../../sshd/src/bin/sftp-server/double.rs"]
#[allow(dead_code, unused_imports)]
mod double;

type Any = Result<(), String>;

const SIDE: &str = "__MACOSX/";

fn time_of(when: SystemTime) -> DateTime {
    let seconds = when.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) as libc::time_t;
    // SAFETY: plain numbers, and a call that only fills them.
    let t = unsafe {
        let mut t: libc::tm = std::mem::zeroed();
        libc::localtime_r(&raw const seconds, &raw mut t);
        t
    };
    DateTime::from_date_and_time((t.tm_year + 1900) as u16, t.tm_mon as u8 + 1, t.tm_mday as u8, t.tm_hour as u8, t.tm_min as u8, t.tm_sec.min(59) as u8)
        .unwrap_or_default()
}

fn system_time(d: DateTime) -> Option<SystemTime> {
    // SAFETY: as above.
    let seconds = unsafe {
        let mut t: libc::tm = std::mem::zeroed();
        t.tm_year = i32::from(d.year()) - 1900;
        t.tm_mon = i32::from(d.month()) - 1;
        t.tm_mday = d.day().into();
        t.tm_hour = d.hour().into();
        t.tm_min = d.minute().into();
        t.tm_sec = d.second().into();
        t.tm_isdst = -1;
        libc::mktime(&raw mut t)
    };
    Some(UNIX_EPOCH + Duration::from_secs(u64::try_from(seconds).ok()?))
}

#[cfg(unix)]
fn mode_of(m: &fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    m.permissions().mode() & 0o777
}

/// Does `name` match a pattern with `*` (also over folders, as in Info-ZIP) and `?`?
fn matches(pattern: &[u8], name: &[u8]) -> bool {
    match (pattern.first(), name.first()) {
        (None, None) => true,
        (Some(b'*'), _) => matches(&pattern[1..], name) || !name.is_empty() && matches(pattern, &name[1..]),
        (Some(b'?'), Some(_)) => matches(&pattern[1..], &name[1..]),
        (Some(p), Some(c)) => p == c && matches(&pattern[1..], &name[1..]),
        _ => false,
    }
}

fn any(patterns: &[String], name: &str) -> bool {
    patterns.iter().any(|p| matches(p.as_bytes(), name.as_bytes()))
}

/// The name of a path in an archive: no `/` at the front, no `.` and no `..`.
fn name_in(path: &Path) -> String {
    use std::path::Component::Normal;
    path.components().filter_map(|c| if let Normal(n) = c { Some(n.to_string_lossy()) } else { None }).collect::<Vec<_>>().join("/")
}

/// Where the other half of NAME is in the archive.
fn side_name(name: &str) -> String {
    let (folder, file) = name.rsplit_once('/').map_or(("", name), |(a, b)| (a, b));
    if folder.is_empty() { format!("{SIDE}._{file}") } else { format!("{SIDE}{folder}/._{file}") }
}

fn percent(size: u64, packed: u64) -> u64 {
    if size == 0 { 0 } else { (size.saturating_sub(packed) * 100 + size / 2) / size }
}

fn is_zip_name(name: &str) -> bool {
    Path::new(name).file_name().is_some_and(|n| n.to_string_lossy().contains('.'))
}

struct Reading<'a>(&'a double::Reader, u64);
impl Read for Reading<'_> {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        let n = self.0.read_at(to, self.1)?;
        self.1 += n as u64;
        Ok(n)
    }
}

/// An option word as single letters; the long names that count as letters.
fn letters(word: &str) -> Option<String> {
    Some(match word.strip_prefix("--") {
        Some("recurse-paths") => "r".into(),
        Some("quiet") => "q".into(),
        Some("junk-paths") => "j".into(),
        Some("delete") => "d".into(),
        Some("help") => "h".into(),
        Some(_) => return None,
        None => word.strip_prefix('-').filter(|w| !w.is_empty())?.into(),
    })
}

const ZIP_USAGE: &str = "usage: zip [-rqjmXD0123456789] ARCHIVE FILE... [-x PATTERN...] [-i PATTERN...]
       zip -d ARCHIVE PATTERN...
  -r  with what is in folders      -j  without the folders' names    -m  delete the files afterwards
  -q  say nothing                  -X  without resource forks        -D  no entries for folders";

pub fn zip(args: Vec<OsString>) -> i32 {
    report("zip", zip_with(&args))
}

fn report(name: &str, done: Any) -> i32 {
    match done {
        Ok(()) => 0,
        Err(e) if e.is_empty() => 1,
        Err(e) => {
            eprintln!("{name}: {e}");
            if e.starts_with("usage") { 2 } else { 1 }
        }
    }
}

fn zip_with(args: &[OsString]) -> Any {
    let (mut deep, mut quiet, mut junk, mut remove, mut plain, mut delete, mut no_folders, mut level) = (false, false, false, false, false, false, false, 6);
    let (mut words, mut without, mut only) = (vec![], vec![], vec![]);
    let mut list = 0;
    for a in &args[1..] {
        let a = a.to_string_lossy().into_owned();
        let Some(options) = letters(&a) else {
            if a.starts_with('-') { return Err(format!("no such option: {a}\n{ZIP_USAGE}")); }
            match list { 0 => &mut words, 1 => &mut without, _ => &mut only }.push(a);
            continue;
        };
        list = 0;
        for c in options.chars() {
            match c {
                'r' => deep = true,
                'q' => quiet = true,
                'j' => junk = true,
                'm' => remove = true,
                'X' => plain = true,
                'D' => no_folders = true,
                'd' => delete = true,
                'x' => list = 1,
                'i' => list = 2,
                '0'..='9' => level = c as i64 - '0' as i64,
                'h' => { println!("{ZIP_USAGE}"); return Ok(()) }
                _ => return Err(format!("no such option: -{c}\n{ZIP_USAGE}")),
            }
        }
    }
    let mut words = words.into_iter();
    let (Some(archive), rest) = (words.next(), words.collect::<Vec<_>>()) else { return Err(ZIP_USAGE.into()) };
    if rest.is_empty() { return Err(ZIP_USAGE.into()); }
    let archive = PathBuf::from(if is_zip_name(&archive) { archive } else { archive + ".zip" });
    let mut old = match File::open(&archive) {
        Ok(f) => Some(ZipArchive::new(BufReader::new(f)).map_err(|e| format!("{}: {e}", archive.display()))?),
        Err(e) if e.kind() == io::ErrorKind::NotFound && !delete => None,
        Err(e) => return Err(format!("{}: {e}", archive.display())),
    };
    // The files, and their names in the archive.
    let mut files: Vec<(PathBuf, String, fs::Metadata)> = vec![];
    let mut bad = false;
    let whole = fs::canonicalize(&archive).ok();
    if !delete {
        let mut todo: Vec<PathBuf> = rest.iter().rev().map(PathBuf::from).collect();
        while let Some(path) = todo.pop() {
            let m = match fs::metadata(&path) {
                Ok(m) => m,
                Err(e) => { eprintln!("zip: {}: {e}", path.display()); bad = true; continue }
            };
            if m.is_dir() && deep {
                let mut inside = fs::read_dir(&path).and_then(|d| d.map(|e| e.map(|e| e.path())).collect::<io::Result<Vec<_>>>()).map_err(|e| format!("{}: {e}", path.display()))?;
                inside.sort_by(|a, b| b.cmp(a));
                todo.extend(inside);
            }
            let mut name = if junk { path.file_name().unwrap_or_default().to_string_lossy().into_owned() } else { name_in(&path) };
            if name.is_empty() || any(&without, &name) || !only.is_empty() && !any(&only, &name) { continue; }
            if m.is_dir() {
                if junk || no_folders { continue; }
                name.push('/');
            } else if !m.is_file() || whole.is_some() && fs::canonicalize(&path).ok() == whole {
                continue;
            }
            files.push((path, name, m));
        }
        if files.is_empty() { return Err("nothing to do".into()); }
    }
    // A new archive beside the old one, which stays until all is well.
    let mut temporary = archive.clone().into_os_string();
    temporary.push(".new");
    let temporary = PathBuf::from(temporary);
    let done = (|| -> Any {
        let say = |e: &dyn std::fmt::Display| format!("{}: {e}", archive.display());
        let mut out = ZipWriter::new(BufWriter::with_capacity(32 << 10, File::create(&temporary).map_err(|e| say(&e))?));
        let new: HashSet<String> = files.iter().flat_map(|(_, n, _)| [n.clone(), side_name(n)]).collect();
        let mut had = HashSet::new();
        let mut deleted = 0;
        if let Some(old) = &mut old {
            for i in 0..old.len() {
                let entry = old.by_index_raw(i).map_err(|e| say(&e))?;
                let name = entry.name().map_err(|e| say(&e))?.into_owned();
                if new.contains(&name) { had.insert(name); continue; }
                if delete && (any(&rest, &name) || rest.iter().any(|r| name == side_name(r))) {
                    if !quiet { println!("deleting: {name}"); }
                    deleted += 1;
                    continue;
                }
                out.raw_copy_file(entry).map_err(|e| say(&e))?;
            }
        }
        if delete && deleted == 0 { return Err("nothing to do".into()); }
        for (path, name, m) in &files {
            let at = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
            let mut options = SimpleFileOptions::default().unix_permissions(mode_of(m)).large_file(m.len() > u64::from(u32::MAX))
                .last_modified_time(m.modified().map_or_else(|_| DateTime::default(), time_of));
            options = if level == 0 || m.len() == 0 { options.compression_method(CompressionMethod::Stored) }
                else { options.compression_method(CompressionMethod::Deflated).compression_level(Some(level)) };
            let word = if had.contains(name) { "updating" } else { "  adding" };
            if m.is_dir() {
                out.add_directory(name.trim_end_matches('/'), options).map_err(|e| at(&e))?;
                if !quiet { println!("{word}: {name} (stored 0%)"); }
                continue;
            }
            let mut file = File::open(path).map_err(|e| at(&e))?;
            out.start_file(name.as_str(), options).map_err(|e| at(&e))?;
            io::copy(&mut file, &mut out).map_err(|e| at(&e))?;
            if !plain && double::shown(path).is_some() {
                let half = double::Reader::open(path).map_err(|e| at(&e))?;
                out.start_file(side_name(name), options.compression_method(if level == 0 { CompressionMethod::Stored } else { CompressionMethod::Deflated })).map_err(|e| at(&e))?;
                io::copy(&mut Reading(&half, 0), &mut out).map_err(|e| at(&e))?;
            }
            if !quiet { println!("{word}: {name}"); }
        }
        out.finish().and_then(|mut f| Ok(f.flush()?)).map_err(|e| say(&e))
    })();
    drop(old);      // Mac OS cannot replace an open file
    let done = done.and_then(|()| fs::rename(&temporary, &archive).map_err(|e| format!("{}: {e}", archive.display())));
    if let Err(e) = done {
        let _ = fs::remove_file(&temporary);
        return Err(e);
    }
    if remove && !bad {
        for (path, name, _) in files.iter().rev() {
            let gone = if name.ends_with('/') { fs::remove_dir(path) } else { fs::remove_file(path) };
            if let Err(e) = gone { eprintln!("zip: {}: {e}", path.display()); bad = true; }
        }
    }
    if bad { Err(String::new()) } else { Ok(()) }
}

const UNZIP_USAGE: &str = "usage: unzip [-lptonqjX] ARCHIVE [PATTERN...] [-x PATTERN...] [-d FOLDER]
  -l  list what is in it     -p  write the files to the output     -t  test them
  -o  replace files          -n  never replace files               -j  without folders
  -q  say nothing            -X  without resource forks";

pub fn unzip(args: Vec<OsString>) -> i32 {
    report("unzip", unzip_with(&args))
}

/// Asks whether to replace a file. The answers A and N are for all others too.
fn replace(path: &Path, always: &mut Option<bool>) -> Result<bool, String> {
    if let Some(a) = always { return Ok(*a); }
    loop {
        eprint!("replace {}? [y]es, [n]o, [A]ll, [N]one: ", path.display());
        let mut line = String::new();
        if io::stdin().lock().read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            eprintln!(" NULL\n(end of the input: the others stay as they are)");
            *always = Some(false);
            return Ok(false);
        }
        match line.trim() {
            "y" | "yes" => return Ok(true),
            "n" | "no" => return Ok(false),
            "A" => { *always = Some(true); return Ok(true) }
            "N" => { *always = Some(false); return Ok(false) }
            _ => {}
        }
    }
}

fn unzip_with(args: &[OsString]) -> Any {
    let (mut list, mut pipe, mut test, mut quiet, mut junk, mut plain) = (false, false, false, false, false, false);
    let mut always = None;
    let (mut words, mut without) = (vec![], vec![]);
    let mut folder = PathBuf::new();
    let mut excluding = false;
    let mut args = args[1..].iter().map(|a| a.to_string_lossy().into_owned());
    while let Some(a) = args.next() {
        let Some(options) = letters(&a) else {
            if a.starts_with('-') { return Err(format!("no such option: {a}\n{UNZIP_USAGE}")); }
            if excluding { without.push(a) } else { words.push(a) }
            continue;
        };
        excluding = false;
        let mut options = options.chars();
        while let Some(c) = options.next() {
            match c {
                'l' | 'v' => list = true,
                'p' | 'c' => pipe = true,
                't' => test = true,
                'o' => always = Some(true),
                'n' => always = Some(false),
                'q' => quiet = true,
                'j' => junk = true,
                'X' => plain = true,
                'x' => excluding = true,
                'd' => {
                    let rest: String = options.by_ref().collect();
                    folder = if rest.is_empty() { args.next().ok_or(UNZIP_USAGE)? } else { rest }.into();
                }
                'h' => { println!("{UNZIP_USAGE}"); return Ok(()) }
                _ => return Err(format!("no such option: -{c}\n{UNZIP_USAGE}")),
            }
        }
    }
    if words.is_empty() { return Err(UNZIP_USAGE.into()); }
    let archive = words.remove(0);
    let (file, archive) = match File::open(&archive) {
        Err(e) if e.kind() == io::ErrorKind::NotFound && !is_zip_name(&archive) => (File::open(archive.clone() + ".zip"), archive + ".zip"),
        f => (f, archive),
    };
    let mut zip = file.map_err(|e| e.to_string()).and_then(|f| ZipArchive::new(BufReader::with_capacity(32 << 10, f)).map_err(|e| e.to_string())).map_err(|e| format!("{archive}: {e}"))?;
    let wanted = |name: &str| (words.is_empty() || any(&words, name)) && !any(&without, name);
    let mut out = io::stdout().lock();
    if !quiet && !pipe { let _ = writeln!(out, "Archive:  {archive}"); }
    if list { return list_all(&mut zip, &mut out, &wanted).map_err(|e| format!("{archive}: {e}")); }
    let (mut found, mut bad) = (false, false);
    let mut early = double::Early::default();
    let mut written = HashSet::new();
    let mut dates = vec![];
    // The files first, and then their other halves.
    for halves in [false, true] {
        for i in 0..zip.len() {
            let mut entry = match zip.by_index(i) {
                Ok(e) => e,
                Err(e) => { if !halves { eprintln!("unzip: {archive}, entry {}: {e}", i + 1); bad = true; } continue }
            };
            let name = entry.name().map_err(|e| e.to_string())?.into_owned();
            let half = !plain && !pipe && name.strip_prefix(SIDE).is_some_and(|n| n.rsplit('/').next().is_some_and(|n| n.starts_with("._")));
            if half != halves || !half && !wanted(&name) || !half && !plain && !pipe && name.starts_with(SIDE) { continue; }
            found |= !half;
            if pipe {
                if !entry.is_dir() { io::copy(&mut entry, &mut out).map_err(|e| format!("{name}: {e}"))?; }
                continue;
            }
            if test {
                let ok = io::copy(&mut entry, &mut io::sink());
                if !quiet || ok.is_err() { let _ = writeln!(out, "    testing: {name:<22}  {}", ok.as_ref().map_or_else(ToString::to_string, |_| "OK".into())); }
                bad |= ok.is_err();
                continue;
            }
            // Never outside of the folder, whatever the archive says.
            let Some(inside) = entry.enclosed_name() else {
                eprintln!("unzip: {name}: not in the folder, left out");
                bad = true;
                continue;
            };
            if half {
                let Some(target) = inside.strip_prefix("__MACOSX").ok().and_then(double::target) else { continue };
                let target = folder.join(if junk { target.file_name().unwrap_or_default().into() } else { target });
                if !written.contains(&target) { continue; }
                let done = (|| {
                    let mut to = double::Writer::new(target.clone());
                    let (mut buffer, mut at) = (vec![0; 32 << 10], 0);
                    loop {
                        // The first piece must have the whole header.
                        let mut n = 0;
                        while n < buffer.len() {
                            let more = entry.read(&mut buffer[n..])?;
                            if more == 0 { break; }
                            n += more;
                        }
                        if n == 0 { break; }
                        to.write_at(&buffer[..n], at)?;
                        at += n as u64;
                    }
                    to.finish(&mut early)
                })();
                if let Err(e) = done { eprintln!("unzip: {}: its resource fork: {e}", target.display()); bad = true; }
                continue;
            }
            if entry.is_dir() {
                if !junk {
                    let new = folder.join(&inside);
                    if !new.is_dir() {
                        fs::create_dir_all(&new).map_err(|e| format!("{}: {e}", new.display()))?;
                        if !quiet { let _ = writeln!(out, "   creating: {}/", new.display()); }
                    }
                }
                continue;
            }
            let to = folder.join(if junk { inside.file_name().unwrap_or_default().into() } else { inside });
            if entry.is_symlink() { eprintln!("unzip: {}: a symbolic link, written as a file with the name it points to", to.display()); }
            if to.exists() {
                let _ = out.flush();
                if !replace(&to, &mut always)? { continue; }
            }
            if let Some(parent) = to.parent() { fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?; }
            if !quiet {
                let how = if entry.compression() == CompressionMethod::Stored { " extracting" } else { "  inflating" };
                let _ = writeln!(out, "{how}: {}", to.display());
            }
            let done = File::create(&to).and_then(|mut f| io::copy(&mut entry, &mut f));
            if let Err(e) = done {
                eprintln!("unzip: {}: {e}", to.display());
                bad = true;
                continue;
            }
            #[cfg(unix)]
            if entry.unix_mode().is_some_and(|m| m & 0o111 != 0) {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&to, fs::Permissions::from_mode(0o755));
            }
            if let Some(when) = entry.last_modified().and_then(system_time) { dates.push((to.clone(), when)); }
            written.insert(to);
        }
    }
    // Last, because a new resource fork changes the date.
    for (file, when) in dates {
        let _ = File::options().write(true).open(&file).and_then(|f| f.set_modified(when));
    }
    if !found && !zip.is_empty() { return Err("no such file in the archive".into()); }
    if test && !bad { let _ = writeln!(out, "No errors in {archive}."); }
    if bad { Err(String::new()) } else { Ok(()) }
}

fn list_all(zip: &mut ZipArchive<impl Read + Seek>, out: &mut impl Write, wanted: &dyn Fn(&str) -> bool) -> Result<(), Box<dyn std::error::Error>> {
    writeln!(out, "  Length  Packed      Date    Time    Name\n--------  ------  ---------- -----   ----")?;
    let (mut size, mut packed, mut count) = (0, 0, 0);
    for i in 0..zip.len() {
        let e = zip.by_index_raw(i)?;
        let name = e.name()?;
        if !wanted(&name) { continue; }
        let t = e.last_modified().unwrap_or_default();
        writeln!(out, "{:>8}  {:>5}%  {:04}-{:02}-{:02} {:02}:{:02}   {name}", e.size(), percent(e.size(), e.compressed_size()), t.year(), t.month(), t.day(), t.hour(), t.minute())?;
        (size, packed, count) = (size + e.size(), packed + e.compressed_size(), count + 1);
    }
    writeln!(out, "--------  ------                     ----\n{size:>8}  {:>5}%                     {count} file{}", percent(size, packed), if count == 1 { "" } else { "s" })?;
    Ok(())
}
