//! A sequence of keyed rows, each with a height: what a windowed list
//! keeps of every row it shows, mounted or not (`craft_ui`'s virtual
//! regions, docs/history/FAMILIES_UI.md §4.3).
//!
//! A row's top is the sum of the heights before it, a prefix sum: kept in
//! a tree (a treap over the rows' order, each node its subtree's count and
//! height), so where a row is, which row is at a height, and inserting,
//! removing, moving or resizing a row are each O(log n) expected, not a
//! pass over the rows. A key finds its node through a map; a node finds its
//! place by walking to the root.
//!
//! Heights are integers (fixed-point pixels, as `virtual_window`'s tops):
//! sums are exact, so a top read twice is the same top.
//!
//! A row not measured yet is *estimated*: it is as tall as the tree's one
//! estimate (`set_estimate`), which each node counts in its subtree beside
//! the measured rows' sum, so changing it (to the measured rows' mean, as
//! more are measured) is O(1), not a pass over the estimated rows.

use alloc::vec::Vec;
use crate::sorted::Sorted;

const NIL: u32 = u32::MAX;

struct Node<K> {
    key: Option<K>,
    /// Its own height, if measured.
    h: i64,
    /// Whether it is estimated (`h` unused).
    est: bool,
    /// Its subtree's measured rows' height.
    sum: i64,
    /// Its subtree's rows, and of them the estimated.
    n: u32,
    e: u32,
    prio: u64,
    l: u32,
    r: u32,
    p: u32,
}

/// Rows in order, each a key and a height, with their tops as prefix sums.
pub struct Measured<K> {
    nodes: Vec<Node<K>>,
    free: Vec<u32>,
    root: u32,
    at: Sorted<K>,
    seed: u64,
    /// An estimated row's height.
    est: i64,
}

impl<K: Ord + Clone> Default for Measured<K> {
    fn default() -> Self { Self::new() }
}

impl<K: Ord + Clone> Measured<K> {
    pub fn new() -> Self { Measured { nodes: Vec::new(), free: Vec::new(), root: NIL, at: Sorted::new(), seed: 0x9e37_79b9_7f4a_7c15, est: 0 } }

    /// How many rows.
    pub fn len(&self) -> usize { self.size(self.root) as usize }
    pub fn is_empty(&self) -> bool { self.root == NIL }
    /// Every row's height.
    pub fn total(&self) -> i64 { self.sum(self.root) }
    /// Whether `key` is a row.
    pub fn contains(&self, key: &K) -> bool { self.at.get(key).is_some() }
    /// `key`'s height (the estimate, if not measured).
    pub fn height(&self, key: &K) -> Option<i64> { self.at.get(key).map(|x| self.own(x)) }
    /// `key`'s measured height: none if it is estimated (or not a row).
    pub fn measured(&self, key: &K) -> Option<i64> { self.at.get(key).and_then(|x| (!self.nodes[x as usize].est).then(|| self.nodes[x as usize].h)) }
    /// An estimated row's height.
    pub fn estimate(&self) -> i64 { self.est }
    /// Every estimated row is `h` tall from now: O(1).
    pub fn set_estimate(&mut self, h: i64) { self.est = h; }
    /// The measured rows' mean height, if any is measured.
    pub fn mean(&self) -> Option<i64> {
        let measured = self.size(self.root) - self.estimated(self.root);
        (measured > 0).then(|| self.raw(self.root) / measured as i64)
    }

