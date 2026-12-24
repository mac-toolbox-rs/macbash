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
pub fn install(_: &str) -> Result<(), String> {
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

#[cfg(target_os = "macosclassic")]
pub fn install(from: &str) -> Result<(), String> {
    use std::fs;
    let from = std::path::absolute(from).map_err(|e| e.to_string())?;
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

    // Settings that are there already stay, for the changes in them.
    let settings = to.join("settings");
    if settings.exists() {
        println!("Kept {}", settings.display());
    } else {
        fs::write(&settings, format!("home {}\n", home.display())).map_err(|e| format!("{}: {e}", settings.display()))?;
        println!("Made {}: home is {}", settings.display(), home.display());
    }
    println!("Installed {}\nIt starts when this Mac starts next.", server.display());
    Ok(())
}

#[cfg(target_os = "macosclassic")]
fn copy(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::copy(from, to).map(|_| ()).map_err(|e| format!("{} to {}: {e}", from.display(), to.display()))
}
