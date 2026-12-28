//! `ps`: the programs that run, from the Process Manager. The arguments of those that a program here started come from the
//! table that the C library's programs share (`runtime/libc/proc.h` of the SDK).

use std::ffi::{CStr, OsString};

const USAGE: &str = "usage: ps [-e | -A | ax] [-f | u] [-p PID,...] [-C NAME] [-o COLUMN,...]
Without -e: the programs that were started from a shell or another program here.
Columns: pid ppid user comm args time etime start vsz rss %cpu %mem stat tty";

/// The Process Manager's `ProcessInfoRec`.
#[repr(C)]
struct Info {
    length: u32,
    name: *mut u8,
    number: [u32; 2],
    kind: u32,
    signature: [u8; 4],
    mode: u32,
    location: u32,
    size: u32,
    free: u32,
    launcher: [u32; 2],
    launched: u32,
    active: u32,
    file: u32,
}
const _: () = assert!(size_of::<Info>() == 60);
const ONLY_BACKGROUND: u32 = 1024;

unsafe extern "C" {
    fn GetNextProcess(number: *mut [u32; 2]) -> i16;
    fn GetProcessInformation(number: *const [u32; 2], info: *mut Info) -> i16;
    fn TickCount() -> u32;
    fn __mac_sh_table(make: i32) -> *const u8;
    fn __mac_sh_enter();
    fn __mac_sh_leave();
    fn Gestalt(selector: u32, value: *mut i32) -> i16;
    /// Who a server started the program for, or "" (the SDK's macspawn.h).
    fn mac_process_user(pid: i32) -> *const std::ffi::c_char;
}

/// Runs `work` on the program's main thread. `main` may be in a preemptive task (the C library's `proc.c`), and those must not
/// call the Toolbox. While `work` runs, no other program does, unless it makes a call that lets one.
pub(crate) fn on_main_thread<R>(work: impl FnOnce() -> R) -> R {
    use std::ffi::c_void;
    struct Call<F, R>(Option<F>, Option<R>);
    extern "C" fn run<F: FnOnce() -> R, R>(call: *mut c_void) {
        // SAFETY: the `Call` below, which waits for this.
        let call = unsafe { &mut *call.cast::<Call<F, R>>() };
        call.1 = call.0.take().map(|work| work());
    }
    fn start<F: FnOnce() -> R, R>(call: &mut Call<F, R>) {
        unsafe extern "C" {
            fn __mac_blue_call(work: extern "C" fn(*mut c_void), argument: *mut c_void);
        }
        // SAFETY: it comes back when `run` is done.
        unsafe { __mac_blue_call(run::<F, R>, std::ptr::from_mut(call).cast()) }
    }
    let mut call = Call(Some(work), None);
    start(&mut call);
    call.1.expect("the main thread did it")
}

/// Asks the login window of Multiple Users to turn the Mac off or to restart it, as its own button does; false when it is not
/// there. The Shutdown Manager waits until every program has quit, and the login window never does: nobody could log in then.
/// It answers the Finder's events, and is of the Finder's type.
pub(crate) fn ask_login_window(restart: bool) -> bool {
    /// `AEDesc`: a descriptor, an address or an event.
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Desc(u32, *mut std::ffi::c_void);
    unsafe extern "C" {
        fn AECreateDesc(kind: u32, data: *const [u32; 2], size: i32, desc: *mut Desc) -> i16;
        fn AECreateAppleEvent(class: u32, id: u32, to: *const Desc, answer: i16, transaction: i32, event: *mut Desc) -> i16;
        fn AESend(event: *const Desc, reply: *mut Desc, mode: i32, priority: i16, timeout: i32, idle: usize, filter: usize) -> i16;
        fn AEDisposeDesc(desc: *mut Desc) -> i16;
    }
    let code = u32::from_be_bytes;
    let none = Desc(code(*b"null"), std::ptr::null_mut());
    let mut number = [0; 2];
    // SAFETY: buffers that outlive the calls, on the main thread; what is made is disposed of.
    unsafe {
        while GetNextProcess(&raw mut number) == 0 {
            let mut info: Info = std::mem::zeroed();
            info.length = size_of::<Info>() as u32;
            if GetProcessInformation(&raw const number, &raw mut info) != 0
                || info.kind != code(*b"FNDR")
                || info.signature != *b"fred"
            {
                continue;
            }
            let (mut to, mut event, mut reply) = (none, none, none);
            let id = code(if restart { *b"rest" } else { *b"shut" });
            let asked = AECreateDesc(code(*b"psn "), &raw const number, 8, &raw mut to) == 0
                && AECreateAppleEvent(code(*b"FNDR"), id, &raw const to, -1, 0, &raw mut event) == 0
                && AESend(&raw const event, &raw mut reply, 1, 0, -1, 0, 0) == 0; // 1: no reply
            AEDisposeDesc(&raw mut event);
            AEDisposeDesc(&raw mut to);
            return asked;
        }
    }
    false
}

