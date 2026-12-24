//! Makes the server start with the Mac. The system starts every background program (a file of the type
//! `appe`) that is in the Extensions folder, before the Finder, with no window.

use std::path::{Path, PathBuf};

/// The server's name in Extensions, and of its folder in Preferences.
#[cfg(target_os = "macosclassic")]
const NAME: &str = "SSH Server";
/// What is replaced goes here first: Mac OS removes no program that runs.
#[cfg(target_os = "macosclassic")]
const REPLACED: [&str; 2] = ["old sshd", "old sftp-server"];

#[cfg(not(target_os = "macosclassic"))]
pub fn settings_folder() -> Option<PathBuf> {
    None
}

#[cfg(not(target_os = "macosclassic"))]
pub fn remove_replaced(_: &Path) {}

#[cfg(not(target_os = "macosclassic"))]
pub fn install(_: &str, _: bool) -> Result<(), String> {
    Err("install is for Mac OS 9".into())
}

/// A folder of the system that is running, by the Folder Manager's name for it.
#[cfg(target_os = "macosclassic")]
fn system_folder(kind: &[u8; 4]) -> Result<PathBuf, String> {
    use std::os::unix::ffi::OsStringExt;
    unsafe extern "C" {
        fn FindFolder(volume: i16, kind: u32, create: u8, found: *mut i16, folder: *mut i32) -> i16;
        /// The SDK's C library: a folder's path, from malloc when the buffer is null.
        fn __mac_folder_path(volume: i16, folder: i32, buffer: *mut libc::c_char, size: usize) -> *mut libc::c_char;
    }
    const ON_SYSTEM_DISK: i16 = -32768;
    let (mut volume, mut folder) = (0, 0);
    // SAFETY: the calls get valid addresses, and the path is freed once.
    unsafe {
        let err = FindFolder(ON_SYSTEM_DISK, u32::from_be_bytes(*kind), 1, &raw mut volume, &raw mut folder);
        let path = if err == 0 { __mac_folder_path(volume, folder, std::ptr::null_mut(), 0) } else { std::ptr::null_mut() };
        if path.is_null() {
            return Err(format!("no folder {} ({err})", String::from_utf8_lossy(kind)));
        }
        let bytes = std::ffi::CStr::from_ptr(path).to_bytes().to_vec();
        libc::free(path.cast());
        Ok(std::ffi::OsString::from_vec(bytes).into())
    }
}

#[cfg(target_os = "macosclassic")]
pub fn settings_folder() -> Option<PathBuf> {
    system_folder(b"pref").ok().map(|p| p.join(NAME))
}

#[cfg(target_os = "macosclassic")]
pub fn remove_replaced(folder: &Path) {
    for name in REPLACED {
        let _ = std::fs::remove_file(folder.join(name));
    }
}

/// Removes the programs that `copy` put aside in the user's folder.
#[cfg(target_os = "macosclassic")]
pub fn remove_aside(home: &Path) {
    for name in ["old Terminal", "bin/old bash", "bin/old fetch", "ssh/old sshd", "ssh/old sftp-server"] {
        let _ = std::fs::remove_file(home.join(name));
    }
}
#[cfg(not(target_os = "macosclassic"))]
pub fn remove_aside(_: &Path) {}

