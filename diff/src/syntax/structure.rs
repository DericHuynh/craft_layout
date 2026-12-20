//! The structural diff of two parsed texts, given their line diff.
//!
//! [`Matcher::diff`] takes the line diff's hunks (the runs of changed
//! lines), and per side the text, its tree and where its lines start:
//!
//! 1. Each hunk's bytes on each side, widened to whole tokens (a block
//!    comment or string can reach past a changed line). Hunks whose
//!    widened bytes overlap on either side form one *group*.
//! 2. A group's *roots* per side: the largest nodes inside its bytes
//!    (`flat::roots`). Their ids name the group's subtrees exactly (a node
//!    id names an immutable subtree), so the group's local diff
//!    (`matching::local`) is cached by them. After an edit, a group whose
//!    roots stand as they were is not matched again: only groups the edit
//!    reached are.
//! 3. Moves across groups (`matching::global`), over what the groups left
//!    unmatched.
//!
//! The result, [`Structure`], lists per side the tokens that truly changed
//! or moved, each with its node id and bytes. Every one touches a line the
//! line diff changed: tokens on unchanged lines are never looked at.

use super::flat::{self, Flat};
use super::matching::{self, Status};
use crate::lines::Hunk;
use crate::rows::{Finer, LineSpans};
use crate::Side;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::ops::Range;
use craft_syntax::{Node, NodeId, Tree};
use hashbrown::HashMap;

/// One side as the structural diff reads it.
#[derive(Clone, Copy)]
pub struct SideText<'a> {
    pub text: &'a str,
    pub tree: &'a Tree,
    /// Where each line starts (as [`line_starts`] gives them).
    pub starts: &'a [usize],
}

impl SideText<'_> {
    fn line_start(&self, line: usize) -> usize { self.starts.get(line).copied().unwrap_or(self.text.len()) }
}

/// Where each line of `text` starts, lines cut as
/// [`split_lines`](crate::split_lines) cuts them.
pub fn line_starts(text: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    if !text.is_empty() { out.push(0); }
    for (i, &b) in text.iter().enumerate() {
        if b == b'\n' && i + 1 < text.len() { out.push(i + 1); }
    }
    out
}

/// A token the structural diff marks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub id: NodeId,
    /// Its bytes.
    pub range: Range<usize>,
    /// It moved (else it changed).
    pub moved: bool,
    /// For a changed token of which only some words changed: those bytes.
    pub spans: Option<Vec<Range<usize>>>,
}

impl Mark {
    /// The bytes that changed (none for a moved token).
    pub fn changed(&self) -> impl Iterator<Item = Range<usize>> + '_ {
        let whole = (!self.moved && self.spans.is_none()).then(|| self.range.clone());
        whole.into_iter().chain(self.spans.iter().flatten().cloned())
    }
}

/// What the structural diff found: per side, the tokens that changed or
/// moved, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Structure {
    pub marks: [Vec<Mark>; 2],
}

impl Structure {
    /// The marks of `side` whose bytes meet `lo..hi`.
    pub fn marks_in(&self, side: Side, lo: usize, hi: usize) -> &[Mark] {
        let m = &self.marks[side as usize];
        let a = m.partition_point(|x| x.range.end <= lo);
        let b = a + m[a..].partition_point(|x| x.range.start < hi);
        &m[a..b]
    }

    /// The marks without their ids: what a fresh diff of the same texts
    /// must give (ids differ between trees).
    pub fn without_ids(&self) -> [Vec<(Range<usize>, bool, Option<Vec<Range<usize>>>)>; 2] {
        core::array::from_fn(|s| self.marks[s].iter().map(|m| (m.range.clone(), m.moved, m.spans.clone())).collect())
    }

    /// The finer answer for each changed line of two texts (for
    /// [`layout_with`](crate::layout_with)).
    pub fn lines<'a>(&'a self, text: [&'a [u8]; 2], starts: [&'a [usize]; 2]) -> Lines<'a> { Lines { structure: self, text, starts } }
}

/// A [`Structure`] answering for lines: each changed line's changed bytes.
pub struct Lines<'a> {
    structure: &'a Structure,
    text: [&'a [u8]; 2],
    starts: [&'a [usize]; 2],
}

impl LineSpans for Lines<'_> {
    fn line(&self, side: Side, line: usize) -> Option<Finer> {
        let (text, starts) = (self.text[side as usize], self.starts[side as usize]);
        let lo = *starts.get(line)?;
        let end = starts.get(line + 1).copied().unwrap_or(text.len());
        let hi = lo + crate::display(&text[lo..end]).len();
        let mut f = Finer::default();
        let (mut moved, mut changed) = (false, false);
        for m in self.structure.marks_in(side, lo, end) {
            if m.moved { moved = true; continue; }
            changed = true;
            for r in m.changed() {
                let (a, b) = (r.start.max(lo), r.end.min(hi));
                if a >= b { continue; }
                match f.spans.last_mut() { Some(l) if l.end >= a - lo => l.end = l.end.max(b - lo), _ => f.spans.push(a - lo..b - lo) }
            }
        }
        f.moved = moved && !changed;
        Some(f)
    }
}

/// A group's diff, as cached: both sides flattened and each token's
/// status.
struct Group {
    flat: [Flat; 2],
    status: [Vec<Status>; 2],
}