struct Process {
    pid: u32,
    parent: u32,
    /// Who it runs for, when a server started it for another user than who is at the Mac.
    user: String,
    name: String,
    /// The arguments, when a program here started it.
    words: Option<Vec<String>>,
    size: u32,
    used: u32,
    /// Ticks (60 a second): how long it has run, and how long it had the processor.
    age: u32,
    active: u32,
    background: bool,
}

/// The arguments of the programs in the shared table, by process.
fn arguments() -> Vec<(u32, Vec<String>)> {
    /// `struct sh_table`: where its 32 processes begin, their size, and the places in one.
    const PROCS: usize = 8;
    const PROC: usize = 356;
    let mut all = vec![];
    // SAFETY: the table stays until the Mac restarts, and its layout is part of its magic number, which the
    // library checks. Its strings stay where they are while no other program runs, and this makes no call that lets one.
    unsafe {
        let table = __mac_sh_table(0);
        if table.is_null() {
            return all;
        }
        __mac_sh_enter();
        for i in 0..32 {
            let p = table.add(PROCS + i * PROC).cast::<u32>();
            let at = |offset: usize| p.add(offset / 4).read_volatile();
            let (state, pid, count, strings, size) = (at(0), at(4), at(40), at(120) as *const u8, at(124) as usize);
            if !matches!(state, 1 | 2) || pid == 0 || strings.is_null() {
                continue;
            }
            let text = std::slice::from_raw_parts(strings, size);
            let words: Vec<_> = text.split(|c| *c == 0).take(count as usize).map(String::from_utf8_lossy).collect();
            all.push((pid, words.iter().map(|w| w.replace(|c: char| c.is_control(), " ")).collect()));
        }
        __mac_sh_leave();
    }
    all
}

/// Whose session a program is part of: "" for who is at the Mac.
fn user_of(pid: u32) -> String {
    // SAFETY: a string of the shared table, which stays.
    unsafe { CStr::from_ptr(mac_process_user(pid.cast_signed())) }.to_string_lossy().into_owned()
}

/// The name for the programs that are nobody's session.
fn owner() -> String {
    let mine = || std::env::var("USER").ok().filter(|_| user_of(std::process::id()).is_empty());
    let first = || std::fs::read_to_string("/etc/passwd").ok()?.split(':').next().map(ToOwned::to_owned);
    mine().or_else(first).unwrap_or_else(|| "mac".into())
}

fn processes() -> Vec<Process> {
    on_main_thread(all_processes)
}

