//! What is in ~/.ssh: the keys, the computers that are trusted, and the settings.

use std::io::Write;
use std::path::{Path, PathBuf};

use sunset::{KeyType, SignKey};

fn folder() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| "/".into()).join(".ssh")
}

/// A Mac's text file may have returns.
fn text(file: PathBuf) -> std::io::Result<String> {
    Ok(String::from_utf8_lossy(&std::fs::read(file)?).replace('\r', "\n"))
}

fn matches(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern.eq_ignore_ascii_case(name),
        Some((head, rest)) => name.strip_prefix(head).is_some_and(|n| rest.is_empty() || (0..=n.len()).any(|i| n.is_char_boundary(i) && matches(rest, &n[i..]))),
    }
}

/// Reads the settings for `host`, and gives its real name.
pub fn configure(host: &str, set: &mut dyn FnMut(&str, &str) -> Result<(), String>) -> Result<String, String> {
    let (mut real, mut ours) = (None, true);
    for line in text(folder().join("config")).unwrap_or_default().lines() {
        let line = line.trim();
        let Some((name, value)) = line.split_once([' ', '\t', '=']).filter(|_| !line.starts_with('#')) else { continue };
        let value = value.trim_start_matches([' ', '\t', '=']).trim_matches('"');
        match name.to_ascii_lowercase().as_str() {
            "host" => ours = value.split_whitespace().any(|p| matches(p, host)) && !value.split_whitespace().any(|p| p.strip_prefix('!').is_some_and(|p| matches(p, host))),
            "match" => ours = false,
            "hostname" if ours => real = real.or_else(|| Some(value.replace("%h", host))),
            _ if ours => set(name, value)?,
            _ => {}
        }
    }
    Ok(real.unwrap_or_else(|| host.into()))
}

pub enum Known {
    Yes,
    Other,
    No,
}

/// The public key as in OpenSSH's files: "ssh-ed25519 BASE64"
pub fn public_text(key: &[u8; 32]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    // 51 bytes, so there is nothing to fill up.
    let blob = [&b"\0\0\0\x0bssh-ed25519\0\0\0\x20"[..], key].concat();
    let mut text = String::from("ssh-ed25519 ");
    for b in blob.chunks(3) {
        let bits = u32::from(b[0]) << 16 | u32::from(b[1]) << 8 | u32::from(b[2]);
        text.extend([18, 12, 6, 0].map(|s| DIGITS[(bits >> s & 63) as usize] as char));
    }
    text
}

pub fn known(name: &str, key: &str) -> Known {
    let mut found = Known::No;
    for line in text(folder().join("known_hosts")).unwrap_or_default().lines() {
        let mut words = line.splitn(2, ' ');
        let (Some(names), Some(its)) = (words.next(), words.next()) else { continue };
        if names.starts_with('#') || !names.split(',').any(|n| matches(n, name)) || !its.starts_with("ssh-ed25519 ") {
            continue;
        }
        if its.trim() == key || its.starts_with(&format!("{key} ")) {
            return Known::Yes;
        }
        found = Known::Other;
    }
    found
}

pub fn remember(name: &str, key: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(folder())?;
    let mut file = std::fs::OpenOptions::new().append(true).create(true).open(folder().join("known_hosts"))?;
    writeln!(file, "{name} {key}")
}

/// The keys to try. A file that was named must be there; without the usual one there may be a password.
pub fn keys(named: &[String], verbose: bool) -> Result<Vec<SignKey>, String> {
    let read = |file: &Path| {
        let text = text(file.into()).map_err(|e| format!("{}: {e}", file.display()))?;
        SignKey::from_openssh(text).map_err(|_| format!("{}: not an ed25519 key without a passphrase", file.display()))
    };
    if named.is_empty() {
        let usual = folder().join("id_ed25519");
        return Ok(match read(&usual) {
            Ok(key) => vec![key],
            Err(e) => {
                if verbose || usual.exists() {
                    eprintln!("ssh: {e}");
                }
                vec![]
            }
        });
    }
    named.iter().map(|n| read(&n.strip_prefix("~/").map_or_else(|| n.into(), |n| std::env::home_dir().unwrap_or_default().join(n)))).collect()
}

/// The text in a file, or with "-" what the program is given.
fn given(from: &str) -> Result<String, String> {
    if from == "-" {
        let mut all = vec![];
        std::io::Read::read_to_end(&mut std::io::stdin().lock(), &mut all).map_err(|e| e.to_string())?;
        return Ok(String::from_utf8_lossy(&all).replace('\r', "\n"));
    }
    text(from.into()).map_err(|e| format!("{from}: {e}"))
}

