// This file is part of the uutils tar package.
//
// For the full copyright and license information, please view the LICENSE
// file that was distributed with this source code.

//! `bzip2` and `xz` archives, through the programs of these names.

use crate::errors::TarError;
use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::process::{Child, Command, Stdio};

/// The program that a file needs, by its first bytes. The file is at its start again afterwards.
pub(crate) fn needed(file: &mut File) -> io::Result<Option<&'static str>> {
    let mut magic = Vec::new();
    Read::by_ref(file).take(6).read_to_end(&mut magic)?;
    file.rewind()?;
    Ok(if magic.starts_with(b"BZh") {
        Some("bzip2")
    } else if magic == b"\xfd7zXZ\0" {
        Some("xz")
    } else {
        None
    })
}

fn start(program: &str, option: &str, input: Stdio, output: Stdio) -> Result<Child, TarError> {
    Command::new(program)
        .arg(option)
        .stdin(input)
        .stdout(output)
        .spawn()
        .map_err(|e| TarError::TarOperationError(format!("{program}: {e}")))
}

fn ended(program: &str, child: &mut Child) -> io::Result<()> {
    let status = child.wait()?;
    if status.success() {
        return Ok(());
    }
    Err(io::Error::other(format!("{program} failed ({status})")))
}

/// What a program unpacks from an archive.
pub(crate) struct Unpacked {
    program: &'static str,
    child: Child,
}

impl Unpacked {
    pub(crate) fn new(program: &'static str, input: Stdio) -> Result<Self, TarError> {
        let child = start(program, "-dc", input, Stdio::piped())?;
        Ok(Self { program, child })
    }
}

impl Read for Unpacked {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.child.stdout.as_mut().map_or(Ok(0), |out| out.read(buf))?;
        if n == 0 && !buf.is_empty() {
            ended(self.program, &mut self.child)?;
        }
        Ok(n)
    }
}

impl Drop for Unpacked {
    fn drop(&mut self) {
        // tar may stop before the end: the program must not wait for a reader.
        drop(self.child.stdout.take());
        let _ = self.child.wait();
    }
}

/// An archive that a program packs.
pub(crate) struct Packed {
    program: &'static str,
    child: Child,
}

impl Packed {
    pub(crate) fn new(program: &'static str, output: Stdio) -> Result<Self, TarError> {
        let child = start(program, "-c", Stdio::piped(), output)?;
        Ok(Self { program, child })
    }

    pub(crate) fn finish(mut self) -> Result<(), TarError> {
        drop(self.child.stdin.take());
        ended(self.program, &mut self.child).map_err(TarError::Io)
    }
}

impl Write for Packed {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match &mut self.child.stdin {
            Some(input) => input.write(buf),
            None => Err(io::ErrorKind::BrokenPipe.into()),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