fn all_processes() -> Vec<Process> {
    let mut words = arguments();
    let mut all = vec![];
    let mut number = [0; 2];
    // SAFETY: plain numbers and buffers that outlive the calls.
    let now = unsafe { TickCount() };
    while unsafe { GetNextProcess(&raw mut number) } == 0 {
        let mut name = [0u8; 256];
        let mut info: Info = unsafe { std::mem::zeroed() };
        info.length = size_of::<Info>() as u32;
        info.name = name.as_mut_ptr();
        if unsafe { GetProcessInformation(&raw const number, &raw mut info) } != 0 {
            continue;
        }
        let pid = number[1];
        let at = words.iter().position(|w| w.0 == pid);
        let words = at.map(|at| words.swap_remove(at).1);
        // Of a program that runs twice, the second is a copy with a name that says nothing.
        // And the utilities are one program, whose first argument is the utility's name.
        let own = words.as_ref().and_then(|w| {
            let base = |i: usize| w.get(i).and_then(|w| w.rsplit('/').next()).filter(|w| !w.is_empty());
            base(0).filter(|own| *own != "utils" || w.len() < 2).or_else(|| base(1))
        });
        all.push(Process {
            pid,
            parent: info.launcher[1],
            user: user_of(pid),
            name: own.map_or_else(|| String::from_utf8_lossy(&name[1..=name[0] as usize]).into_owned(), ToOwned::to_owned),
            words,
            size: info.size,
            used: info.size.saturating_sub(info.free),
            age: now.wrapping_sub(info.launched),
            active: info.active,
            background: info.mode & ONLY_BACKGROUND != 0,
        });
    }
    all.sort_by_key(|p| p.pid);
    all
}

