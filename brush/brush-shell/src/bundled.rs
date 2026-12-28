//! Bundled commands: utilities that ship inside the brush binary.
//!
//! Utilities are shipped busybox-style (one binary, many names) but execute
//! as a subprocess of brush so that shell redirections, pipes, and
//! process-group state are honored by code that reads/writes the host
//! process's standard fds (e.g., uutils crates).
//!
//! ## Protocol
//!
//! The brush binary recognizes a hidden first-position argument
//! [`DISPATCH_FLAG`] followed by `<NAME> [ARGS...]`. When present, brush
//! dispatches early in `main()` to the registered function for `NAME`, before
//! any shell state is built, and exits with the function's return code. The
//! dispatched function has the same signature as `uutils`' `uumain`:
//! `fn(Vec<OsString>) -> i32`, with the bundled name as `argv[0]`.
//!
//! ## Shell integration
//!
//! For every entry in the registry, [`register_shims`] installs a brush
//! builtin (using `builtins::Registry::register_if_absent`, so brush's own
//! builtins always win on conflict). The builtin's execution path uses brush-core's existing
//! external-command machinery to spawn `current_exe() <DISPATCH_FLAG> <name>
//! <args...>`, inheriting the shell's redirection state for free.
//!
//! The mechanism is generic — the registry is just `name → fn pointer`. The
//! `experimental-bundled-coreutils` feature populates it with uutils, but
//! anything matching the signature can be registered.

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;

use brush_core::ExecutionExitCode;
use brush_core::builtins::{
    Builtin, ContentOptions, ContentType, Invocation, ParseArgs, Registration, UsageError,
};
use brush_core::commands::{self, CommandArg, ExecutionContext};
use brush_core::extensions::ShellExtensions;

/// The leading flag that signals a bundled-command dispatch.
///
/// Deliberately obscure so that it's unlikely to collide with future
/// first-class shell flags or with scripts that happen to contain the
/// literal token.
pub const DISPATCH_FLAG: &str = "--invoke-bundled";

/// Signature of a bundled command's entry point — matches `uu_*::uumain`.
pub type BundledFn = fn(args: Vec<OsString>) -> i32;

/// Process-wide registry. Set once at startup, read on each shim invocation
/// (and during bundled-dispatch fast path).
static REGISTRY: OnceLock<HashMap<String, BundledFn>> = OnceLock::new();

/// Cached path to the running brush executable. Populated lazily on first
/// shim invocation; left as `Err`-equivalent if `current_exe()` fails.
static SELF_EXE: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Installs the bundled-command registry. Idempotent: only the first call
/// takes effect.
#[allow(
    clippy::implicit_hasher,
    reason = "registry uses the default hasher; callers build with HashMap::new()"
)]
pub fn install(commands: HashMap<String, BundledFn>) {
    let _ = REGISTRY.set(commands);
}

/// Installs the registry from all compiled-in providers.
///
/// Providers are controlled by Cargo features. Binaries should call this
/// once, before [`maybe_dispatch`], so both the dispatch fast path and the
/// shell's shim builtins see a populated registry.
pub fn install_default_providers() {
    #[allow(unused_mut)]
    let mut commands: HashMap<String, BundledFn> = HashMap::new();

    #[cfg(feature = "experimental-bundled-coreutils")]
    {
        commands.extend(brush_coreutils_builtins::bundled_commands());
        commands.extend(macbash_tools::commands().map(|(name, run)| (name.to_owned(), run)));
    }

    #[cfg(target_os = "macosclassic")]
    commands.insert("memstat".into(), memstat);
    #[cfg(target_os = "macosclassic")]
    commands.insert("open".into(), open);
    #[cfg(target_os = "macosclassic")]
    commands.insert("shutdown".into(), shutdown);
    #[cfg(target_os = "macosclassic")]
    commands.insert("clear".into(), clear);
    // Run by `which` below, in the shell: only it knows its own commands.
    #[cfg(target_os = "macosclassic")]
    commands.insert("which".into(), |_| 1);
    #[cfg(target_os = "macosclassic")]
    commands.insert("unix2mac".into(), unix2mac);
    #[cfg(target_os = "macosclassic")]
    commands.insert("mac2unix".into(), mac2unix);
    #[cfg(target_os = "macosclassic")]
    commands.extend(crate::mac_commands::commands().map(|(name, run)| (name.to_owned(), run)));

    install(commands);
}

