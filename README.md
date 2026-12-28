# MacBash

MacBash is this project's name as a product since 2026-12-24; `docs/macbash.md` is the plan for it. A Unix-like terminal for Mac OS 9 (PowerPC): the application `Terminal`, and in its windows the shell `bash`. That is
[brush](https://github.com/reubeno/brush) 0.5.0, a shell compatible with GNU Bash but not GNU Bash itself, with 74 utilities of
[uutils coreutils](https://github.com/uutils/coreutils) built in, and `grep`, `sed`, `find`, `xargs`, `diff` and `cmp`. `awk`, `make`, `tar`, `gzip`, `patch` and
the editor `nano` are programs beside it (`ports/README.md`). It starts Mac applications, and
command-line programs with standard input and output, pipes, signals and exit statuses. `git`, `ssh`, `scp`, `sftp`, `cargo`,
`rustc` and `pef-ld` run from its prompt. An SSH server that starts with the Mac gives the same shell, and the
Mac's files (SFTP), to other computers.

## Building from a clone

On a Mac with Apple silicon, with Apple's command line tools, and `meson` and `ninja` from [Homebrew](https://brew.sh):

```bash
tools/fetch-tools.sh                                 # rustc, clang and the libraries' sources, to host/tools (about 1.3 GB)
tools/build-all.sh                                   # out/*.bin
tools/install-disk.py disk                           # disk/Install MacBash.img, for an emulator
tools/install-disk.py disk --cd 1.0                  # disk/MacBash-1.0-PowerPC-CD.iso, for a CD
```

The compilers are those of the latest release of [mac-toolbox-rs/toolchain](https://github.com/mac-toolbox-rs/toolchain), and the sources are the commits that it was
built from. Without `host/tools`, the scripts take what is in the folders beside this one, which is for work on the compilers and the C library
themselves (`tools/env.sh` has the list). The disks for tests in an emulator, below, need your own copy of the Mac OS 9.2.1 CD. The compilers that run on the
Mac itself are not part of this: they come from `host/mac`, which is not published.

**CI** (`.github/workflows/`): each pull request, and `main` after it, is built like that, and its disk is there to download for two weeks. `main` takes pull
requests only, when "Checks" has passed. A tag such as `v1.0` makes a draft of the release MacBash 1.0 with the CD image and the source code; someone tries the CD on a
Mac and then publishes it.

**Licenses and source code**: every disk has the complete source code of what is on it, in its folder `Source` (`tools/sources.py`): MacBash and
the programs with our changes, and the libraries in them (the crates, the C library, LLVM's runtime, Rust's standard library). git, make, nano,
gzip and patch are under the GPL, which asks for that. The license texts and notices of all of it are installed to `/usr/share/licenses` (`tools/licenses.py`).
Who gives a disk away gives both with it.

**The CD** has the installer, the files and the source code, on one Mac OS Extended volume, for Mac OS 8.6 to 9.2.2. Burn the `.iso` as an image: `hdiutil burn FILE` on macOS, or
any program that burns ISO images. It is a disk for Macs all the same: other systems show no files on it. It does not start a Mac.

## Use

```bash
tools/build.sh                                       # out/*.bin
tools/build-ports.sh                                 # awk, gzip, make, nano and patch
tools/build-llvm.sh                                  # clang and pef-ld that run on the Mac (long)
tools/cargo-disk.sh target/try                       # the disks: Mac OS 9.2.1's CD, and Work
tools/run.py target/try --window --ram 1472          # QEMU, in a window (--no-window: for SSH alone)
tools/ssh.sh target/try                              # in another terminal: a prompt
tools/ssh.sh target/try 'cd app && cargo build'      # or one command, with its output and exit status
sftp -F target/try/ssh/config mac                    # its files; scp -F ... too
tools/copy_mac.py target/try app.bin mac:bin         # whole Mac files: resource fork and type
tools/ssh.sh target/try shutdown                     # turns the Mac off, and saves its disks
```

`tools/make-disk.py` makes a disk without cargo (512 MB of memory is enough for that one). Shut the Mac
down with Special > Shut Down, so that files on Work are saved. `tools/cargo-disk.sh` makes Work anew.

**Folders** are as on Unix: `/usr/bin`, `/etc`, `/tmp`, your files in `/home/NAME`, and the disks beside them (`/Macintosh HD`). All of
it is one folder, `Unix`, on the startup disk. `docs/layout.md` explains it. On the disks of `make-disk.py` it is on the disk Work.

At the prompt: `cargo new app`, `cargo run`, `open -a SimpleText file`, `open folder`, `fetch` (what this Mac is),
`which NAME`, `clear`, `memstat` (malloc's pool). Command-period or Control-C stops a program, and Control-D ends its input.

**Scripts**: a text file runs once it is marked with `chmod +x` (a Finder flag keeps the mark), by the program in its first line, as
`#!/bin/sh` or `#!/usr/bin/env bash`. `sh` is bash. Other programs, such as `make` or git's hooks, start scripts, `sh` and the utilities too: the
Mac has no symbolic links, so `/usr/bin/cp` is a script of one line for `/usr/lib/macbash/utils`, the utilities without the shell.

**C programs** (disks made with `--clang`): `cc -o hello hello.c` compiles with clang and links with `pef-ld`, and `make` works. `~/hello-c` is an
example. The headers are in `/usr/include`, those of the Toolbox too. `make -j3` runs three commands at a time, but one processor does all of them.

**C++ and CMake** (the same disks): `c++` compiles C++ with the standard library, exceptions and threads, and `ar` makes static libraries.
CMake 4.5.2 makes the makefiles, and builds with them:

```bash
cd ~/hello-cmake && cmake -B build && cmake --build build      # ~/shapes-cmake is one in C++ with a library
```

It has no `ccmake` or `cmake-gui`, and no ninja. Setting up a new project takes most of the time, as CMake compiles its small tests then: in QEMU
35 to 50 seconds, and about 20 seconds for a build after a change to one file.

**Differences from GNU's tools**: `tar` has one `-C` for all files, and no `-j`, `-J` or `--strip-components`. A change to a file within a second of
a build can escape `make`, because the Mac's file dates are in whole seconds.

**Terminal**: File > New (Command-N) opens another session, up to 12. Closing a window ends its session and what runs in it at
once; Terminal stays open without windows. The menu Window lists the sessions (Command-1 to 9). The menu SSH turns the SSH server on and off
and manages keys, see below. Drag over text and choose Edit > Copy; Paste types the clipboard, also several lines. A new window has 80 by 24
characters; drag its corner or click its zoom box for another size, from 20 by 4 to 320 by 200. Long lines wrap anew, and full-screen programs such as `nano`
draw for the new size at once. What has scrolled off stays, about 4000 lines in each window: use the scroll bar, Page Up and Page Down, or Shift-Home for the
oldest and Shift-End for the last lines. Typing goes back to the prompt. While a full-screen program runs, those keys go to it. `clear` cleans the screen, and
`printf '\e[3J'` forgets the older lines.

The text is Monaco, in the system's size: that of the Views Font (for lists and icons) in the control panel Appearance, under Fonts, which is 10
unless you change it. Terminal follows a change there at once. The menu Text has other sizes, 9 to 36 points, and Larger and Smaller (Command-+
and Command--); Same as System goes back. The choice is for all windows and is remembered, in the file `Terminal Preferences` in the
Preferences folder. A window keeps its columns and rows; when they don't fit on the screen in large letters it gets fewer, until they fit again.

**Text files**: the tools end lines as Unix does (LF), and the Mac's programs with CR, so SimpleText shows a box at each line end.
`unix2mac FILE...` changes a file for SimpleText, `mac2unix` back.

## git

```bash
git clone https://github.com/OWNER/NAME.git          # on the Mac; pull and push too
git clone USER@HOST:NAME                             # over SSH, with a key or a password
GIT_SSH_COMMAND="ssh -F $PWD/target/ptolemy/ssh/config" git clone mac:NAME    # on this computer, from the Mac
```

The last one also pushes to the Mac. Push to another branch than the one that is checked out there, or run
`git config receive.denyCurrentBranch updateInstead` in the Mac's repository.

- **Its name for commits**: `git config --global user.name NAME` and `user.email ADDRESS`, once.
- **Keys**: `ssh-keygen` makes `~/.ssh/id_ed25519` and shows the line for GitHub's settings. Mac OS 9 has no strong source of
  random numbers, so a key made on another computer and copied to the Mac is better. `ssh` knows ed25519 keys without a passphrase only.
- **https with a login**: git asks for the name and a token, and `git config --global credential.helper store` keeps them, readable for anyone at the Mac.
- **Mac files**: git keeps a file's data, not its resource fork or type. An application in a repository does not start after a clone.
  Text comes with Unix line ends (see "Text files").
- **Editor and pager**: `git commit` opens `nano` for the message. `git log` and `git diff` show long output with `less`.
- **What is left out**: `gitk` and the Perl parts, `git daemon`, big-file extensions.

git is `git/` (2.55.0), changed for the Mac in `config.mak.uname`, `run-command.c`, `transport-helper.c` and `compat/macosclassic/`.
`tools/build-git.sh` builds it, after `tools/build-cargo.sh`, whose curl it uses. git is under GPL version 2: who gives
the program to others must offer this source.

## To other computers: ssh, scp and sftp

On the Mac:

```bash
ssh sam@192.168.1.20                                # a shell there; ssh HOST COMMAND runs one command
scp notes.txt sam@192.168.1.20:                     # a file there; -r for folders, -p keeps dates
scp 'sam@192.168.1.20:src/*.c' .                    # and back; the quotes leave the * to the other computer
sftp sam@192.168.1.20                               # a prompt: ls, cd, get, put, help
```

- **Logging in**: with `~/.ssh/id_ed25519` (Terminal's menu SSH makes or installs it) if the other computer takes it, else it asks for the
  password, three times at most. Servers that ask their own questions (keyboard-interactive) work too. `~/.ssh/config` is read: `Host`, `HostName`, `User`, `Port`, `IdentityFile`
  and the options for passwords.
- **The other computer's key** is shown the first time, and kept in `~/.ssh/known_hosts` after a yes. It must be an ed25519 key, which very old servers don't have.
- **In a session**, Return `~.` cuts a connection that hangs.
- **Whole Mac files**: `scp` and `sftp` send the resource fork and the type as a file `._NAME` beside `NAME`, and put them together again on the way back.
  `COPYFILE_DISABLE=1` before the command leaves them out.
- **Safety**: Mac OS 9 has no good source of random numbers, so somebody who records a connection might find its keys, and a password in it. Use
  passwords only in a network that you trust.
- **Not there**: forwarding, an agent, compression, keys with a passphrase or of other kinds, copies between two other computers.

`sshd/src/bin/ssh/` is one program for all four; `scp` and `sftp` are scripts of one line that start it (`#!/usr/bin/ssh --as-scp`).
`tests/client.py host` checks them on this computer against OpenSSH's server and ours, `tests/client.py FOLDER` the ones in Mac OS 9.

## Installing

```bash
tools/install-disk.py target/disk        # makes "target/disk/Install MacBash.img", which fits on a CD
```

On the Mac, open the disk `MacBash` and `Install MacBash` in it. It is a window in the style of Apple's installers (`installer/installer.c`),
with one step on each page:

1. **License**, and **Destination**: the disk, or any folder, that gets the folder `Unix`. When MacBash is there already, it is updated where it is.
   The installer looks for other copies on all disks: it warns of a second one, and offers to go on with one that Mac OS has lost sight of. It also
   warns when the disk has an older version than the Mac, and when a folder `Unix` is there that is something else.
2. **Utilities**: a list to check. The shell, Terminal and about 100 utilities in one program are always installed; `git`, `ssh`, `curl`,
   `nano`, `vi`, `less`, `awk`, `make`, `patch`, `file`, `gzip`, `bzip2`, `xz` and `fetch` are choices (`PARTS` in `tools/disklib.py`).
   `sshd`, the SSH server, is an extra: it is not checked at first.
   An update has those checked that are installed. Leaving one out does not remove it. The compilers are not on this disk.
3. **User name**: by default the first name of the Mac's owner, for whom it is. The other users of Multiple Users have the names of their accounts. It is the first line of `/etc/passwd`, from where `getpwuid` has it. An
   update with another name renames the home folder.
4. **SSH Server**, if `sshd` is chosen: on or off, which is off at first, and a public key that may log in.
5. **SSH Keys**, if `ssh` is chosen: a key pair of your own: a new one, one from another computer (pasted or from a file), or none.
6. **Other Users**, if `sshd` is chosen and Multiple Users has some who have logged in at the Mac before: who of them gets a key pair to log in with, and whether they may use their
   Mac password. The private key is in `.ssh` in the user's home, for the user to take to the other computer.

Nothing changes before the button Install. `sshd setup` (`sshd/src/setup.rs`) then copies, and tells the window how far it is. Terminal goes to
the Applications folder; one in the folder `Unix`, where it was until 2026-12-27, moves there. A program that runs is put aside as `old NAME`
until the next start of the server. The last page has Copy Public Key, Quit and Restart, which is needed only then.

**Updates lose nothing.** `/usr/lib/macbash/version` has the version, and `/usr/lib/macbash/installed/` a checksum of each file that was installed
(`sshd/src/record.rs`), so that an update can tell MacBash's files from yours:

- Your home folder is not touched.
- Settings in `/etc`: one that you changed stays, and the new default goes beside it as `NAME.new`. One that you didn't change is updated, and one that
  you removed stays away.
- Other files: when you changed one of MacBash's, or have one of your own in its place, yours goes to `/var/backup/VERSION` first.
- When an update is stopped, or the power fails, the next one finishes it.

An installation of before version 1.0 has no such record: its programs are replaced, and its settings and homes stay.

The version comes from the file `VERSION`, with `-dev` behind it except in a release. Terminal's About box and Get Info in the Finder show it.

## The SSH server

`sshd/` has two programs: `sshd`, and `sftp-server`, which it starts for SFTP and scp. They work with any SSH client:
terminals with their size and Control-C, commands, several sessions at a time, SFTP version 3.

**In Ptolemy**, whose network lets the Mac connect to others but nobody to the Mac, a disk with prepared keys:

```bash
tools/install-disk.py target/ptolemy --ssh        # makes "target/ptolemy/Install MacBash.img"
```

In Ptolemy, while the Mac runs, choose Insert Disk Image and that file. On the Mac open the disk `MacBash` and `Install MacBash` in it (see
[Installing](#installing)). With `--ssh` the server is on by default there. `tools/ssh.sh
target/ptolemy`, `sftp -F target/ptolemy/ssh/config mac` and `tools/copy_mac.py target/ptolemy` reach the Mac. The server
calls this computer about once a second (the setting `connect ADDRESS:PORT`), and `tools/answer.py`, which ssh starts by itself, takes the
call. The addresses are this computer's own, Tailscale's first because it stays the same; when only the other one is there and
changes, change `connect` in the settings on the Mac. For a new version, run `install-disk.py --ssh` again and repeat, or
`tools/update-mac.sh target/ptolemy` sends the utilities that the Mac has over SSH in some minutes; restart the Mac then.

`tools/cargo-install-disk.py target/ptolemy` makes `Install Rust.img`, a disk of its own, which adds cargo, rustc, pef-ld, the Toolbox crates of
`mac-toolbox-rs` and an example with a window (`~/window`) to that folder, in the same way. It needs no restart.

**On another Mac OS 9** (a real one, or an emulator with a hard disk): the same disk image works. With `--ssh` its server calls the
computer that made the disk, and also takes connections on port 22 if others can reach the Mac. The server is the file `SSH Server` in the Extensions
folder, from where Mac OS starts it at each start, before the Finder. Its keys and settings are in the folder `SSH Server` in Preferences:

- `authorized_keys`: who may log in. One `ssh-ed25519 ...` line for each key, as in `~/.ssh/id_ed25519.pub`. It is read at
  each login. (On the disks of `make-disk.py` it is on the CD, which nothing can write to: make the disk again.) The owner has no password here, and other kinds of keys do not work.
- `host_key`: the key that says which Mac this is, made with `ssh-keygen -t ed25519 -N ""`. Whoever reads it can pass for this Mac.
- `settings`: `home`, `shell`, `sftp`, `log`, `port`, `address` and `connect` (`sshd -h` explains them). It can be empty.

`/var/log/sshd.log` has what the server did since the Mac started.

**From Terminal's menu SSH**, without another computer's help:

- **Enable SSH Server** has a check mark while the server is on. It starts or ends at once, and starts with the Mac from then on or no more. The
  menu moves the file `SSH Server` between Extensions and Extensions (Disabled), as Extensions Manager does. Turning it off ends the open sessions. The
  server is a program of its own, so it works without Terminal's windows and without Terminal.
- **Install SSH Server...** puts it on the startup disk, or a newer version, and starts it. Keys and settings that are there stay; the first time it makes a `host_key`.
- **Allow Public Key...** is a window to paste the public key of a computer that may log in, or to take it from a file. It goes to `~/.ssh/authorized_keys`,
  which counts beside the server's own `authorized_keys`, from the next login on.
- **Generate Key Pair...** makes your own pair, `~/.ssh/id_ed25519` and `.pub`, for `ssh` and git; **Copy Public Key** puts the public one on the clipboard.
- **Install Key Pair...** is a window to paste a pair that another computer has made, or to take it from files. The keys are checked first, and an earlier
  pair stays as `id_ed25519.old`. Only ed25519 keys without a passphrase work.

In the shell the same is `/usr/lib/macbash/sshd on`, `off`, `status` and `install --start /usr/lib/macbash`, and `ssh-keygen`, with `--allow FILE` and `--install FILE`.

**Other users.** With Multiple Users on, each user logs in as themself: `ssh ann@mac`, or `boblee` for "Bob Lee", also while the owner uses the Mac.

- **With a key** in the user's own `~/.ssh/authorized_keys` (`Users:Ann:Documents:Unix:.ssh`). `ssh-keygen --for /home/ann`, run by the owner, makes a pair and allows it;
  the installer does this too.
- **With the Mac password** of the account, unless `sshd passwords off`. Accounts without a password, and the owner, need a key. After ten wrong ones in a row the
  server takes no password for five minutes. Mac OS keeps these passwords badly: it makes no difference between capital and small letters, and anyone who can read the owner's disk can
  guess at them. So a key is better.
- An account that may not log in at the Mac ("Can log in" in the control panel) can't here either. A user needs one login at the Mac first: Mac OS makes their folders then.
- A session has the user's own home and programs. It can't read other homes or the system's Preferences, write outside the user's folder, `/tmp` and Shared
  Documents, open Mac applications, or stop other users' programs. This keeps honest users apart. It is no wall: Mac OS 9 has none, and a program that
  goes around our C library can do everything.
- While a limited user is logged in at the Mac, Mac OS lets nobody write outside that user's folders, SSH sessions included.
- `ps` shows only one's own programs; `ps -e` shows all.

**Whole Mac files.** SFTP knows no resource forks and types. The server shows them as a file `._NAME` beside `NAME`, in
the format (AppleDouble) that macOS uses. `tools/copy_mac.py` packs and unpacks them, so programs arrive ready to
start; a plain `sftp` or `scp` of a program without its `._` file gives one that does not start.

**Safety.** Mac OS 9 has no protection between programs or users: who logs in as the owner can do everything, and the others are kept apart only as above. It has no good
source of random numbers either: the keys of each connection come from the clock, the mouse and the like. So
keep it in a network that you trust, not on the internet. `run.py` opens the port to this computer only.
There is no forwarding, no agent and no compression, and the client's variables are refused.

`tests/keygen.sh` checks how keys are installed, on this computer. `tests/ssh.py host` checks the server on this computer, `tests/ssh.py FOLDER` the one in Mac OS 9.

## What is here

- `brush/`, `coreutils/`, `vendor/`: the sources. The first commit has them as published, and the second
  has our changes: `git diff 82af9d5 a9f0841`, and later commits more.
  `vendor/sunset-0.6.0` is the SSH protocol, changed for a server like this one (larger windows, the status of a
  program, the size of a terminal). `vendor/libc` is for the crates, `vendor/libc-std` for std.
- `tools/prepare.sh`: builds the C library, and copies Rust's standard library, from `main` of mac-toolbox-rs/mac-sdk and
  mac-toolbox-rs/rust as they were fetched last (`git fetch fork` in `../clang-retro-mac-sdk` and `../rust-lang-rust`). It does not
  matter what those folders have checked out. `SDK_REF` and `RUST_REF` name another commit. The compiler, clang and
  picolibc are what is built or checked out in the folders beside this one.
- `tools/run.py`: also runs without a window and types: `run.py FOLDER SECONDS "ls -l" "@wait 2" "@shot a"`.
- `terminal/`: Terminal, one file of C (`tools/build-terminal.sh`). `tools/icon.py` draws MacBash's icon and puts it into programs. `tests/terminal-text.py` checks how it keeps its text, on this computer.
- `fetch/`: [fastfetch](https://github.com/fastfetch-cli/fastfetch) 2.73.1 (MIT), as the command `fetch`. The Mac's part is
  `src/macosclassic/`; `tools/build-fetch.py` builds it. `git log -- fetch` has the published source and our changes.
- `unix/`: the text files of the folder `Unix`; `docs/layout.md` explains the folders.
- `git/`: git, see above. `sshd/src/bin/ssh/` is the client: `ssh`, `scp`, `sftp` and `ssh-keygen`.
- `tests/`: `s1/brushrc` is a script that tries everything a shell does with programs, `kid.c` and
  `kidrs/` are the programs that it starts.
- `host/` (not in git): `pef-ld`, the linker for this Mac (`tools/build-host-ld.sh`, from `main` of mac-toolbox-rs/llvm), and `mac/`, the toolchain
  that runs in Mac OS 9: cargo (with TLS), rustc 1.102-dev (with proc macros), pef-ld, a sysroot, the C library and the Toolbox
  crates. `tools/take-toolchain.py DISC FOLDER` takes them from the disc of the self-hosting work
  (`../toolchain-macos9/test-programs/self-host/disc`). Since 2026-12-24 cargo, rustc and pef-ld are our own builds, for speed:
  `tools/build-cargo.sh` builds cargo from `host/cargo-src/`, and `tools/rustc/README.md` says how rustc was built.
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

## Programs run beside each other

Mac OS 9 gives the processor from one application to another only when that one asks. A program's `main` runs in a preemptive task
of Multiprocessing Services instead, unless the program itself calls the Toolbox, which only the main thread may do. The linker
`pef-ld` finds that out, here and on the Mac, so what `cc` and `cargo` build there is preemptive too. `--main-task` and
`--no-main-task` override it, and `--verbose` names the Toolbox calls (`LDFLAGS_MAC=--verbose cc ...`). "Multitasking" in the
SDK's `docs/posix.md` has the rules.

- Preemptive: `bash`, the utilities, the SSH server, `git`, `make`, `cmake`, `clang`, `pef-ld`, `ar`, `cargo`, `rustc`, `ssh`,
  `nano`, `vi` and the other tools. `bash`, `utils` and `sshd` send their few Toolbox calls to the main thread, and `clang`, `cargo`
  and `rustc` contain `dlopen` but load nothing that calls the Toolbox: these six are linked with `--main-task`.
- Cooperative: Terminal, `fetch`, the installers, programs with windows, and `less`, whose handler of Control-C jumps out with `longjmp`: signal
  handlers run on the main thread, and such a jump only works when `main` is there too (`--no-main-task`).
- A program that you build with `cc` or `cargo` is cooperative when its own code or a library linked into it calls the Toolbox, or
  when it uses `dlopen` (the linker cannot see what a library calls that is loaded later). Otherwise it is preemptive.
- Inside `bash` the utilities still run one after another.

Measured on 2026-12-25 in Ptolemy 1.0, typing 36 characters into Terminal while a tool works, before and after:

| While this runs | typical key | slowest key | Control-C stops it in | the tool's own time |
|---|---|---|---|---|
| `clang` | 1288 ms, now 83 ms | 2610 ms, now 615 ms | 416 ms, now 58 ms | 3.3 s, now 3.3 s |
| `pef-ld` | 133 ms, now 58 ms | 416 ms, now 233 ms | 297 ms, now 143 ms | 0.85 s, now 0.67 s |
| `xz` | 58 ms, now 17 ms | 200 ms, now 632 ms | 72 ms, now 449 ms | 1.1 s, now 0.9 to 3.0 s |

In QEMU the tools took up to a quarter of a second or 15% longer. A program that waits costs what it did before.

The SSH server, copying a file of 96 MB on the same day with `sftp`, before and after it became preemptive:

| | before | now |
|---|---|---|
| to the Mac | 16.1 to 17.5 s | 6.8 and 7.0 s |
| from the Mac | 7.7 to 9.0 s | 5.5 and 7.2 s |
| slowest key in Terminal during the copy to / from the Mac | 33 / 50 ms | 50 / 67 ms |

Ptolemy's use of this computer's processor, with the Mac idle: 35% of a core before and 52% now with nobody connected, 86% and 66% with an
idle SSH session.

So typing during a copy was not a problem before either. A call that needs the main thread takes 10 ms or more from a task when other
programs run: a program that makes one for every few kilobytes gets slower as a task. `waitpid`, starting programs and `fcntl` are such calls.

## How fast cargo is

Measured on 2026-12-24 in Ptolemy 1.0 on this computer (an M-series Mac), Mac OS 9.2.1, 1472 MB. In QEMU it is about four times slower.

| | |
|---|---|
| `cargo new`'s hello, first build | 3.4 s |
| `~/window` (12 crates, with `syn` and the Toolbox crates), first build | 107 s |
| the same crates in another project | 5 s |
| nothing changed | 0.8 s |
| a line of `main.rs` changed | 4 to 5 s |

What makes it so (`host/mac/config.toml`):

- `build-dir` in cargo's home: what one project compiled, the next one uses.
- The project's own crates are compiled incrementally, in up to 16 parts and without ThinLTO between them; other crates in one part each.
- Macros are not optimized: that made `syn` alone take a minute instead of about 20 seconds, and saved half a second per build later.

Where the time of a small change goes: about 1 s is cargo, 1 s rustc's start (a program of 158 MB), 1 s loading and running the
macros, 0.5 s linking. A std and Toolbox crates as shared libraries (Code Fragment Manager) would save a part of that
half second; rustc reads their metadata either way.

**Memory**: rustc needs 50 to 120 MB for most crates, and 300 MB for `syn` and 280 MB for `mac-toolbox-sys`, the largest here. Its
partition is 400 MB, and what does not fit in its pool it takes from the memory that is free outside it. `MAC_MEMORY_REPORT=1` in
the environment makes each program print its use when it ends.

## Limits

- Utilities run one after another: `yes | head` with the built-in `yes` never ends (Command-period or Control-C
  stops it).
- `&` jobs have no process number, so `kill %1` does not work.
- While the mouse holds a window's corner or a menu, the other programs stand still: Mac OS 9 gives them no time then.
- `vi` is nextvi, a small one: `:help` and most of vim's commands are not there, and `:r !COMMAND` is `:r \!COMMAND`.
- Control-Z does nothing: no program can be stopped and go on later.
- rustc takes a 400 MB partition, and pef-ld runs beside it. With 1 GB even a new project does not link: pef-ld
  ends with `std::bad_alloc` (QEMU, 2026-12-24). With 1472 MB it does. A proc macro crate with `syn` (`~/window`) needs that too.
- If a build is cut off (an SSH connection that ends), its rustc may still run. Wait for it before the next `cargo build`: two that
  write the same file leave a damaged one, and rustc then panics. `cargo clean` helps.
- File names are UTF-8 for programs, whatever the Finder shows: `QuickDraw™ 3D`, `déjà vu`, `日本語.txt`. Mac OS 9 can't keep a name of more than
  22 to 27 characters (by the disk) that has one which MacRoman lacks, unless it ends in a short extension: such a name is refused ("File name too
  long"). Terminal shows `?` for what its font lacks, and Japanese or Korean can't be typed in it; over SSH both work.
- `shutdown` asks the login window of Multiple Users to turn the Mac off when that is what is on the screen: the Shutdown Manager
  waits for every program to quit, and the login window never does. With a user logged in it calls the Shutdown Manager, which
  asks each program to quit, but not whether to save.
- `nano` shows accents in UTF-8 text as other characters, but saves them as they were; `vi` shows them right. The C library knows no
  locale but "C", so programs that ask it do not know that the text is UTF-8.
- There is no `/dev/urandom`.
- `xz` needs about 94 MB of memory to compress and 9 MB to decompress; `xz -1` compresses with 9 MB. `xz -9` does not fit.
- `ps` numbers programs as the Process Manager does. The shell's own utilities are not programs, so `ps` does not show them.
- `zip` and `unzip` have the options that are used most, not all of Info-ZIP's, and no passwords. A file's resource fork is in
  the archive as macOS puts it there (`__MACOSX/`).
- `cat FILE/..namedfork/rsrc` does not find the resource fork, as the C library's `stat` does not know such names. `< FILE/..namedfork/rsrc` works.
- A program that runs cannot be overwritten ("Text file busy"). Rename it first.
- SFTP writes about 200 KB/s in QEMU, and reads about 700 KB/s.
- In Ptolemy, a very large program (`clang`, 104 MB) that is started straight from an inserted disk image freezes the Mac. Copy it to
  the hard disk first, as the installers do.
- QEMU cannot restart a Mac: its firmware hangs. `run.py --window` and `--no-window` start QEMU anew instead.

## Checked on 2026-12-27, virtual memory, `ls` and `shutdown` (Mac OS 9.2.1 in QEMU, 640 by 480)

A copy of a hard disk with virtual memory on (998 MB with 512 MB of memory): a new installation with the installer, `Install Rust` and the same again over it,
`cargo new`, `cargo build` and `cargo run`. The freeze that the C library's change is for (mac-sdk pull request 24) was seen by the CodeWyrm project:
on one disk every start with a cargo from before it froze (9 of 9, one of them with bash and git from here), and none of two with cargo linked against it.
There the Unix folder was on a second disk and cargo was typed in Terminal; other disks froze sometimes or never. Here, over SSH and with the folder on the
startup disk, the old cargo did not freeze in five starts, so these checks show that the new programs work with virtual memory on, no more.
`ls` with accented and Japanese names in an SSH session and in Terminal (`LANG=C.UTF-8` is set from the shell's start; `tests/ssh.py typing` has it).
With Multiple Users on: `shutdown` and `shutdown -r` at the login window, where they hung before, `shutdown` with a limited user logged in and
`shutdown -r` with the owner, and an update with the installer. `tests/ssh.py` (all 16 suites), `tests/client.py`, `tests/keygen.sh`,
`tests/terminal-text.py`; clang with a makefile and with CMake. Not tried: Ptolemy.

## Checked on 2026-12-27, names in UTF-8 (Mac OS 9.2.1 in QEMU, 640 by 480)

`tests/ssh.py` (16 suites; the new one is `names`: the shell, `*`, find, grep, tar, git and SFTP with names such as `QuickDraw™ 3D`, `Zażółć` and
`日本語.txt`, and a name that is refused), `tests/client.py`, `tests/keygen.sh`, `tests/terminal-text.py`. A start-up disk with the name
`Disque Été™`, with Multiple Users on: an update with the installer, its Restart, the server after it, `tests/users/session.c` as Ann with that name
(206 checks), and a text file `日本語 Été.txt` opened from the Finder in `nano`. clang, cargo and CMake with a small project each.

## Checked on 2026-12-27, Multiple Users (Mac OS 9.2.1 in QEMU, 640 by 480)

A normal user (Ann), a limited one (Bob Lee) and the owner. SSH as each with a key, and with Ann's password in small and capital letters, also while the control panel was
open. Refused: another's key, a wrong password, an empty one, an unknown name, an account that may not log in. `tests/users/session.c`: 206 checks. `scp` and `sftp` as Ann. The
installer's page Other Users, its last page and its Restart. A text file opened from the Finder in `nano`, and the warning for a file that is no text. `tests/ssh.py` (15 suites) and
`tests/client.py` with Multiple Users off. 12 starts with Ann or Bob at the Mac, each with four rounds of
`git init`, `add`, `commit` and `log` over SSH: no freeze.
Not tried: Ptolemy, accounts of the kind Panels, a file server's users.

While Multiple Users is on, the first file calls of a preemptive program could freeze the whole Mac. The library's main thread makes them since 2026-12-27.
Programs that were built before, an earlier `Install Rust.img` among them, can still freeze such a Mac. The compilers here (clang, pef-ld, ar, CMake, cargo, rustc) were linked again
on that day and tried with a C, a cargo and a CMake project, with Multiple Users off.

## Checked on 2026-12-27, the installer (Mac OS 9.2.1 in QEMU, a copy of a hard disk, 640 by 480)

New installations with a part of the utilities, with the basic ones only, and into a folder that was chosen; another user name; the server, on
without a restart, and a login with the key that was typed into the window; a new key pair, and one from a file; Stop, and installing again after
it; an update of the older layout with Terminal open (Terminal moved, `home/mac` renamed with its files, a changed `/etc/profile` kept), its
Restart, and the server after it; adding utilities; the list with the mouse, the scroll bar and the keys; `tools/update-mac.sh`; `tests/ssh.py`.
Not tried: Ptolemy, a disk with Mac OS Standard format, a second hard disk.

## Checked on 2026-12-27, the size of Terminal's text (Mac OS 9.2.1 in QEMU, 640 by 480)

Sizes 9, 10, 12, 14, 18, 24 and 36 from the menu and the keys, with `fetch`'s colors, two windows, `nano` and selected text; 80 by 24 again after large letters;
nothing left on the screen after `clear`; the size remembered after Quit; another size in Appearance while Terminal was open, in the background too.
`tests/terminal-text.py`. Not in Ptolemy.

## Checked on 2026-12-25, all programs over mac-sdk 6f95a33 (Mac OS 9.2.1 in QEMU)

Everything was built anew after mac-sdk pull requests 18 and 19 (a listener that hears again; local sockets and named pipes). All suites of
`tests/ssh.py` and `tests/client.py`; `tests/terminal-text.py` and `tests/keygen.sh`; the SDK's `tests/net.c`, cooperative and preemptive;
`make` with clang, a CMake project, `cargo new` and `cargo run` (12 s, 5 s after a change), `fetch` in Terminal's window; git push and clone
to a folder and over SSH, and a clone over https. Not tried: Ptolemy.

git had been broken since its `main` became preemptive the night before (`cd79a230`): each push, and each clone that sends a pack, ended with
"thread crashed". Its threads had 32 KB of stack and a buffer of 64 KB on it; they have 256 KB now (`--thread-stack` in `tools/build-git.sh`).
Run `tests/client.py` too, not only `tests/ssh.py`, after a change like that.

## Checked on 2026-12-24, the client (Mac OS 9.2.1 in QEMU)

All suites of `tests/client.py` against OpenSSH and our server: password logins, wrong ones, Control-C at the question; a session with `vi`, another window
size and `~.`; files, folders, patterns, dates and whole programs with `scp` and `sftp`; git push and clone. The same by hand in Terminal's window.
Keyboard-interactive only as far as the question and a refused answer. Not tried: Ptolemy, and other servers than these two.

## Checked on 2026-12-24 (Mac OS 9.2.1 in QEMU, a copy of a hard disk)

Terminal's menus: switching windows; installing the server on a Mac without one, off, on, and a restart, after which it was there; SSH with no
window open and with Terminal quit; a key pair made, one installed from a file and by pasting, wrong ones refused, and a login with a pasted public
key. `tar -xzf` of `hello-c` and `make` with clang (8 s). `tests/keygen.sh`, and all suites of `tests/ssh.py`.

## Checked on 2026-12-24 (Ptolemy 1.0, a copy of a Mac OS 9.2.1 machine, 1472 MB)

`Install bash` over the first version (`brush`, `brushrc`) and a restart; `Install Rust`, with the Toolbox crates compiled at its end; `tests/ssh.py`;
the builds of the table above; 12 compiles of proc-macro2 with equal files; `cargo run 2>&1 |` with its lines in order; pipelines of three.
Seen once and not again: the Mac froze during a 48 MB upload while the program that was being replaced was started. The same
steps did not repeat it, in Ptolemy or QEMU.

## Checked on 2026-12-23 (Mac OS 9.2.1 in QEMU, 1 GB)

The output of `tests/s1`; `cp`, `cp -r` and `mv` of programs; names over 31 characters; `cargo new`, `build`, `run`, `run --release` with a path
dependency, a compile error, and Command-period during a build. The first debug build of a new project took 11 s in the script.
Over SSH: `tests/ssh.py`; `cargo new`, `run` and a compile error; `ssh/sshd install` on a Mac OS 9.2.1 hard disk, its start
with the Mac, a new version installed over SSH while it ran, a key added and taken away, and the Finder's
Shut Down, also with a session open.
Ptolemy 1.0, on a copy of a Mac OS 9.2.1 machine, without a window: `Install` from the inserted disk, a login 34 s after power-on,
`tests/ssh.py`, and a new version sent over SSH. A login takes 1.3 s; SFTP writes 120 KB/s and reads 280 KB/s. Not tried: the
restart itself, which Ptolemy does only with its window.

## License

MacBash's own code is under the Apache License 2.0 (`LICENSE`). The copies of other projects, git and the GNU tools among them, stay under theirs: `LICENSES.md` lists them.
