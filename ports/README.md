# Tools from other projects

Copies of published sources, each committed unchanged first (2026-12-24), then changed for Mac OS 9.
The GNU ones were checked with their signatures and the GNU keyring; the others have none, so the SHA-256 of GitHub's archive is here.

| Folder | Version | From | Licence | SHA-256 of the archive |
|---|---|---|---|---|
| `awk` | 20261106 | https://github.com/onetrueawk/awk | its own, permissive | `1b354fe6fa0089a959ef912085e7a064236d15a7d3c9e6ce86456c3b87d3f464` |
| `bzip2` | 1.0.8 | https://crates.io/crates/bzip2-sys, 0.1.13+1.0.8 | its own, permissive | `225bff33b2141874fe80d71e07d6eec4f85c5c216453dd96388240f96e1acc14` |
| `cmake` | 4.5.2 | https://github.com/Kitware/CMake/releases | BSD 3-clause | `643d30d1e939eaf827a9a8c4f1ec3ff67c2f6df9f8b90dc523f2c37eb545a2a7` |
| `curl` | 8.21.0 | https://crates.io/crates/curl-sys, 0.4.90+curl-8.21.0 | its own, permissive | `97799a0d220bfb3361e0fe4936966ff8c4b24d65c3f06dfc70d7b680b44e7897` |
| `diffutils` | 0.6.0 | https://github.com/uutils/diffutils | MIT or Apache 2.0 | `74f9c60ae86a63433bc82190e473b943057153d63f6ad39e646cc84350a3d9fa` |
| `file` | 5.48 | https://astron.com/pub/file/ | its own, permissive | `ed14656883b23a364b4057c05595d93252da9bc473d30106519519d0da141283` |
| `findutils` | 0.11.0 | https://github.com/uutils/findutils | MIT | `43d1fbb69a0e67e708435bd104966d1dd61357755452b733db9dabfd66cbf974` |
| `grep` | 0.2.0 | https://github.com/uutils/grep | MIT | `aabb48c5f14aa46befa4b0b2848889d3ca2ff819d5855acfab590f7f47d223b9` |
| `gzip` | 1.14 | https://ftp.gnu.org/gnu/gzip/ | GPL 3 or later | `613d6ea44f1248d7370c7ccdeee0dd0017a09e6c39de894b3c6f03f981191c6b` |
| `less` | 710 | https://www.greenwoodsoftware.com/less/ | GPL 3 or later, or its own, permissive | `d1008fb78dcae1323ddab664bcb352a61f022b1b131bd8018548e021d975ec7a` |
| `make` | 4.4.1 | https://ftp.gnu.org/gnu/make/ | GPL 3 or later | `dd16fb1d67bfab79a72f5e8390735c49e3e8e70b4945a15ab1f81ddb78658fb3` |
| `nano` | 8.6 | https://ftp.gnu.org/gnu/nano/ | GPL 3 or later | `86608f72b77787bf15dde922077c62a679aa4536192942991f58a92062838187` |
| `ncurses` | 6.5 | https://ftp.gnu.org/gnu/ncurses/ | MIT-X11 | `136d91bc269a9a5785e5f9e980bc76ab57428f604ce3e5a5a90cebc767971cc6` |
| `patch` | 2.8 | https://ftp.gnu.org/gnu/patch/ | GPL 3 or later | `308a4983ff324521b9b21310bfc2398ca861798f02307c79eb99bb0e0d2bf980` |
| `sed` | 0.3.0 | https://github.com/uutils/sed | MIT | `d879d292ff93f4f769f299fb183be69d3ea6bcedeb2a698d944595ebc3a8dd6c` |
| `tar` | c7d45d2 | https://github.com/uutils/tar | MIT | `0b4611ab2c040afd6c9234c929b02317c3631ae3fc5c2b0774a1f9d198837c84` |
| `vi` | nextvi 7.10 (46ab5ac) | https://github.com/kyx0r/nextvi | its own, permissive | `8311ccaa105a736cd927cf5caaa74502108d136796fc0967b477b97333428e31` |
| `xz` | 5.2.5 | https://crates.io/crates/lzma-sys, 0.1.20 | public domain, and GPL 2 or later for parts | `5fda04ab3764e6cde78b9974eec4f779acaba7c4e84b36eca3cf77c581b85d27` |

`bzip2`, `curl` and `xz` are from the packages with which cargo builds itself, so they were here already; the SHA-256 is the package's, as in `Cargo.lock`.
The sums of `less` and `file` are also Homebrew's.

## How they are built

- **Rust** (`grep`, `sed`, `findutils`, `diffutils`, `tar`): the crate `tools/` gives them to the shell and to `utils` as functions, so
  `tools/build.sh` builds them. The shell runs them inside itself: none may call `exit`. `tar`, `zip` and `unzip`
  are only in `utils`. The last two are ours (`tools/src/zip.rs`), over the crate `zip`.
- **C, without `configure`** (`bzip2`, `curl`, `vi`, `xz`): the same script compiles their sources with the settings in `compat/`. `curl` takes its
  TLS (rustls), nghttp2 and zlib from `tools/build-cargo.sh`.
- **C** (`awk`, `file`, `less`, `gzip`, `make`, `nano` over `ncurses`, `patch`): `tools/build-ports.sh [NAME...]`, a program each in `out/`. It runs their `configure` with
  `tools/mac-cc` as the compiler; `tools/ports.cache` has the answers that `configure` cannot find out on another computer, and
  `compat/` the few functions that our C library lacks. ncurses has the terminals built in, from this computer's `infocmp`.

- **CMake** (C++): `tools/build-cmake.sh`, with the CMake of this computer and `tools/cmake/macos9.cmake`. Its libraries are the copies that it brings along.
  `Modules/Platform/MacOS.cmake` is what it needs to know to build for the Mac, on the Mac.

What was changed: `git log -p -- ports/NAME` after the import. The larger ones:

- `make`: `main` has no third argument on the Mac (`environ` instead), and no signal ends a wait for a free job, so it looks every 30 ms.
- `file`: its list of file types (`/usr/share/misc/magic.mgc`, 11 MB) is made by the same version, built for this computer.
- `less`: nothing.
- `cmake`: libuv has a part for Mac OS 9 (`Utilities/cmlibuv/src/unix/macos-classic.c`; it waits with `poll`), and its C++ compiler is `c++`, never `CC`,
  which is `cc` on a disk that does not tell capitals from small letters.
- `vi`: the C library has another `itoa`, and Control-Z does nothing, as SIGSTOP ends a program on the Mac.
- `sed`: reads files instead of mapping them, as a mapped file stays open, and `mv` and `patch` cannot replace an open file.
- `tar`: has `-C` now, and `-j` and `-J`, for which it starts `bzip2` and `xz`. It sees by itself what an archive needs.
