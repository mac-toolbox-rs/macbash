# brush for Mac OS 9

A shell for Mac OS 9 (PowerPC): [brush](https://github.com/reubeno/brush) 0.5.0 with 74 utilities of
[uutils coreutils](https://github.com/uutils/coreutils) built in. It starts Mac applications, and
command-line programs with standard input and output, pipes, signals and exit statuses. `cargo`,
`rustc` and `pef-ld` run from its prompt.

## Use

```bash
tools/build.sh                                       # out/brush.bin and out/starter.bin
tools/cargo-disk.sh target/try                       # the disks: Mac OS 9.2.1's CD, and Work
tools/run.py target/try --window --ram 1024          # QEMU, in a window
```

`tools/make-disk.py` makes a disk without cargo (512 MB of memory is enough for that one). Shut the Mac
down with Special > Shut Down, so that files on Work are saved. `tools/cargo-disk.sh` makes Work anew.

At the prompt: `cargo new app`, `cargo run`, `open -a SimpleText file`, `open folder`,
`memstat` (malloc's pool). Command-period stops a program, and Command-D ends its input.

## What is here

- `brush/`, `coreutils/`, `vendor/`: the sources. The first commit has them as published, and the second
  has our changes: `git diff 82af9d5 a9f0841`. `vendor/libc` is for the crates, `vendor/libc-std` for std.
- `tools/prepare.sh`: builds the C library from the branch `brush-build` of `../clang-retro-mac-sdk` (a
  local merge of mac-sdk's PRs 1, 2, 4, 5 and 6, with fixes for long names and `macfile.h`), and copies Rust's
  standard library from `../rust-lang-rust` with
  `../toolchain-macos9/test-programs/self-host/command/std-command.patch` (`std::process::Command`).
- `tools/run.py`: also runs without a window and types: `run.py FOLDER SECONDS "ls -l" "@wait 2" "@shot a"`.
- `tests/`: `s1/brushrc` is a script that tries everything a shell does with programs, `kid.c` and
  `kidrs/` are the programs that it starts, and `cargorc` the settings for cargo.
- `host/` (not in git): `pef-ld`, a linker for this Mac with a large TOC (mac-toolbox-rs/llvm PR 3), and
  `mac/`, the toolchain that runs in Mac OS 9: cargo 0.101 (built as in `self-host/cargo`, without its
  `mac_test.rs`), rustc 1.102-dev, pef-ld, a sysroot and the C library. They come from the
  self-hosting work of 2026-12-23; there is no script here that rebuilds them.
- `target/`, `out/` (not in git): build outputs.

## How it works

The target is `target_family = "unix"`, but the port uses the WebAssembly code paths of both projects, and
its cfgs leave `macosclassic` out of `unix`.

- A program is an application of its own, started with the C library's `posix_spawn`
  (`brush/brush-core/src/sys/wasm/mac_process.rs`); see "Starting programs" in the SDK's `docs/posix.md`.
- A utility is a call in brush's own process (`run_in_process` in `brush/brush-shell/src/bundled.rs`), with
  descriptors 0 to 2 replaced for its time.
- A pipe between two utilities is in memory; one with a program at an end is a real pipe
  (`mac_pipes.rs`).

## Limits

- Utilities run one after another: `yes | head` with the built-in `yes` never ends, and
  Command-period does not stop a utility.
- `&` jobs have no process number, so `kill %1` does not work.
- No history, arrow keys or scrolling in the window. No `find`, `grep`, `sed`, `awk` or `vi`.
- rustc takes a 400 MB partition, so cargo needs a Mac with 1 GB.
- cargo: no crates.io (no TLS). Build scripts and proc macros were not tried.

## Checked on 2026-12-23 (Mac OS 9.2.1 in QEMU, 1 GB)

The output of `tests/s1`; `cp`, `cp -r` and `mv` of programs; names over 31 characters; `cargo new`, `build`, `run`, `run --release` with a path
dependency, a compile error, and Command-period during a build. The first debug build of a new project took 11 s in the script.
