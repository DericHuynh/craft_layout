//! The diff kept through edits.
//!
//! [`Engine`] holds two documents (before and after), each an [`Order`] of
//! keyed lines, and their diff: per line its partner on the other side,
//! whether it anchors, whether a cut follows it (no pair crosses it), its move grams and
//! whether it moved. It keeps the sets of changed and moved keys as
//! [`LineSet`]s, which `live.rs` hands to `Members`.
//!
//! An edit is a splice of one side. It is diffed again only where it can
//! matter:
//!
//! 1. The lines out and in update each content's count per side. A content
//!    whose *unique pair* changed (it was or is now once on each side) is a
//!    dirty point where its lines stand, and so is the splice itself.
//! 2. Around each point, the nearest cuts that no new pair crosses
//!    (`anchors.rs`): a removed pair only clears cuts, and a new pair
//!    breaks only the cuts it crosses, so those still stand. Between them
//!    the segments and their anchors are computed again.
//! 3. Around each such window, the nearest anchors that did not change.
//!    Between them the gaps are diffed again (histogram), and the move
//!    grams of their changed lines are counted again; a gram whose count on
//!    one side goes to or from zero rechecks the lines it covers on the
//!    other side, wherever they are.
//!
//! The result is the diff from scratch of the two texts (`LineDiff::new`),
//! exactly: the oracle tests check it after every one of thousands of
//! random edits. A file with no unique lines has no cuts, so there an edit
//! diffs the whole file again: correct, not faster.

use crate::anchors;
use crate::intern::Interner;
use crate::lines::{self, LineDiff};
use crate::moves;
use crate::order::Order;
use crate::set::LineSet;
use alloc::vec::Vec;
use hashbrown::HashMap;

/// No key.
const NONE: u64 = u64::MAX;

/// Which document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side { Before = 0, After = 1 }

impl Side {
    pub fn other(self) -> Side { if self == Side::Before { Side::After } else { Side::Before } }
}

/// A line and its place in the diff.
#[derive(Clone, Debug)]
pub struct Line {
    /// Its interned content.
    pub id: u32,
    /// The key of the line it matches on the other side (`NONE`: changed).
    partner: u64,
    /// It belongs to a unique pair that anchors the diff.
    anchor: bool,
    /// It belongs to a unique pair no other pair crosses (a cut follows it).
    cut: bool,
    /// The gram of the line alone, and of the line with the next (0: none).
    g1: u64,
    g2: u64,
    moved: bool,
}

impl Line {
    fn new(id: u32) -> Self { Line { id, partner: NONE, anchor: false, cut: false, g1: 0, g2: 0, moved: false } }
    /// The key of the line it matches on the other side.
    pub fn partner(&self) -> Option<u64> { (self.partner != NONE).then_some(self.partner) }
    pub fn is_moved(&self) -> bool { self.moved }
}

/// A content's occurrences per side: how many, and the xor of their keys
/// (the key itself where there is one).
#[derive(Clone, Copy, Default)]
struct Count { n: [u32; 2], xor: [u64; 2] }

/// A move gram's occurrences per side: how many, and the keys of the lines
/// they start at.
struct Gram { n: [u32; 2], at: [Vec<u64>; 2], two: bool }

/// A line whose moved mark may have changed: its side, its key, and
/// whether the line after it may have too.
type Recheck = (u8, u64, bool);

/// What the last splice cost (for tests and benchmarks).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    /// Windows between cuts whose anchors were computed again.
    pub windows: usize,
    /// Unique pairs in them.
    pub pairs: usize,
    /// Lines (both sides) whose matching was computed again.
    pub lines: usize,
}

/// The keys a splice took out and put in.
#[derive(Clone, Debug, Default)]
pub struct Edit { pub removed: Vec<u64>, pub inserted: Vec<u64> }

/// Two documents and their diff, kept through edits (see the module docs).
pub struct Engine {
    interner: Interner,
    counts: Vec<Count>,
    sides: [Order<Line>; 2],
    grams: HashMap<u64, Gram>,
    next_key: u64,
    changed: [LineSet; 2],
    moved: LineSet,
    work: Work,
}

