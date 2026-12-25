//! The utilities of other uutils projects, as functions that the shell can call.
//!
//! The shell runs them as calls inside itself, so none of them may end the process.

use std::ffi::OsString;

mod zip;

fn egrep(mut args: Vec<OsString>) -> i32 {
    args.insert(1, "-E".into());
    grep(args)
}

fn fgrep(mut args: Vec<OsString>) -> i32 {
    args.insert(1, "-F".into());
    grep(args)
}

fn grep(args: Vec<OsString>) -> i32 {
    uu_grep::uumain(args.into_iter())
}

fn sed(args: Vec<OsString>) -> i32 {
    ::sed::sed::uumain(args.into_iter())
}

fn tar(args: Vec<OsString>) -> i32 {
    uu_tar::uumain(args.into_iter())
}

/// findutils takes its arguments as text.
fn with_text(args: Vec<OsString>, run: impl FnOnce(&[&str]) -> i32) -> i32 {
    let mut words = vec![];
    for a in args {
        match a.into_string() {
            Ok(a) => words.push(a),
            Err(a) => {
                eprintln!("an argument is not UTF-8: {}", a.to_string_lossy());
                return 1;
            }
        }
    }
    run(&words.iter().map(String::as_str).collect::<Vec<_>>())
}

fn find(args: Vec<OsString>) -> i32 {
    with_text(args, |a| findutils::find::find_main(a, &findutils::find::StandardDependencies::new()))
}

fn xargs(args: Vec<OsString>) -> i32 {
    with_text(args, findutils::xargs::xargs_main)
}

fn diff(args: Vec<OsString>) -> i32 {
    diffutilslib::diff::main(args.into_iter().peekable())
}

fn cmp(args: Vec<OsString>) -> i32 {
    diffutilslib::cmp::main(args.into_iter().peekable())
}

/// Sets the name that the next utility has in its messages.
pub fn set_name(name: &str) {
    uucore::set_utility_name(name.to_owned());
}

/// The utilities for the shell itself, each by its name.
pub fn commands() -> [(&'static str, fn(Vec<OsString>) -> i32); 8] {
    [("grep", grep), ("egrep", egrep), ("fgrep", fgrep), ("sed", sed), ("find", find), ("xargs", xargs), ("diff", diff), ("cmp", cmp)]
}

/// Those that are only programs: tar and zip bring compression libraries, and the Mac reads the shell whole each time it starts.
pub fn programs() -> [(&'static str, fn(Vec<OsString>) -> i32); 3] {
    [("tar", tar), ("zip", zip::zip), ("unzip", zip::unzip)]
}