/// What the last diff cost (for tests and benchmarks).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    /// Groups of hunks.
    pub groups: usize,
    /// Groups matched again (not found in the cache).
    pub matched: usize,
    /// Tokens in the groups matched again.
    pub tokens: usize,
}

/// The structural diff, with each group's local diff cached by its roots
/// (see the module docs). One matcher serves one pair of documents through
/// their edits; [`Matcher::new`] each time is the diff from scratch.
#[derive(Default)]
pub struct Matcher {
    cache: HashMap<[Vec<NodeId>; 2], (Rc<Group>, u64)>,
    stamp: u64,
    work: Work,
}

impl Matcher {
    pub fn new() -> Self { Self::default() }

    /// What the last diff cost.
    pub fn work(&self) -> Work { self.work }

    /// Diffs two sides given their line diff's hunks, in order.
    pub fn diff(&mut self, sides: [SideText<'_>; 2], hunks: &[Hunk]) -> Structure {
        self.stamp += 1;
        self.work = Work::default();
        // 1. Each hunk's bytes, widened to whole tokens, and the groups.
        let widen = |s: usize, lines: &Range<usize>| -> Option<Range<usize>> {
            if lines.is_empty() { return None; }
            let side = &sides[s];
            let (lo, hi) = (side.line_start(lines.start), side.line_start(lines.end));
            if lo >= hi { return None; }
            let lo = flat::token_at(side.tree, lo).map_or(lo, |t| t.range().start.min(lo));
            let hi = flat::token_at(side.tree, hi - 1).map_or(hi, |t| t.range().end.max(hi));
            Some(lo..hi)
        };
        let mut groups: Vec<[Vec<Range<usize>>; 2]> = Vec::new();
        for h in hunks {
            let r = [widen(0, &h.before), widen(1, &h.after)];
            let meets = |g: &[Vec<Range<usize>>; 2]| (0..2).any(|s| matches!((g[s].last(), &r[s]), (Some(l), Some(x)) if l.end > x.start));
            match groups.last_mut() {
                Some(g) if meets(g) => {
                    for s in 0..2 {
                        let Some(x) = r[s].clone() else { continue };
                        match g[s].last_mut() { Some(l) if l.end > x.start => l.end = l.end.max(x.end), _ => g[s].push(x) }
                    }
                }
                _ => groups.push(r.map(|x| x.into_iter().collect())),
            }
        }
        self.work.groups = groups.len();

        // 2. Each group's roots, and its local diff (cached by them).
        let mut found: Vec<(Rc<Group>, [Vec<usize>; 2])> = Vec::with_capacity(groups.len());
        let mut roots: [Vec<Node<'_>>; 2] = Default::default();
        for g in &groups {
            for s in 0..2 {
                roots[s].clear();
                for r in &g[s] { flat::roots(sides[s].tree, r.start, r.end, &mut roots[s]); }
            }
            let starts: [Vec<usize>; 2] = core::array::from_fn(|s| roots[s].iter().map(|n| n.start()).collect());
            let key: [Vec<NodeId>; 2] = core::array::from_fn(|s| roots[s].iter().map(|n| n.id()).collect());
            let stamp = self.stamp;
            let group = match self.cache.get_mut(&key) {
                Some(e) => { e.1 = stamp; e.0.clone() }
                None => {
                    let flat: [Flat; 2] = core::array::from_fn(|s| Flat::build(sides[s].text, &roots[s]));
                    let status = matching::local([&flat[0], &flat[1]], [sides[0].text, sides[1].text], [&starts[0], &starts[1]]);
                    self.work.matched += 1;
                    self.work.tokens += flat[0].leaves.len() + flat[1].leaves.len();
                    let group = Rc::new(Group { flat, status });
                    self.cache.insert(key, (group.clone(), stamp));
                    group
                }
            };
            found.push((group, starts));
        }
        self.cache.retain(|_, e| e.1 == self.stamp);

        // 3. Moves across groups.
        let flats: [Vec<&Flat>; 2] = core::array::from_fn(|s| found.iter().map(|(g, _)| &g.flat[s]).collect());
        let mut status: [Vec<Vec<Status>>; 2] = core::array::from_fn(|s| found.iter().map(|(g, _)| g.status[s].clone()).collect());
        matching::global([&flats[0], &flats[1]], &mut status);

        // The marks, in order.
        let mut out = Structure::default();
        for s in 0..2 {
            for (g, (group, starts)) in found.iter().enumerate() {
                let f = &group.flat[s];
                for (t, st) in status[s][g].iter().enumerate() {
                    let leaf = f.leaf(t as u32);
                    let base = starts[s][leaf.root as usize];
                    let range = base + leaf.rel.start as usize..base + leaf.rel.end as usize;
                    let at = |v: &Vec<Range<u32>>| v.iter().map(|r| range.start + r.start as usize..range.start + r.end as usize).collect();
                    match st {
                        Status::Same => {}
                        Status::Moved => out.marks[s].push(Mark { id: leaf.id, range, moved: true, spans: None }),
                        Status::Changed(spans) => out.marks[s].push(Mark { id: leaf.id, range: range.clone(), moved: false, spans: spans.as_ref().map(at) }),
                    }
                }
            }
        }
        out
    }
}
