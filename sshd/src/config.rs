//! What the command line and the files in the server's folder say.

use std::path::{Path, PathBuf};

use sunset::{PubKey, SignKey};

use crate::accounts::{Guesses, Login, is_locked, password_file, password_is};

const USAGE: &str = "usage: sshd [FOLDER]
  FOLDER has host_key (an ed25519 key made by ssh-keygen), authorized_keys (the ssh-ed25519
  keys that may log in, with those in .ssh/authorized_keys of the home) and settings, with lines like these:
    root /Work/Unix        the folder that is \"/\" for the programs, where the Mac has no other
    home /Work/me          where a session begins; default on a Mac: the user's, /home/NAME
    shell /usr/bin/bash    that is the default
    sftp /Work/sftp        the program for SFTP; default: sftp-server in FOLDER
    log /Work/log.txt      default: /var/log/sshd.log on a Mac, else log.txt in FOLDER; - is standard
                           output
    port 22
    address 0.0.0.0
    passwords no           the users of Multiple Users log in with a key only, and not with their password
    connect 192.0.2.1:2299 also call this computer, where tools/answer.py waits: for a Mac
                           that nobody can connect to; several such lines are tried in turn
  Without FOLDER, on a Mac: the folder \"SSH Server\" in Preferences.
       sshd on | off | status
  Turns the server of this Mac on (now, and each time the Mac starts) or off, or tells which it is.
       sshd install [--start] [FOLDER]
  Makes the server start with this Mac, and with --start also now. FOLDER (default: ssh) has sshd and sftp-server, and
  may have host_key, authorized_keys and settings to add. Without a host_key one is made.
       sshd setup --to FOLDER --user NAME [--package NAME ...] FILES
  Copies MacBash from its disk: what the window of Install MacBash does before it sets up keys and the server.";

pub struct Config {
    pub address: String,
    pub port: u16,
    /// Where to call.
    pub connect: Vec<String>,
    pub home: PathBuf,
    pub shell: PathBuf,
    pub sftp: PathBuf,
    pub host_key: SignKey,
    /// The files with the keys that may log in, and the keys in them when the server started.
    lists: [PathBuf; 2],
    pub keys: Vec<[u8; 32]>,
    passwords: bool,
    owner: String,
    guesses: std::cell::RefCell<Guesses>,
}

impl Config {
    /// Reads the settings and the keys, and opens the log.
    pub fn read(folder: Option<String>) -> Result<Self, String> {
        // Only the Mac's own start names no folder.
        let starts = folder.is_none();
        let folder = match folder {
            Some(f) if f.starts_with('-') => return Err(USAGE.into()),
            Some(f) => PathBuf::from(f),
            None => crate::install::settings_folder().ok_or(USAGE)?,
        };
        // Relative paths would change their meaning in a session.
        let folder = std::path::absolute(&folder).map_err(|e| e.to_string())?;
        let file = folder.join("settings");
        let text = String::from_utf8_lossy(&read(&file)?).replace('\r', "\n");
        let settings = settings(&text).map_err(|line| format!("{}: \"{line}\" is no setting", file.display()))?;
        let get = |name: &str| settings.iter().rev().find(|(n, _)| n == name).map(|(_, v)| v.as_str());
        let path = |name: &str| get(name).map(PathBuf::from);

        if let Some(root) = get("root") {
            crate::system::set_unix_root(root);
        }
        let on_mac = crate::system::unix_root().is_some();
        if on_mac {
            crate::system::for_owner();
        }
        match get("log") {
            Some("-") => {}
            Some(log) => crate::system::log_to(Path::new(log)),
            None if on_mac => crate::system::log_to(Path::new("/var/log/sshd.log")),
            None => crate::system::log_to(&folder.join("log.txt")),
        }
        crate::install::remove_replaced(&folder);
        if starts {
            crate::install::tidy();
        }

        let home = path("home").or_else(|| on_mac.then(|| crate::system::user().1));
        let home = home.ok_or_else(|| format!("{} does not say home", file.display()))?;
        let port = match get("port") {
            Some(p) => p.parse().map_err(|_| format!("{}: port {p}", file.display()))?,
            None => 22,
        };
        let key = folder.join("host_key");
        let host_key = SignKey::from_openssh(read(&key)?).map_err(|e| format!("{}: {e}", key.display()))?;
        let lists = lists(&folder, &home);
        let keys = may(&lists);
        if keys.is_empty() {
            // The files are read at each login, so one that is added later counts.
            crate::log!("nobody may log in yet: no ssh-ed25519 key in {} or {}", lists[0].display(), lists[1].display());
        }
        Ok(Self {
            address: get("address").unwrap_or("0.0.0.0").into(),
            port,
            connect: settings.iter().filter(|(n, _)| n == "connect").map(|(_, v)| v.clone()).collect(),
            shell: path("shell").unwrap_or_else(|| "/usr/bin/bash".into()),
            sftp: path("sftp").unwrap_or_else(|| folder.join("sftp-server")),
            home,
            host_key,
            lists,
            keys,
            passwords: get("passwords") != Some("no"),
            owner: crate::system::user().0,
            guesses: Default::default(),
        })
    }

