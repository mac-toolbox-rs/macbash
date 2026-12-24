//! The one user of a classic Mac, for `-user`, `-group`, `-ls` and `-printf %u`: number 0, by the name in USER.

use std::io;

/// A user, with the parts of `nix::unistd::User` that `find` uses.
pub struct User {
    pub uid: nix::unistd::Uid,
}

/// A group, with the parts of `nix::unistd::Group` that `find` uses.
pub struct Group {
    pub gid: nix::unistd::Gid,
}

fn name() -> String {
    std::env::var("USER").unwrap_or_else(|_| "mac".into())
}

impl User {
    pub fn from_name(user: &str) -> nix::Result<Option<Self>> {
        Ok((user == name()).then(|| Self { uid: nix::unistd::Uid::from_raw(0) }))
    }

    pub fn from_uid(uid: nix::unistd::Uid) -> nix::Result<Option<Self>> {
        Ok((uid.as_raw() == 0).then_some(Self { uid }))
    }
}

impl Group {
    pub fn from_name(group: &str) -> nix::Result<Option<Self>> {
        Ok((group == name()).then(|| Self { gid: nix::unistd::Gid::from_raw(0) }))
    }

    pub fn from_gid(gid: nix::unistd::Gid) -> nix::Result<Option<Self>> {
        Ok((gid.as_raw() == 0).then_some(Self { gid }))
    }
}

pub fn uid2usr(id: u32) -> io::Result<String> {
    if id == 0 { Ok(name()) } else { Err(io::ErrorKind::NotFound.into()) }
}

pub fn gid2grp(id: u32) -> io::Result<String> {
    uid2usr(id)
}
