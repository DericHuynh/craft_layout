//! Matching the tokens of a changed region, and moves across regions.
//!
//! [`local`] diffs one group of changed lines (the line diff's hunks whose
//! tokens touch), given both sides' flattened subtrees:
//!
//! 1. **Subtrees, top down** (as GumTree does): from the tallest down,
//!    nodes of the same height and hash on the two sides are matched, in
//!    document order where a hash recurs; a node left unmatched opens its
//!    children. Only subtrees of `MATCH_WEIGHT` bytes or more are matched
//!    this way; smaller ones are left to the tokens.
//! 2. **In place or moved.** The heaviest set of matched subtrees in the
//!    same order on both sides (a weighted longest rising subsequence)
//!    stays in place; the others moved.
//! 3. **Tokens.** Between subtrees in place, the remaining tokens are
//!    matched by kind and text with Myers' diff. A run of these token
//!    matches lighter than `TRIVIAL` bytes with changes on both of its ends
//!    (a lone comma or dot between edits) is dropped.
//! 4. **Brackets as pairs.** A bracket stays matched only if its partner
//!    is the matching bracket of the node whose partner holds the other
//!    one: `(` and `)` of one node go to `(` and `)` of one node. A
//!    bracket whose pair lies outside the region (its node straddles the
//!    region's edge) stays matched only to a bracket of the same role
//!    whose pair lies outside too. Unmatching one bracket can break
//!    another pair, so this runs until nothing changes.
//! 5. **Within tokens.** A changed named token that replaced one of the
//!    same kind, both of several words (a comment, a string), is diffed by
//!    words, so only the words that changed are marked.
//!
//! [`global`] then takes what no group matched: the largest subtrees all
//! of whose tokens changed, on both sides and across all groups, matched
//! top down by hash again. A match there is a move (a function moved and
//! reindented is still the same subtree), and so are lone tokens of
//! `TOKEN_MOVE_WEIGHT` bytes or more.

use super::flat::{Delim, FNode, Flat, NONE};
use crate::atoms::Words;
use alloc::collections::VecDeque;
use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;
use hashbrown::HashMap;

/// Bytes a subtree needs to be matched whole, or to count as moved.
pub const MATCH_WEIGHT: u32 = 8;
/// Bytes a lone token needs to count as moved.
pub const TOKEN_MOVE_WEIGHT: u32 = 20;
/// Token matches between changes lighter than this are dropped.
pub const TRIVIAL: u32 = 3;

/// What became of a token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    /// Matched in place.
    Same,
    /// Matched elsewhere: part of a subtree that moved.
    Moved,
    /// Not matched; with the parts that changed (from the token's first
    /// byte) when only some did.
    Changed(Option<Vec<Range<u32>>>),
}

/// A node of a group's flat side: which group, which node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Cand { g: u32, n: u32 }

/// Top-down matching by hash (step 1 and the moves): `start` per side,
/// `eligible` for a match, `descend` for a child of an unmatched node to be
/// tried in turn. Pairs in the order made.
fn top_down(flats: [&[&Flat]; 2], start: [Vec<Cand>; 2], eligible: &dyn Fn(&FNode) -> bool, descend: &dyn Fn(&FNode) -> bool) -> Vec<(Cand, Cand)> {
    let node = |s: usize, c: Cand| &flats[s][c.g as usize].nodes[c.n as usize];
    let top = start.iter().enumerate().flat_map(|(s, v)| v.iter().map(move |&c| node(s, c).height)).max();
    let Some(top) = top else { return Vec::new() };
    let mut buckets: Vec<[Vec<Cand>; 2]> = (0..=top).map(|_| Default::default()).collect();
    for (s, v) in start.into_iter().enumerate() {
        for c in v { buckets[node(s, c).height as usize][s].push(c); }
    }
    let mut out = Vec::new();
    let mut waiting: HashMap<u64, VecDeque<usize>> = HashMap::new();
    for h in (0..=top as usize).rev() {
        let [mut b, mut a] = core::mem::take(&mut buckets[h]);
        b.sort_unstable();
        a.sort_unstable();
        waiting.clear();
        for (i, &c) in a.iter().enumerate() {
            if eligible(node(1, c)) { waiting.entry(node(1, c).hash).or_default().push_back(i); }
        }
        let mut open: [Vec<Cand>; 2] = Default::default();
        let mut taken = vec![false; a.len()];
        for &c in &b {
            let x = node(0, c);
            match eligible(x).then(|| waiting.get_mut(&x.hash).and_then(|q| q.pop_front())).flatten() {
                Some(i) => { taken[i] = true; out.push((c, a[i])); }
                None => open[0].push(c),
            }
        }
        // What stayed waiting on the after side is unmatched too.
        open[1] = a.iter().zip(&taken).filter(|(_, t)| !**t).map(|(c, _)| *c).collect();
        for (s, v) in open.into_iter().enumerate() {
            for c in v {
                let f = flats[s][c.g as usize];
                for k in f.children(c.n) {
                    let kn = &f.nodes[k as usize];
                    if descend(kn) { buckets[kn.height as usize][s].push(Cand { g: c.g, n: k }); }
                }
            }
        }
    }
    out
}

