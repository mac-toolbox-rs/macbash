//! Who logs in: the owner of the Mac, or another user of its Multiple Users.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Who a connection's sessions run for.
#[derive(Clone, Debug, PartialEq)]
pub struct Login {
    pub name: String,
    pub home: PathBuf,
    /// For another user than the owner: the account's own name ("Bob Lee"), in the Mac's letters. The C library keeps
    /// such a session out of what is not this user's (`mac_spawn_user`).
    pub account: Option<Vec<u8>>,
}

/// So many wrong passwords in a row, from everybody together, end password logins for a while.
const WRONG: u32 = 10;
const PAUSE: Duration = Duration::from_secs(300);

#[derive(Default)]
pub struct Guesses {
    wrong: u32,
    until: Option<Instant>,
}

impl Guesses {
    pub fn paused(&self) -> bool {
        self.until.is_some_and(|t| Instant::now() < t)
    }

    pub fn note(&mut self, right: bool) {
        self.wrong = if right { 0 } else { self.wrong + 1 };
        self.until = None;
        if self.wrong >= WRONG {
            crate::log!("{WRONG} wrong passwords in a row: no more for {} minutes", PAUSE.as_secs() / 60);
            self.until = Some(Instant::now() + PAUSE);
            self.wrong = 0;
        }
    }
}

/// Whether `password` is the one of `account`. Mac OS 9 keeps the MD5 of the password in capital letters, in a
/// file in the system's Preferences folder: a record of 512 bytes for each account.
pub fn password_is(records: &[u8], account: &[u8], password: &str) -> bool {
    // An account without a password lets everybody at the Mac in, but not everybody on the network.
    if password.is_empty() || !password.is_ascii() {
        return false;
    }
    let given = md5(password.to_ascii_uppercase().as_bytes());
    // Every byte is looked at, so that the time says nothing.
    record(records, account).is_some_and(|r| r[LOCKED] == 0 && r[DIGEST..DIGEST + 16].iter().zip(given).fold(0, |d, (a, b)| d | (a ^ b)) == 0)
}

/// Whether "Can log in" is off for `account` in the control panel Multiple Users.
pub fn is_locked(records: &[u8], account: &[u8]) -> bool {
    record(records, account).is_some_and(|r| r[LOCKED] != 0)
}

const NAME: usize = 0x10;
const DIGEST: usize = 0x38;
const LOCKED: usize = 0x8d;

fn record<'a>(records: &'a [u8], account: &[u8]) -> Option<&'a [u8]> {
    records.get(0xe00..)?.chunks_exact(512).find(|r| {
        // The first byte is 0x80 and more in a record that is used.
        r[0] & 0x80 != 0 && r[1] == 1 && r[NAME + 1..DIGEST].get(..r[NAME].into()) == Some(account)
    })
}

pub fn password_file(preferences: &Path) -> PathBuf {
    preferences.join("Multi-User Items/Users/Users DB.data")
}

/// The digest of RFC 1321, which is good for nothing else any more than for reading that file.
fn md5(text: &[u8]) -> [u8; 16] {
    const TURN: [[u32; 4]; 4] = [[7, 12, 17, 22], [5, 9, 14, 20], [4, 11, 16, 23], [6, 10, 15, 21]];
    let mut sum = [0x6745_2301u32, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    let mut all = text.to_vec();
    all.push(0x80);
    all.resize((all.len() + 8).next_multiple_of(64) - 8, 0);
    all.extend((text.len() as u64 * 8).to_le_bytes());
    for block in all.chunks_exact(64) {
        let word = |i: usize| u32::from_le_bytes([block[4 * i], block[4 * i + 1], block[4 * i + 2], block[4 * i + 3]]);
        let [mut a, mut b, mut c, mut d] = sum;
        for i in 0..64 {
            let (f, at) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), 7 * i % 16),
            };
            let constant = (((i + 1) as f64).sin().abs() * 4_294_967_296.0) as u32;
            let turned = a.wrapping_add(f).wrapping_add(constant).wrapping_add(word(at)).rotate_left(TURN[i / 16][i % 4]);
            (a, d, c, b) = (d, c, b, b.wrapping_add(turned));
        }
        for (s, v) in sum.iter_mut().zip([a, b, c, d]) {
            *s = s.wrapping_add(v);
        }
    }
    let mut out = [0; 16];
    for (o, s) in out.chunks_exact_mut(4).zip(sum) {
        o.copy_from_slice(&s.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: [u8; 16]) -> String {
        b.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn digests() {
        // from RFC 1321
        assert_eq!(hex(md5(b"")), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(hex(md5(b"message digest")), "f96b697d7cb7938d525a2f31aaf161d0");
        let long = b"12345678901234567890123456789012345678901234567890123456789012345678901234567890";
        assert_eq!(hex(md5(long)), "57edf4a22be3c955ac49da2e2107b67a");
    }

    #[test]
    fn passwords() {
        let mut file = vec![0; 0xe00 + 3 * 512];
        for (i, (used, name, password)) in [(0x82, "Ann", "TEST ONE"), (0x81, "Bob Lee", ""), (0, "Old", "TEST ONE")].iter().enumerate() {
            let r = &mut file[0xe00 + i * 512..][..512];
            (r[0], r[1], r[0x10]) = (*used, 1, name.len() as u8);
            r[0x11..0x11 + name.len()].copy_from_slice(name.as_bytes());
            r[0x38..0x48].copy_from_slice(&md5(password.as_bytes()));
        }
        assert!(password_is(&file, b"Ann", "Test one") && password_is(&file, b"Ann", "TEST ONE"));
        for (account, password) in [("Ann", "test two"), ("Ann", ""), ("An", "test one"), ("Bob Lee", ""), ("Bob Lee", "test one"), ("Old", "test one")] {
            assert!(!password_is(&file, account.as_bytes(), password), "{account} {password}");
        }
        assert!(!is_locked(&file, b"Ann") && !is_locked(&file, b"Nobody"));
        file[0xe00 + 0x8d] = 1;
        assert!(is_locked(&file, b"Ann") && !is_locked(&file, b"Bob Lee") && !password_is(&file, b"Ann", "test one"));
        assert!(!password_is(&file[..100], b"Ann", "test one") && !password_is(&[], b"Ann", "test one"));
    }

    #[test]
    fn stops_guesses() {
        let mut g = Guesses::default();
        (0..9).for_each(|_| g.note(false));
        g.note(true);
        (0..9).for_each(|_| g.note(false));
        assert!(!g.paused());
        g.note(false);
        assert!(g.paused());
    }
}