/// `1:02`, `1:02:03` or, as in `etime`, `01:02`.
fn clock(ticks: u32, minutes: usize) -> String {
    let s = ticks / 60;
    let days = s / 86400;
    let hours = s / 3600 % 24;
    let rest = format!("{:0minutes$}:{:02}", s / 60 % 60, s % 60);
    match (days, hours) {
        (0, 0) => rest,
        (0, h) => format!("{h:02}:{:02}:{:02}", s / 60 % 60, s % 60),
        (d, h) => format!("{d}-{h:02}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}

/// A column: its heading, whether it is set to the right, and what it says about a process.
fn column(name: &str) -> Option<(&'static str, bool, fn(&Process) -> String)> {
    /// The memory of the Mac, in bytes.
    fn memory() -> u32 {
        let mut bytes = 0;
        // SAFETY: Gestalt writes a number. 'ram ' is what is built in.
        on_main_thread(|| unsafe { Gestalt(u32::from_be_bytes(*b"ram "), &raw mut bytes) });
        (bytes as u32).max(1)
    }
    fn tenths(part: u32, all: u32) -> String {
        let n = u64::from(part) * 1000 / u64::from(all.max(1));
        format!("{}.{}", n / 10, n % 10)
    }
    fn start(p: &Process) -> String {
        let begin = std::time::SystemTime::now() - std::time::Duration::from_secs((p.age / 60).into());
        let seconds = begin.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as libc::time_t;
        // SAFETY: the call only fills the structure.
        let t = unsafe {
            let mut t: libc::tm = std::mem::zeroed();
            libc::localtime_r(&raw const seconds, &raw mut t);
            t
        };
        format!("{:02}:{:02}", t.tm_hour, t.tm_min)
    }
    Some(match name {
        "pid" => ("PID", true, |p| p.pid.to_string()),
        "ppid" => ("PPID", true, |p| p.parent.to_string()),
        "user" | "uid" | "ruser" | "euser" => ("USER", false, |p| if p.user.is_empty() { owner() } else { p.user.clone() }),
        "comm" | "ucomm" => ("COMMAND", false, |p| p.name.clone()),
        "args" | "command" | "cmd" => ("COMMAND", false, |p| p.words.as_ref().map_or_else(|| p.name.clone(), |w| w.join(" "))),
        "time" | "cputime" => ("TIME", true, |p| clock(p.active, 1)),
        "etime" => ("ELAPSED", true, |p| clock(p.age, 2)),
        "start" | "stime" | "lstart" => ("START", true, start),
        "vsz" | "vsize" => ("VSZ", true, |p| (p.size >> 10).to_string()),
        "rss" | "rssize" => ("RSS", true, |p| (p.used >> 10).to_string()),
        "%cpu" | "pcpu" => ("%CPU", true, |p| tenths(p.active, p.age)),
        "%mem" | "pmem" => ("%MEM", true, |p| tenths(p.size, memory())),
        "stat" | "state" | "s" => ("STAT", false, |p| {
            let mut s = String::from(if p.pid == std::process::id() { "R" } else { "S" });
            if !p.background { s.push('+'); }       // it can have windows
            s
        }),
        "tty" | "tt" | "tname" => ("TT", false, |_| "-".into()),
        _ => return None,
    })
}

pub(super) fn ps(args: Vec<OsString>) -> i32 {
    match show(&args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("ps: {e}");
            2
        }
    }
}

fn show(args: &[OsString]) -> Result<i32, String> {
    let (mut all, mut style) = (false, "pid,time,args");
    let (mut only, mut names, mut columns) = (vec![], vec![], vec![]);
    let mut args = args[1..].iter().map(|a| a.to_string_lossy().into_owned());
    while let Some(word) = args.next() {
        if word == "--help" {
            println!("{USAGE}");
            return Ok(0);
        }
        // `ps aux` has no dash, and `ps 123` names a process.
        if word.bytes().all(|c| c.is_ascii_digit() || c == b',') {
            only.extend(word.split(',').filter_map(|n| n.parse::<u32>().ok()));
            continue;
        }
        let letters = word.strip_prefix('-').unwrap_or(&word);
        let mut rest = letters.chars();
        while let Some(c) = rest.next() {
            match c {
                'e' | 'A' | 'x' | 'a' => all |= c != 'a' || letters.contains('x'),
                'f' => style = "user,pid,ppid,stime,time,args",
                'u' => style = "user,pid,%cpu,%mem,vsz,rss,tt,stat,start,time,args",
                'j' | 'l' => style = "user,pid,ppid,stat,vsz,rss,time,args",
                'w' => {}
                'p' | 'C' | 'o' => {
                    let value: String = rest.by_ref().collect();
                    let value = if value.is_empty() { args.next().ok_or_else(|| format!("-{c} needs a value\n{USAGE}"))? } else { value };
                    match c {
                        'p' => for n in value.split([',', ' ']) { only.push(n.parse().map_err(|_| format!("not a process number: {n}"))?) },
                        'C' => names.extend(value.split(',').map(ToOwned::to_owned)),
                        _ => columns.push(value),
                    }
                }
                _ => return Err(format!("no such option: {c}\n{USAGE}")),
            }
        }
    }
    // Columns: `-o pid,args`, and `-o pid=` or `-o pid=NUMBER` with a heading of one's own.
    let mut table = vec![];
    if columns.is_empty() { columns.push(style.into()); }
    for list in &columns {
        let mut words = list.split([',', ' ']).filter(|w| !w.is_empty());
        for w in words.by_ref() {
            let (name, heading) = w.split_once('=').map_or((w, None), |(n, h)| (n, Some(h.to_owned())));
            let (own, right, value) = column(name).ok_or_else(|| format!("no such column: {name}\n{USAGE}"))?;
            table.push((heading.unwrap_or_else(|| own.into()), right, value));
        }
    }
    let mine = user_of(std::process::id());
    let shown: Vec<_> = processes().into_iter().filter(|p| {
        if !only.is_empty() || !names.is_empty() {
            return only.contains(&p.pid) || names.contains(&p.name);
        }
        all || p.pid == std::process::id() || p.words.is_some() && p.user == mine
    }).collect();
    let mut lines: Vec<Vec<String>> = vec![];
    if table.iter().any(|c| !c.0.is_empty()) { lines.push(table.iter().map(|c| c.0.clone()).collect()); }
    lines.extend(shown.iter().map(|p| table.iter().map(|c| (c.2)(p)).collect()));
    let widths: Vec<usize> = (0..table.len()).map(|i| lines.iter().map(|l| l[i].chars().count()).max().unwrap_or(0)).collect();
    let mut text = String::new();
    for line in &lines {
        let mut row = String::new();
        for (i, word) in line.iter().enumerate() {
            let width = widths[i];
            if i > 0 { row.push(' '); }
            row += &if table[i].1 { format!("{word:>width$}") } else { format!("{word:<width$}") };
        }
        text += row.trim_end();
        text.push('\n');
    }
    use std::io::Write;
    std::io::stdout().write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(i32::from(shown.is_empty()))
}