    /// Empties it.
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.free.clear();
        self.at = Sorted::new();
        self.root = NIL;
    }

    /// `key` as a row of height `h`, before `before`'s row (last when
    /// `None`, or when `before` is not a row). A row already there moves.
    pub fn insert(&mut self, key: K, h: i64, before: Option<&K>) { self.insert_as(key, Some(h), before) }

    /// `key` as an estimated row before `before`'s (as `insert`).
    pub fn insert_estimated(&mut self, key: K, before: Option<&K>) { self.insert_as(key, None, before) }

    fn insert_as(&mut self, key: K, h: Option<i64>, before: Option<&K>) {
        if self.contains(&key) { self.remove(&key); }
        let at = before.and_then(|b| self.index_of(b)).unwrap_or(self.len());
        let x = self.alloc(key.clone(), h);
        self.at.get_or_insert(key, || x);
        let (a, b) = self.split(self.root, at as u32);
        let m = self.merge(a, x);
        self.root = self.merge(m, b);
        self.orphan_root();
    }

    /// The rows become `keys`, in that order: a key already a row keeps
    /// its height, a new one is estimated, a row not among them goes. O(n)
    /// in the rows (a linear build, no split or merge per row): for a
    /// change that touches a good share of them. `keys` holds no repeats.
    pub fn rebuild(&mut self, keys: &[K]) {
        // The keys by key, merged with the map's (no lookup a key): a key
        // in both keeps its node, one only new gets a node, one only old
        // goes. The map is then built whole from the merged run.
        let mut by_key: Vec<u32> = (0..keys.len() as u32).collect();
        by_key.sort_by(|&a, &b| keys[a as usize].cmp(&keys[b as usize]));
        let old_at = core::mem::replace(&mut self.at, Sorted::new());
        let mut old = old_at.in_order().expect("keyed by key, not dense").peekable();
        let mut xs = alloc::vec![NIL; keys.len()];
        let mut at = Vec::with_capacity(keys.len());
        for &i in &by_key {
            let key = &keys[i as usize];
            while let Some(&(k, _)) = old.peek() && k < key {
                let (_, x) = old.next().expect("peeked");
                self.nodes[x as usize].key = None;
                self.free.push(x);
            }
            let x = match old.peek() {
                Some(&(k, _)) if k == key => old.next().expect("peeked").1,
                _ => self.alloc(key.clone(), None),
            };
            debug_assert!(at.last().is_none_or(|(k, _): &(K, u32)| k < key), "a key twice");
            xs[i as usize] = x;
            at.push((key.clone(), x));
        }
        for (_, x) in old {
            self.nodes[x as usize].key = None;
            self.free.push(x);
        }
        self.at = Sorted::from_sorted(at);
        self.root = self.build(&xs);
    }

    /// The treap of nodes `xs`, in that order, by their priorities: the
    /// Cartesian tree, built with a stack (each node pushed and popped
    /// once). A node leaves the stack with its subtree whole, and is
    /// counted and summed then.
    fn build(&mut self, xs: &[u32]) -> u32 {
        let mut spine: Vec<u32> = Vec::new();
        for &x in xs {
            let mut last = NIL;
            while let Some(&top) = spine.last() {
                if self.nodes[top as usize].prio >= self.nodes[x as usize].prio { break; }
                spine.pop();
                self.pull(top);
                last = top;
            }
            let node = &mut self.nodes[x as usize];
            node.l = last;
            node.r = NIL;
            if let Some(&top) = spine.last() { self.nodes[top as usize].r = x; }
            spine.push(x);
        }
        let root = spine.first().copied().unwrap_or(NIL);
        while let Some(top) = spine.pop() { self.pull(top); }
        if root != NIL { self.nodes[root as usize].p = NIL; }
        root
    }

    /// `key` as the last row, measured `h` tall (a row already there moves).
    pub fn push(&mut self, key: K, h: i64) { self.insert(key, h, None) }

    /// Takes `key`'s row out; its height.
    pub fn remove(&mut self, key: &K) -> Option<i64> {
        let x = self.at.remove(key)?;
        let i = self.place(x);
        let (a, b) = self.split(self.root, i);
        let (m, c) = self.split(b, 1);
        debug_assert_eq!(m, x);
        self.root = self.merge(a, c);
        self.orphan_root();
        let h = self.own(x);
        self.nodes[x as usize].key = None;
        self.free.push(x);
        Some(h)
    }

    /// Sets `key`'s measured height; whether it is a row.
    pub fn set(&mut self, key: &K, h: i64) -> bool {
        let Some(x) = self.at.get(key) else { return false };
        let node = &mut self.nodes[x as usize];
        if !node.est && node.h == h { return true; }
        node.h = h;
        node.est = false;
        let mut y = x;
        while y != NIL {
            self.pull(y);
            y = self.nodes[y as usize].p;
        }
        true
    }

    /// Where `key`'s row is, from 0.
    pub fn index_of(&self, key: &K) -> Option<usize> { self.at.get(key).map(|x| self.place(x) as usize) }

    /// `key`'s top: the heights of the rows before it.
    pub fn top_of(&self, key: &K) -> Option<i64> {
        let mut x = self.at.get(key)?;
        let mut top = self.sum(self.nodes[x as usize].l);
        loop {
            let p = self.nodes[x as usize].p;
            if p == NIL { break; }
            if self.nodes[p as usize].r == x { top += self.sum(self.nodes[p as usize].l) + self.own(p); }
            x = p;
        }
        Some(top)
    }

    /// The key of row `i`.
    pub fn key_at(&self, i: usize) -> Option<&K> {
        let x = self.node_at(i)?;
        self.nodes[x as usize].key.as_ref()
    }

    /// Row `i`'s top (the total for `i == len`).
    pub fn top_at(&self, i: usize) -> i64 {
        if i >= self.len() { return self.total(); }
        let (mut x, mut i, mut top) = (self.root, i as u32, 0i64);
        loop {
            let n = &self.nodes[x as usize];
            let ls = self.size(n.l);
            if i < ls { x = n.l; }
            else if i == ls { return top + self.sum(n.l); }
            else { top += self.sum(n.l) + self.own(x); i -= ls + 1; x = n.r; }
        }
    }

    /// The keys of rows `a..b`, in order.
    pub fn keys(&self, a: usize, b: usize) -> Vec<K> {
        let b = b.min(self.len());
        let mut out = Vec::with_capacity(b.saturating_sub(a));
        let Some(mut x) = (a < b).then(|| self.node_at(a)).flatten() else { return out };
        for _ in a..b {
            out.push(self.nodes[x as usize].key.clone().expect("a live row has its key"));
            x = self.successor(x);
        }
        out
    }

    /// Every key, in order.
    pub fn all(&self) -> Vec<K> { self.keys(0, self.len()) }

    /// The rows meeting `[lo, hi)`: from the first ending after `lo` (or
    /// empty and at or after it) to the first starting at or after `hi`,
    /// as `virtual_window::window` over the same tops.
    pub fn meeting(&self, lo: i64, hi: i64) -> (usize, usize) {
        let first = self.first_ending_after(lo);
        let end = first.max(self.first_starting_at(hi));
        (first, end)
    }

    /// The first row whose end is past `at`, or that is empty and starts at
    /// or after it (`len` when none).
    pub fn first_ending_after(&self, at: i64) -> usize {
        let past = self.first_end(|end| end > at);
        past.min(self.first_starting_at(at))
    }

    /// The first row whose top is at or after `at` (`len` when none).
    pub fn first_starting_at(&self, at: i64) -> usize {
        if at <= 0 { return 0; }
        (self.first_end(|end| end >= at) + 1).min(self.len())
    }

    // ------------------------------------------------------------ the tree

    fn size(&self, x: u32) -> u32 { if x == NIL { 0 } else { self.nodes[x as usize].n } }
    /// `x`'s subtree's height, its estimated rows at the estimate.
    fn sum(&self, x: u32) -> i64 { if x == NIL { 0 } else { self.nodes[x as usize].sum + self.nodes[x as usize].e as i64 * self.est } }
    /// `x`'s subtree's measured rows' height.
    fn raw(&self, x: u32) -> i64 { if x == NIL { 0 } else { self.nodes[x as usize].sum } }
    fn estimated(&self, x: u32) -> u32 { if x == NIL { 0 } else { self.nodes[x as usize].e } }
    /// Row `x`'s height.
    fn own(&self, x: u32) -> i64 { let n = &self.nodes[x as usize]; if n.est { self.est } else { n.h } }

    fn alloc(&mut self, key: K, h: Option<i64>) -> u32 {
        // splitmix64: priorities independent of the keys and their order.
        self.seed = self.seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        let prio = z ^ (z >> 31);
        let est = h.is_none();
        let h = h.unwrap_or(0);
        let node = Node { key: Some(key), h, est, sum: h, n: 1, e: est as u32, prio, l: NIL, r: NIL, p: NIL };
        match self.free.pop() {
            Some(x) => { self.nodes[x as usize] = node; x }
            None => { self.nodes.push(node); (self.nodes.len() - 1) as u32 }
        }
    }

    fn pull(&mut self, x: u32) {
        let (l, r) = (self.nodes[x as usize].l, self.nodes[x as usize].r);
        let n = self.size(l) + self.size(r) + 1;
        let own = &self.nodes[x as usize];
        let s = self.raw(l) + self.raw(r) + if own.est { 0 } else { own.h };
        let e = self.estimated(l) + self.estimated(r) + own.est as u32;
        let node = &mut self.nodes[x as usize];
        node.n = n;
        node.sum = s;
        node.e = e;
        if l != NIL { self.nodes[l as usize].p = x; }
        if r != NIL { self.nodes[r as usize].p = x; }
    }

    fn orphan_root(&mut self) { if self.root != NIL { self.nodes[self.root as usize].p = NIL; } }

    /// `x`'s first `k` rows and the rest.
    fn split(&mut self, x: u32, k: u32) -> (u32, u32) {
        if x == NIL { return (NIL, NIL); }
        let l = self.nodes[x as usize].l;
        let ls = self.size(l);
        if k <= ls {
            let (a, b) = self.split(l, k);
            self.nodes[x as usize].l = b;
            self.pull(x);
            if a != NIL { self.nodes[a as usize].p = NIL; }
            self.nodes[x as usize].p = NIL;
            (a, x)
        } else {
            let r = self.nodes[x as usize].r;
            let (a, b) = self.split(r, k - ls - 1);
            self.nodes[x as usize].r = a;
            self.pull(x);
            if b != NIL { self.nodes[b as usize].p = NIL; }
            self.nodes[x as usize].p = NIL;
            (x, b)
        }
    }

    /// `a`'s rows, then `b`'s.
    fn merge(&mut self, a: u32, b: u32) -> u32 {
        if a == NIL { return b; }
        if b == NIL { return a; }
        if self.nodes[a as usize].prio > self.nodes[b as usize].prio {
            let r = self.nodes[a as usize].r;
            let m = self.merge(r, b);
            self.nodes[a as usize].r = m;
            self.pull(a);
            a
        } else {
            let l = self.nodes[b as usize].l;
            let m = self.merge(a, l);
            self.nodes[b as usize].l = m;
            self.pull(b);
            b
        }
    }

    /// Where node `x` is, from 0.
    fn place(&self, mut x: u32) -> u32 {
        let mut i = self.size(self.nodes[x as usize].l);
        loop {
            let p = self.nodes[x as usize].p;
            if p == NIL { return i; }
            if self.nodes[p as usize].r == x { i += self.size(self.nodes[p as usize].l) + 1; }
            x = p;
        }
    }

    fn node_at(&self, i: usize) -> Option<u32> {
        if i >= self.len() { return None; }
        let (mut x, mut i) = (self.root, i as u32);
        loop {
            let n = &self.nodes[x as usize];
            let ls = self.size(n.l);
            if i < ls { x = n.l; }
            else if i == ls { return Some(x); }
            else { i -= ls + 1; x = n.r; }
        }
    }

    fn successor(&self, mut x: u32) -> u32 {
        let r = self.nodes[x as usize].r;
        if r != NIL {
            let mut y = r;
            while self.nodes[y as usize].l != NIL { y = self.nodes[y as usize].l; }
            return y;
        }
        loop {
            let p = self.nodes[x as usize].p;
            if p == NIL || self.nodes[p as usize].l == x { return p; }
            x = p;
        }
    }

    /// The first row whose end `holds` (rising: once it holds it holds
    /// for every later row); `len` when none.
    fn first_end(&self, holds: impl Fn(i64) -> bool) -> usize {
        let (mut x, mut base, mut before, mut best) = (self.root, 0i64, 0u32, self.len() as u32);
        while x != NIL {
            let n = &self.nodes[x as usize];
            let left_end = base + self.sum(n.l);
            if n.l != NIL && holds(left_end) { x = n.l; continue; }
            let end = left_end + self.own(x);
            if holds(end) { best = before + self.size(n.l); break; }
            base = end;
            before += self.size(n.l) + 1;
            x = n.r;
        }
        best as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tops of `rows`, as `virtual_window` takes them.
    fn tops(rows: &[(u32, i64)]) -> Vec<i64> {
        let mut t = Vec::with_capacity(rows.len() + 1);
        let mut at = 0;
        t.push(0);
        for &(_, h) in rows { at += h; t.push(at); }
        t
    }

    fn window(tops: &[i64], lo: i64, hi: i64) -> (usize, usize) {
        let n = tops.len() - 1;
        let mut first = n;
        for i in 0..n {
            if tops[i + 1] > lo || (tops[i] == tops[i + 1] && tops[i] >= lo) { first = i; break; }
        }
        let mut end = first;
        while end < n && tops[end] < hi { end += 1; }
        (first, end)
    }

    #[test]
    fn follows_a_plain_list() {
        let mut m = Measured::new();
        let mut model: Vec<(u32, i64)> = Vec::new();
        let mut seed = 7u64;
        let mut next = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        for step in 0..4000 {
            let r = next();
            match r % 6 {
                0 | 1 => {
                    let key = (next() % 500) as u32;
                    let h = (next() % 5) as i64 * 7;
                    if let Some(at) = model.iter().position(|(k, _)| *k == key) { model.remove(at); }
                    let before = if model.is_empty() || next() % 4 == 0 { None } else { Some(model[(next() as usize) % model.len()].0) };
                    match before {
                        Some(b) => { let at = model.iter().position(|(k, _)| *k == b).unwrap(); model.insert(at, (key, h)); }
                        None => model.push((key, h)),
                    }
                    m.insert(key, h, before.as_ref());
                }
                2 => if !model.is_empty() {
                    let (key, h) = model.remove((next() as usize) % model.len());
                    assert_eq!(m.remove(&key), Some(h));
                },
                3 => if !model.is_empty() {
                    let at = (next() as usize) % model.len();
                    let h = (next() % 9) as i64 * 3;
                    model[at].1 = h;
                    assert!(m.set(&model[at].0, h));
                },
                _ => {}
            }
            assert_eq!(m.len(), model.len());
            let t = tops(&model);
            assert_eq!(m.total(), t[model.len()]);
            if step % 7 == 0 {
                assert_eq!(m.all(), model.iter().map(|(k, _)| *k).collect::<Vec<_>>());
                for (i, (k, h)) in model.iter().enumerate() {
                    assert_eq!(m.index_of(k), Some(i));
                    assert_eq!(m.top_of(k), Some(t[i]));
                    assert_eq!(m.top_at(i), t[i]);
                    assert_eq!(m.height(k), Some(*h));
                    assert_eq!(m.key_at(i), Some(k));
                }
                for _ in 0..8 {
                    let lo = (next() % (t[model.len()] as u64 + 20)) as i64 - 10;
                    let hi = lo + (next() % 60) as i64;
                    assert_eq!(m.meeting(lo, hi), window(&t, lo, hi), "lo {lo} hi {hi} tops {t:?}");
                }
                let a = if model.is_empty() { 0 } else { (next() as usize) % model.len() };
                let b = a + (next() as usize) % 10;
                assert_eq!(m.keys(a, b), model[a..b.min(model.len())].iter().map(|(k, _)| *k).collect::<Vec<_>>());
            }
        }
    }

    #[test]
    fn rebuilds_in_any_order() {
        let mut m = Measured::new();
        let mut seed = 11u64;
        let mut next = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        let mut model: Vec<(u32, i64)> = Vec::new();
        for round in 0..200 {
            // Some keys kept (in a shuffled order), some new, the rest gone.
            let mut keys: Vec<u32> = model.iter().map(|(k, _)| *k).filter(|_| next() % 3 != 0).collect();
            for _ in 0..(next() % 40) { let k = (next() % 300) as u32; if !keys.contains(&k) { keys.push(k); } }
            for i in (1..keys.len()).rev() { let j = (next() as usize) % (i + 1); keys.swap(i, j); }
            let h = (round % 7) as i64 * 5;
            let old: alloc::collections::BTreeMap<u32, i64> = model.iter().cloned().collect();
            // New keys estimated: every estimated row takes the new estimate.
            let measured: alloc::collections::BTreeSet<u32> = keys.iter().copied().filter(|k| m.measured(k).is_some()).collect();
            m.set_estimate(h);
            m.rebuild(&keys);
            model = keys.iter().map(|k| (*k, if measured.contains(k) { old[k] } else { h })).collect();
            if round % 3 == 0 && !model.is_empty() {
                let at = (next() as usize) % model.len();
                model[at].1 = 9;
                m.set(&model[at].0, 9);
            }
            if next() % 2 == 0 && !model.is_empty() {
                let at = (next() as usize) % model.len();
                let k = 1000 + round as u32;
                m.insert(k, 3, Some(&model[at].0));
                model.insert(at, (k, 3));
            }
            assert_eq!(m.len(), model.len());
            assert_eq!(m.all(), model.iter().map(|(k, _)| *k).collect::<Vec<_>>());
            let t = tops(&model);
            for (i, (k, h)) in model.iter().enumerate() {
                assert_eq!(m.index_of(k), Some(i));
                assert_eq!(m.top_of(k), Some(t[i]));
                assert_eq!(m.height(k), Some(*h));
            }
            assert_eq!(m.total(), t[model.len()]);
        }
    }

    #[test]
    fn a_hundred_thousand_rows() {
        let mut m = Measured::new();
        for k in 0..100_000u32 { m.push(k, 64 * 20); }
        assert_eq!(m.mean(), Some(64 * 20));
        assert_eq!(m.total(), 100_000 * 64 * 20);
        assert_eq!(m.index_of(&54_321), Some(54_321));
        assert_eq!(m.meeting(64 * 20 * 500, 64 * 20 * 510), (500, 510));
        m.set(&10, 64 * 40);
        assert_eq!(m.top_of(&11), Some(64 * 20 * 11 + 64 * 20));
        m.insert(1_000_000, 64, Some(&0));
        assert_eq!(m.index_of(&0), Some(1));
        assert_eq!(m.key_at(0), Some(&1_000_000));
    }

    /// Estimated rows: the estimate moves every one of them at once, and
    /// a measured row leaves it.
    #[test]
    fn estimated_rows_follow_the_estimate() {
        let mut m = Measured::new();
        m.set_estimate(10);
        m.rebuild(&[1u32, 2, 3, 4]);
        assert_eq!((m.total(), m.mean(), m.measured(&2)), (40, None, None));
        m.set(&2, 30);
        assert_eq!((m.total(), m.mean(), m.measured(&2)), (60, Some(30), Some(30)));
        m.set_estimate(30);
        assert_eq!((m.total(), m.top_of(&4), m.top_at(3)), (120, Some(90), 90));
        assert_eq!(m.meeting(31, 61), (1, 3));
        m.insert_estimated(5, Some(&1));
        assert_eq!((m.index_of(&1), m.top_of(&1), m.height(&5)), (Some(1), Some(30), Some(30)));
        assert_eq!(m.remove(&2), Some(30));
        assert_eq!((m.mean(), m.total()), (None, 120));
    }
}
