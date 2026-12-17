//! Lines as numbers: equal lines get the same id, so the diffs compare
//! `u32`s, not bytes.
//!
//! A line's bytes include its `\n` when it has one. So a last line with no
//! newline differs from the same text with one, as it does for git, and a
//! `\r` before the newline is part of the line (CRLF lines differ from LF
//! lines, as they do for git).

use alloc::boxed::Box;
use alloc::vec::Vec;
use hashbrown::HashMap;

/// Mixes a 64-bit value (splitmix64's finalizer). Used for move grams and
/// the persistent sets' priorities: deterministic, so a diff from scratch
/// and one kept by edits make the same choices.
#[inline]
pub(crate) fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Interned lines: an id per distinct line, its bytes, and its weight.
#[derive(Default)]
pub struct Interner {
    ids: HashMap<Box<[u8]>, u32>,
    bytes: Vec<Box<[u8]>>,
    weights: Vec<u32>,
}

impl Interner {
    pub fn new() -> Self { Self::default() }

    /// The id of `line` (its bytes with the newline, if any), made if new.
    pub fn intern(&mut self, line: &[u8]) -> u32 {
        if let Some(&id) = self.ids.get(line) { return id; }
        let id = self.bytes.len() as u32;
        let owned: Box<[u8]> = line.into();
        self.weights.push(weight(line));
        self.bytes.push(owned.clone());
        self.ids.insert(owned, id);
        id
    }

    /// The bytes of line `id`, newline included.
    pub fn bytes(&self, id: u32) -> &[u8] { &self.bytes[id as usize] }

    /// How many bytes of line `id` are not whitespace: how much a line
    /// says, so a moved blank line or a lone brace is not called a move.
    pub fn weight(&self, id: u32) -> u32 { self.weights[id as usize] }

    /// How many distinct lines.
    pub fn len(&self) -> usize { self.bytes.len() }
    pub fn is_empty(&self) -> bool { self.bytes.is_empty() }
}

/// Bytes that are not ASCII whitespace.
fn weight(line: &[u8]) -> u32 { line.iter().filter(|b| !b.is_ascii_whitespace()).count() as u32 }

/// Splits `text` into lines, each with its `\n` (the last one may have
/// none). An empty text has no lines, as git counts them.
pub fn split_lines(text: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, &b) in text.iter().enumerate() {
        if b == b'\n' { out.push(&text[start..=i]); start = i + 1; }
    }
    if start < text.len() { out.push(&text[start..]); }
    out
}

/// A line's text for display: without its `\n` and a `\r` before it.
pub fn display(line: &[u8]) -> &[u8] {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    line.strip_suffix(b"\r").unwrap_or(line)
}