/// The utilities that are in the program `utils` and not in the shell.
#[cfg(feature = "experimental-bundled-coreutils")]
pub use macbash_tools::programs;

/// Prints the state of malloc's pool (macmem.h, struct __mac_memory_info).
#[cfg(target_os = "macosclassic")]
fn memstat(args: Vec<OsString>) -> i32 {
    unsafe extern "C" { fn __mac_memory_info(out: *mut u32); }
    let mut i = [0u32; 32];
    unsafe { __mac_memory_info(i.as_mut_ptr()) };
    let label = args.get(1).map(|a| a.to_string_lossy().into_owned()).unwrap_or_default();
    println!("mem {label}: pool {}K free {}K largest {}K live {}K peak {}K overflow {}K (peak {}K) chunks {}",
        i[1] >> 10, i[2] >> 10, i[3] >> 10, i[4] >> 10, i[5] >> 10, i[6] >> 10, i[7] >> 10, i[8]);
    let _ = std::io::stdout().flush();
    0
}

/// Clears the terminal, and what it keeps of earlier lines.
#[cfg(target_os = "macosclassic")]
fn clear(_args: Vec<OsString>) -> i32 {
    let mut out = std::io::stdout();
    i32::from(out.write_all(b"\x1b[H\x1b[2J\x1b[3J").and_then(|()| out.flush()).is_err())
}

/// `unix2mac [FILE...]`: ends the lines of text files as the Mac's own programs do (CR).
/// SimpleText shows the other line end (LF) as a box.
#[cfg(target_os = "macosclassic")]
fn unix2mac(args: Vec<OsString>) -> i32 {
    line_ends(args, b'\r')
}

/// `mac2unix [FILE...]`: ends the lines of text files as the tools here expect (LF).
#[cfg(target_os = "macosclassic")]
fn mac2unix(args: Vec<OsString>) -> i32 {
    line_ends(args, b'\n')
}

/// Text with each CR LF, CR or LF as `end`; `None` when there is nothing to change.
#[cfg(any(target_os = "macosclassic", test))]
fn with_line_ends(text: &[u8], end: u8) -> Option<Vec<u8>> {
    let other = if end == b'\r' { b'\n' } else { b'\r' };
    text.contains(&other).then(|| {
        let mut out = Vec::with_capacity(text.len());
        let mut before = 0;
        for &c in text {
            match c {
                b'\n' if before == b'\r' => {}
                b'\r' | b'\n' => out.push(end),
                _ => out.push(c),
            }
            before = c;
        }
        out
    })
}

#[cfg(target_os = "macosclassic")]
fn line_ends(args: Vec<OsString>, end: u8) -> i32 {
    use std::io::Read;
    let name = args[0].to_string_lossy().into_owned();
    let files = &args[1..];
    if files.is_empty() {
        let mut text = vec![];
        let done = std::io::stdin().read_to_end(&mut text).and_then(|_| {
            std::io::stdout().write_all(with_line_ends(&text, end).as_deref().unwrap_or(&text))
        });
        return i32::from(done.is_err());
    }
    let mut bad = 0;
    for file in files {
        // The file is written in place: it keeps its type, its creator and its resource fork.
        let result = std::fs::read(file).and_then(|text| {
            if text.contains(&0) {
                return Err(std::io::Error::other("not a text file"));
            }
            with_line_ends(&text, end).map_or(Ok(()), |new| std::fs::write(file, new))
        });
        if let Err(e) = result {
            eprintln!("{name}: {}: {e}", file.to_string_lossy());
            bad = 1;
        }
    }
    bad
}

