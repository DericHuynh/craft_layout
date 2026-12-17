//! Patch space: hunks as git writes them with no context (`-U0`), and what
//! each line is in such a patch.
//!
//! A reader that stages from git's own patch (lazygit) must be told lines
//! as git sees them, not as this crate paints them: a line this diff calls
//! moved, or matched differently, is still a deletion or an addition to
//! git. [`PatchMap`] answers per line from a patch's hunks, whether git's
//! (`parse_git`) or this crate's (`from_diff`), with git's arithmetic:
//!
//! - a hunk header's start is the hunk's first line, from 1; for a side
//!   with no lines in the hunk, the line before it (0 at the top);
//! - a deleted line's new place is the after line it stands before: the
//!   hunk's first after line (a `-U0` hunk deletes before it adds), which
//!   for a hunk that only deletes is its header's start plus one; in an
//!   empty after file, 0 (`+0,0`);
//! - any other line maps to the line across from it, counting the lines
//!   the hunks before it added and deleted.

use crate::lines::Hunk;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// What a line is in a patch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Context, Added, Deleted }

/// A line's identity in a patch: its kind, and its new and old line
/// numbers (from 1). A deleted line's `new` is where it would stand; an
/// added line has no `old`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ident { pub kind: Kind, pub new: u32, pub old: Option<u32> }

/// A hunk's header, as git writes it: `@@ -a,b +c,d @@` (`,1` left out).
pub fn header(h: &Hunk) -> String {
    let side = |r: &core::ops::Range<usize>| {
        let start = if r.is_empty() { r.start } else { r.start + 1 };
        if r.len() == 1 { format!("{start}") } else { format!("{start},{}", r.len()) }
    };
    format!("@@ -{} +{} @@", side(&h.before), side(&h.after))
}

/// The `-U0` patch body of `hunks` (headers and lines; no file header), as
/// `git diff -U0` writes it, for comparing with git's.
pub fn format_u0(hunks: &[Hunk], before: &[&[u8]], after: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    let line = |out: &mut Vec<u8>, sign: u8, text: &[u8]| {
        out.push(sign);
        out.extend_from_slice(text);
        if !text.ends_with(b"\n") { out.extend_from_slice(b"\n\\ No newline at end of file\n"); }
    };
    for h in hunks {
        out.extend_from_slice(header(h).as_bytes());
        out.push(b'\n');
        for i in h.before.clone() { line(&mut out, b'-', before[i]); }
        for j in h.after.clone() { line(&mut out, b'+', after[j]); }
    }
    out
}

/// The hunks of a `-U0` patch of one file, as git writes it (file header
/// lines before the first hunk are skipped). `None` when it is not one: a
/// binary notice, a hunk with context lines, or counts that do not add up.
pub fn parse_git(patch: &[u8]) -> Option<Vec<Hunk>> {
    let mut hunks = Vec::new();
    // Lines the current hunk still expects per side.
    let mut left = [0usize; 2];
    let mut in_hunk = false;
    for line in patch.split(|&b| b == b'\n') {
        if line.starts_with(b"@@ ") {
            if left != [0, 0] { return None; }
            let h = parse_header(line)?;
            left = [h.before.len(), h.after.len()];
            hunks.push(h);
            in_hunk = true;
        } else if !in_hunk {
            if line.starts_with(b"Binary files ") || line.starts_with(b"GIT binary patch") { return None; }
        } else if let Some(&c) = line.first() {
            match c {
                b'-' if left[0] > 0 => left[0] -= 1,
                b'+' if left[1] > 0 => left[1] -= 1,
                b'\\' => {}
                _ => return None,
            }
        }
    }
    (left == [0, 0]).then_some(hunks)
}

fn parse_header(line: &[u8]) -> Option<Hunk> {
    let text = core::str::from_utf8(line).ok()?;
    let rest = text.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(" +")?;
    let (new, _) = rest.split_once(" @@")?;
    let range = |s: &str| -> Option<core::ops::Range<usize>> {
        let (start, len) = match s.split_once(',') { Some((a, b)) => (a.parse::<usize>().ok()?, b.parse::<usize>().ok()?), None => (s.parse().ok()?, 1) };
        if len == 0 { Some(start..start) } else { Some(start.checked_sub(1)?..start - 1 + len) }
    };
    Some(Hunk { before: range(old)?, after: range(new)? })
}

/// Each line's identity in a patch (see the module docs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatchMap { hunks: Vec<Hunk>, lens: [usize; 2] }

impl PatchMap {
    /// The map of `hunks` over files of `lens` lines; `None` when the hunks
    /// do not fit them (out of order, past the end, or the unchanged lines
    /// between them not the same number on both sides).
    pub fn new(hunks: Vec<Hunk>, lens: [usize; 2]) -> Option<Self> {
        let (mut b, mut a) = (0usize, 0usize);
        for h in &hunks {
            if h.before.start < b || h.after.start < a || h.before.end > lens[0] || h.after.end > lens[1] { return None; }
            if h.before.start - b != h.after.start - a || (h.before.is_empty() && h.after.is_empty()) { return None; }
            b = h.before.end;
            a = h.after.end;
        }
        (lens[0] - b == lens[1] - a).then_some(PatchMap { hunks, lens })
    }

    /// This crate's own patch of a diff.
    pub fn from_diff(diff: &crate::LineDiff) -> Self {
        PatchMap { hunks: diff.hunks(), lens: diff.lens }
    }

    pub fn hunks(&self) -> &[Hunk] { &self.hunks }

    /// Before line `o` (from 0).
    pub fn before(&self, o: usize) -> Ident {
        let at = self.hunks.partition_point(|h| h.before.start <= o);
        if at > 0 && self.hunks[at - 1].before.contains(&o) {
            let h = &self.hunks[at - 1];
            let new = if self.lens[1] == 0 { 0 } else { h.after.start as u32 + 1 };
            return Ident { kind: Kind::Deleted, new, old: Some(o as u32 + 1) };
        }
        let shift = self.hunks[..at].last().map_or(0, |h| h.after.end as isize - h.before.end as isize);
        Ident { kind: Kind::Context, new: (o as isize + shift) as u32 + 1, old: Some(o as u32 + 1) }
    }

    /// After line `n` (from 0).
    pub fn after(&self, n: usize) -> Ident {
        let at = self.hunks.partition_point(|h| h.after.start <= n);
        if at > 0 && self.hunks[at - 1].after.contains(&n) {
            return Ident { kind: Kind::Added, new: n as u32 + 1, old: None };
        }
        let shift = self.hunks[..at].last().map_or(0, |h| h.before.end as isize - h.after.end as isize);
        Ident { kind: Kind::Context, new: n as u32 + 1, old: Some((n as isize + shift) as u32 + 1) }
    }

    /// Whether git's patch deletes before line `o` / adds after line `n`.
    pub fn deletes(&self, o: usize) -> bool { self.before(o).kind == Kind::Deleted }
    pub fn adds(&self, n: usize) -> bool { self.after(n).kind == Kind::Added }

    /// The before lines and after lines the patch changes.
    pub fn changed(&self) -> (Vec<usize>, Vec<usize>) {
        (self.hunks.iter().flat_map(|h| h.before.clone()).collect(), self.hunks.iter().flat_map(|h| h.after.clone()).collect())
    }

    pub fn lens(&self) -> [usize; 2] { self.lens }
}
