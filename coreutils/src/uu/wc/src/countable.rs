// This file is part of the uutils coreutils package.
//
// For the full copyright and license information, please view the LICENSE
// file that was distributed with this source code.

//! Traits and implementations for iterating over lines in a file-like object.
//!
//! This module provides a [`WordCountable`] trait and implementations
//! for some common file-like objects. Use the [`WordCountable::buffered`]
//! method to get an iterator over lines of a file-like object.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, StdinLock};

#[cfg(all(unix, not(target_os = "macosclassic")))]
use std::os::fd::AsFd;

#[cfg(all(unix, not(target_os = "macosclassic")))]
pub trait WordCountable: AsFd + Read {
    type Buffered: BufRead;
    fn buffered(self) -> Self::Buffered;
}

#[cfg(all(not(all(unix, not(target_os = "macosclassic"))), not(any(target_os = "wasi", target_os = "macosclassic"))))]
pub trait WordCountable: Read {
    type Buffered: BufRead;
    fn buffered(self) -> Self::Buffered;
    fn inner_file(&mut self) -> Option<&mut File>;
}

#[cfg(any(target_os = "wasi", target_os = "macosclassic"))]
pub trait WordCountable: Read {
    type Buffered: BufRead;
    fn buffered(self) -> Self::Buffered;
}

#[cfg(not(any(target_os = "wasi", target_os = "macosclassic")))]
impl WordCountable for StdinLock<'_> {
    type Buffered = Self;

    fn buffered(self) -> Self::Buffered {
        self
    }
    #[cfg(not(all(unix, not(target_os = "macosclassic"))))]
    fn inner_file(&mut self) -> Option<&mut File> {
        None
    }
}

#[cfg(any(target_os = "wasi", target_os = "macosclassic"))]
impl WordCountable for StdinLock<'_> {
    type Buffered = Self;

    fn buffered(self) -> Self::Buffered {
        self
    }
}

#[cfg(not(any(target_os = "wasi", target_os = "macosclassic")))]
impl WordCountable for File {
    type Buffered = BufReader<Self>;

    fn buffered(self) -> Self::Buffered {
        BufReader::new(self)
    }

    #[cfg(not(all(unix, not(target_os = "macosclassic"))))]
    fn inner_file(&mut self) -> Option<&mut File> {
        Some(self)
    }
}

#[cfg(any(target_os = "wasi", target_os = "macosclassic"))]
impl WordCountable for File {
    type Buffered = BufReader<Self>;

    fn buffered(self) -> Self::Buffered {
        BufReader::new(self)
    }
}