/// `shutdown` turns the Mac off, and `shutdown -r` starts it again. The Shutdown Manager saves the
/// disks, but asks no program: what is not saved in one is lost.
#[cfg(target_os = "macosclassic")]
fn shutdown(args: Vec<OsString>) -> i32 {
    unsafe extern "C" {
        fn ShutDwnPower();
        fn ShutDwnStart();
    }
    let again = match args.get(1).map(|a| a.to_string_lossy()).as_deref() {
        None => false,
        Some("-r") => true,
        Some(_) => {
            eprintln!("usage: shutdown [-r]");
            return 2;
        }
    };
    use crate::mac_commands::ps;
    ps::on_main_thread(|| {
        if ps::ask_login_window(again) {
            return;
        }
        // SAFETY: plain calls, on the main thread.
        unsafe { if again { ShutDwnStart() } else { ShutDwnPower() } }
    });
    0
}

/// The creator of a file: the application that the Finder opens it with.
#[cfg(target_os = "macosclassic")]
fn creator(file: &std::path::Path) -> Option<[u8; 4]> {
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn mac_get_finder_info(path: *const std::ffi::c_char, info: *mut [u8; 16]) -> i32;
    }
    let path = std::ffi::CString::new(file.as_os_str().as_bytes()).ok()?;
    let mut info = [0; 16];
    // SAFETY: a path, and the 16 bytes that the call fills.
    (unsafe { mac_get_finder_info(path.as_ptr(), &raw mut info) } == 0).then(|| [info[4], info[5], info[6], info[7]])
}

/// `open FILE...`, `open APPLICATION...` and `open -a APPLICATION [FILE...]`:
/// what a double click in the Finder does.
#[cfg(target_os = "macosclassic")]
fn open(args: Vec<OsString>) -> i32 {
    let mut rest: Vec<PathBuf> = args.into_iter().skip(1).map(PathBuf::from).collect();
    let app = if rest.first().is_some_and(|a| a.as_os_str() == "-a") && rest.len() > 1 {
        rest.remove(0);
        let name = rest.remove(0);
        // A bare name is looked for along PATH, as a command is.
        let found = std::env::var_os("PATH")
            .filter(|_| !name.exists() && name.components().count() == 1)
            .and_then(|path| std::env::split_paths(&path).map(|d| d.join(&name)).find(|p| p.exists()));
        Some(found.unwrap_or(name))
    } else {
        None
    };
    if app.is_none() && rest.is_empty() {
        eprintln!("usage: open [-a application] file...");
        return 2;
    }
    // Terminal opens the text files that MacBash writes, in the editor. SimpleText can still be a file's program.
    let simple = |file: &std::path::Path| match &app {
        Some(a) => a.file_name().is_some_and(|n| n.eq_ignore_ascii_case("SimpleText")),
        None => creator(file).is_some_and(|c| c == *b"ttxt"),
    };
    let boxes = rest.iter().find(|f| {
        use std::io::Read;
        let mut start = [0; 4096];
        simple(f) && std::fs::File::open(f).and_then(|mut f| f.read(&mut start)).is_ok_and(|n| {
            let text = &start[..n];
            text.contains(&b'\n') && !text.contains(&b'\r') && !text.contains(&0)
        })
    });
    if let Some(file) = boxes {
        eprintln!("open: the lines of {0} end as on Unix, which SimpleText shows as boxes. To change them: unix2mac '{0}'", file.display());
    }
    match brush_core::sys::process::open(app.as_deref(), &rest) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("open: {}: {e}", app.or_else(|| rest.into_iter().next()).unwrap_or_default().display());
            1
        }
    }
}