/// Which of `pairs` (each a before position, an after position and a
/// weight; before positions distinct) form the heaviest chain rising on
/// both sides.
fn heaviest_rising(pairs: &[(u32, u32, u32)]) -> Vec<bool> {
    let n = pairs.len();
    let mut by_b: Vec<usize> = (0..n).collect();
    by_b.sort_unstable_by_key(|&i| pairs[i].0);
    let mut ranks: Vec<u32> = pairs.iter().map(|p| p.1).collect();
    ranks.sort_unstable();
    ranks.dedup();
    // Fenwick tree of (best chain weight, its last pair) over after ranks.
    let mut fen = vec![(0u64, usize::MAX); ranks.len() + 1];
    let mut prev = vec![usize::MAX; n];
    let mut best = vec![0u64; n];
    for &i in &by_b {
        let r = ranks.binary_search(&pairs[i].1).unwrap();
        // Best chain ending below rank r.
        let (mut q, mut at) = ((0u64, usize::MAX), r);
        while at > 0 { if fen[at].0 > q.0 { q = fen[at]; } at &= at - 1; }
        best[i] = q.0 + pairs[i].2 as u64;
        prev[i] = q.1;
        let mut at = r + 1;
        while at < fen.len() { if best[i] > fen[at].0 { fen[at] = (best[i], i); } at += at & at.wrapping_neg(); }
    }
    let mut keep = vec![false; n];
    let mut i = (0..n).max_by_key(|&i| (best[i], core::cmp::Reverse(pairs[i].0))).unwrap_or(usize::MAX);
    while i != usize::MAX { keep[i] = true; i = prev[i]; }
    keep
}

/// Token partners of one group, both sides.
struct Links { partner: [Vec<u32>; 2], moved: [Vec<bool>; 2], by_tokens: Vec<bool> }

impl Links {
    fn link(&mut self, b: u32, a: u32, moved: bool) {
        self.partner[0][b as usize] = a;
        self.partner[1][a as usize] = b;
        self.moved[0][b as usize] = moved;
        self.moved[1][a as usize] = moved;
    }
    fn unlink(&mut self, s: usize, t: u32) {
        let p = self.partner[s][t as usize];
        if p == NONE { return; }
        self.partner[s][t as usize] = NONE;
        self.partner[1 - s][p as usize] = NONE;
        self.moved[s][t as usize] = false;
        self.moved[1 - s][p as usize] = false;
    }
    /// Matches in place, in order: (before token, after token).
    fn in_place(&self) -> Vec<(u32, u32)> {
        self.partner[0].iter().enumerate().filter(|&(b, &a)| a != NONE && !self.moved[0][b]).map(|(b, &a)| (b as u32, a)).collect()
    }
}