impl Engine {
    /// Two documents of the given lines (each with its `\n`, as
    /// [`split_lines`](crate::split_lines) gives them), diffed. Keys are
    /// numbered from 0, before's first.
    pub fn new(before: &[&[u8]], after: &[&[u8]]) -> Self {
        let mut e = Engine { interner: Interner::new(), counts: Vec::new(), sides: [Order::new(), Order::new()], grams: HashMap::new(), next_key: 0, changed: Default::default(), moved: LineSet::new(), work: Work::default() };
        for (s, text) in [before, after].into_iter().enumerate() {
            let lines: Vec<(u64, Line)> = text.iter().map(|t| { let id = e.intern(t); let k = e.next_key; e.next_key += 1; e.count(s, id, k, 1); (k, Line::new(id)) }).collect();
            e.sides[s] = Order::from_lines(lines);
        }
        e.rebuild_anchors(None, None);
        let mut rechecks = Vec::new();
        e.rematch(None, None, &mut rechecks);
        e.recheck(rechecks);
        e
    }

    /// Two documents from texts.
    pub fn from_texts(before: &[u8], after: &[u8]) -> Self {
        Self::new(&crate::split_lines(before), &crate::split_lines(after))
    }

    fn intern(&mut self, text: &[u8]) -> u32 {
        let id = self.interner.intern(text);
        if self.counts.len() <= id as usize { self.counts.resize(id as usize + 1, Count::default()); }
        id
    }

    fn count(&mut self, s: usize, id: u32, key: u64, d: i32) {
        let c = &mut self.counts[id as usize];
        c.n[s] = (c.n[s] as i32 + d) as u32;
        c.xor[s] ^= key;
    }

    /// The unique pair of content `id`: its before key and after key.
    fn unique(&self, id: u32) -> Option<(u64, u64)> {
        let c = self.counts[id as usize];
        (c.n == [1, 1]).then_some((c.xor[0], c.xor[1]))
    }

    fn pos(&self, s: usize, key: u64) -> usize { self.sides[s].place(key).expect("a live key") }

    // ------------------------------------------------------------ reads

    /// A side's lines in order.
    pub fn order(&self, side: Side) -> &Order<Line> { &self.sides[side as usize] }
    pub fn interner(&self) -> &Interner { &self.interner }
    /// The bytes of a line (with its newline).
    pub fn text(&self, side: Side, key: u64) -> Option<&[u8]> { self.sides[side as usize].get(key).map(|l| self.interner.bytes(l.id)) }
    /// The changed lines of a side: those matched to none.
    pub fn changed(&self, side: Side) -> &LineSet { &self.changed[side as usize] }
    /// The changed lines that moved, both sides' keys.
    pub fn moved(&self) -> &LineSet { &self.moved }
    /// What the last splice cost.
    pub fn work(&self) -> Work { self.work }
    /// A side's interned lines, in order.
    pub fn ids(&self, side: Side) -> Vec<u32> { self.sides[side as usize].iter().map(|(_, l)| l.id).collect() }

    /// The diff in places (O(n log n)): for rendering a whole file, and to
    /// compare with [`LineDiff::new`].
    pub fn line_diff(&self) -> LineDiff {
        let pairs = self.sides[0].iter().enumerate().filter_map(|(i, (_, l))| l.partner().map(|p| (i as u32, self.pos(1, p) as u32))).collect();
        let moved = core::array::from_fn(|s| self.sides[s].iter().map(|(_, l)| l.moved).collect());
        LineDiff { pairs, lens: [self.sides[0].len(), self.sides[1].len()], moved }
    }

    /// The runs of changed lines, in order, as [`LineDiff::hunks`] gives
    /// them: found from the changed sets and the partners around each run,
    /// O(changed lines · log n), not by walking the documents.
    pub fn hunks(&self) -> Vec<lines::Hunk> {
        let mut out: Vec<lines::Hunk> = Vec::new();
        for s in 0..2 {
            let o = 1 - s;
            let mut places: Vec<usize> = self.changed[s].iter().map(|&k| self.pos(s, k)).collect();
            places.sort_unstable();
            let mut i = 0;
            while i < places.len() {
                let mut j = i + 1;
                while j < places.len() && places[j] == places[j - 1] + 1 { j += 1; }
                let (lo, hi) = (places[i], places[j - 1] + 1);
                // The matched lines around the run, and where their partners stand.
                let partner_place = |p: usize| { let (_, l) = self.sides[s].at(p).unwrap(); self.pos(o, l.partner) };
                let olo = if lo == 0 { 0 } else { partner_place(lo - 1) + 1 };
                let ohi = if hi == self.sides[s].len() { self.sides[o].len() } else { partner_place(hi) };
                out.push(if s == 0 { lines::Hunk { before: lo..hi, after: olo..ohi } } else { lines::Hunk { before: olo..ohi, after: lo..hi } });
                i = j;
            }
        }
        out.sort_unstable_by_key(|h| (h.before.start, h.after.start));
        out.dedup();
        out
    }

    // ------------------------------------------------------------ edits