/// Returns the registered bundled commands, if [`install`] was called.
#[must_use]
pub fn registry() -> Option<&'static HashMap<String, BundledFn>> {
    REGISTRY.get()
}

/// Runs the bundled-command fast path if the process was invoked for it.
///
/// If the process was invoked as `brush <DISPATCH_FLAG> <NAME> [ARGS...]`
/// (with `<DISPATCH_FLAG>` as the very first argument after `argv[0]`), runs
/// the registered function and returns its exit code as `Some(code)`. The
/// caller is responsible for exiting the process with that code —
/// centralizing the exit call in the binary's `main()` keeps destructors /
/// panic hooks / tracing guards in the loop.
///
/// Returns `None` when the process was not invoked as a bundled dispatch, so
/// normal shell startup can proceed.
///
/// The dispatch flag is only recognized in the leading position so that
/// ordinary scripts and command lines containing the literal token elsewhere
/// are not affected.
#[must_use]
pub fn maybe_dispatch() -> Option<i32> {
    let mut raw = std::env::args_os();
    let _argv0 = raw.next();
    let first = raw.next()?;
    if first != DISPATCH_FLAG {
        return None;
    }

    // Everything after `DISPATCH_FLAG` belongs to the bundled command. The
    // first such argument is the command name; subsequent arguments form its
    // argv (with the name itself supplied as argv[0] to match the convention
    // `uutils` and most CLI tools expect).
    let rest: Vec<OsString> = raw.collect();
    let Some((name, args)) = rest.split_first() else {
        eprintln!("brush: {DISPATCH_FLAG} requires a command name");
        return Some(exit_code(ExecutionExitCode::InvalidUsage));
    };

    // The registry is keyed by UTF-8 `String`, so a non-UTF-8 name can never
    // match. Reject up front rather than allocating a lossy-substituted
    // lookup key that could accidentally collide with a real registration.
    let Some(name_str) = name.to_str() else {
        eprintln!("brush: unknown bundled command: {}", name.to_string_lossy());
        return Some(exit_code(ExecutionExitCode::NotFound));
    };

    let Some(func) = REGISTRY.get().and_then(|r| r.get(name_str)) else {
        eprintln!("brush: unknown bundled command: {name_str}");
        return Some(exit_code(ExecutionExitCode::NotFound));
    };

    let mut argv: Vec<OsString> = Vec::with_capacity(1 + args.len());
    argv.push(name.clone());
    argv.extend(args.iter().cloned());

    Some(func(argv))
}

fn exit_code(code: ExecutionExitCode) -> i32 {
    u8::from(code).into()
}

/// Returns the path to the running brush executable (cached).
fn self_exe() -> Option<&'static PathBuf> {
    SELF_EXE
        .get_or_init(|| std::env::current_exe().ok())
        .as_ref()
}

/// The builtin shared by all bundled commands. It parses nothing: its
/// arguments are passed to the bundled utility as they are.
struct BundledCommand {
    args: Vec<CommandArg>,
}

impl ParseArgs for BundledCommand {
    /// Help/usage content for the shim builtin. brush calls this for
    /// `help <name>`, `type <name>`, etc.
    fn content(
        name: &str,
        content_type: ContentType,
        _options: &ContentOptions,
    ) -> Result<String, brush_core::Error> {
        match content_type {
            ContentType::ShortDescription => Ok(format!("{name} - bundled command")),
            ContentType::DetailedHelp => Ok(format!(
                "{name} - bundled command (executes via `brush {DISPATCH_FLAG} {name}`)\n"
            )),
            // A bundled command never contributes its own short-usage or man page
            // through this path; detailed help comes from the bundled utility
            // itself (`brush <DISPATCH_FLAG> <name> --help` or equivalent).
            ContentType::ShortUsage | ContentType::ManPage => Ok(String::new()),
        }
    }