/// Writes a private key, which only its owner needs.
fn write_private(file: &Path, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut new = std::fs::OpenOptions::new();
    new.write(true).create_new(true).mode(0o600).open(file).and_then(|mut f| f.write_all(text.as_bytes()))
}

/// Makes the key pair in FILE, a private key from another computer, the user's own. The public key is in it too.
fn install(from: &str, replace: bool, check: bool) -> Result<(), String> {
    const BEGIN: &str = "-----BEGIN OPENSSH PRIVATE KEY-----";
    const END: &str = "-----END OPENSSH PRIVATE KEY-----";
    let all = given(from)?;
    let place = all.find(BEGIN).and_then(|b| Some((b, b + all[b..].find(END)? + END.len())));
    let Some((begin, end)) = place else {
        return Err(if all.contains(BEGIN) {
            "The end of the private key is missing.".into()
        } else if all.trim_start().starts_with("ssh-") {
            "This is a public key. The private key is in the file without .pub.".into()
        } else {
            "This is no private key of ssh-keygen. It begins with BEGIN OPENSSH PRIVATE KEY.".to_string()
        });
    };
    let lines: Vec<_> = all[begin..end].lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let given = format!("{}\n", lines.join("\n"));
    let key = ssh_key::PrivateKey::from_openssh(&given).map_err(|_| "This private key is damaged, or of a kind that does not work here. Use an ed25519 key: ssh-keygen -t ed25519.")?;
    if key.is_encrypted() {
        return Err("This key has a passphrase, which does not work here. On the other computer, take it off a copy of the key: ssh-keygen -p -f COPY.".into());
    }
    if key.algorithm() != ssh_key::Algorithm::Ed25519 {
        return Err(format!("This is a key of the kind {}. Only ed25519 works here: ssh-keygen -t ed25519.", key.algorithm()));
    }
    let SignKey::Ed25519(ref pair) = SignKey::from_openssh(&given).map_err(|_| "This private key does not work here.")? else { return Err("Only ed25519 keys work here.".into()) };
    let bare = public_text(&pair.verifying_key().to_bytes());
    let mut line = format!("{bare} {}\n", key.comment()).replace(" \n", "\n");
    // The public key may come along. It has to be the one that belongs to this private key.
    for l in [&all[..begin], &all[end..]].into_iter().flat_map(str::lines).map(|l| l.trim_matches(|c: char| c.is_whitespace() || c.is_control())).filter(|l| !l.is_empty()) {
        if l != bare && !l.starts_with(&format!("{bare} ")) {
            return Err("The public key does not belong to this private key.".into());
        }
        line = format!("{l}\n");
    }

    if check {
        println!("This key works here.");
        return Ok(());
    }

    let file = folder().join("id_ed25519");
    let public = folder().join("id_ed25519.pub");
    std::fs::create_dir_all(folder()).map_err(|e| e.to_string())?;
    if file.exists() {
        if text(file.clone()).is_ok_and(|t| t == given) {
            println!("This is your key pair already.");
            return Ok(());
        }
        if !replace {
            return Err(format!("{} is there already. With --replace it stays as id_ed25519.old.", file.display()));
        }
        for f in [&file, &public] {
            let old = PathBuf::from(format!("{}.old", f.display()));
            let _ = std::fs::remove_file(&old);
            if f.exists() {
                std::fs::rename(f, &old).map_err(|e| format!("{}: {e}", f.display()))?;
            }
        }
    }
    write_private(&file, &given).and_then(|()| std::fs::write(&public, &line)).map_err(|e| format!("{}: {e}", file.display()))?;
    println!("The key pair is installed. Its public key:\n{}", line.trim_end());
    Ok(())
}

/// Lets those with the public keys in FILE log in to this Mac.
fn allow(from: &str) -> Result<(), String> {
    let names = allow_in(&folder(), &given(from)?)?;
    println!("{names} may log in to this Mac. To take that back, remove the line from .ssh/authorized_keys in your home folder.");
    Ok(())
}

