//! A compiled language as bytes: what `build.rs` writes for the shipped
//! grammars and [`crate::Language::from_bytes`] reads, so startup builds
//! no tables, and a grammar can ship as a data file fetched apart from
//! the code (craft_ui's data chunks).
//!
//! The format is little-endian and versioned ([`VERSION`]): a magic
//! `CSYN`, the version, then the language's parts in a fixed order
//! (`Language::encode`). Tables are kept as sparse rows, identical rows
//! once, and expanded to dense arrays when read (a copy, not a table
//! construction). Scanners are code: the bytes name them, and reading
//! pairs each name with a scanner the caller gives.

use alloc::string::String;
use alloc::vec::Vec;

/// The format's magic.
pub(crate) const MAGIC: &[u8; 4] = b"CSYN";
/// The format's version: bumped by any change to what is written.
pub const VERSION: u32 = 3;

/// Why bytes did not read as a language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// Not a compiled language (no magic).
    NotALanguage,
    /// Written by another version of the format.
    Version(u32),
    /// Shorter than what it says it holds.
    Truncated,
    /// A value out of range: the bytes are damaged.
    Corrupt(&'static str),
    /// A named token the caller gave no scanner for.
    NoScanner(String),
}

impl core::fmt::Display for LoadError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            LoadError::NotALanguage => write!(f, "not a compiled language"),
            LoadError::Version(v) => write!(f, "format version {v}, expected {VERSION}"),
            LoadError::Truncated => write!(f, "truncated"),
            LoadError::Corrupt(what) => write!(f, "corrupt: {what}"),
            LoadError::NoScanner(name) => write!(f, "no scanner for token {name:?}"),
        }
    }
}

/// Writes values.
#[derive(Default)]
pub(crate) struct Writer {
    pub out: Vec<u8>,
}

impl Writer {
    pub fn u8(&mut self, x: u8) { self.out.push(x); }
    pub fn u16(&mut self, x: u16) { self.out.extend_from_slice(&x.to_le_bytes()); }
    pub fn u32(&mut self, x: u32) { self.out.extend_from_slice(&x.to_le_bytes()); }
    pub fn i32(&mut self, x: i32) { self.out.extend_from_slice(&x.to_le_bytes()); }
    pub fn len(&mut self, n: usize) { self.u32(n as u32); }
    pub fn bytes(&mut self, b: &[u8]) { self.len(b.len()); self.out.extend_from_slice(b); }
    pub fn str(&mut self, s: &str) { self.bytes(s.as_bytes()); }
    /// Bits, eight to a byte, after their count.
    pub fn bits(&mut self, bits: impl ExactSizeIterator<Item = bool>) {
        self.len(bits.len());
        let mut byte = 0u8;
        let mut n = 0;
        for b in bits {
            if b { byte |= 1 << n; }
            n += 1;
            if n == 8 { self.u8(byte); byte = 0; n = 0; }
        }
        if n > 0 { self.u8(byte); }
    }
}

/// Reads values, failing past the end.
pub(crate) struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(b: &'a [u8]) -> Reader<'a> { Reader { b, at: 0 } }
    fn take(&mut self, n: usize) -> Result<&'a [u8], LoadError> {
        let s = self.b.get(self.at..self.at.checked_add(n).ok_or(LoadError::Truncated)?).ok_or(LoadError::Truncated)?;
        self.at += n;
        Ok(s)
    }
    pub fn u8(&mut self) -> Result<u8, LoadError> { Ok(self.take(1)?[0]) }
    pub fn u16(&mut self) -> Result<u16, LoadError> { Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap())) }
    pub fn u32(&mut self) -> Result<u32, LoadError> { Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap())) }
    pub fn i32(&mut self) -> Result<i32, LoadError> { Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap())) }
    /// A count, no larger than the bytes left could hold (`unit` bytes
    /// each): damaged counts fail here rather than allocate.
    pub fn len(&mut self, unit: usize) -> Result<usize, LoadError> {
        let n = self.u32()? as usize;
        if n.saturating_mul(unit.max(1)) > self.b.len() - self.at { return Err(LoadError::Truncated); }
        Ok(n)
    }
    pub fn bytes(&mut self) -> Result<&'a [u8], LoadError> { let n = self.len(1)?; self.take(n) }
    pub fn str(&mut self) -> Result<String, LoadError> {
        core::str::from_utf8(self.bytes()?).map(String::from).map_err(|_| LoadError::Corrupt("a name is not UTF-8"))
    }
    pub fn bits(&mut self) -> Result<Vec<bool>, LoadError> {
        let n = self.u32()? as usize;
        let bytes = self.take(n.div_ceil(8))?;
        Ok((0..n).map(|i| bytes[i / 8] & (1 << (i % 8)) != 0).collect())
    }
    pub fn done(&self) -> bool { self.at == self.b.len() }
}
