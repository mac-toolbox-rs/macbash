# Licenses

MacBash's own code is under the [Apache License 2.0](LICENSE). It is everything that is not in the lists below:
`terminal/`, `installer/`, `sshd/` (the SSH server, `ssh`, `scp`, `sftp` and `ssh-keygen`), `unix/`, `tools/`, `tests/`, `docs/`, `examples/`, `ports/tools/` and
the files directly in `ports/compat/`.

The rest are copies of other projects, with changes for Mac OS 9. Each stays under its own license, and so do our changes and
the files that we added in its folder.

| Folder | What it is | License | Text |
|---|---|---|---|
| `brush/` | brush, the shell | MIT | [LICENSE](brush/LICENSE) |
| `coreutils/` | uutils coreutils | MIT | [LICENSE](coreutils/LICENSE) |
| `git/` | git | GPL 2 only; parts are under other licenses that go with it | [COPYING](git/COPYING), [LGPL-2.1](git/LGPL-2.1), [sha1dc](git/sha1dc/LICENSE.txt), [reftable](git/reftable/LICENSE) |
| `fetch/` | fastfetch | MIT; the libraries in `src/3rdparty/` have their own | [LICENSE](fetch/LICENSE) |
| `ports/awk/` | awk | its own, permissive | [LICENSE](ports/awk/LICENSE) |
| `ports/bzip2/` | bzip2 | its own, permissive | [LICENSE](ports/bzip2/LICENSE) |
| `ports/cmake/` | CMake | BSD 3-clause; the libraries in `Utilities/` have their own | [LICENSE.rst](ports/cmake/LICENSE.rst) |
| `ports/curl/` | curl | its own, permissive | [COPYING](ports/curl/COPYING) |
| `ports/diffutils/` | uutils diffutils | MIT or Apache 2.0 | [MIT](ports/diffutils/LICENSE-MIT), [Apache](ports/diffutils/LICENSE-APACHE) |
| `ports/file/` | file | its own, permissive | [COPYING](ports/file/COPYING) |
| `ports/findutils/` | uutils findutils | MIT | [LICENSE](ports/findutils/LICENSE) |
| `ports/grep/` | uutils grep | MIT | [LICENSE](ports/grep/LICENSE) |
| `ports/gzip/` | GNU gzip | GPL 3 or later | [COPYING](ports/gzip/COPYING) |
| `ports/less/` | less | GPL 3 or later, or its own, permissive | [COPYING](ports/less/COPYING), [LICENSE](ports/less/LICENSE) |
| `ports/make/` | GNU make | GPL 3 or later | [COPYING](ports/make/COPYING) |
| `ports/nano/` | GNU nano | GPL 3 or later | [COPYING](ports/nano/COPYING) |
| `ports/ncurses/` | ncurses | MIT-X11 | [COPYING](ports/ncurses/COPYING) |
| `ports/patch/` | GNU patch | GPL 3 or later | [COPYING](ports/patch/COPYING) |
| `ports/sed/` | uutils sed | MIT | [LICENSE](ports/sed/LICENSE) |
| `ports/tar/` | uutils tar | MIT | [LICENSE](ports/tar/LICENSE) |
| `ports/vi/` | nextvi | its own, permissive | [LICENSE](ports/vi/LICENSE) |
| `ports/xz/` | xz | public domain, and GPL 2 or later for parts | [COPYING](ports/xz/COPYING) |

`ports/README.md` says which version each of the ports is and where it is from.

Rust crates in `vendor/`, whose texts are in their folders:

| Crate | License |
|---|---|
| `argmax-0.4.0` | MIT OR Apache-2.0 |
| `byteorder-1.5.1` | Unlicense OR MIT |
| `cached-2.0.2` | MIT |
| `ctrlc-3.5.4` | MIT OR Apache-2.0 |
| `curl-sys-0.4.90` | MIT |
| `errno-0.3.15` | MIT OR Apache-2.0 |
| `filetime-0.2.30` | MIT OR Apache-2.0 |
| `getrandom-0.2.17` | MIT OR Apache-2.0 |
| `getrandom-0.4.4` | MIT OR Apache-2.0 |
| `libc-std` | MIT OR Apache-2.0 |
| `libc` | MIT OR Apache-2.0 |
| `memmap2-0.9.12` | MIT OR Apache-2.0 |
| `nix-0.32.0` | MIT |
| `platform-info-2.2.1` | MIT |
| `rustls-ffi-0.15.8` | Apache-2.0 OR ISC OR MIT |
| `rustix-1.1.7` | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| `sunset-0.6.0` | 0BSD |
| `terminal_size-0.4.4` | MIT OR Apache-2.0 |

## What is linked into the programs

The programs have more in them than what is here: the C library (Apache 2.0 with the LLVM exceptions, and picolibc's licenses), LLVM's runtime,
Rust's standard library, and the crates that the `Cargo.lock` files name. Those have licenses of their own.

- `tools/licenses.py` collects the license texts, copyright notices and `NOTICE` files of all of it. The disks have them, and install them to
  `/usr/share/licenses`.
- `tools/sources.py` collects the source code of all of it. It is in the folder `Source` of every disk, and beside the CD image of a release. The
  GPL asks for that for git, make, nano, gzip and patch, with the libraries in them.

**`git-remote-http`**, git's program for `https://` addresses, needs a look, since git is under version 2 of the GPL only, which the Free Software Foundation regards
as incompatible with the Apache License 2.0. Everything linked into it can be used under other terms: the cryptography is `rustls-rustcrypto`, not `ring`, and all
Rust crates in it are offered under MIT, ISC or BSD terms too, except `webpki-roots`, a list of certificates under CDLA-Permissive-2.0; the C library and LLVM's runtime
have the LLVM exceptions, which allow version 2 of the GPL. `ports/https` is under Apache 2.0 and has no code, only the names of the libraries. A new
library for it has to pass the same test.