    fn parse(invocation: Invocation<'_>) -> Result<Self, UsageError> {
        Ok(Self {
            args: invocation.into_args(),
        })
    }
}

impl<SE: ShellExtensions> Builtin<SE> for BundledCommand {
    type Error = brush_core::Error;

    /// Runs a bundled command: looks up the invoked name from
    /// `context.command_name` and re-executes the running brush binary as
    /// `brush <DISPATCH_FLAG> <name> <args>`.
    ///
    /// Reuses the same entry point the `command` builtin uses (see
    /// `brush-builtins/src/command.rs`): constructs a [`commands::SimpleCommand`]
    /// whose `command_name` is the absolute brush exe path. Because that contains
    /// a path separator, `SimpleCommand::execute` routes directly to the
    /// external-execution path, bypassing the builtin/function lookup that would
    /// otherwise re-enter this very shim.
    ///
    /// `use_functions = false` is defensive: even though the path-separator
    /// branch already skips function dispatch, we don't want a hypothetical
    /// refactor of `SimpleCommand` to silently break us.
    //
    // TODO(bundled): Process-group propagation.
    // The shim leaves `SimpleCommand::process_group_id` as `None`, so when a
    // bundled command appears in a pipeline it doesn't join the pipeline's
    // pgid — job control and pipeline-wide signal delivery misbehave.
    // `ExecutionContext` doesn't currently carry the dispatcher's pgid, so
    // fixing this requires plumbing the pgid through the builtin dispatch
    // boundary (likely as a field on `ExecutionParameters` or a new
    // `ExecutionContext` accessor).
    //
    // TODO(bundled): Pipeline serialization.
    // The builtin contract returns an `ExecutionResult` (a completed command),
    // not an `ExecutionSpawnResult` (a spawn handle), so this function has to
    // `.await` the child to completion before returning. That's fine for a
    // standalone bundled command or for the tail of a pipeline, but for a
    // bundled stage in the middle of `a | b | c` it means stage N only
    // "starts" (from brush's perspective) after its child has fully exited —
    // downstream stages get no parallelism with it. Fixing this means
    // bypassing the builtin API for bundled dispatch: either detect the shim
    // inside `SimpleCommand::execute`'s dispatch table and return an
    // `ExecutionSpawnResult::StartedProcess` directly (same shape as external
    // dispatch), or generalize the builtin API so a builtin can return a
    // spawn handle instead of a finished result.
    async fn execute(
        self,
        context: ExecutionContext<'_, SE>,
    ) -> Result<brush_core::ExecutionResult, Self::Error> {
        #[cfg(target_os = "macosclassic")]
        return Ok(if context.command_name == "which" {
            which(&self.args, &context)
        } else {
            run_in_process(self.args, &context)
        });
        #[cfg(not(target_os = "macosclassic"))]
        {
        let exe_path = if let Some(p) = self_exe() {
            p.to_string_lossy().into_owned()
        } else {
            let _ = writeln!(
                context.stderr(),
                "brush: cannot determine path to running executable"
            );
            return Ok(ExecutionExitCode::CannotExecute.into());
        };

        // Build the argv for the spawned brush. `SimpleCommand::args[0]` is
        // dropped by the external-execution path (argv[0] of the spawned
        // process comes from `cmd.argv0` below), so a placeholder suffices.
        // The builtin's arguments follow `DISPATCH_FLAG` and an explicit
        // `<name>`, so the child's dispatcher sees the name in a fixed slot.
        let bundled_name = context.command_name.clone();
        let mut child_args: Vec<CommandArg> = Vec::with_capacity(self.args.len() + 2);
        child_args.push(CommandArg::String(String::new())); // args[0], dropped
        child_args.push(CommandArg::String(DISPATCH_FLAG.into()));
        child_args.push(CommandArg::String(bundled_name.clone()));
        child_args.extend(self.args);

        let mut cmd = commands::SimpleCommand::new(
            commands::ShellForCommand::ParentShell(context.shell),
            context.params,
            exe_path,
            child_args,
        );
        cmd.use_functions = false;
        // Override the spawned process's argv[0] so tools that report errors
        // via their own argv[0] (uutils' `uucore::util_name()` reads
        // `std::env::args_os()[0]` into a LazyLock at first use) render as
        // `<name>:` rather than `brush:`. Without this the child sees the
        // brush exe path as argv[0] and misattributes errors.
        cmd.argv0 = Some(bundled_name);

        let spawn_result = cmd.execute().await?;
        let wait_result = spawn_result.wait().await?;
        Ok(wait_result.into())
        }
    }
}

