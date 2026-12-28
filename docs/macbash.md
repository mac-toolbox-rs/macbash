# MacBash: the product plan

Started on 2026-12-24. MacBash is to the classic Mac what MSYS2 (MinGW's shell and package manager) is to Windows: a bash, the Unix
tools, and packages, enough to run modern compilers and to build programs with them on the Mac itself. Most people will go on compiling
on a modern computer. This is for those who want to do it all on the Mac, and a step to an IDE that runs there.

**Decided by the user:** the name; `macpak`, an extremely light package manager; `clang`, `pef-ld`, `rustc` and `cargo` are add-ons; an installer on a CD with choices; an editor
(vi or nano); SSH tools; `sh` is bash, as on Red Hat's Linux; a package manager with precompiled packages, fat (68K and PowerPC) where
that works; `rustup` as a package. Programs never need MacBash to run.

## What it is made of

| Part | Contents | |
|---|---|---|
| Base | Terminal, `bash`, `sh`, the utilities, `macpak`, `Read Me` | always |
| Build tools | `make`, `patch`, `m4`, `ar`, `nm`, `strip` | default |
| Editors | `nano`, `vi`, `less` | default |
| Network tools | `ssh`, `scp`, `sftp`, `ssh-keygen`, `curl` | default |
| SSH server | `sshd`, `sftp-server` | extra, off |
| git | `git` | default |
| SSH server | starts with the Mac; off unless chosen, because Mac OS 9 has no protection between users. Terminal's menu SSH installs it and turns it on and off | choice |
| Clang | `clang`, `pef-ld`, the C library, the Toolbox headers | add-on |
| Rust | `cargo`, `rustc`, the Toolbox crates; later through `rustup` | add-on |

## The tools

The commands are in `bash` or programs of their own. Added on 2026-12-24 (`ports/`, with versions and licences in `ports/README.md`): `grep sed find xargs diff cmp tar awk make
patch gzip nano bzip2 xz zip unzip curl df du ps less vi file`. Missing: `strings stty timeout stat m4 bc ar nm`. `scp` and `sftp` are part of our `ssh`.

| Tools | From | Licence |
|---|---|---|
| `grep`, `sed`, `find`, `xargs`, `diff`, `cmp`, `tar` | uutils' [grep](https://github.com/uutils/grep), [sed](https://github.com/uutils/sed), [findutils](https://github.com/uutils/findutils), [diffutils](https://github.com/uutils/diffutils), [tar](https://github.com/uutils/tar): Rust, like the utilities now, and built into the same two programs | MIT, Apache |
| `stat`, `timeout`, `stty` | uutils coreutils, which we have: they are off, because they want Unix calls. (`chmod`, `env`, `install`, `id`, `nice`, `nohup`, `tty`, `hostname` have small versions of ours since 2026-12-24) | MIT |
| `awk` | [the One True AWK](https://github.com/onetrueawk/awk) (C, small). uutils' awk says that it is unfinished | permissive |
| `make` | GNU make: real makefiles need its extensions | GPL 3 |
| `nano`, `less` | GNU nano over ncurses; less | GPL 3; own |
| `vi` | [nextvi](https://github.com/kyx0r/nextvi) (C, needs no ncurses), or vim, much larger | own |
| `gzip`, `xz`, `bzip2`, `patch`, `m4`, `bc` | C programs, with the C library | mixed |
| `ar`, `nm`, `strip` | LLVM's, in one program | Apache |

GPL programs are separate files and may be on the CD, if we offer their source with it (as for git now).

## What had to be there first

Found on 2026-12-24 by a program that starts others as `make` does: there was no `sh`, a script with `#!` did not start ("Exec format
error"), and `cp` and the others were only inside `bash`, so nothing but bash could start them. No `make`, `configure` or git hook works so.

- `posix_spawn` runs scripts by their first line (the SDK, [pull request 13](https://github.com/mac-toolbox-rs/mac-sdk/pull/13), merged), and `chmod +x` is kept, as a Finder flag. A script starts by its path without the mark too, unlike on Unix.
- `/usr/lib/macbash/utils` has the utilities without the shell. The Mac has no symbolic links, so `/usr/bin/cp` is a script of one line,
  `#!/usr/lib/macbash/utils cp`. `/usr/bin/sh` is `#!/usr/bin/bash --as-sh`. Inside bash the utilities stay built in, which is faster.

Next of this kind: the parts of a pipeline one after another inside bash (`yes | head` never ends, and `od FILE | head` converts the whole
file first). Now that a utility is a program too, a pipeline can start its parts beside each other.

## Packages

One mechanism for all of it: the CD, the add-ons and downloads. The installer is a window in front of the package manager.

- **A package** is a `.tar.gz`. Resource forks and types are in it as `._NAME` files (AppleDouble), as macOS and our SFTP server do. A file in it
  has its name, version, licence, what it needs, its architectures, the memory and disk it takes, and each file's SHA-256.
- **Where things go**: `/usr`. `/usr/local` stays the user's own. `/var/lib/macpak` records which files came with which package, so a package can be
  removed or updated, and a file that the user changed in `/etc` is kept.
- **The repository**: recipes (one folder per port: source address and SHA-256, patches, how to build) in a git repository, as with
  MacPorts. A modern computer or GitHub's CI cross-compiles them, since a vintage Mac would need days, and publishes the packages with a signed index.
  The Mac checks signature and sums. Over HTTPS with the Rust TLS that cargo and git use here already; a CD or a folder is a repository too.

### The command: `macpak`

The user's choice (2026-12-24): the name, and that it is extremely light.

```
macpak install rustup       # with what it needs
macpak remove nano
macpak update               # fetch the list; upgrade: install what is newer
macpak list | search WORD | info NAME
macpak install ./x.tar.gz   # or a CD's folder: no network
```

Light means:

- **One program**, in Rust, no daemon, no scripts to interpret, no recipes on the Mac: it only downloads, checks, unpacks and removes. The recipes
  are read where packages are built. Goal: under 2 MB, and it runs in 4 MB of memory.
- **The list is one text file**, a line per package: name, version, architecture, size, SHA-256, needs. Installed packages are
  text files too (`/var/lib/macpak/NAME`: the version, then a line per file).
- **Needs are names only**, no version ranges and so nothing to solve: the list always holds one version of each that work together.
- **It streams**: the download goes through the checksum and the unpacker to the disk, never whole in memory. An interrupted install leaves the
  old version: files are written beside the old ones and renamed at the end.
- **TLS is the largest part.** The list is signed (Ed25519) and has every package's SHA-256, so packages stay safe over plain HTTP too, which
  small Macs need: TLS can be left out of the 68K build.
- A program that runs cannot be replaced on Mac OS: it is put aside as "old NAME" and removed at the next start, as our installer does now.

`mac-toolbox-rs` had a tool of the same name, which gave PEF files their resource forks, from before today's linkers.

### 68K and PowerPC

A fat program is one file for both: PowerPC code (PEF) in the data fork, and 68K code in `CODE` resources in the resource fork. Every
Mac takes the half it can run, and our SDK links such files now (`macapp.py --cpu fat`). PEF for 68K exists as well (CFM-68K), but it needs an
extension on System 7 and no linker of ours writes it, so `CODE` resources reach more Macs.

What stands in the way of a 68K MacBash is not the format. In our C library `posix_spawn`, pipes between programs and terminals are PowerPC
only: a 68K Mac can run a single tool, but no shell that starts others. So:

1. The package format has architectures from the first day (`fat`, `ppc`, `68k`).
2. First packages: PowerPC. Programs that need no other program (`grep`, `nano`, `awk`) can be fat soon, and run on a 68K Mac without MacBash.
3. Then starting programs on 68K (System 7 and later), then `bash` there.
4. `rustc` and `clang` stay PowerPC: 100 to 160 MB each, and LLVM does not compile for 68K yet.

Large programs are better as two packages, of which the Mac takes its own: a fat one is twice the download and the disk space.

## Programs without MacBash

The rule: what is compiled here runs on any Mac with the right system, by double-click, without the folder `Unix`. Its C library or
Rust's std is inside it. MacBash is only found when it is there: paths such as `/usr` then work.

- A program with windows (Toolbox) needs nothing else.
- A command-line program brings its console: a window (`macapp.py --console window`), or a text file beside it. Under
  bash the same program uses the shell's terminal instead.
- An installer of another product may put a tool into MacBash with a package, but must not need it.

## The installer

*Built on 2026-12-27*: `Install MacBash`, a Mac application in the style of Apple's installers, one step on each page (README.md, "Installing"). **Decided by
the user:** it asks for the place of the folder `Unix`, the user name, the SSH server and keys, and has a list of the utilities to check; it does
not offer C, C++ and Rust; Terminal goes to the Applications folder; the last page has only Copy Public Key, Quit and Restart; with Multiple
Users on it makes SSH keys for the other users too, who can also use their Mac passwords. An update keeps `/home`, `/usr/local` and the files in
`/etc`. `Install Rust` is still a disk of its own.

It shows the licence, and installs the texts of all licences to `/usr/share/licenses` (`tools/licenses.py` collects them). Not there yet: removing, and utilities from packages of `macpak` instead of folders on the disk.

## Milestones

1. **Foundation**: `sh`, scripts, `chmod +x`, utilities for other programs, windows for programs that `cargo` makes. *Done on 2026-12-24.*
2. **Build a C program on the Mac**: grep, sed, awk, find, diff, tar, gzip, patch, make; Clang as an add-on (`cc`). Done when `make`
   builds a program from a tarball with clang. The tools: *done on 2026-12-24*. Still open: pipelines whose parts run beside each other.
3. **Work in it**: nano (*done on 2026-12-24*), vi, less, and Terminal with scrolling back and windows of any size (*done on 2026-12-24*).
4. **Packages**: the format, the manager, the repository with its build on GitHub.
5. **The CD**: the installer (*done on 2026-12-27*), with everything above as packages.
6. **Network tools**: `ssh` with passwords, `scp`, `sftp` (*done on 2026-12-24*); `curl` (*done*); other kinds of keys.
7. **rustup**: the `toolchain` repository has a rustup channel for other computers. It needs builds of `rustc` and `cargo` that run on the Mac in
   it, and `rustup` ported (it wants links for `cargo` and `rustc`: the one-line scripts do).
8. **68K**: programs that start programs, then bash.
9. Later: ninja for CMake (CMake with `make`, C and C++: *done on 2026-12-24*), more languages (MicroPython or CPython, QuickJS for JavaScript), and the IDE: an editor, a file browser, the terminal and
   the compilers in one application.

## Risks

- **Memory.** `make` starts `sh`, which starts `clang`: each is an application with a partition of its own.
- **Speed.** Starting a program takes a part of a second, and `configure` starts thousands.
- **The name.** "Bash" is the name of the GNU project's shell. Ours is brush, which is compatible with it. The About box and the Read Me should say so.
