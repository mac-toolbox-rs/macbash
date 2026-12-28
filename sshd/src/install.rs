//! Makes the server start with the Mac. The system starts every background program (a file of the type
//! `appe`) that is in the Extensions folder, before the Finder, with no window.

use std::path::{Path, PathBuf};

#[cfg(target_os = "macosclassic")]
use crate::main_thread::on_main_thread;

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
pub fn preferences() -> Result<PathBuf, String> {
    Err("this is no Mac with Mac OS 9".into())
}

#[cfg(not(target_os = "macosclassic"))]
pub fn owner_only() -> Result<(), String> {
    Ok(())
}

#[cfg(not(target_os = "macosclassic"))]
pub fn remove_replaced(_: &Path) {}

#[cfg(not(target_os = "macosclassic"))]
pub fn turn_on() -> Result<(), String> {
    Err("on is for Mac OS 9".into())
}

#[cfg(not(target_os = "macosclassic"))]
pub fn turn_off() -> Result<(), String> {
    Err("off is for Mac OS 9".into())
}

#[cfg(not(target_os = "macosclassic"))]
pub fn status() -> Result<(), String> {
    Err("status is for Mac OS 9".into())
}

#[cfg(not(target_os = "macosclassic"))]
pub fn install(_: &str) -> Result<(), String> {
    Err("install is for Mac OS 9".into())
}

/// A folder of the system that is running, by the Folder Manager's name for it.
#[cfg(target_os = "macosclassic")]
pub fn system_folder(kind: &[u8; 4]) -> Result<PathBuf, String> {
    on_main_thread(|| find_system_folder(kind))
}

#[cfg(target_os = "macosclassic")]
fn find_system_folder(kind: &[u8; 4]) -> Result<PathBuf, String> {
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
        let err = FindFolder(ON_SYSTEM_DISK, u32::from_be_bytes(*kind), u8::from(kind != b"cusr"), &raw mut volume, &raw mut folder);
        let path = if err == 0 { __mac_folder_path(volume, folder, std::ptr::null_mut(), 0) } else { std::ptr::null_mut() };
        if path.is_null() {
            return Err(format!("no folder {} ({err})", String::from_utf8_lossy(kind)));
        }
        let bytes = std::ffi::CStr::from_ptr(path).to_bytes().to_vec();
        libc::free(path.cast());
        Ok(std::ffi::OsString::from_vec(bytes).into())
    }
}

/// The system's Preferences folder. The Folder Manager's `pref` is another one while a user of Multiple Users is
/// logged in: that user's own. `sprf` is always this one, where it is known.
#[cfg(target_os = "macosclassic")]
pub fn preferences() -> Result<PathBuf, String> {
    system_folder(b"sprf").or_else(|_| system_folder(b"pref"))
}

/// Gives an error when a user of Multiple Users is logged in who is not the owner of the Mac.
#[cfg(target_os = "macosclassic")]
pub fn owner_only() -> Result<(), String> {
    match system_folder(b"cusr") {
        Ok(_) => Err("only the owner of this Mac can do this: log in as the owner".into()),
        Err(_) => Ok(()),
    }
}

#[cfg(target_os = "macosclassic")]
pub fn settings_folder() -> Option<PathBuf> {
    preferences().ok().map(|p| p.join(NAME))
}

#[cfg(target_os = "macosclassic")]
pub fn remove_replaced(folder: &Path) {
    for name in REPLACED {
        let _ = std::fs::remove_file(folder.join(name));
    }
}

/// Where the server is when it starts with the Mac, and where it is when not. The second is the folder of the
/// Extensions Manager for this, so that may turn it on and off too.
#[cfg(target_os = "macosclassic")]
fn places() -> Result<(PathBuf, PathBuf), String> {
    Ok((system_folder(b"extn")?.join(NAME), system_folder(b"extD")?.join(NAME)))
}

/// The process IDs of the server that started with the Mac, or that `turn_on` started.
#[cfg(target_os = "macosclassic")]
fn running() -> Vec<i32> {
    on_main_thread(find_running)
}

