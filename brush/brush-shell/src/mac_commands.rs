//! Utilities that uutils has only for systems with users and permission bits, in the form that makes sense on the Mac:
//! `chmod`, `env`, `install`, `nice`, `nohup`, `id`, `whoami`, `hostname`, `nproc`, `tty` and `ps`.

/// The mode that a `chmod` word makes of a file's mode: `755`, `+x`, `u=rw,go-w`. `None` for a word that is no mode.
#[cfg_attr(not(target_os = "macosclassic"), allow(dead_code))]
fn new_mode(word: &str, mut mode: u32, folder: bool) -> Option<u32> {
    if !word.is_empty() && word.bytes().all(|c| c.is_ascii_digit()) {
        return u32::from_str_radix(word, 8).ok().filter(|m| *m <= 0o7777);
    }
    for clause in word.split(',') {
        let at = clause.find(['+', '-', '='])?;
        let mut who = 0;
        for c in clause[..at].chars() {
            who |= match c { 'u' => 0o700, 'g' => 0o070, 'o' => 0o007, 'a' => 0o777, _ => return None };
        }
        if at == 0 {
            who = 0o777;
        }
        let mut rest = &clause[at..];
        while let Some(how) = rest.chars().next() {
            rest = &rest[1..];
            let end = rest.find(['+', '-', '=']).unwrap_or(rest.len());
            let mut bits = 0;
            for c in rest[..end].chars() {
                bits |= match c {
                    'r' => 0o444,
                    'w' => 0o222,
                    'x' => 0o111,
                    'X' if folder || mode & 0o111 != 0 => 0o111,
                    'X' | 's' | 't' => 0,
                    _ => return None,
                };
            }
            mode = match how { '+' => mode | bits & who, '-' => mode & !(bits & who), _ => mode & !who | bits & who };
            rest = &rest[end..];
        }
    }
    Some(mode)
}

/// Tells a mode from an option: `chmod -x` takes a permission away.
#[cfg_attr(not(target_os = "macosclassic"), allow(dead_code))]
fn is_mode(word: &str) -> bool {
    new_mode(word, 0, false).is_some()
}

#[cfg(target_os = "macosclassic")]
pub(crate) use mac::commands;

#[cfg(target_os = "macosclassic")]
#[path = "mac_ps.rs"]
pub(crate) mod ps;

