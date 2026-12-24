#!/usr/bin/env python3
"""std-copy.py FILE: changes std's fs::copy for the Mac (std/src/sys/fs/unix.rs): it writes through a buffer, and gives the
new file its mode last. A read-only file is locked on the Mac, and its resource fork could not be written after that."""
import sys
p = sys.argv[1]; s = open(p).read()
i = s.index('#[cfg(target_os = "macosclassic")]\npub fn copy('); j = s.index('\n}\n', i); f = s[i:j]
if 'crate::fs::set_permissions(to' not in f:    # std has it itself since mac-toolbox-rs/rust PR 4
    def sub(a, b):
        global f
        assert f.count(a) == 1, f'std-copy: std has changed: {a}'
        f = f.replace(a, b)
    sub('    let (mut writer, _) = open_to_and_set_permissions(to, &reader_metadata)?;\n', '    let mut writer = crate::fs::File::create(to)?;\n')
    if 'BufWriter' not in f:
        sub('    let bytes = io::copy(&mut reader, &mut writer)?;\n', '''    let mut buffered = io::BufWriter::with_capacity(256 * 1024, &mut writer);
    let bytes = io::copy(&mut reader, &mut buffered)?;
    io::Write::flush(&mut buffered)?;
    drop(buffered);
''')
    sub('    Ok(bytes)', '''    // the mode last: a read-only file is locked
    crate::fs::set_permissions(to, reader_metadata.permissions())?;
    Ok(bytes)''')
    open(p, 'w').write(s[:i] + f + s[j:])
