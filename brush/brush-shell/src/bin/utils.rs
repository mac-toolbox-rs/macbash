//! The utilities as a program of their own: `utils NAME PATH [ARGS...]`.
//!
//! In the shell they are built in. Other programs (`make`, `git`) start `cp` by its name, and the Mac has no
//! symbolic links: `/usr/bin/cp` is a script of one line, `#!/usr/lib/macbash/utils cp`. PATH is that script's.

use std::ffi::OsString;

fn which(names: &[OsString]) -> i32 {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut missing = 0;
    for name in names {
        let found = if name.to_string_lossy().contains('/') {
            Some(name.into()).filter(|p: &std::path::PathBuf| p.is_file())
        } else {
            std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file())
        };
        match found {
            Some(p) => println!("{}", p.display()),
            None => missing = 1,
        }
    }
    missing
}

fn main() {
    let mut args: Vec<OsString> = std::env::args_os().skip(1).collect();
    brush_shell::bundled::install_default_providers();
    let mut commands = brush_shell::bundled::registry().cloned().unwrap_or_default();
    #[cfg(feature = "experimental-bundled-coreutils")]
    commands.extend(brush_shell::bundled::programs().map(|(name, run)| (name.to_owned(), run)));
    let code = match args.first().map(|a| a.to_string_lossy().into_owned()).as_deref() {
        // The names, for the disks' maker and the installer
        None | Some("--list") => {
            let mut names: Vec<_> = commands.keys().collect();
            names.sort();
            for name in names {
                println!("{name}");
            }
            0
        }
        Some("which") => which(args.get(2..).unwrap_or_default()),
        Some(name) => {
            if let Some(run) = commands.get(name) {
                #[cfg(feature = "experimental-bundled-coreutils")]
                macbash_tools::set_name(name);
                if args.len() > 1 {
                    args.remove(1);
                }
                run(args)
            } else {
                eprintln!("utils: no utility {name}");
                127
            }
        }
    };
    std::process::exit(code);
}
