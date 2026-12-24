# Folder layout: a proposal

Status: proposed, 2026-12-24. Nothing of this is built. Today everything is in the folder `brush` of the startup disk, which is
also `HOME`, and `/` lists the disks.

## The idea

As with MSYS2 (MinGW's shell), one folder of the hard disk is the root. The Unix names lead into it, and the disks stay
where they are:

| Path | On the disk |
|---|---|
| `/` | lists the folders below, and the disks |
| `/bin`, `/usr/bin` | `Unix:usr:bin`: `bash`, `cargo`, `rustc`, `pef-ld`. One folder: the Mac has no symbolic links |
| `/usr/lib`, `/usr/share`, `/usr/include` | `Unix:usr:…`: the Rust sysroot, the C library, the Toolbox crates |
| `/usr/local/…` | `Unix:usr:local:…`: what the user installs; an update never touches it |
| `/etc` | `Unix:etc`: `profile`, `bashrc` (for every user) |
| `/tmp` | `Unix:tmp`, emptied when the Mac starts |
| `/var/log` | `Unix:var:log`: the SSH server's log |
| `/home/NAME` | the user's folder, see below |
| `/dev/null`, `/dev/tty` | in the C library, as now |
| `/Volumes/NAME`, `/NAME` | the disks. `/Macintosh HD/…` keeps working; a disk called `usr` is only at `/Volumes/usr` |

The folder is `Unix` on the startup disk by default, and can be renamed or moved. `Terminal` and a `Read Me` are at its top, for the
Finder.

## How a program finds the root

The C library turns every path into a Mac path in one place (`runtime/libc/path.c`), so the names work in all programs that
are built with it, Rust's `std` included, and not only in the shell.

- The installer writes an alias of the folder to `Preferences:Unix Root`. An alias still finds a folder that was renamed or moved.
- A program reads it the first time a path begins with one of the names above. A program that `posix_spawn` starts gets it
  from its parent.
- Without that file nothing changes: `/` is the list of disks. Other programs that use the C library are not affected.
- `getcwd` and `realpath` give the short form (`/home/mac`), so a path has one spelling.

## Homes and Multiple Users

- **Multiple Users off, or the owner:** `/home/mac` is `Unix:home:mac`.
- **Another user, with Multiple Users on:** `/home/NAME` is a folder `Unix` in the user's own folder (`Users:NAME`), because limited
  users can write only there.
- A home has `.profile`, `.bashrc`, `.cargo`, `.ssh` and `bin` (first in `PATH`).
- `PATH` is `$HOME/bin:/usr/local/bin:/usr/bin`.

To check on Mac OS 9 first: how a program gets the current user's folder (`FindFolder`), and whether the SSH server runs before anyone
logs in.

## What it costs

- `cargo`, `rustc` and `pef-ld` must be linked again with the new C library. Until then they need full paths
  (`/Macintosh HD/Unix/…`) in `PATH`, `HOME` and their settings.
- Paths that begin with `/usr` or `/bin` are looked up in one more step. Other paths cost a comparison.
- An installer moves the present folder: `bin` to `usr/bin`, `rust` to `usr/lib/rust`, `cargo-home` to `.cargo`, `bashrc` and the rest
  to the home. It copies first and removes nothing itself.

## Order of work

1. The C library: the root, `/Volumes`, the short form, tests in the simulators.
2. The installer, `Terminal` and the SSH server use the layout; tests in QEMU.
3. Relink cargo, rustc and pef-ld. Short paths everywhere.
4. Homes for Multiple Users.