#[cfg(target_os = "macosclassic")]
fn find_running() -> Vec<i32> {
    #[repr(C)]
    struct Info {
        length: u32, name: *mut u8, number: [u32; 2], kind: u32, signature: u32, mode: u32, location: *mut u8, size: u32, free: u32,
        launcher: [u32; 2], launched: u32, active: u32, file: *mut u8,
    }
    unsafe extern "C" {
        fn GetNextProcess(number: *mut [u32; 2]) -> i16;
        fn GetProcessInformation(number: *const [u32; 2], info: *mut Info) -> i16;
    }
    let mut number = [0u32; 2];
    let mut found = vec![];
    // SAFETY: the calls get valid addresses, and the name is a buffer for a Str31.
    unsafe {
        while GetNextProcess(&raw mut number) == 0 {
            let mut name = [0u8; 256];
            let mut info: Info = std::mem::zeroed();
            info.length = size_of::<Info>() as u32;
            info.name = name.as_mut_ptr();
            if GetProcessInformation(&raw const number, &raw mut info) == 0
                && info.kind == u32::from_be_bytes(*b"appe")
                && name[1..=usize::from(name[0])] == *NAME.as_bytes()
            {
                found.push(number[1] as i32);
            }
        }
    }
    found
}

/// Turns the server on: it starts with the Mac, and now.
#[cfg(target_os = "macosclassic")]
pub fn turn_on() -> Result<(), String> {
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn mac_open(app: *const libc::c_char, documents: *const *mut libc::c_char) -> libc::c_int;
    }
    let (on, off) = places()?;
    if !on.exists() {
        if !off.exists() {
            return Err("the SSH server is not installed".into());
        }
        std::fs::rename(&off, &on).map_err(|e| format!("{}: {e}", off.display()))?;
    }
    let folder = settings_folder().ok_or("no Preferences folder")?;
    if running().is_empty() {
        let path = std::ffi::CString::new(on.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
        // SAFETY: a path, and no documents.
        let err = unsafe { mac_open(path.as_ptr(), std::ptr::null()) };
        if err != 0 {
            return Err(format!("the SSH server does not start: {}", std::io::Error::from_raw_os_error(err)));
        }
        // It ends soon when something is wrong with its settings, and has written why.
        let tenths = |n: u32| (0..n).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            running().is_empty()
        });
        for _ in 0..50 {
            if !running().is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        if tenths(25) {
            let logs = [PathBuf::from("/var/log/sshd.log"), folder.join("log.txt")];
            let newest = logs.iter().filter(|l| l.exists()).max_by_key(|l| std::fs::metadata(l).and_then(|m| m.modified()).ok());
            let why = newest.map(|l| text_of(l)).unwrap_or_default();
            return Err(format!("the SSH server ended at once. {}", why.lines().last().unwrap_or("It wrote no reason.")));
        }
    }
    if crate::config::key_count(&folder) == 0 {
        println!("The SSH server is on, but nobody may log in yet. Give this Mac the public key of the other computer: Allow Public Key in Terminal's menu SSH.");
    } else {
        println!("The SSH server is on. It starts with this Mac.");
    }
    Ok(())
}