    /// Replaces the lines of `side` at places `at..at + remove` by `insert`
    /// (each with its `\n`), and updates the diff (see the module docs).
    pub fn splice(&mut self, side: Side, at: usize, remove: usize, insert: &[&[u8]]) -> Edit {
        let (s, o) = (side as usize, side.other() as usize);
        let mut rechecks: Vec<Recheck> = Vec::new();
        // Each touched content's unique pair before the edit.
        let mut touched: Vec<(u32, Option<(u64, u64)>)> = Vec::new();
        let touch = |e: &Self, id: u32, touched: &mut Vec<(u32, Option<(u64, u64)>)>| {
            if !touched.iter().any(|t| t.0 == id) { touched.push((id, e.unique(id))); }
        };
        let new: Vec<(u64, Line)> = insert.iter().map(|t| { let id = self.intern(t); let k = self.next_key; self.next_key += 1; (k, Line::new(id)) }).collect();
        let inserted: Vec<u64> = new.iter().map(|n| n.0).collect();
        let removed = self.sides[s].splice(at, remove, new.iter().cloned());
        for (key, line) in &removed {
            touch(self, line.id, &mut touched);
            self.count(s, line.id, *key, -1);
            if let Some(p) = line.partner() && let Some(pl) = self.sides[o].get_mut(p) { pl.partner = NONE; }
            self.drop_gram(s, line.g1, *key, &mut rechecks);
            self.drop_gram(s, line.g2, *key, &mut rechecks);
            self.changed[s].remove(*key);
            self.moved.remove(*key);
        }
        for (key, line) in &new {
            touch(self, line.id, &mut touched);
            self.count(s, line.id, *key, 1);
        }

        // 1. Dirty points (a side and places `lo..hi`), and the new pairs.
        let mut points: Vec<(usize, usize, usize)> = alloc::vec![(s, at, at + insert.len())];
        let mut added: Vec<(usize, usize)> = Vec::new();
        for &(id, old) in &touched {
            let now = self.unique(id);
            if old == now { continue; }
            if let Some((kb, ka)) = old {
                for (side, k) in [(0, kb), (1, ka)] {
                    if let Some(l) = self.sides[side].get_mut(k) {
                        l.cut = false;
                        l.anchor = false;
                        let p = self.pos(side, k);
                        points.push((side, p, p + 1));
                    }
                }
            }
            if let Some((kb, ka)) = now {
                let (i, j) = (self.pos(0, kb), self.pos(1, ka));
                added.push((i, j));
                points.push((0, i, i + 1));
            }
        }

        // 2. Windows between standing cuts, merged where they overlap; the
        // anchors between them computed again.
        let len0 = self.sides[0].len();
        let mut windows: Vec<(Option<u64>, Option<u64>)> = points.iter().map(|&(side, lo, hi)| (self.cut_left(side, lo, &added), self.cut_right(side, hi, &added))).collect();
        let at0 = |e: &Self, k: Option<u64>, edge: isize| k.map_or(edge, |k| e.pos(0, k) as isize);
        windows.sort_by_key(|w| at0(self, w.0, -1));
        let mut merged: Vec<(Option<u64>, Option<u64>)> = Vec::new();
        for w in windows {
            if let Some(last) = merged.last_mut() && at0(self, w.0, -1) < at0(self, last.1, len0 as isize) {
                if at0(self, w.1, len0 as isize) > at0(self, last.1, len0 as isize) { last.1 = w.1; }
                continue;
            }
            merged.push(w);
        }
        self.work = Work { windows: merged.len(), ..Work::default() };
        for &(l, r) in &merged { self.rebuild_anchors(l, r); }

        // 3. Regions between anchors that stand, merged; the gaps in them
        // diffed again.
        let mut regions: Vec<(Option<u64>, Option<u64>)> = merged.iter().map(|&(l, r)| {
            let left = l.and_then(|k| self.anchor_left(self.pos(0, k)));
            let right = r.and_then(|k| self.anchor_right(self.pos(0, k) + 1));
            (left, right)
        }).collect();
        regions.sort_by_key(|w| at0(self, w.0, -1));
        let mut spans: Vec<(Option<u64>, Option<u64>)> = Vec::new();
        for w in regions {
            if let Some(last) = spans.last_mut() && at0(self, w.0, -1) < at0(self, last.1, len0 as isize) {
                if at0(self, w.1, len0 as isize) > at0(self, last.1, len0 as isize) { last.1 = w.1; }
                continue;
            }
            spans.push(w);
        }
        for &(l, r) in &spans { self.rematch(l, r, &mut rechecks); }
        self.recheck(rechecks);
        Edit { removed: removed.into_iter().map(|r| r.0).collect(), inserted }
    }

