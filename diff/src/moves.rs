//! Moves: changed lines whose text left one place and arrived at another.
//!
//! The diff matches lines in order, so a block moved past other lines
//! comes out deleted where it was and added where it went. Those lines
//! are told apart by *grams*: within a run of consecutive changed lines on
//! one side, each two neighbours that together say enough (`PAIR_WEIGHT`
//! bytes that are not whitespace) form a gram, and a line long enough on
//! its own (`LINE_WEIGHT`) forms one by itself. A changed line is *moved*
//! when a gram covering it also occurs among the other side's changed
//! lines. A block moved intact is moved throughout; a blank line or a
//! lone brace that happens to recur is not.
//!
//! Grams depend only on the matching and the lines, so the engine keeps
//! them per line and counts them per side, and the moved lines it keeps
//! are exactly those computed here from scratch.

use crate::intern::{mix, Interner};
use alloc::vec::Vec;
use hashbrown::HashMap;

/// Bytes, not whitespace, two neighbouring lines need between them.
pub const PAIR_WEIGHT: u32 = 8;
/// Bytes, not whitespace, a line needs to count as moved on its own.
pub const LINE_WEIGHT: u32 = 20;

/// The gram of a line on its own (0: none).
#[inline]
pub(crate) fn single(id: u32, interner: &Interner) -> u64 {
    if interner.weight(id) >= LINE_WEIGHT { mix(0x5_0000_0000 | id as u64) | 1 } else { 0 }
}

/// The gram of two neighbouring changed lines (0: none).
#[inline]
pub(crate) fn pair(first: u32, second: u32, interner: &Interner) -> u64 {
    if interner.weight(first) + interner.weight(second) >= PAIR_WEIGHT { mix(mix(first as u64 ^ 0x9e37_79b9) ^ second as u64) | 1 } else { 0 }
}

/// Which lines of each side are moved, given the lines' ids and whether
/// each is matched.
pub fn moved(ids: [&[u32]; 2], matched: [&[bool]; 2], interner: &Interner) -> [Vec<bool>; 2] {
    // Each line's own gram and the gram it starts with the next line.
    let grams: [Vec<(u64, u64)>; 2] = core::array::from_fn(|s| {
        let (ids, matched) = (ids[s], matched[s]);
        (0..ids.len()).map(|p| {
            if matched[p] { return (0, 0); }
            let next = if p + 1 < ids.len() && !matched[p + 1] { pair(ids[p], ids[p + 1], interner) } else { 0 };
            (single(ids[p], interner), next)
        }).collect()
    });
    let mut counts: [HashMap<u64, u32>; 2] = Default::default();
    for s in 0..2 {
        for &(g1, g2) in &grams[s] {
            for g in [g1, g2] { if g != 0 { *counts[s].entry(g).or_default() += 1; } }
        }
    }
    core::array::from_fn(|s| {
        let other = &counts[1 - s];
        let seen = |g: u64| g != 0 && other.contains_key(&g);
        (0..ids[s].len()).map(|p| {
            let (g1, g2) = grams[s][p];
            !matched[s][p] && (seen(g1) || seen(g2) || (p > 0 && seen(grams[s][p - 1].1)))
        }).collect()
    })
}
