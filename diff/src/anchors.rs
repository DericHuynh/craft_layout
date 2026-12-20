//! Anchors: the unique lines a diff is pinned to before anything else.
//!
//! A line that occurs exactly once before and once after is a *unique
//! pair* `(i, j)`. Taken in before order, the pairs' after positions `j`
//! mostly rise; where they do not, lines moved. The anchors are a longest
//! rising subsequence of them (patience diff's idea), and the lines
//! between two anchors (a *gap*) are diffed by the histogram diff.
//!
//! The longest rising subsequence is computed per *segment*. A pair that
//! no other pair crosses (every pair before it in before order is before
//! it in after order too, and every pair after it, after) is followed by a
//! *cut*: no move spans it, and it is a corner on both sides. Segments are
//! the runs of pairs between cuts, and each gets its own longest rising
//! subsequence. Cutting first is what makes edits cheap: removing a pair
//! never uncuts a pair, and a new pair uncuts only the pairs it crosses, so
//! after an edit the engine recomputes the segments between the nearest
//! cuts that still stand, and the result is exactly the one computed from
//! scratch (`engine.rs`).

use alloc::vec::Vec;

const NONE: usize = usize::MAX;

/// For pairs in before order with after positions `js` (distinct), whose
/// window is bounded by cuts (or the file's ends): whether a cut follows
/// each pair, and whether each pair is an anchor.
pub(crate) fn segment(js: &[u32], cut: &mut Vec<bool>, anchor: &mut Vec<bool>) {
    let n = js.len();
    cut.clear();
    cut.resize(n, false);
    anchor.clear();
    anchor.resize(n, false);
    // The smallest j after each pair.
    let mut after_min = alloc::vec![u32::MAX; n];
    for t in (0..n.saturating_sub(1)).rev() { after_min[t] = after_min[t + 1].min(js[t + 1]); }
    let mut max_before: Option<u32> = None;
    let mut start = 0;
    let mut tails: Vec<usize> = Vec::new();
    let mut prev: Vec<usize> = alloc::vec![NONE; n];
    for t in 0..n {
        // Uncrossed: above every j before it, below every j after it.
        if max_before.is_none_or(|m| m < js[t]) && js[t] < after_min[t] {
            cut[t] = true;
            rising(js, start, t + 1, &mut tails, &mut prev, anchor);
            start = t + 1;
        }
        max_before = Some(max_before.map_or(js[t], |m| m.max(js[t])));
    }
    rising(js, start, n, &mut tails, &mut prev, anchor);
}

/// Marks in `anchor` a longest rising subsequence of `js[from..to]`
/// (patience sorting; ties go to the pile's newest card, so the choice is
/// fixed by the input).
fn rising(js: &[u32], from: usize, to: usize, tails: &mut Vec<usize>, prev: &mut [usize], anchor: &mut [bool]) {
    tails.clear();
    for t in from..to {
        let at = tails.partition_point(|&s| js[s] < js[t]);
        prev[t] = if at > 0 { tails[at - 1] } else { NONE };
        if at == tails.len() { tails.push(t) } else { tails[at] = t }
    }
    let mut t = tails.last().copied().unwrap_or(NONE);
    while t != NONE { anchor[t] = true; t = prev[t]; }
}