    /// The nearest cut at or before place `from - 1` of `side` that no new
    /// pair crosses: its pair's before key (`None`: the start).
    fn cut_left(&self, side: usize, from: usize, added: &[(usize, usize)]) -> Option<u64> {
        let mut p = from;
        while p > 0 {
            p -= 1;
            let (_, l) = self.sides[side].at(p).unwrap();
            if l.cut && let Some(k) = self.standing(l.id, added) { return Some(k); }
        }
        None
    }

    /// The nearest cut at or after place `from` of `side` that no new pair
    /// crosses (`None`: the end).
    fn cut_right(&self, side: usize, from: usize, added: &[(usize, usize)]) -> Option<u64> {
        for (_, l) in self.sides[side].iter_from(from) {
            if l.cut && let Some(k) = self.standing(l.id, added) { return Some(k); }
        }
        None
    }

    /// The before key of content `id`'s pair, if the cut after it crosses
    /// no new pair.
    fn standing(&self, id: u32, added: &[(usize, usize)]) -> Option<u64> {
        let (kb, ka) = self.unique(id)?;
        let (i, j) = (self.pos(0, kb), self.pos(1, ka));
        (!added.iter().any(|&(ai, aj)| (ai <= i) != (aj <= j))).then_some(kb)
    }

    /// The nearest anchor at or before place `from` of before (`None`: the
    /// start): its before key.
    fn anchor_left(&self, from: usize) -> Option<u64> {
        let mut p = from + 1;
        while p > 0 {
            p -= 1;
            let (k, l) = self.sides[0].at(p).unwrap();
            if l.anchor { return Some(k); }
        }
        None
    }

    /// The nearest anchor at or after place `from` of before (`None`: the
    /// end).
    fn anchor_right(&self, from: usize) -> Option<u64> {
        self.sides[0].iter_from(from).find(|(_, l)| l.anchor).map(|(k, _)| k)
    }

    /// Computes the cuts and anchors of the unique pairs whose before line
    /// stands after cut `left` and up to cut `right` (keys of before lines;
    /// `None`: the file's start, its end).
    fn rebuild_anchors(&mut self, left: Option<u64>, right: Option<u64>) {
        let lo = left.map_or(0, |k| self.pos(0, k) + 1);
        let hi = right.map_or(self.sides[0].len(), |k| self.pos(0, k) + 1);
        let mut pairs: Vec<(u64, u64)> = Vec::new();
        for (k, l) in self.sides[0].iter_from(lo).take(hi.saturating_sub(lo)) {
            if let Some((kb, ka)) = self.unique(l.id) { debug_assert_eq!(kb, k); pairs.push((kb, ka)); }
        }
        let js: Vec<u32> = pairs.iter().map(|&(_, ka)| self.pos(1, ka) as u32).collect();
        let (mut cut, mut anchor) = (Vec::new(), Vec::new());
        anchors::segment(&js, &mut cut, &mut anchor);
        for (t, &(kb, ka)) in pairs.iter().enumerate() {
            for (s, k) in [(0, kb), (1, ka)] {
                let l = self.sides[s].get_mut(k).unwrap();
                l.cut = cut[t];
                l.anchor = anchor[t];
            }
        }
        self.work.pairs += pairs.len();
    }