/// Adds the public keys in `given` to the list in `folder`, and gives their names.
fn allow_in(folder: &Path, given: &str) -> Result<String, String> {
    if given.contains("PRIVATE KEY") {
        return Err("This is a private key, which stays on the computer that it is for. Choose the public one, whose name ends in .pub.".into());
    }
    let mut keys = vec![];
    for line in given.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if !ssh_key::PublicKey::from_openssh(line).is_ok_and(|k| k.algorithm() == ssh_key::Algorithm::Ed25519) {
            return Err("This is no ed25519 public key. Such a file has a line that begins with ssh-ed25519.".into());
        }
        keys.push(line);
    }
    if keys.is_empty() {
        return Err("There is no key in this file.".into());
    }
    let file = folder.join("authorized_keys");
    let mut all = text(file.clone()).unwrap_or_default();
    let mut names = vec![];
    for key in keys {
        let mut words = key.splitn(3, ' ');
        let bare = format!("{} {}", words.next().unwrap_or_default(), words.next().unwrap_or_default());
        names.push(words.next().unwrap_or("This key"));
        if !all.lines().any(|l| l.trim() == bare || l.trim().starts_with(&format!("{bare} "))) {
            if !all.is_empty() && !all.ends_with('\n') {
                all.push('\n');
            }
            all.push_str(&format!("{key}\n"));
        }
    }
    std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&file, &all)).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(names.join(", "))
}

/// Another user of this Mac, whose home is HOME, gets a key pair that logs in here. The user takes the private key
/// from there to the other computer.
fn make_for(home: &str) -> Result<(), String> {
    let name = Path::new(home).file_name().ok_or("--for needs a home folder")?.to_string_lossy().into_owned();
    let folder = Path::new(home).join(".ssh");
    let file = folder.join("id_ed25519");
    if !file.exists() {
        make(&file, &format!("{name}@mac"))?;
    }
    let public = folder.join("id_ed25519.pub");
    allow_in(&folder, &text(public.clone()).map_err(|e| format!("{}: {e}", public.display()))?)?;
    println!("{name} may log in to this Mac with the key {}", file.display());
    Ok(())
}

/// ssh-keygen: makes ~/.ssh/id_ed25519 (or -f FILE), and shows the public key.
pub fn keygen() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--install", file] => return install(file, false, false),
        ["--check", file] => return install(file, false, true),
        ["--install", "--replace", file] => return install(file, true, false),
        ["--allow", file] => return allow(file),
        ["--for", home] => return make_for(home),
        _ => {}
    }
    let after = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    if args.iter().any(|a| a.starts_with('-') && !matches!(a.as_str(), "-t" | "-f" | "-C" | "-N" | "-q")) || after("-t").is_some_and(|t| t != "ed25519") || after("-N").is_some_and(|n| !n.is_empty()) {
        return Err("usage: ssh-keygen [-t ed25519] [-f FILE] [-C COMMENT]\n       ssh-keygen --install [--replace] FILE\n       ssh-keygen --allow FILE\n       ssh-keygen --check FILE\n       ssh-keygen --for HOME\nIt makes an ed25519 key without a passphrase. --install makes the private key FILE, from another computer, yours;\n--allow lets who has the public key in FILE log in to this Mac. FILE - is standard input.\n--check only tells if --install would work. --for gives another user of this Mac, with the home folder HOME,\na key pair that logs in here.".into());
    }
    let file = after("-f").map_or_else(|| folder().join("id_ed25519"), PathBuf::from);
    let public = PathBuf::from(format!("{}.pub", file.display()));
    if file.exists() {
        println!("{} is there already. Its public key:\n{}", file.display(), text(public).unwrap_or_default().trim_end());
        return Ok(());
    }
    let comment = after("-C").unwrap_or_else(|| "mac-os-9".into());
    let line = make(&file, &comment)?;
    println!("Made {}. Keep it private. Give this line, its public key, to the computers that are to let you in:\n{line}", file.display());
    println!("Mac OS 9 has no strong source of random numbers. Where that matters, make the key on another computer and copy it here.");
    Ok(())
}

/// Makes the pair FILE and FILE.pub, and gives the public key's line.
fn make(file: &Path, comment: &str) -> Result<String, String> {
    let public = PathBuf::from(format!("{}.pub", file.display()));
    if let Some(folder) = file.parent().filter(|f| !f.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    let SignKey::Ed25519(ref key) = SignKey::generate(KeyType::Ed25519, None).map_err(|e| e.to_string())? else { return Err("no key".into()) };
    let pair = ssh_key::private::Ed25519Keypair::from_bytes(&key.to_keypair_bytes()).map_err(|e| e.to_string())?;
    let mut private = ssh_key::PrivateKey::from(pair);
    private.set_comment(comment);
    let private = private.to_openssh(ssh_key::LineEnding::LF).map_err(|e| e.to_string())?;
    let line = format!("{} {comment}\n", public_text(&key.verifying_key().to_bytes()));
    let made = write_private(file, &private);
    made.and_then(|()| std::fs::write(&public, &line)).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(line)
}