/// Turns the server off: it ends now, with the sessions on it, and does not start with the Mac.
#[cfg(target_os = "macosclassic")]
pub fn turn_off() -> Result<(), String> {
    let (on, off) = places()?;
    if on.exists() {
        let _ = std::fs::remove_file(&off);
        std::fs::rename(&on, &off).map_err(|e| format!("{}: {e}", on.display()))?;
    }
    for process in running() {
        // SAFETY: a plain call.
        unsafe { libc::kill(process, libc::SIGTERM) };
    }
    for _ in 0..50 {
        if running().is_empty() {
            println!("The SSH server is off.");
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err("the SSH server does not start with this Mac any more, but it still runs. Restart the Mac to end it".into())
}

#[cfg(target_os = "macosclassic")]
pub fn status() -> Result<(), String> {
    let (on, off) = places()?;
    let is = if on.exists() { "on" } else if off.exists() { "off" } else { "not installed" };
    let keys = settings_folder().map_or(0, |f| crate::config::key_count(&f));
    println!("{is}\n{}\n{keys} key(s) may log in", if running().is_empty() { "does not run now" } else { "runs now" });
    Ok(())
}

/// When the Mac starts: removes the programs that were put aside, and what is in /tmp.
#[cfg(target_os = "macosclassic")]
pub fn tidy() {
    use std::fs;
    let Some(root) = crate::system::unix_root() else { return };
    remove_asides(&root);
    for item in fs::read_dir(root.join("tmp")).into_iter().flatten().flatten() {
        let _ = if item.path().is_dir() { fs::remove_dir_all(item.path()) } else { fs::remove_file(item.path()) };
    }
}
#[cfg(not(target_os = "macosclassic"))]
pub fn tidy() {}

/// Where programs are.
#[cfg(target_os = "macosclassic")]
fn program_folders(root: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = ["", "usr/bin", "usr/lib/macbash", "usr/lib/git-core"].iter().map(|f| root.join(f)).collect();
    all.extend(system_folder(b"apps").ok());
    all
}

/// The programs that an update has put aside, because they ran.
#[cfg(target_os = "macosclassic")]
pub fn asides(root: &Path) -> Vec<PathBuf> {
    let items = program_folders(root).into_iter().filter_map(|f| std::fs::read_dir(f).ok()).flatten().flatten().map(|i| i.path());
    items.filter(|p| p.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_prefix("old ")).is_some_and(|n| p.with_file_name(n).is_file()) && p.is_file()).collect()
}

#[cfg(target_os = "macosclassic")]
pub fn remove_asides(root: &Path) {
    for old in asides(root) {
        let _ = std::fs::remove_file(old);
    }
}

#[cfg(target_os = "macosclassic")]
pub fn aside(program: &Path) -> PathBuf {
    program.with_file_name(format!("old {}", program.file_name().unwrap_or_default().display()))
}

/// Text with a Unix line's end, "" when there is no file.
#[cfg(target_os = "macosclassic")]
pub fn text_of(file: &Path) -> String {
    std::fs::read(file).map(|b| String::from_utf8_lossy(&b).replace('\r', "\n")).unwrap_or_default()
}

#[cfg(target_os = "macosclassic")]
pub fn write(file: &Path, text: &str) -> Result<(), String> {
    std::fs::write(file, text).map_err(|e| format!("{}: {e}", file.display()))
}

/// Makes the alias file `file` for a folder or a program. `kind` is the type and creator of such an alias: b"fdrpMACS" for a folder.
#[cfg(target_os = "macosclassic")]
pub fn make_alias(item: &Path, file: &Path, kind: &[u8; 8]) -> Result<(), String> {
    on_main_thread(|| write_alias(item, file, u64::from_be_bytes(*kind)))
}

#[cfg(target_os = "macosclassic")]
fn write_alias(item: &Path, file: &Path, kind: u64) -> Result<(), String> {
    use std::os::unix::ffi::OsStrExt;
    type Handle = *mut *mut u8;
    #[repr(C)]
    struct FSSpec { volume: i16, folder: [u16; 2], name: [u8; 64] }
    #[repr(C)]
    struct FInfo { kind: [u16; 2], creator: [u16; 2], flags: u16, place: [i16; 2], folder: i16 }
    unsafe extern "C" {
        fn mac_pascal_path(path: *const libc::c_char, name: *mut u8) -> libc::c_int;
        fn FSMakeFSSpec(volume: i16, folder: i32, name: *const u8, spec: *mut FSSpec) -> i16;
        fn NewAliasMinimal(target: *const FSSpec, alias: *mut Handle) -> i16;
        fn FSpCreateResFile(spec: *const FSSpec, creator: u32, kind: u32, script: i16);
        fn FSpOpenResFile(spec: *const FSSpec, permission: i8) -> i16;
        fn AddResource(data: Handle, kind: u32, id: i16, name: *const u8);
        fn ResError() -> i16;
        fn CloseResFile(file: i16);
        fn FSpGetFInfo(spec: *const FSSpec, info: *mut FInfo) -> i16;
        fn FSpSetFInfo(spec: *const FSSpec, info: *const FInfo) -> i16;
    }
    const NOT_FOUND: i16 = -43;
    const BAD_NAME: i16 = -37;
    const IS_ALIAS: u16 = 0x8000;
    // "/Macintosh HD/Unix" is the Mac's "Macintosh HD:Unix", in MacRoman.
    let spec = |path: &Path| {
        let path = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap_or_default();
        let mut name = [0; 256];
        let mut spec = FSSpec { volume: 0, folder: [0; 2], name: [0; 64] };
        // SAFETY: a path, room for a Pascal string, and a record of the call's layout.
        let err = unsafe {
            if mac_pascal_path(path.as_ptr(), name.as_mut_ptr()) == 0 { FSMakeFSSpec(0, 0, name.as_ptr(), &raw mut spec) } else { BAD_NAME }
        };
        (spec, err)
    };
    let failed = |what: &str, err: i16| Err(format!("{}: {what} ({err})", file.display()));
    let _ = std::fs::remove_file(file);
    let (target, err) = spec(item);
    if err != 0 {
        return failed("nothing to make an alias of", err);
    }
    let (new, err) = spec(file);
    if err != 0 && err != NOT_FOUND {
        return failed("no place for it", err);
    }
    // SAFETY: the records have the calls' layouts; the resource file owns the handle after AddResource, and its close
    // writes it.
    unsafe {
        let mut alias: Handle = std::ptr::null_mut();
        let err = NewAliasMinimal(&raw const target, &raw mut alias);
        if err != 0 {
            return failed("no alias", err);
        }
        FSpCreateResFile(&raw const new, kind as u32, (kind >> 32) as u32, -1);
        let open = FSpOpenResFile(&raw const new, 3);
        if open == -1 {
            return failed("not made", ResError());
        }
        AddResource(alias, u32::from_be_bytes(*b"alis"), 0, c"".as_ptr().cast());
        let err = ResError();
        CloseResFile(open);
        let mut info: FInfo = std::mem::zeroed();
        let err = if err == 0 { FSpGetFInfo(&raw const new, &raw mut info) } else { err };
        info.flags |= IS_ALIAS;
        let err = if err == 0 { FSpSetFInfo(&raw const new, &raw const info) } else { err };
        if err == 0 { Ok(()) } else { failed("not written", err) }
    }
}

#[cfg(target_os = "macosclassic")]
pub fn install(from: &str) -> Result<(), String> {
    use std::fs;
    owner_only()?;
    let from = std::path::absolute(from).map_err(|e| e.to_string())?;
    let names = ["sshd", "sftp-server"];
    for name in names {
        if !from.join(name).is_file() {
            return Err(format!("{} has no {name}", from.display()));
        }
    }
    if crate::system::unix_root().is_none() {
        return Err("this Mac has no Unix folder yet: install MacBash".into());
    }
    let to = preferences()?.join(NAME);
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
    // A version that was turned off: this one is on.
    let _ = fs::remove_file(places()?.1);
    let key = to.join("host_key");
    if from.join("host_key").is_file() {
        copy(&from.join("host_key"), &key)?;
    } else if !key.exists() {
        let made = std::process::Command::new("/usr/bin/ssh-keygen").arg("-f").arg(&key).stdout(std::process::Stdio::null()).status();
        if !made.is_ok_and(|s| s.success()) || !key.exists() {
            return Err("ssh-keygen made no key for this Mac".into());
        }
    }

    // Keys that are there already may log in as before, and settings stay, for the changes in them. The home that the
    // installer wrote until 2026-12-24 goes: /home/mac is the default.
    let was = to.components().take(2).collect::<PathBuf>().join("brush");
    let was = format!("home {}", was.display());
    for name in ["authorized_keys", "settings"] {
        let file = to.join(name);
        let mut text: String = text_of(&file).lines().filter(|l| **l != *was).map(|l| format!("{l}\n")).collect();
        for line in text_of(&from.join(name)).lines() {
            if !text.lines().any(|l| l == line) {
                text.push_str(line);
                text.push('\n');
            }
        }
        if name == "settings" {
            // A Unix folder that is not where programs look for one has to be named. An earlier place counts no more.
            let old = text_of(&to.join(name));
            let ours = text_of(&from.join(name));
            text = text.lines().filter(|l| !l.starts_with("root ") || !old.contains(*l) || ours.contains(*l)).map(|l| format!("{l}\n")).collect();
            if let Some(root) = std::env::var("UNIX_ROOT").ok().filter(|r| !r.is_empty()) {
                if !text.lines().any(|l| l == format!("root {root}")) {
                    text.push_str(&format!("root {root}\n"));
                }
            }
        }
        write(&file, &text)?;
        if name == "settings" && !text.is_empty() {
            println!("Settings ({}):\n{}", file.display(), text.trim_end());
        }
    }
    println!("Installed {}\nIt starts when this Mac starts next.", server.display());
    Ok(())
}

#[cfg(target_os = "macosclassic")]
pub fn copy(from: &Path, to: &Path) -> Result<(), String> {
    let mut done = std::fs::copy(from, to);
    // A read-only file is locked on the Mac. This one is from an installation before.
    if done.as_ref().is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied) && to.is_file() {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(to, std::fs::Permissions::from_mode(0o666));
        done = std::fs::copy(from, to);
    }
    // A program that runs now goes aside, and is removed when the Mac starts next.
    if done.as_ref().is_err_and(|e| e.raw_os_error() == Some(libc::ETXTBSY)) {
        let _ = std::fs::remove_file(aside(to));
        done = std::fs::rename(to, aside(to)).and_then(|()| std::fs::copy(from, to));
    }
    done.map(|_| ()).map_err(|e| format!("{} to {}: {e}", from.display(), to.display()))
}