    /// Matches again the lines strictly between anchors `left` and `right`
    /// (before keys; `None`: the file's start, its end), and counts their
    /// move grams again.
    fn rematch(&mut self, left: Option<u64>, right: Option<u64>, rechecks: &mut Vec<Recheck>) {
        let partner_of = |e: &Self, k: u64| { let id = e.sides[0].get(k).unwrap().id; e.counts[id as usize].xor[1] };
        let b0 = left.map_or(0, |k| self.pos(0, k) + 1);
        let b1 = right.map_or(self.sides[0].len(), |k| self.pos(0, k));
        let a0 = left.map_or(0, |k| self.pos(1, partner_of(self, k)) + 1);
        let a1 = right.map_or(self.sides[1].len(), |k| self.pos(1, partner_of(self, k)));
        let ranges = [b0..b1, a0..a1];
        self.work.lines += (b1 - b0) + (a1 - a0);
        // The lines and their contents; their grams and matches dropped.
        let mut keys: [Vec<u64>; 2] = Default::default();
        let mut ids: [Vec<u32>; 2] = Default::default();
        for s in 0..2 {
            for (k, l) in self.sides[s].iter_from(ranges[s].start).take(ranges[s].len()) { keys[s].push(k); ids[s].push(l.id); }
            for &k in &keys[s] {
                let l = self.sides[s].get_mut(k).unwrap();
                let (g1, g2, p) = (l.g1, l.g2, l.partner);
                l.g1 = 0;
                l.g2 = 0;
                l.partner = NONE;
                if p != NONE && let Some(pl) = self.sides[1 - s].get_mut(p) && pl.partner == k { pl.partner = NONE; }
                self.drop_gram(s, g1, k, rechecks);
                self.drop_gram(s, g2, k, rechecks);
            }
        }
        // Anchors, and the gaps between them.
        let mut pairs: Vec<(u32, u32)> = Vec::new();
        let (mut bi, mut aj) = (0u32, 0u32);
        for (i, &k) in keys[0].iter().enumerate() {
            let l = self.sides[0].get(k).unwrap();
            if !l.anchor { continue; }
            let j = (self.pos(1, self.counts[l.id as usize].xor[1]) - a0) as u32;
            lines::gap(&ids[0], &ids[1], bi..i as u32, aj..j, &mut pairs);
            pairs.push((i as u32, j));
            bi = i as u32 + 1;
            aj = j + 1;
        }
        lines::gap(&ids[0], &ids[1], bi..ids[0].len() as u32, aj..ids[1].len() as u32, &mut pairs);
        for &(i, j) in &pairs {
            let (kb, ka) = (keys[0][i as usize], keys[1][j as usize]);
            self.sides[0].get_mut(kb).unwrap().partner = ka;
            self.sides[1].get_mut(ka).unwrap().partner = kb;
        }
        // Grams of the changed lines, and the changed sets.
        for s in 0..2 {
            let matched: Vec<bool> = keys[s].iter().map(|&k| self.sides[s].get(k).unwrap().partner != NONE).collect();
            for p in 0..keys[s].len() {
                let k = keys[s][p];
                self.changed[s].set(k, !matched[p]);
                rechecks.push((s as u8, k, false));
                if matched[p] { continue; }
                let g1 = moves::single(ids[s][p], &self.interner);
                let g2 = if p + 1 < keys[s].len() && !matched[p + 1] { moves::pair(ids[s][p], ids[s][p + 1], &self.interner) } else { 0 };
                let l = self.sides[s].get_mut(k).unwrap();
                l.g1 = g1;
                l.g2 = g2;
                self.add_gram(s, g1, k, false, rechecks);
                self.add_gram(s, g2, k, true, rechecks);
            }
        }
    }

    fn add_gram(&mut self, s: usize, g: u64, key: u64, two: bool, rechecks: &mut Vec<Recheck>) {
        if g == 0 { return; }
        let gram = self.grams.entry(g).or_insert_with(|| Gram { n: [0, 0], at: Default::default(), two });
        gram.n[s] += 1;
        gram.at[s].push(key);
        if gram.n[s] == 1 { for &k in &gram.at[1 - s] { rechecks.push(((1 - s) as u8, k, gram.two)); } }
    }

    fn drop_gram(&mut self, s: usize, g: u64, key: u64, rechecks: &mut Vec<Recheck>) {
        if g == 0 { return; }
        let gram = self.grams.get_mut(&g).expect("a counted gram");
        gram.n[s] -= 1;
        let at = gram.at[s].iter().position(|&k| k == key).expect("a counted gram's line");
        gram.at[s].swap_remove(at);
        if gram.n[s] == 0 {
            for &k in &gram.at[1 - s] { rechecks.push(((1 - s) as u8, k, gram.two)); }
            if gram.n[1 - s] == 0 { self.grams.remove(&g); }
        }
    }

    /// Whether gram `g` occurs on side `s`.
    fn seen(&self, s: usize, g: u64) -> bool { g != 0 && self.grams.get(&g).is_some_and(|x| x.n[s] > 0) }

    /// Decides again whether the lines named moved.
    fn recheck(&mut self, mut rechecks: Vec<Recheck>) {
        rechecks.sort_unstable();
        rechecks.dedup();
        for (s, k, two) in rechecks {
            let s = s as usize;
            let Some(p) = self.sides[s].place(k) else { continue };
            self.mark(s, p);
            if two && p + 1 < self.sides[s].len() { self.mark(s, p + 1); }
        }
    }

    fn mark(&mut self, s: usize, p: usize) {
        let o = 1 - s;
        let (k, l) = self.sides[s].at(p).unwrap();
        let prev = if p > 0 { self.sides[s].at(p - 1).unwrap().1.g2 } else { 0 };
        let moved = l.partner == NONE && (self.seen(o, l.g1) || self.seen(o, l.g2) || self.seen(o, prev));
        self.sides[s].get_mut(k).unwrap().moved = moved;
        self.moved.set(k, moved);
    }
}
