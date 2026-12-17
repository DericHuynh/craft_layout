//! Within a changed region: which deleted line became which added line,
//! and which atoms of each changed.
//!
//! Lines are paired in order by how much of them stayed (a small dynamic
//! program over the region; past `PAIRING_LIMIT` cells, in order of place).
//! A pair's atoms are diffed with Myers' diff, comparing their text; the
//! atoms left unmatched are the changed spans. A pair too unlike to share
//! `MIN_SIMILAR` of its bytes is not paired: both lines are wholly changed.

use crate::atoms::{Atom, Atoms};
use crate::Side;
use alloc::vec::Vec;
use core::ops::Range;

/// Pairs considered at most by the dynamic program.
const PAIRING_LIMIT: usize = 4096;
/// Least share of bytes kept for two lines to count as one line changed.
pub(crate) const MIN_SIMILAR: f32 = 0.4;

/// The changed byte ranges of two versions of a line, and the share of
/// bytes kept (0 to 1).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Painted {
    pub before: Vec<Range<usize>>,
    pub after: Vec<Range<usize>>,
    pub similar: f32,
}

/// Diffs two versions of a line by atoms.
pub fn paint(source: &dyn Atoms, before: (usize, &str), after: (usize, &str)) -> Painted {
    let (mut xa, mut ya) = (Vec::new(), Vec::new());
    source.atoms(Side::Before, before.0, before.1, &mut xa);
    source.atoms(Side::After, after.0, after.1, &mut ya);
    paint_atoms(&xa, &ya, before.1.len() + after.1.len())
}

fn paint_atoms(xa: &[Atom<'_>], ya: &[Atom<'_>], total: usize) -> Painted {
    let xt: Vec<&str> = xa.iter().map(|a| a.text).collect();
    let yt: Vec<&str> = ya.iter().map(|a| a.text).collect();
    let mut pairs = Vec::new();
    crate::myers::diff(&xt, &yt, 0, 0, &mut pairs);
    let mut kept = [alloc::vec![false; xa.len()], alloc::vec![false; ya.len()]];
    let mut same = 0;
    for &(i, j) in &pairs { kept[0][i as usize] = true; kept[1][j as usize] = true; same += 2 * xa[i as usize].text.len(); }
    let spans = |atoms: &[Atom<'_>], kept: &[bool]| {
        let mut out: Vec<Range<usize>> = Vec::new();
        for (a, &k) in atoms.iter().zip(kept) {
            if k { continue; }
            match out.last_mut() { Some(r) if r.end == a.range.start => r.end = a.range.end, _ => out.push(a.range.clone()) }
        }
        out
    };
    Painted { before: spans(xa, &kept[0]), after: spans(ya, &kept[1]), similar: if total == 0 { 1.0 } else { same as f32 / total as f32 } }
}

/// Pairs the deleted lines `before` with the added lines `after` of one
/// region (each a place and a text), in order: `(index in before, index
/// in after, painted)`.
pub fn pair_lines(source: &dyn Atoms, before: &[(usize, &str)], after: &[(usize, &str)]) -> Vec<(usize, usize, Painted)> {
    let (n, m) = (before.len(), after.len());
    if n == 0 || m == 0 { return Vec::new(); }
    if n * m > PAIRING_LIMIT {
        return (0..n.min(m)).map(|k| (k, k, paint(source, before[k], after[k]))).filter(|p| p.2.similar >= MIN_SIMILAR).collect();
    }
    let painted: Vec<Vec<Painted>> = before.iter().map(|&b| after.iter().map(|&a| paint(source, b, a)).collect()).collect();
    // best[i][j]: the most similarity pairing before[i..] with after[j..].
    let mut best = alloc::vec![alloc::vec![0f32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let s = painted[i][j].similar;
            let take = if s >= MIN_SIMILAR { s + best[i + 1][j + 1] } else { f32::MIN };
            best[i][j] = take.max(best[i + 1][j]).max(best[i][j + 1]);
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    let mut painted = painted;
    while i < n && j < m {
        let s = painted[i][j].similar;
        if s >= MIN_SIMILAR && best[i][j] == s + best[i + 1][j + 1] {
            out.push((i, j, core::mem::take(&mut painted[i][j])));
            i += 1;
            j += 1;
        } else if best[i][j] == best[i + 1][j] { i += 1 } else { j += 1 }
    }
    out
}