    /// Whose name a client gave. While this Mac has one user, every name is the owner's.
    pub fn login(&self, name: &str) -> Option<Login> {
        if name == self.owner || !crate::system::multiple_users() {
            return Some(Login { name: self.owner.clone(), home: self.home.clone(), account: None });
        }
        let (home, account) = crate::system::account(&name.to_ascii_lowercase())?;
        Some(Login { name: name.to_ascii_lowercase(), home, account: Some(account) })
    }

    pub fn may_log_in(&self, who: &Login, key: &PubKey) -> bool {
        // The files are read again for each login, so that a change in them counts at once.
        let own = [who.home.join(".ssh/authorized_keys")];
        let lists: &[PathBuf] = if who.account.is_some() { &own } else { &self.lists };
        // While the control panel is open, nobody can read what it says.
        let locked = who.account.as_ref().is_some_and(|a| records().is_ok_and(|r| is_locked(&r, a)));
        !locked && matches!(key, PubKey::Ed25519(k) if may(lists).contains(&k.key.0))
    }

    /// Whether passwords are of use at all.
    pub fn takes_passwords(&self) -> bool {
        self.passwords && crate::system::multiple_users()
    }

    /// Whether it is this user's password on the Mac. The owner has none here.
    pub fn password_is(&self, who: Option<&Login>, password: &str) -> bool {
        let mut guesses = self.guesses.borrow_mut();
        if !self.takes_passwords() || guesses.paused() {
            return false;
        }
        let right = who.and_then(|w| w.account.as_ref()).is_some_and(|account| {
            match records() {
                Ok(records) => password_is(&records, account, password),
                Err(e) => {
                    // The control panel Multiple Users keeps the file to itself while it is open.
                    crate::log!("can't read the passwords: {e}");
                    false
                }
            }
        });
        guesses.note(right);
        right
    }
}

/// What Mac OS knows of the accounts of Multiple Users.
fn records() -> Result<Vec<u8>, String> {
    read(&password_file(&crate::install::preferences()?))
}

/// The files with keys: the server's own, and the user's, where other computers have it.
fn lists(folder: &Path, home: &Path) -> [PathBuf; 2] {
    [folder.join("authorized_keys"), home.join(".ssh/authorized_keys")]
}

/// The keys in the files. One that can't be read has none.
fn may(lists: &[PathBuf]) -> Vec<[u8; 32]> {
    lists.iter().filter_map(|l| std::fs::read(l).ok()).flat_map(|text| authorized(&String::from_utf8_lossy(&text))).collect()
}

/// How many keys may log in to the server with this folder.
#[cfg(target_os = "macosclassic")]
pub fn key_count(folder: &Path) -> usize {
    let text = std::fs::read(folder.join("settings")).unwrap_or_default();
    let settings = settings(&String::from_utf8_lossy(&text).replace('\r', "\n")).unwrap_or_default();
    let home = settings.iter().rev().find(|(n, _)| n == "home").map_or_else(|| crate::system::user().1, |(_, v)| v.into());
    may(&lists(folder, &home)).len()
}

