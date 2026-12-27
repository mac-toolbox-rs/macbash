# Folder layout

Built on 2026-12-24 as proposed. `tools/install-disk.py` makes the disk that installs it.

## The idea

As with MSYS2 (MinGW's shell), one folder of the hard disk is the root. The Unix names lead into it, and the disks stay
where they are:

| Path | On the disk |
|---|---|
| `/` | lists the folders below, and the disks |
| `/bin`, `/usr/bin` | `Unix:usr:bin`: `bash`, `git`, `ssh`, `scp`, `sftp`, `fetch`, `cargo`, `rustc`, `pef-ld`. One folder: the Mac has no symbolic links |
| `/usr/lib`, `/usr/share`, `/usr/include` | `Unix:usr:…`: the Rust sysroot, the C library, the Toolbox crates |
| `/usr/local/…` | `Unix:usr:local:…`: what the user installs; an update never touches it |
| `/etc` | `Unix:etc`: `profile`, `bashrc`, `profile.d` and `gitconfig` (for every user), `skel` (a new home's first files). An update leaves files that are there |
| `/tmp` | `Unix:tmp`, emptied when the Mac starts |
| `/var/log` | `Unix:var:log`: the SSH server's log |
| `/home/NAME` | the user's folder, see below |
| `/dev/null`, `/dev/tty` | in the C library, as now |
| `/Volumes/NAME`, `/NAME` | the disks. `/Macintosh HD/…` keeps working; a disk called `usr` is only at `/Volumes/usr` |

The folder is `Unix` on the startup disk by default; the installer asks for the place, and the folder can be renamed or moved later. A `Read Me` is
at its top, for the Finder. Terminal is in the Applications folder (since 2026-12-27), and `usr:lib:macbash:Terminal` is an alias of it, for
a `bash` that is opened in the Finder.

## How a program finds the root

The C library turns every path into a Mac path in one place (`runtime/libc/path.c`), so the names work in all programs that
are built with it, Rust's `std` included, and not only in the shell.

- The installer writes an alias of the folder to `Preferences:Unix Root`. An alias still finds a folder that was renamed or moved.
- A program reads it when its first path begins with `/`. The variable `UNIX_ROOT` goes before the alias: `Terminal` sets it to its own
  folder when there is no alias, and `tools/make-disk.py`'s disk works that way.
- Without that file nothing changes: `/` is the list of disks. Other programs that use the C library are not affected.
- `getcwd` and `realpath` give the short form (`/home/mac`), so a path has one spelling.

## Homes and Multiple Users

- **Multiple Users off, or the owner:** `/home/NAME` is `Unix:home:NAME`. NAME is chosen in the installer and is the first one in `/etc/passwd`;
  without that file it is `mac`.
- **Another user, with Multiple Users on:** `/home/NAME` is a folder `Unix` in the user's own folder (`Users:NAME`), because limited
  users can write only there.
- A home has `.profile`, `.bashrc`, `.cargo`, `.ssh` and `bin` (first in `PATH`).
- `PATH` is `$HOME/bin:/usr/local/bin:/usr/bin`.

Not tried on Mac OS 9 yet: a login as another user of Multiple Users. The simulator's test (`tests/root.c` in the SDK) has it, but on Mac OS 9 that
test fails (2026-12-27, also before the change of that day): `getcwd` gives the long path of such a home, and `ls /home` does not show it. The SSH
server uses the home of who uses the Mac when it starts, before a login: the owner's.

## From the folder `brush`

Until 2026-12-24 everything was in a folder `brush`. The installers of 2026-12-24 to 2026-12-26 copied the user's files from it; `Install MacBash` does not.