/// `which [-a] NAME...`: what each name runs, as the shell looks for it: a function, a command of
/// the shell itself (the utilities are inside it), or the path of a program in PATH.
#[cfg(target_os = "macosclassic")]
fn which<SE: ShellExtensions>(args: &[CommandArg], context: &ExecutionContext<'_, SE>) -> brush_core::ExecutionResult {
    let mut names: Vec<String> = args.iter().map(ToString::to_string).collect();
    let all = names.first().is_some_and(|a| a == "-a");
    if all {
        names.remove(0);
    }
    if names.is_empty() {
        let _ = writeln!(context.stderr(), "usage: which [-a] name...");
        return brush_core::ExecutionResult::new(2);
    }
    let shell = &context.shell;
    let mut missing = 0;
    for name in names {
        let mut found = vec![];
        if !name.contains('/') {
            if shell.funcs().get(&name).is_some() {
                found.push(format!("{name}: shell function"));
            }
            if shell.builtins().get(&name).is_some_and(|b| b.is_enabled()) {
                found.push(format!("{name}: built into bash"));
            }
            found.extend(shell.find_executables_in_path(&name).map(|p| p.display().to_string()));
        } else if shell.resolve_command_in_path(&name).is_some() || shell.absolute_path(&name).is_file() {
            found.push(name.clone());
        }
        if found.is_empty() {
            let _ = writeln!(context.stderr(), "which: no {name} in {}", shell.env_str("PATH").unwrap_or_default());
            missing = 1;
        }
        for line in found.iter().take(if all { usize::MAX } else { 1 }) {
            let _ = writeln!(context.stdout(), "{line}");
        }
    }
    brush_core::ExecutionResult::new(missing)
}