#[cfg(target_os = "macosclassic")]
mod mac {
    use super::{is_mode, new_mode};
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};
    use std::os::unix::fs::PermissionsExt;

    const SIGHUP: i32 = 1;
    const SIG_IGN: usize = 1;
    unsafe extern "C" {
        fn gethostname(name: *mut std::ffi::c_char, size: usize) -> i32;
        fn signal(signal: i32, handler: usize) -> usize;
    }

    /// Each name and what it runs.
    pub(crate) fn commands() -> [(&'static str, crate::bundled::BundledFn); 11] {
        [("chmod", chmod), ("env", env), ("install", install), ("nice", nice), ("nohup", nohup), ("id", id),
            ("whoami", whoami), ("hostname", hostname), ("nproc", nproc), ("tty", tty), ("ps", super::ps::ps)]
    }

    fn set_mode(path: &Path, mode: u32) -> std::io::Result<()> {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
    }

    /// `chmod [-Rvfc] MODE FILE...`. The Mac keeps two of the bits: write (a locked file has none) and execute.
    fn chmod(args: Vec<OsString>) -> i32 {
        let mut words = args[1..].iter().peekable();
        let (mut deep, mut quiet) = (false, false);
        while let Some(w) = words.peek().map(|w| w.to_string_lossy()) {
            if !w.starts_with('-') || is_mode(&w) {
                break;
            }
            deep |= w == "--recursive" || !w.starts_with("--") && w.contains('R');
            quiet |= w == "--silent" || !w.starts_with("--") && w.contains('f');
            words.next();
        }
        let mode = words.next().map(|w| w.to_string_lossy().into_owned());
        let Some(mode) = mode.filter(|m| is_mode(m)).filter(|_| words.peek().is_some()) else {
            eprintln!("usage: chmod [-R] MODE FILE...    (MODE: 755, +x, u=rw,go-w)");
            return 2;
        };
        let mut failed = 0;
        let mut files: Vec<PathBuf> = words.map(PathBuf::from).collect();
        while let Some(file) = files.pop() {
            let done = std::fs::metadata(&file).and_then(|m| {
                if deep && m.is_dir() {
                    for item in std::fs::read_dir(&file)? {
                        files.push(item?.path());
                    }
                }
                set_mode(&file, new_mode(&mode, m.permissions().mode() & 0o777, m.is_dir()).unwrap_or(0o644))
            });
            if let Err(e) = done {
                failed = 1;
                if !quiet {
                    eprintln!("chmod: {}: {e}", file.display());
                }
            }
        }
        failed
    }

    /// Runs a program in place of this command, and gives its exit status.
    fn run(name: &str, command: &[OsString], change: impl FnOnce(&mut std::process::Command)) -> i32 {
        let mut c = std::process::Command::new(&command[0]);
        c.args(&command[1..]);
        change(&mut c);
        match c.status() {
            Ok(s) => s.code().unwrap_or_else(|| 128 + std::os::unix::process::ExitStatusExt::signal(&s).unwrap_or(0)),
            Err(e) => {
                eprintln!("{name}: {}: {e}", command[0].display());
                if e.kind() == std::io::ErrorKind::NotFound { 127 } else { 126 }
            }
        }
    }

    /// `env [-i] [-u NAME] [-C FOLDER] [NAME=VALUE...] [COMMAND [ARGS...]]`
    fn env(args: Vec<OsString>) -> i32 {
        let mut words = args.into_iter().skip(1).peekable();
        let (mut empty, mut without, mut folder, mut set) = (false, vec![], None, vec![]);
        while let Some(w) = words.peek().map(|w| w.to_string_lossy().into_owned()) {
            match &*w {
                "-" | "-i" | "--ignore-environment" => empty = true,
                "-u" | "-C" => {
                    words.next();
                    let Some(value) = words.peek().cloned() else {
                        eprintln!("env: {w} needs a value");
                        return 125;
                    };
                    if w == "-u" { without.push(value) } else { folder = Some(value) }
                }
                "--" => {
                    words.next();
                    break;
                }
                _ if w.starts_with('-') => {
                    eprintln!("env: unknown option {w}\nusage: env [-i] [-u NAME] [-C FOLDER] [NAME=VALUE...] [COMMAND [ARGS...]]");
                    return 125;
                }
                _ => break,
            }
            words.next();
        }
        while let Some((k, v)) = words.peek().and_then(|w| w.to_str()?.split_once('=')) {
            set.push((k.to_owned(), v.to_owned()));
            words.next();
        }
        let command: Vec<OsString> = words.collect();
        if command.is_empty() {
            let mut all: Vec<(OsString, OsString)> = if empty { vec![] } else { std::env::vars_os().collect() };
            all.retain(|(k, _)| !without.contains(k) && !set.iter().any(|s| k == &*s.0));
            all.extend(set.into_iter().map(|(k, v)| (k.into(), v.into())));
            for (k, v) in all {
                println!("{}={}", k.display(), v.display());
            }
            return 0;
        }
        run("env", &command, |c| {
            if empty {
                c.env_clear();
            }
            for name in without {
                c.env_remove(name);
            }
            c.envs(set);
            if let Some(folder) = folder {
                c.current_dir(folder);
            }
        })
    }

    /// `nice [-n NUMBER] COMMAND`: Mac OS has no priorities between programs.
    fn nice(args: Vec<OsString>) -> i32 {
        let skip = match args.get(1).map(|a| a.to_string_lossy()) {
            Some(a) if a == "-n" => 3,
            Some(a) if a.starts_with('-') => 2,
            _ => 1,
        };
        match args.get(skip..).filter(|c| !c.is_empty()) {
            Some(command) => run("nice", command, |_| {}),
            None => {
                println!("0");
                0
            }
        }
    }

    /// `nohup COMMAND`
    fn nohup(args: Vec<OsString>) -> i32 {
        if args.len() < 2 {
            eprintln!("usage: nohup COMMAND [ARGS...]");
            return 125;
        }
        // SAFETY: a plain call; the program that starts keeps a signal that is ignored.
        unsafe { signal(SIGHUP, SIG_IGN) };
        run("nohup", &args[1..], |_| {})
    }

    /// `install [-cpsv] [-D] [-m MODE] FILE... TARGET`, and `install -d [-m MODE] FOLDER...`
    fn install(args: Vec<OsString>) -> i32 {
        let (mut mode, mut folders, mut parents, mut target) = ("755".to_owned(), false, false, None);
        let mut files: Vec<PathBuf> = vec![];
        let mut words = args.into_iter().skip(1);
        while let Some(w) = words.next() {
            let text = w.to_string_lossy().into_owned();
            if !text.starts_with('-') || text == "-" {
                files.push(w.into());
                continue;
            }
            if let Some(m) = text.strip_prefix("--mode=") {
                mode = m.into();
                continue;
            }
            let mut flags = text[1..].chars();
            while let Some(f) = flags.next() {
                match f {
                    'd' => folders = true,
                    'D' => parents = true,
                    'c' | 'p' | 's' | 'v' | 'C' => {}
                    'm' | 'o' | 'g' | 't' => {
                        let rest: String = flags.by_ref().collect();
                        let value = if rest.is_empty() { words.next() } else { Some(rest.into()) };
                        let Some(value) = value else {
                            eprintln!("install: -{f} needs a value");
                            return 2;
                        };
                        match f {
                            'm' => mode = value.to_string_lossy().into_owned(),
                            't' => target = Some(PathBuf::from(value)),
                            _ => {} // the Mac's files have no owner
                        }
                    }
                    _ => {
                        eprintln!("install: unknown option {text}");
                        return 2;
                    }
                }
            }
        }
        let Some(bits) = new_mode(&mode, 0, folders) else {
            eprintln!("install: bad mode {mode}");
            return 2;
        };
        if !folders && target.is_none() && files.len() > 1 {
            target = files.pop();
        }
        if files.is_empty() || !folders && target.is_none() {
            eprintln!("usage: install [-D] [-m MODE] FILE... TARGET\n       install -d [-m MODE] FOLDER...");
            return 2;
        }
        let to = target.unwrap_or_default();
        let into = to.is_dir() || files.len() > 1;
        let mut failed = 0;
        for file in &files {
            let done = if folders {
                std::fs::create_dir_all(file)
            } else {
                let to = if into { to.join(file.file_name().unwrap_or_default()) } else { to.clone() };
                let made = if parents { to.parent().map_or(Ok(()), std::fs::create_dir_all) } else { Ok(()) };
                made.and_then(|()| {
                    // Not into the old file: it may be a locked one, or a program that runs.
                    if to.is_file() {
                        std::fs::remove_file(&to)?;
                    }
                    std::fs::copy(file, &to)?;
                    set_mode(&to, bits)
                })
            };
            if let Err(e) = done {
                eprintln!("install: {}: {e}", file.display());
                failed = 1;
            }
        }
        failed
    }

    fn user() -> String {
        std::env::var("USER").unwrap_or_else(|_| "mac".into())
    }

    /// `id [-u|-g|-G|-n]`: the one user of the Mac is number 0, as for the C library.
    fn id(args: Vec<OsString>) -> i32 {
        let flags: String = args[1..].iter().map(|a| a.to_string_lossy().into_owned()).filter(|a| a.starts_with('-')).collect();
        if flags.contains('n') {
            println!("{}", user());
        } else if flags.contains(['u', 'g', 'G']) {
            println!("0");
        } else {
            println!("uid=0({0}) gid=0({0})", user());
        }
        0
    }

    fn whoami(_: Vec<OsString>) -> i32 {
        println!("{}", user());
        0
    }

    fn hostname(_: Vec<OsString>) -> i32 {
        let mut name = [0u8; 256];
        // SAFETY: the buffer and its length.
        if unsafe { gethostname(name.as_mut_ptr().cast(), name.len()) } != 0 {
            eprintln!("hostname: {}", std::io::Error::last_os_error());
            return 1;
        }
        println!("{}", String::from_utf8_lossy(name.split(|c| *c == 0).next().unwrap_or_default()));
        0
    }

    /// `nproc [--all] [--ignore=N]`: the processors that Mac OS gives to tasks of Multiprocessing Services, which
    /// programs are too. Never less than one.
    fn nproc(args: Vec<OsString>) -> i32 {
        let mut ignore = 0;
        let mut words = args[1..].iter().map(|a| a.to_string_lossy());
        while let Some(word) = words.next() {
            let number = match word.as_ref() {
                "--all" => continue,
                "--ignore" => words.next(),
                w => w.strip_prefix("--ignore=").map(|n| n.to_owned().into()),
            };
            match number.as_ref().map(|n| n.parse::<usize>()) {
                Some(Ok(n)) => ignore = n,
                _ => {
                    eprintln!("usage: nproc [--all] [--ignore=N]");
                    return 1;
                }
            }
        }
        let n = std::thread::available_parallelism().map_or(1, |n| n.get());
        println!("{}", n.saturating_sub(ignore).max(1));
        0
    }

    fn tty(args: Vec<OsString>) -> i32 {
        let yes = std::io::IsTerminal::is_terminal(&std::io::stdin());
        if args.get(1).is_none_or(|a| a != "-s") {
            println!("{}", if yes { "/dev/tty" } else { "not a tty" });
        }
        i32::from(!yes)
    }
}

#[cfg(test)]
mod tests {
    use super::new_mode;

    #[test]
    fn modes() {
        assert_eq!(new_mode("755", 0, false), Some(0o755));
        assert_eq!(new_mode("+x", 0o644, false), Some(0o755));
        assert_eq!(new_mode("-x", 0o755, false), Some(0o644));
        assert_eq!(new_mode("u=rw,go-w", 0o777, false), Some(0o655));
        assert_eq!(new_mode("a+r-w", 0o222, false), Some(0o444));
        assert_eq!(new_mode("u+X", 0o644, false), Some(0o644));
        assert_eq!(new_mode("u+X", 0o644, true), Some(0o744));
        assert_eq!(new_mode("go=", 0o755, false), Some(0o700));
        for bad in ["", "x", "+q", "999", "u", "-R", "-v"] {
            assert_eq!(new_mode(bad, 0, false), None, "{bad}");
        }
    }
}