#[cfg(target_os = "macosclassic")]
pub fn install(from: &str, copy_first: bool) -> Result<(), String> {
    use std::fs;
    let mut from = std::path::absolute(from).map_err(|e| e.to_string())?;
    if copy_first {
        let (home, name) = from.parent().zip(from.file_name()).ok_or("a disk can't be the folder")?;
        let preferences = system_folder(b"pref")?;
        let disk: PathBuf = preferences.components().take(2).collect();
        let to = disk.join("brush");
        println!("Copying to {}", to.display());
        // The shell's name was brush, and its settings brushrc, until 2026-12-24.
        if to.join("brushrc").exists() && !to.join("bashrc").exists() {
            fs::rename(to.join("brushrc"), to.join("bashrc")).map_err(|e| format!("{}/brushrc: {e}", to.display()))?;
        }
        copy_all(home, &to)?;
        if to.join("bin/bash").exists() {
            let _ = fs::remove_file(to.join("brush"));
        }
        from = to.join(name);
    }
    let home = from.parent().ok_or("a disk can't be the folder")?;
    let names = ["sshd", "sftp-server", "host_key", "authorized_keys"];
    for name in names {
        if !from.join(name).is_file() {
            return Err(format!("{} has no {name}", from.display()));
        }
    }
    let to = system_folder(b"pref")?.join(NAME);
    let server = system_folder(b"extn")?.join(NAME);
    fs::create_dir_all(&to).map_err(|e| format!("{}: {e}", to.display()))?;
    remove_replaced(&to);

    for ((name, target), old) in names.iter().zip([server.clone(), to.join("sftp-server")]).zip(REPLACED) {
        // The old one is still there when it runs: then the new one is from an installation just before.
        if target.exists() && !to.join(old).exists() {
            fs::rename(&target, to.join(old)).map_err(|e| format!("{}: {e}", target.display()))?;
        }
        copy(&from.join(name), &target)?;
    }
    copy(&from.join("host_key"), &to.join("host_key"))?;

    // Keys that are there already may log in as before.
    let list = to.join("authorized_keys");
    let mut keys = fs::read_to_string(&list).unwrap_or_default().replace('\r', "\n");
    let new = fs::read_to_string(from.join("authorized_keys")).map_err(|e| e.to_string())?.replace('\r', "\n");
    for line in new.lines() {
        if !keys.lines().any(|l| l == line) {
            if !keys.is_empty() && !keys.ends_with('\n') {
                keys.push('\n');
            }
            keys.push_str(line);
            keys.push('\n');
        }
    }
    fs::write(&list, keys).map_err(|e| format!("{}: {e}", list.display()))?;

    // Settings that are there already stay, for the changes in them; new ones are added.
    let settings = to.join("settings");
    let mut text = fs::read_to_string(&settings).unwrap_or_default().replace('\r', "\n");
    if text.is_empty() {
        text = format!("home {}\n", home.display());
    } else if !text.ends_with('\n') {
        text.push('\n');
    }
    let more = fs::read_to_string(from.join("settings")).unwrap_or_default().replace('\r', "\n");
    for line in more.lines().filter(|l| !l.starts_with("home ")) {
        if !text.lines().any(|l| l == line) {
            text.push_str(line);
            text.push('\n');
        }
    }
    fs::write(&settings, &text).map_err(|e| format!("{}: {e}", settings.display()))?;
    println!("Settings ({}):\n{}", settings.display(), text.trim_end());
    println!("Installed {}\nIt starts when this Mac starts next.", server.display());
    Ok(())
}

#[cfg(target_os = "macosclassic")]
fn copy(from: &Path, to: &Path) -> Result<(), String> {
    let mut done = std::fs::copy(from, to);
    // A program that runs now goes aside, and is removed when the server starts next.
    if done.as_ref().is_err_and(|e| e.raw_os_error() == Some(libc::ETXTBSY)) {
        let old = to.with_file_name(format!("old {}", to.file_name().unwrap_or_default().display()));
        let _ = std::fs::remove_file(&old);
        done = std::fs::rename(to, old).and_then(|()| std::fs::copy(from, to));
    }
    done.map(|_| ()).map_err(|e| format!("{} to {}: {e}", from.display(), to.display()))
}

/// Copies a folder's files into another folder. The settings of the shell stay when there are some.
#[cfg(target_os = "macosclassic")]
fn copy_all(from: &Path, to: &Path) -> Result<(), String> {
    let error = |e: std::io::Error| format!("{}: {e}", from.display());
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for item in std::fs::read_dir(from).map_err(error)? {
        let item = item.map_err(error)?;
        let target = to.join(item.file_name());
        if item.path().is_dir() {
            copy_all(&item.path(), &target)?;
        } else if !(item.file_name() == "bashrc" && target.exists()) {
            copy(&item.path(), &target)?;
        }
    }
    Ok(())
}