/// Runs a bundled utility as a call. Its standard input comes from, and its standard
/// output and error go to, files that stand in for the shell's streams.
#[cfg(target_os = "macosclassic")]
fn run_in_process<SE: ShellExtensions>(
    args: Vec<CommandArg>,
    context: &ExecutionContext<'_, SE>,
) -> brush_core::ExecutionResult {
    use brush_core::openfiles::OpenFile;
    use std::io::{Read, Seek};
    use std::os::fd::AsRawFd;
    unsafe extern "C" { fn dup(fd: i32) -> i32; fn dup2(fd: i32, to: i32) -> i32; fn close(fd: i32) -> i32; }
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let temp = || -> std::io::Result<(PathBuf, std::fs::File)> {
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("brush-tmp-{}-{n}", std::process::id()));
        let file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&path)?;
        Ok((path, file))
    };
    let result = (|| -> std::io::Result<i32> {
        let mut files: Vec<(usize, PathBuf, std::fs::File)> = vec![];
        // A file, or a program's pipe, is used as it is.
        let open_files: Vec<_> = (0..3).map(|i| context.try_fd(i)).collect();
        let mut direct: Vec<(i32, i32)> = vec![];
        for (i, f) in open_files.iter().enumerate() {
            match f {
                Some(OpenFile::File(f)) => direct.push((i as i32, f.as_raw_fd())),
                Some(OpenFile::Stream(s)) if i == 0 => {
                    if let Some(fd) = s.direct_fd() { direct.push((0, fd)); }
                }
                _ => {}
            }
        }
        let is_direct = |i: i32| direct.iter().any(|d| d.0 == i);
        if !is_direct(0) && !matches!(open_files[0], Some(OpenFile::Stdin(_)) | None) {
            let (path, mut file) = temp()?;
            std::io::copy(&mut context.stdin(), &mut file)?;
            file.rewind()?;
            files.push((0, path, file));
        }
        for i in 1..3 {
            let console = matches!(context.try_fd(i), Some(OpenFile::Stdout(_) | OpenFile::Stderr(_)) | None);
            if !console && !is_direct(i as i32) {
                let (path, file) = temp()?;
                files.push((i as usize, path, file));
            }
        }
        let name = context.command_name.clone();
        let mut argv: Vec<OsString> = vec![name.clone().into()];
        argv.extend(args.into_iter().map(|a| OsString::from(a.to_string())));
        let Some(func) = REGISTRY.get().and_then(|r| r.get(&name)) else { return Ok(127) };
        // Never in another folder than the shell's: a tool could change the wrong files.
        std::env::set_current_dir(context.shell.working_dir())?;
        let _ = std::io::stdout().flush();
        let all: Vec<_> = files.iter().map(|(i, _, f)| (*i as i32, f.as_raw_fd())).chain(direct.iter().copied()).collect();
        let old: Vec<_> = all.iter().map(|(i, f)| (*i, unsafe {
            let saved = dup(*i);
            assert!(saved > 2 && dup2(*f, *i) == *i);
            saved
        })).collect();
        #[cfg(feature = "experimental-bundled-coreutils")]
        macbash_tools::set_name(&name);
        let tool = || std::panic::catch_unwind(|| func(argv)).unwrap_or(101);
        let code = brush_core::sys::signal::run_tool(tool).unwrap_or(130);
        let _ = std::io::stdout().flush();
        for (i, fd) in old { unsafe { dup2(fd, i); close(fd) }; }
        for (i, path, mut file) in files {
            if i > 0 {
                file.rewind()?;
                let mut text = vec![];
                file.read_to_end(&mut text)?;
                if i == 1 { context.stdout().write_all(&text)? } else { context.stderr().write_all(&text)? }
            }
            drop(file);
            let _ = std::fs::remove_file(path);
        }
        Ok(code)
    })();
    match result {
        Ok(code) => brush_core::ExecutionResult::new(code as u8),
        Err(e) => {
            let _ = writeln!(context.stderr(), "brush: {}: {e}", context.command_name);
            brush_core::ExecutionResult::new(1)
        }
    }
}

/// Registers a shim builtin for every name in the installed bundled-command
/// registry.
///
/// Uses `builtins::Registry::register_if_absent` so brush's own builtins (echo, printf,
/// true, false, etc.) win on conflict.
pub fn register_shims<SE: ShellExtensions>(shell: &mut brush_core::Shell<SE>) {
    let Some(registry) = REGISTRY.get() else {
        return;
    };
    for name in registry.keys() {
        // These need the shell's exported variables, which only a program of its own gets (/usr/bin/env).
        if cfg!(target_os = "macosclassic") && ["env", "printenv", "nice", "nohup"].contains(&name.as_str()) {
            continue;
        }
        shell
            .builtins_mut()
            .register_if_absent(name.clone(), Registration::of::<BundledCommand>());
    }
}

#[cfg(test)]
mod tests {
    use super::with_line_ends;

    #[test]
    fn line_ends() {
        assert_eq!(with_line_ends(b"a\nb\r\nc\rd\n\n", b'\r').unwrap(), b"a\rb\rc\rd\r\r");
        assert_eq!(with_line_ends(b"a\nb\r\nc\rd\r\r", b'\n').unwrap(), b"a\nb\nc\nd\n\n");
        assert_eq!(with_line_ends(b"a\rb", b'\r'), None);
    }
}