/// `sshd passwords [on | off]`: whether the users of Multiple Users can log in with their password on the Mac.
pub fn passwords(say: Option<&str>) -> Result<(), String> {
    let folder = crate::install::settings_folder().ok_or("no Preferences folder")?;
    let file = folder.join("settings");
    let text = String::from_utf8_lossy(&std::fs::read(&file).unwrap_or_default()).replace('\r', "\n");
    match say {
        None => {
            let settings = settings(&text).map_err(|line| format!("{}: \"{line}\" is no setting", file.display()))?;
            let no = settings.iter().rev().find(|(n, _)| n == "passwords").is_some_and(|(_, v)| v == "no");
            println!("{}", if no { "off" } else { "on" });
        }
        Some(state @ ("on" | "off")) => {
            crate::install::owner_only()?;
            std::fs::write(&file, with_passwords(&text, state == "on")).map_err(|e| format!("{}: {e}", file.display()))?;
            println!("Passwords are {state}, from the next start of the server.");
        }
        Some(_) => return Err("passwords on, or passwords off".into()),
    }
    Ok(())
}

/// The settings with passwords on, which is what they are without a line for them, or off.
fn with_passwords(text: &str, on: bool) -> String {
    let others = text.lines().filter(|l| l.split_whitespace().next() != Some("passwords"));
    others.chain((!on).then_some("passwords no")).map(|l| format!("{l}\n")).collect()
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The names and values in a settings file, or the line that is none.
fn settings(text: &str) -> Result<Vec<(String, String)>, String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|line| match line.split_once(char::is_whitespace) {
            Some((name @ ("root" | "home" | "shell" | "sftp" | "log" | "port" | "address" | "connect" | "passwords"), value)) => {
                Ok((name.into(), value.trim().into()))
            }
            _ => Err(line.into()),
        })
        .collect()
}

/// The ed25519 keys in an `authorized_keys` file. A line with options before the key is skipped:
/// they limit what a key may do, and this server would not know how.
fn authorized(text: &str) -> Vec<[u8; 32]> {
    let mut keys = vec![];
    // A Mac's text file has a return at the end of a line.
    for line in text.split(['\n', '\r']).map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let mut words = line.split_ascii_whitespace();
        let key = match words.next() {
            Some("ssh-ed25519") => words.next().and_then(key_bytes),
            _ => None,
        };
        match key {
            Some(k) => keys.push(k),
            None => crate::log!("authorized_keys: skipped a line that is not \"ssh-ed25519 KEY\""),
        }
    }
    keys
}

/// The 32 bytes of a key in base64: the text "ssh-ed25519" and the key, each after its length.
fn key_bytes(text: &str) -> Option<[u8; 32]> {
    let blob = base64(text)?;
    let key = blob.strip_prefix(b"\0\0\0\x0bssh-ed25519\0\0\0\x20")?;
    key.try_into().ok()
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut bits, mut have) = (vec![], 0u32, 0);
    for c in text.trim_end_matches('=').bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(v);
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((bits >> have) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIAABAgMEBQYHCAkKCwwNDg8QERITFBUWFxgZGhscHR4f";

    #[test]
    fn reads_settings() {
        let got = settings("# a\n\nhome /Mac HD/My files \nport\t2200\n").unwrap();
        assert_eq!(got, [("home".into(), "/Mac HD/My files".into()), ("port".into(), "2200".into())]);
        for name in ["root", "home", "shell", "sftp", "log", "port", "address", "connect", "passwords"] {
            assert!(USAGE.contains(&format!("\n    {name} ")) && settings(&format!("{name} x")).is_ok(), "{name}");
        }
        assert_eq!(settings("home /a\nprot 1\n"), Err("prot 1".into()));
    }

    #[test]
    fn turns_passwords_off() {
        let off = with_passwords("root /a\npasswords yes\nport 22", false);
        assert_eq!(off, "root /a\nport 22\npasswords no\n");
        assert_eq!(with_passwords(&off, true), "root /a\nport 22\n");
    }

    #[test]
    fn reads_keys() {
        let want: Vec<u8> = (0..32).collect();
        let text = format!("# mine\n\nssh-ed25519 {KEY} me@here\r\nssh-rsa AAAA x\ncommand=\"ls\" ssh-ed25519 {KEY}\nssh-ed25519 AAAA\n");
        let keys = authorized(&text);
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].to_vec(), want);
    }
}
