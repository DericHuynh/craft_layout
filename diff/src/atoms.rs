//! Atoms: what a changed line is cut into before its two versions are
//! diffed against each other.
//!
//! The source is pluggable ([`Atoms`]). The fallback, [`Words`], knows no
//! language: runs of word characters, runs of whitespace, and every other
//! character alone. A syntax engine (craft_syntax, being built beside this
//! crate) will give its leaves instead, each with the path of nodes above
//! it; the intra-line diff compares atoms by text today, and a structural
//! diff will compare by path too (see the README, "Where syntax attaches").

use alloc::vec::Vec;
use core::ops::Range;

/// One atom of a line: its text, where it stands in the line (bytes), and
/// the path of syntax nodes above it, outermost first (empty: the source
/// knows none).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Atom<'s> {
    pub text: &'s str,
    pub range: Range<usize>,
    pub path: &'s [u32],
}

/// A source of atoms. `line` is the line's place (from 0) on `side`, so a
/// source that parsed the whole document can answer from its tree; `text`
/// is the line without its newline. The atoms cover `text` in order.
pub trait Atoms {
    fn atoms<'s>(&'s self, side: crate::Side, line: usize, text: &'s str, out: &mut Vec<Atom<'s>>);
}

/// The fallback source: words, whitespace runs and single characters.
#[derive(Clone, Copy, Debug, Default)]
pub struct Words;

#[derive(PartialEq, Clone, Copy)]
enum Class { Word, Space, Other }

fn class(c: char) -> Class {
    if c.is_alphanumeric() || c == '_' { Class::Word } else if c.is_whitespace() { Class::Space } else { Class::Other }
}

impl Atoms for Words {
    fn atoms<'s>(&'s self, _: crate::Side, _: usize, text: &'s str, out: &mut Vec<Atom<'s>>) {
        let mut start = 0;
        let mut last: Option<Class> = None;
        for (i, c) in text.char_indices() {
            let k = class(c);
            if let Some(l) = last && (l != k || k == Class::Other) {
                out.push(Atom { text: &text[start..i], range: start..i, path: &[] });
                start = i;
            }
            last = Some(k);
        }
        if start < text.len() { out.push(Atom { text: &text[start..], range: start..text.len(), path: &[] }); }
    }
}
