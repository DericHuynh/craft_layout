//! The line diff, from scratch: anchors on unique lines, the histogram diff
//! between them, then moves.
//!
//! [`LineDiff`] is the result in positions: which before line matches which
//! after line, the hunks, and which changed lines moved. The engine
//! (`engine.rs`) keeps the same result through edits; the two agree
//! exactly (`tests/incremental.rs`).

use crate::anchors;
use crate::intern::Interner;
use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

/// A run of changed lines: `before` replaced by `after` (either empty).
/// Positions from 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub before: Range<usize>,
    pub after: Range<usize>,
}

/// Two texts' lines matched.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct LineDiff {
    /// Matched lines `(before, after)`, rising on both sides.
    pub pairs: Vec<(u32, u32)>,
    /// How many lines each side has.
    pub lens: [usize; 2],
    /// Per side, whether each line is a changed line that moved.
    pub moved: [Vec<bool>; 2],
}

impl LineDiff {
    /// Diffs two sequences of interned lines.
    pub fn new(before: &[u32], after: &[u32], interner: &Interner) -> Self {
        let pairs = match_lines(before, after, interner.len());
        Self::from_pairs(pairs, before, after, interner)
    }

    /// The diff given its matched pairs (computing the moves).
    pub fn from_pairs(pairs: Vec<(u32, u32)>, before: &[u32], after: &[u32], interner: &Interner) -> Self {
        let mut matched = [vec![false; before.len()], vec![false; after.len()]];
        for &(i, j) in &pairs { matched[0][i as usize] = true; matched[1][j as usize] = true; }
        let moved = crate::moves::moved([before, after], [&matched[0], &matched[1]], interner);
        LineDiff { pairs, lens: [before.len(), after.len()], moved }
    }

    /// The runs of changed lines, in order.
    pub fn hunks(&self) -> Vec<Hunk> { hunks_of(&self.pairs, self.lens) }

    /// Per side, the line each line matches on the other (`None`: changed).
    pub fn partners(&self) -> [Vec<Option<u32>>; 2] {
        let mut p = [vec![None; self.lens[0]], vec![None; self.lens[1]]];
        for &(i, j) in &self.pairs { p[0][i as usize] = Some(j); p[1][j as usize] = Some(i); }
        p
    }
}

/// The hunks between matched pairs.
pub fn hunks_of(pairs: &[(u32, u32)], lens: [usize; 2]) -> Vec<Hunk> {
    let mut out = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    for &(pi, pj) in pairs.iter().chain(core::iter::once(&(lens[0] as u32, lens[1] as u32))) {
        let (pi, pj) = (pi as usize, pj as usize);
        if pi > i || pj > j { out.push(Hunk { before: i..pi, after: j..pj }); }
        i = pi + 1;
        j = pj + 1;
    }
    out
}

/// The matched pairs of the canonical diff: anchors, then gaps.
pub(crate) fn match_lines(before: &[u32], after: &[u32], ids: usize) -> Vec<(u32, u32)> {
    // Counts per side, and where the last occurrence after stands.
    let mut counts = vec![[0u32; 2]; ids];
    let mut last_after = vec![0u32; ids];
    for &x in before { counts[x as usize][0] += 1; }
    for (j, &x) in after.iter().enumerate() { counts[x as usize][1] += 1; last_after[x as usize] = j as u32; }
    let unique: Vec<(u32, u32)> = before.iter().enumerate()
        .filter(|&(_, &x)| counts[x as usize] == [1, 1])
        .map(|(i, &x)| (i as u32, last_after[x as usize])).collect();
    let js: Vec<u32> = unique.iter().map(|p| p.1).collect();
    let (mut cut, mut anchor) = (Vec::new(), Vec::new());
    anchors::segment(&js, &mut cut, &mut anchor);
    let mut out = Vec::with_capacity(before.len().min(after.len()));
    let (mut bi, mut aj) = (0u32, 0u32);
    for (t, &(i, j)) in unique.iter().enumerate() {
        if !anchor[t] { continue; }
        gap(before, after, bi..i, aj..j, &mut out);
        out.push((i, j));
        bi = i + 1;
        aj = j + 1;
    }
    gap(before, after, bi..before.len() as u32, aj..after.len() as u32, &mut out);
    out
}

/// Diffs the lines between two anchors.
pub(crate) fn gap(before: &[u32], after: &[u32], b: Range<u32>, a: Range<u32>, out: &mut Vec<(u32, u32)>) {
    if b.is_empty() || a.is_empty() { return; }
    crate::histogram::diff(&before[b.start as usize..b.end as usize], &after[a.start as usize..a.end as usize], b.start, a.start, out);
}