/// Diffs one group (see the module docs): each token's status, per side.
/// `text` is each side's text and `starts` each root's first byte in it.
pub(crate) fn local(f: [&Flat; 2], text: [&str; 2], starts: [&[usize]; 2]) -> [Vec<Status>; 2] {
    let n = [f[0].leaves.len(), f[1].leaves.len()];
    let mut l = Links { partner: [vec![NONE; n[0]], vec![NONE; n[1]]], moved: [vec![false; n[0]], vec![false; n[1]]], by_tokens: vec![false; n[0]] };
    let token_text = |s: usize, t: u32| { let x = f[s].leaf(t); let base = starts[s][x.root as usize]; &text[s][base + x.rel.start as usize..base + x.rel.end as usize] };

    // 1. Subtrees, top down.
    let whole = |x: &FNode| !x.leaf && x.weight >= MATCH_WEIGHT;
    let start: [Vec<Cand>; 2] = core::array::from_fn(|s| f[s].root_nodes.iter().filter(|&&r| whole(&f[s].nodes[r as usize])).map(|&r| Cand { g: 0, n: r }).collect());
    let pairs = top_down([&[f[0]], &[f[1]]], start, &whole, &whole);

    // 2. In place or moved.
    let spans: Vec<(u32, u32, u32)> = pairs.iter().map(|&(x, y)| {
        let (x, y) = (&f[0].nodes[x.n as usize], &f[1].nodes[y.n as usize]);
        (x.first_leaf, y.first_leaf, x.weight)
    }).collect();
    let keep = heaviest_rising(&spans);
    let mut anchors: Vec<(u32, u32, u32, u32)> = Vec::new();
    for (k, &(x, y)) in pairs.iter().enumerate() {
        let (x, y) = (&f[0].nodes[x.n as usize], &f[1].nodes[y.n as usize]);
        for i in 0..x.nleaves.min(y.nleaves) { l.link(x.first_leaf + i, y.first_leaf + i, !keep[k]); }
        if keep[k] { anchors.push((x.first_leaf, x.nleaves, y.first_leaf, y.nleaves)); }
    }
    anchors.sort_unstable();

    // 3. Tokens between the subtrees in place.
    let (mut bi, mut ai) = (0u32, 0u32);
    let mut found = Vec::new();
    for &(b0, bn, a0, an) in anchors.iter().chain(core::iter::once(&(n[0] as u32, 0, n[1] as u32, 0))) {
        let free = |s: usize, r: Range<u32>| -> Vec<u32> { r.filter(|&t| l.partner[s][t as usize] == NONE).collect() };
        let (bs, as_) = (free(0, bi..b0), free(1, ai..a0));
        if !bs.is_empty() && !as_.is_empty() {
            let kb: Vec<u64> = bs.iter().map(|&t| f[0].leaf(t).hash).collect();
            let ka: Vec<u64> = as_.iter().map(|&t| f[1].leaf(t).hash).collect();
            found.clear();
            crate::myers::diff(&kb, &ka, 0, 0, &mut found);
            for &(i, j) in &found {
                let b = bs[i as usize];
                l.link(b, as_[j as usize], false);
                l.by_tokens[b as usize] = true;
            }
        }
        bi = b0 + bn;
        ai = a0 + an;
    }

    // Light token matches between changes go.
    let aligned = l.in_place();
    let mut i = 0;
    while i < aligned.len() {
        if !l.by_tokens[aligned[i].0 as usize] { i += 1; continue; }
        let mut j = i + 1;
        while j < aligned.len() && l.by_tokens[aligned[j].0 as usize] && aligned[j].0 == aligned[j - 1].0 + 1 && aligned[j].1 == aligned[j - 1].1 + 1 { j += 1; }
        let weight: u32 = aligned[i..j].iter().map(|&(b, _)| f[0].leaf(b).weight).sum();
        let (pb, pa) = if i > 0 { (aligned[i - 1].0 as i64, aligned[i - 1].1 as i64) } else { (-1, -1) };
        let (nb, na) = if j < aligned.len() { (aligned[j].0 as i64, aligned[j].1 as i64) } else { (n[0] as i64, n[1] as i64) };
        let before = aligned[i].0 as i64 - pb > 1 || aligned[i].1 as i64 - pa > 1;
        let after = nb - aligned[j - 1].0 as i64 > 1 || na - aligned[j - 1].1 as i64 > 1;
        if weight < TRIVIAL && before && after {
            for &(b, _) in &aligned[i..j] { l.unlink(0, b); }
        }
        i = j;
    }

    // 4. Brackets as pairs, until nothing changes.
    loop {
        let mut changed = false;
        for s in 0..2 {
            let o = 1 - s;
            for x in 0..f[s].nodes.len() {
                let node = &f[s].nodes[x];
                if let Some((open, close)) = node.pair {
                    let (to, tc) = (f[s].nodes[open as usize].first_leaf, f[s].nodes[close as usize].first_leaf);
                    let (po, pc) = (l.partner[s][to as usize], l.partner[s][tc as usize]);
                    if po == NONE && pc == NONE { continue; }
                    let ok = po != NONE && pc != NONE && {
                        let (no, nc) = (f[o].leaves[po as usize], f[o].leaves[pc as usize]);
                        let par = f[o].nodes[no as usize].parent;
                        par != NONE && f[o].nodes[nc as usize].parent == par && f[o].nodes[par as usize].pair == Some((no, nc))
                    };
                    if !ok { l.unlink(s, to); l.unlink(s, tc); changed = true; }
                } else if node.leaf && node.parent == NONE && node.delim != Delim::No {
                    // A bracket whose pair lies outside the region.
                    let t = node.first_leaf;
                    let p = l.partner[s][t as usize];
                    if p == NONE { continue; }
                    let other = f[o].leaf(p);
                    if !(other.parent == NONE && other.delim == node.delim) { l.unlink(s, t); changed = true; }
                }
            }
        }
        if !changed { break; }
    }

    // 5. Statuses, and words within replaced tokens.
    let mut status: [Vec<Status>; 2] = core::array::from_fn(|s| (0..n[s]).map(|t| {
        if l.partner[s][t] == NONE { Status::Changed(None) } else if l.moved[s][t] { Status::Moved } else { Status::Same }
    }).collect());
    let aligned = l.in_place();
    let (mut pb, mut pa) = (0u32, 0u32);
    for &(b, a) in aligned.iter().chain(core::iter::once(&(n[0] as u32, n[1] as u32))) {
        let changed = |r: Range<u32>, status: &[Status]| -> Vec<u32> { r.filter(|&t| matches!(status[t as usize], Status::Changed(_))).collect() };
        let (bs, as_) = (changed(pb..b, &status[0]), changed(pa..a, &status[1]));
        if !bs.is_empty() && !as_.is_empty() {
            let kb: Vec<u16> = bs.iter().map(|&t| f[0].leaf(t).kind).collect();
            let ka: Vec<u16> = as_.iter().map(|&t| f[1].leaf(t).kind).collect();
            found.clear();
            crate::myers::diff(&kb, &ka, 0, 0, &mut found);
            for &(i, j) in &found {
                let (x, y) = (bs[i as usize], as_[j as usize]);
                if !f[0].leaf(x).named || f[0].leaf(x).delim != Delim::No { continue; }
                let (tx, ty) = (token_text(0, x), token_text(1, y));
                if words(tx) < 2 || words(ty) < 2 { continue; }
                let p = crate::intraline::paint(&Words, (0, tx), (0, ty));
                if p.similar < crate::intraline::MIN_SIMILAR { continue; }
                let rel = |v: Vec<Range<usize>>| v.into_iter().map(|r| r.start as u32..r.end as u32).collect();
                status[0][x as usize] = Status::Changed(Some(rel(p.before)));
                status[1][y as usize] = Status::Changed(Some(rel(p.after)));
            }
        }
        pb = b + 1;
        pa = a + 1;
    }
    status
}

