# The rustc that runs in Mac OS 9

A record of how `host/mac/rustc.bin` was built on 2026-12-24, not a build that works as it is: these are the scripts
that were used. Their folders are variables now: `MACBASH` (this project), `PROJECTS` (the folder with its sibling projects),
`WORK` and `SELFHOST` (the work folders of this build and of the self-hosting work, which are not in git).

- The sources are rustc 1.102.0-dev and LLVM with the patches of the self-hosting work: rust-classic-mac-toolchain,
  branch `self-host-patches`, and `toolchain-macos9/test-programs/self-host`. That work has the full recipe.
- What is different here is the speed. The earlier build was made for size (`opt-level = "s"`, LLVM `MinSizeRel`).
  This one has LLVM with `-O2` (`llvm-configure.sh`), rustc with `opt-level = 3`, and the features `llvm` and
  `max_level_info`, which leaves out the debug and trace messages (`cargo-rustc.sh`, `build.sh`).
- The `HAVE_...=0` settings are functions that LLVM's configure step finds in the headers but not in the library.
- It is linked over the C library in `target/lib` (`link.sh`), which must have `keep_vectors` (mac-sdk branch
  `root-folder`): the compiler and std are built for a 7450 without VRSAVE, and Mac OS then loses vector registers.
  The rustc without it wrote damaged files.
- The crate jobserver has `pthread_kill` turned on for this target (`host/cargo-src/rcrates/jobserver-0.1.34`), as in
  cargo. Without it every cargo build ends 6 seconds later.
- `host/mac/pef-ld.bin` and `host/mac/clang.bin` are built by `tools/build-llvm.sh`, from `main` of the forks.
