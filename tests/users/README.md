# Tests with Multiple Users

`session.c` checks what a session of another user may read, write, list and rename, with many ways to write a path. Build it with `tools/mac-cc`, copy it to
the Mac, and run it over SSH as the user `ann` on a Mac with Multiple Users on, the accounts Ann and "Bob Lee" that have both logged in at the Mac and used
MacBash once, the owner's name `sam` with a key pair, and the disk `Macintosh HD`. It prints `206 checks, 0 bad`.
