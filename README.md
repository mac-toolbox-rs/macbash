# brush for Mac OS 9

A shell for Mac OS 9 (PowerPC): [brush](https://github.com/reubeno/brush) 0.5.0 with 74 utilities of
[uutils coreutils](https://github.com/uutils/coreutils) built in. It starts Mac applications, and
command-line programs with standard input and output, pipes, signals and exit statuses. `cargo`,
`rustc` and `pef-ld` run from its prompt. An SSH server that starts with the Mac gives the same shell, and the
Mac's files (SFTP), to other computers.

## Use

```bash
tools/build.sh                                       # out/brush.bin and out/starter.bin
tools/cargo-disk.sh target/try                       # the disks: Mac OS 9.2.1's CD, and Work
tools/run.py target/try --window --ram 1024          # QEMU, in a window (--no-window: for SSH alone)
tools/ssh.sh target/try                              # in another terminal: a prompt
tools/ssh.sh target/try 'cd app && cargo build'      # or one command, with its output and exit status
sftp -F target/try/ssh/config mac                    # its files; scp -F ... too
tools/copy_mac.py target/try app.bin mac:bin         # whole Mac files: resource fork and type
tools/ssh.sh target/try shutdown                     # turns the Mac off, and saves its disks
```

`tools/make-disk.py` makes a disk without cargo (512 MB of memory is enough for that one). Shut the Mac
down with Special > Shut Down, so that files on Work are saved. `tools/cargo-disk.sh` makes Work anew.

At the prompt: `cargo new app`, `cargo run`, `open -a SimpleText file`, `open folder`,
`memstat` (malloc's pool). Command-period stops a program, and Command-D ends its input.

## The SSH server

`sshd/` has two programs: `sshd`, and `sftp-server`, which it starts for SFTP and scp. They work with any SSH client:
terminals with their size and Control-C, commands, several sessions at a time, SFTP version 3.

**In Ptolemy**, whose network lets the Mac connect to others but nobody to the Mac:

```bash
tools/install-disk.py target/ptolemy        # makes "target/ptolemy/Install brush.img"
```

In Ptolemy, while the Mac runs, choose Insert Disk Image and that file. On the Mac open the disk `Install brush`, open
`Install` in it, and restart when it says so. brush is then in the folder `brush` of the startup disk, and `tools/ssh.sh
target/ptolemy`, `sftp -F target/ptolemy/ssh/config mac` and `tools/copy_mac.py target/ptolemy` reach the Mac. The server
calls this computer about once a second (the setting `connect ADDRESS:PORT`), and `tools/answer.py`, which ssh starts by itself, takes the
call. The addresses are this computer's own, Tailscale's first because it stays the same; when only the other one is there and
changes, change `connect` in the settings on the Mac. For a new version, run `install-disk.py` again and repeat, or send the
new `out/sshd.bin` with `copy_mac.py ... mac:ssh` and run `ssh/sshd install; shutdown -r`.

**On another Mac OS 9** (a real one, or an emulator with a hard disk): copy the folder Work (brush, brushrc, bin, ssh)
to it, open brush there, and type `ssh/sshd install`. That puts `SSH Server` in the Extensions folder, from where Mac
OS starts it at each start, before the Finder. Its keys and settings are in the folder `SSH Server` in Preferences:

- `authorized_keys`: who may log in. One `ssh-ed25519 ...` line for each key, as in `~/.ssh/id_ed25519.pub`. It is read at
  each login. (On the disks of `make-disk.py` it is on the CD, which nothing can write to: make the disk again.) There are no passwords, and other kinds of keys do not work.
- `host_key`: the key that says which Mac this is, made with `ssh-keygen -t ed25519 -N ""`. Whoever reads it can pass for this Mac.
- `settings`: `home FOLDER` (needed), and `shell`, `sftp`, `log`, `port`, `address` and `connect` (`sshd -h` explains them).
- `log.txt`: what the server did since the Mac started.

To take it away, move `SSH Server` out of Extensions and restart. To replace it with a new version, `ssh/sshd install`
again, also over SSH, and restart (`shutdown -r`).

**Whole Mac files.** SFTP knows no resource forks and types. The server shows them as a file `._NAME` beside `NAME`, in
the format (AppleDouble) that macOS uses. `tools/copy_mac.py` packs and unpacks them, so programs arrive ready to
start; a plain `sftp` or `scp` of a program without its `._` file gives one that does not start.

**Safety.** Mac OS 9 has no protection between programs or users: who logs in can do everything. It has no good
source of random numbers either: the keys of each connection come from the clock, the mouse and the like. So
keep it in a network that you trust, not on the internet. `run.py` opens the port to this computer only.
There is no forwarding, no agent and no compression, and the client's variables are refused.

`tests/ssh.py host` checks the server on this computer, `tests/ssh.py FOLDER` the one in Mac OS 9.

## What is here

- `brush/`, `coreutils/`, `vendor/`: the sources. The first commit has them as published, and the second
  has our changes: `git diff 82af9d5 a9f0841`, and later commits more.
  `vendor/sunset-0.6.0` is the SSH protocol, changed for a server like this one (larger windows, the status of a
  program, the size of a terminal). `vendor/libc` is for the crates, `vendor/libc-std` for std.
- `tools/prepare.sh`: builds the C library from the branch `brush-build` of `../clang-retro-mac-sdk` (a
  local merge of mac-sdk's PRs 1, 2, 4, 5 and 6, its branch `pty`, and fixes for long names and `macfile.h`), and copies Rust's
  standard library from `../rust-lang-rust` with
  `../toolchain-macos9/test-programs/self-host/command/std-command.patch` (`std::process::Command`).
- `tools/run.py`: also runs without a window and types: `run.py FOLDER SECONDS "ls -l" "@wait 2" "@shot a"`.
- `tests/`: `s1/brushrc` is a script that tries everything a shell does with programs, `kid.c` and
  `kidrs/` are the programs that it starts, and `cargorc` the settings for cargo.
- `host/` (not in git): `pef-ld`, a linker for this Mac with a large TOC (mac-toolbox-rs/llvm PR 3), and
  `mac/`, the toolchain that runs in Mac OS 9: cargo 0.101 (built as in `self-host/cargo`, without its
  `mac_test.rs`), rustc 1.102-dev, pef-ld, a sysroot and the C library. They come from the
  self-hosting work of 2026-12-23; there is no script here that rebuilds them.
- `sshd/`: the SSH server and `sftp-server`. `vendor/sunset-0.6.0` is 0BSD, `vendor/byteorder-1.5.1` Unlicense or MIT.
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

- Utilities run one after another: `yes | head` with the built-in `yes` never ends (Command-period or Control-C
  stops it).
- `&` jobs have no process number, so `kill %1` does not work.
- No history, arrow keys or scrolling in the window (over SSH there are). No `find`, `grep`, `sed`, `awk` or `vi`.
- rustc takes a 400 MB partition, so cargo needs a Mac with 1 GB.
- cargo: no crates.io (no TLS). Build scripts and proc macros were not tried.
- Names with Mac characters (`QuickDraw™ 3D`) reach programs in MacRoman, not UTF-8: `ls` shows them as
  `'QuickDraw'$'\252'' 3D'`, and `*` in the shell does not find such files to open. `cp -r` of their folder works.
- SFTP writes about 200 KB/s in QEMU, and reads about 700 KB/s.
- QEMU cannot restart a Mac: its firmware hangs. `run.py --window` and `--no-window` start QEMU anew instead.

## Checked on 2026-12-23 (Mac OS 9.2.1 in QEMU, 1 GB)

The output of `tests/s1`; `cp`, `cp -r` and `mv` of programs; names over 31 characters; `cargo new`, `build`, `run`, `run --release` with a path
dependency, a compile error, and Command-period during a build. The first debug build of a new project took 11 s in the script.
Over SSH: `tests/ssh.py`; `cargo new`, `run` and a compile error; `ssh/sshd install` on a Mac OS 9.2.1 hard disk, its start
with the Mac, a new version installed over SSH while it ran, a key added and taken away, and the Finder's
Shut Down, also with a session open.
Ptolemy 1.0, on a copy of a Mac OS 9.2.1 machine, without a window: `Install` from the inserted disk, a login 34 s after power-on,
`tests/ssh.py`, and a new version sent over SSH. A login takes 1.3 s; SFTP writes 120 KB/s and reads 280 KB/s. Not tried: the
restart itself, which Ptolemy does only with its window.