/// How many words, spaces and marks a text cuts into.
fn words(text: &str) -> usize {
    let mut out = Vec::new();
    crate::atoms::Atoms::atoms(&Words, crate::Side::Before, 0, text, &mut out);
    out.len()
}

/// Moves across groups (see the module docs): `status[side][group]` as
/// [`local`] left them; tokens of matched subtrees become `Moved`.
pub(crate) fn global(flats: [&[&Flat]; 2], status: &mut [Vec<Vec<Status>>; 2]) {
    let eligible = |x: &FNode| if x.leaf { x.weight >= TOKEN_MOVE_WEIGHT } else { x.weight >= MATCH_WEIGHT };
    // The largest subtrees all of whose tokens changed.
    let start: [Vec<Cand>; 2] = core::array::from_fn(|s| {
        let mut out = Vec::new();
        for (g, f) in flats[s].iter().enumerate() {
            let st = &status[s][g];
            let mut all = vec![false; f.nodes.len()];
            for x in (0..f.nodes.len()).rev() {
                let node = &f.nodes[x];
                all[x] = if node.leaf { matches!(st[node.first_leaf as usize], Status::Changed(_)) } else { f.children(x as u32).all(|c| all[c as usize]) };
            }
            for x in 0..f.nodes.len() {
                let node = &f.nodes[x];
                if all[x] && (node.parent == NONE || !all[node.parent as usize]) && eligible(node) { out.push(Cand { g: g as u32, n: x as u32 }); }
            }
        }
        out
    });
    if start[0].is_empty() || start[1].is_empty() { return; }
    for (x, y) in top_down(flats, start, &eligible, &eligible) {
        for (s, c) in [(0, x), (1, y)] {
            let node = &flats[s][c.g as usize].nodes[c.n as usize];
            for t in node.first_leaf..node.first_leaf + node.nleaves { status[s][c.g as usize][t as usize] = Status::Moved; }
        }
    }
}
