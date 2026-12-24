//! What is in ~/.ssh: the keys, the computers that are trusted, and the settings.

use std::io::Write;
use std::path::PathBuf;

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

/// The keys to try. A file that was named must be there.
pub fn keys(named: &[String], verbose: bool) -> Result<Vec<SignKey>, String> {
    let mut keys = vec![];
    let usual = folder().join("id_ed25519");
    let files: Vec<PathBuf> = if named.is_empty() { vec![usual.clone()] } else { named.iter().map(|n| n.strip_prefix("~/").map_or_else(|| n.into(), |n| std::env::home_dir().unwrap_or_default().join(n))).collect() };
    for file in files {
        match text(file.clone()) {
            Ok(t) => keys.push(SignKey::from_openssh(t).map_err(|_| format!("{}: not an ed25519 key without a passphrase", file.display()))?),
            Err(e) if named.is_empty() => {
                if verbose {
                    eprintln!("ssh: {}: {e}", file.display());
                }
                return Err("you have no key yet. Make one with ssh-keygen, and give the other computer the line that it shows".into());
            }
            Err(e) => return Err(format!("{}: {e}", file.display())),
        }
    }
    Ok(keys)
}

/// ssh-keygen: makes ~/.ssh/id_ed25519 (or -f FILE), and shows the public key.
pub fn keygen() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    if args.iter().any(|a| a.starts_with('-') && !matches!(a.as_str(), "-t" | "-f" | "-C" | "-N" | "-q")) || after("-t").is_some_and(|t| t != "ed25519") || after("-N").is_some_and(|n| !n.is_empty()) {
        return Err("usage: ssh-keygen [-t ed25519] [-f FILE] [-C COMMENT]\nIt makes an ed25519 key without a passphrase.".into());
    }
    let file = after("-f").map_or_else(|| folder().join("id_ed25519"), PathBuf::from);
    let public = PathBuf::from(format!("{}.pub", file.display()));
    if file.exists() {
        println!("{} is there already. Its public key:\n{}", file.display(), text(public).unwrap_or_default().trim_end());
        return Ok(());
    }
    if let Some(folder) = file.parent().filter(|f| !f.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    let SignKey::Ed25519(ref key) = SignKey::generate(KeyType::Ed25519, None).map_err(|e| e.to_string())? else { return Err("no key".into()) };
    let comment = after("-C").unwrap_or_else(|| "mac-os-9".into());
    let pair = ssh_key::private::Ed25519Keypair::from_bytes(&key.to_keypair_bytes()).map_err(|e| e.to_string())?;
    let mut private = ssh_key::PrivateKey::from(pair);
    private.set_comment(comment.clone());
    let private = private.to_openssh(ssh_key::LineEnding::LF).map_err(|e| e.to_string())?;
    let line = format!("{} {comment}\n", public_text(&key.verifying_key().to_bytes()));
    use std::os::unix::fs::OpenOptionsExt;
    let mut new = std::fs::OpenOptions::new();
    let made = new.write(true).create_new(true).mode(0o600).open(&file).and_then(|mut f| f.write_all(private.as_bytes()));
    made.and_then(|()| std::fs::write(&public, &line)).map_err(|e| format!("{}: {e}", file.display()))?;
    println!("Made {}. Keep it private. Give this line, its public key, to the computers that are to let you in:\n{line}", file.display());
    println!("Mac OS 9 has no strong source of random numbers. Where that matters, make the key on another computer and copy it here.");
    Ok(())
}
