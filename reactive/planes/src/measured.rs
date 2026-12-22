//! The heights of a sequence of rows: what a windowed list keeps of every
//! row it shows, mounted or not (`craft_ui`'s virtual regions,
//! docs/history/FAMILIES_UI.md §4.3).
//!
//! Rows are by place, not by key: which key is row `i` is the list's
//! order's to say (a selection keeps its keys ranked, `Ranked`). The tree
//! keeps runs of rows, each a *piece*: one measured row, with its key and
//! height, or any number of rows not measured, *estimated*, as tall as the
//! tree's one estimate, with no key and nothing of their own. A list of a
//! million rows of which fifty were measured is a hundred-odd pieces, and
//! its tree is built, emptied or reset in one step whatever its length:
//! whole areas change at once (`reset`, `splice`, `rebuild` from the
//! measured rows alone).
//!
//! A row's top is the sum of the heights before it, a prefix sum: the
//! pieces form an AVL tree, each node storing its subtree's rows, estimated
//! rows and measured height, so where a row is, which row is at a height,
//! and putting in, taking out or measuring a row are each O(log pieces)
//! in the worst case for the tree walk. The key index finds a measured
//! row's node, which finds its place by walking to the root.
//!
//! Heights are integers (fixed-point pixels, as `virtual_window`'s tops):
//! sums are exact, so a top read twice is the same top. Changing the
//! estimate (to the measured rows' mean, as more are measured) is O(1):
//! each node counts its estimated rows beside its measured height.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

const NIL: u32 = u32::MAX;

struct Node<K> {
    /// The measured row's key; none for a run of estimated rows.
    key: Option<K>,
    /// The measured row's height.
    h: i64,
    /// Its rows: 1 when measured.
    c: u32,
    /// Its subtree's rows, and of them the estimated.
    n: u32,
    e: u32,
    /// Its subtree's measured rows' height.
    sum: i64,
    /// AVL height in nodes. Independent of pixel height.
    depth: u8,
    dirty: bool,
    l: u32,
    r: u32,
    p: u32,
}

/// Rows in order, each measured (a key and a height) or estimated, with
/// their tops as prefix sums.
pub struct Measured<K> {
    nodes: Vec<Node<K>>,
    free: Vec<u32>,
    root: u32,
    at: BTreeMap<K, u32>,
    /// An estimated row's height.
    est: i64,
}

impl<K: Ord + Clone> Default for Measured<K> {
    fn default() -> Self { Self::new() }
}

impl<K: Ord + Clone> Measured<K> {
    /// No rows.
    pub fn new() -> Self { Measured { nodes: Vec::new(), free: Vec::new(), root: NIL, at: BTreeMap::new(), est: 0 } }

    /// How many rows.
    pub fn len(&self) -> usize { self.size(self.root) as usize }
    /// Whether there are none.
    pub fn is_empty(&self) -> bool { self.root == NIL }
    /// Every row's height.
    pub fn total(&self) -> i64 { self.sum(self.root) }
    /// How many pieces the tree holds (runs and measured rows).
    pub fn pieces(&self) -> usize { self.nodes.len() - self.free.len() }
    /// How many rows are measured.
    pub fn measured_len(&self) -> usize { self.at.len() }
    /// `key`'s measured height: none if no row of it is measured.
    pub fn measured(&self, key: &K) -> Option<i64> { self.at.get(key).map(|&x| self.nodes[x as usize].h) }
    /// Every measured row's key and height, by key.
    pub fn measured_rows(&self) -> impl Iterator<Item = (&K, i64)> + '_ { self.at.iter().map(|(k, &x)| (k, self.nodes[x as usize].h)) }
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
        self.at.clear();
        self.root = NIL;
    }

    /// `n` rows, all estimated: O(1) (and the pieces before freed).
    pub fn reset(&mut self, n: usize) {
        self.clear();
        if n > 0 { self.root = self.alloc(None, 0, n as u32); }
    }

    /// `n` rows, estimated but `measured` (place, key, height), by place
    /// and each place and key once: O(measured), whatever `n`.
    pub fn rebuild(&mut self, n: usize, measured: impl IntoIterator<Item = (usize, K, i64)>) {
        self.clear();
        let mut xs = Vec::new();
        let mut at = 0usize;
        for (i, key, h) in measured {
            debug_assert!(i >= at && i < n, "by place, each once, in the rows");
            if i > at { xs.push(self.alloc(None, 0, (i - at) as u32)); }
            let x = self.alloc(Some(key.clone()), h, 1);
            let was = self.at.insert(key, x);
            debug_assert!(was.is_none(), "a key twice");
            xs.push(x);
            at = i + 1;
        }
        if n > at { xs.push(self.alloc(None, 0, (n - at) as u32)); }
        self.root = self.build(&xs);
    }

    /// Row `i` measured: `key`, `h` tall (`i` a row). A row measured of
    /// `key` elsewhere is estimated from now: a key has one row.
    pub fn set(&mut self, i: usize, key: K, h: i64) {
        debug_assert!(i < self.len());
        if let Some((x, _)) = self.piece_at(i) && self.nodes[x as usize].key.as_ref() == Some(&key) {
            return self.set_height(x, h);
        }
        if let Some(&y) = self.at.get(&key) { self.forget_node(y); }
        let (a, b) = self.split(self.root, i as u32);
        let (m, c) = self.split(b, 1);
        if let Some(old) = self.nodes[m as usize].key.take() { self.at.remove(&old); }
        let node = &mut self.nodes[m as usize];
        node.key = Some(key.clone());
        node.h = h;
        self.pull(m);
        self.at.insert(key, m);
        self.root = self.join(a, m, c);
        self.orphan_root();
    }

    /// `key`'s measured row is `h` tall now; whether it has one.
    pub fn set_measured(&mut self, key: &K, h: i64) -> bool {
        let Some(&x) = self.at.get(key) else { return false };
        self.set_height(x, h);
        true
    }

    /// Apply a layout pass in order. Return unmeasured keys with their
    /// heights in the input buffer so the caller can locate new rows.
    /// Already measured keys share the walk back to the root. The key
    /// index still takes O(log measured) per lookup.
    #[must_use]
    pub fn set_measured_batch(&mut self, mut heights: Vec<(K, i64)>) -> Vec<(K, i64)> {
        if let [(key, h)] = heights.as_slice() {
            if self.set_measured(key, *h) { heights.clear(); }
            return heights;
        }
        // Keep the summaries current even if key comparison panics.
        struct Flush<'a, K: Ord + Clone>(&'a mut Measured<K>);
        impl<K: Ord + Clone> Drop for Flush<'_, K> {
            fn drop(&mut self) { self.0.repair(self.0.root); }
        }
        let batch = Flush(self);
        heights.retain(|(key, h)| {
            let tree = &mut *batch.0;
            let Some(mut x) = tree.at.get(key).copied() else { return true };
            if tree.nodes[x as usize].h == *h { return false; }
            tree.nodes[x as usize].h = *h;
            while x != NIL && !tree.nodes[x as usize].dirty {
                tree.nodes[x as usize].dirty = true;
                x = tree.nodes[x as usize].p;
            }
            false
        });
        heights
    }

    /// Changed pieces may be at different depths. Postorder over marked
    /// paths repairs each shared ancestor once, children before parent.
    fn repair(&mut self, x: u32) {
        if x == NIL || !self.nodes[x as usize].dirty { return; }
        let (l, r) = self.children(x);
        self.repair(l);
        self.repair(r);
        self.nodes[x as usize].dirty = false;
        self.refresh_sum(x);
    }

    /// `key`'s row estimated again (its height forgotten); its height.
    pub fn forget(&mut self, key: &K) -> Option<i64> {
        let &x = self.at.get(key)?;
        let h = self.nodes[x as usize].h;
        self.forget_node(x);
        Some(h)
    }

    /// A row before row `i` (last for `len`): measured, as `key` `h` tall,
    /// or estimated.
    pub fn insert(&mut self, i: usize, row: Option<(K, i64)>) {
        let i = i.min(self.len());
        match row {
            None => self.insert_estimated(i, 1),
            Some((key, h)) => {
                if let Some(&y) = self.at.get(&key) { self.forget_node(y); }
                let x = self.alloc(Some(key.clone()), h, 1);
                self.at.insert(key, x);
                let (a, b) = self.split(self.root, i as u32);
                self.root = self.join(a, x, b);
                self.orphan_root();
            }
        }
    }

    /// `k` estimated rows before row `i`: a run next to it grows, else
    /// one piece more.
    pub fn insert_estimated(&mut self, i: usize, k: usize) {
        if k == 0 { return; }
        let i = i.min(self.len());
        let near = self.piece_at(i).filter(|&(x, _)| self.nodes[x as usize].key.is_none())
            .or_else(|| i.checked_sub(1).and_then(|j| self.piece_at(j)).filter(|&(x, _)| self.nodes[x as usize].key.is_none()));
        if let Some((x, _)) = near {
            self.nodes[x as usize].c += k as u32;
            self.pull_up(x);
            return;
        }
        let x = self.alloc(None, 0, k as u32);
        let (a, b) = self.split(self.root, i as u32);
        self.root = self.join(a, x, b);
        self.orphan_root();
    }

    /// Takes row `i` out: its key and height if it was measured.
    pub fn remove(&mut self, i: usize) -> Option<(K, i64)> {
        let (x, _) = self.piece_at(i)?;
        if self.nodes[x as usize].key.is_none() && self.nodes[x as usize].c > 1 {
            self.nodes[x as usize].c -= 1;
            self.pull_up(x);
            return None;
        }
        self.splice(i, 1, 0).pop()
    }

    /// Rows `i..i + out` taken out and `est` estimated rows put in their
    /// place: O(log pieces) and the measured rows taken out, returned
    /// (key, height) in order.
    pub fn splice(&mut self, i: usize, out: usize, est: usize) -> Vec<(K, i64)> {
        let i = i.min(self.len());
        let (a, b) = self.split(self.root, i as u32);
        let (m, c) = self.split(b, out as u32);
        let mut gone = Vec::new();
        self.free_tree(m, &mut gone);
        let x = if est > 0 { self.alloc(None, 0, est as u32) } else { NIL };
        self.root = if x == NIL { self.merge(a, c) } else { self.join(a, x, c) };
        self.orphan_root();
        gone
    }

    /// Where `key`'s measured row is, from 0.
    pub fn index_of(&self, key: &K) -> Option<usize> { self.at.get(key).map(|&x| self.place(x) as usize) }

    /// `key`'s measured row's top: the heights of the rows before it.
    pub fn top_of(&self, key: &K) -> Option<i64> { self.index_of(key).map(|i| self.top_at(i)) }

    /// The key of row `i`, if it is measured.
    pub fn key_at(&self, i: usize) -> Option<&K> {
        let (x, _) = self.piece_at(i)?;
        self.nodes[x as usize].key.as_ref()
    }

    /// Row `i`'s height (the estimate, if not measured).
    pub fn height_at(&self, i: usize) -> Option<i64> { self.piece_at(i).map(|(x, _)| self.row_h(x)) }

    /// Row `i`'s top (the total for `i >= len`).
    pub fn top_at(&self, i: usize) -> i64 {
        if i >= self.len() { return self.total(); }
        let (mut x, mut i, mut top) = (self.root, i as u32, 0i64);
        loop {
            let n = &self.nodes[x as usize];
            let ls = self.size(n.l);
            if i < ls { x = n.l; continue; }
            if i < ls + n.c { return top + self.sum(n.l) + (i - ls) as i64 * self.row_h(x); }
            top += self.sum(n.l) + self.own(x);
            i -= ls + n.c;
            x = n.r;
        }
    }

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
    /// A row's height in piece `x`.
    fn row_h(&self, x: u32) -> i64 { let n = &self.nodes[x as usize]; if n.key.is_some() { n.h } else { self.est } }
    /// Piece `x`'s height.
    fn own(&self, x: u32) -> i64 { self.row_h(x) * self.nodes[x as usize].c as i64 }

    fn alloc(&mut self, key: Option<K>, h: i64, c: u32) -> u32 {
        let measured = key.is_some();
        let node = Node { key, h, c, n: c, e: if measured { 0 } else { c }, sum: if measured { h } else { 0 }, depth: 1, dirty: false, l: NIL, r: NIL, p: NIL };
        match self.free.pop() {
            Some(x) => { self.nodes[x as usize] = node; x }
            None => { self.nodes.push(node); (self.nodes.len() - 1) as u32 }
        }
    }

    /// Frees `x`'s subtree, pushing its measured rows to `gone` in order.
    fn free_tree(&mut self, x: u32, gone: &mut Vec<(K, i64)>) {
        if x == NIL { return; }
        let (l, r) = (self.nodes[x as usize].l, self.nodes[x as usize].r);
        self.free_tree(l, gone);
        if let Some(key) = self.nodes[x as usize].key.take() {
            self.at.remove(&key);
            gone.push((key, self.nodes[x as usize].h));
        }
        self.free.push(x);
        self.free_tree(r, gone);
    }

    fn set_height(&mut self, mut x: u32, h: i64) {
        let old = self.nodes[x as usize].h;
        if old == h { return; }
        self.nodes[x as usize].h = h;
        // Structure and estimated counts are unchanged. A single path
        // needs neither sibling reads nor pending marks.
        while x != NIL {
            let node = &mut self.nodes[x as usize];
            node.sum = node.sum - old + h;
            x = node.p;
        }
    }

    fn refresh_sum(&mut self, x: u32) {
        let node = &self.nodes[x as usize];
        let own = if node.key.is_some() { node.h } else { 0 };
        self.nodes[x as usize].sum = self.raw(node.l) + self.raw(node.r) + own;
    }

    /// Measured row `x` estimated again (it stays a piece of its own).
    fn forget_node(&mut self, x: u32) {
        if let Some(key) = self.nodes[x as usize].key.take() { self.at.remove(&key); }
        self.pull_up(x);
    }

    fn pull(&mut self, x: u32) {
        let (l, r) = (self.nodes[x as usize].l, self.nodes[x as usize].r);
        let own = &self.nodes[x as usize];
        let (c, measured) = (own.c, own.key.is_some());
        let n = self.size(l) + self.size(r) + c;
        self.refresh_sum(x);
        let e = self.estimated(l) + self.estimated(r) + if measured { 0 } else { c };
        let depth = 1 + self.depth(l).max(self.depth(r));
        let node = &mut self.nodes[x as usize];
        node.depth = depth;
        node.n = n;
        node.e = e;
        if l != NIL { self.nodes[l as usize].p = x; }
        if r != NIL { self.nodes[r as usize].p = x; }
    }

    fn pull_up(&mut self, mut x: u32) {
        while x != NIL {
            self.pull(x);
            x = self.nodes[x as usize].p;
        }
    }

    fn orphan_root(&mut self) { if self.root != NIL { self.nodes[self.root as usize].p = NIL; } }

    fn depth(&self, x: u32) -> u8 { if x == NIL { 0 } else { self.nodes[x as usize].depth } }

    fn children(&self, x: u32) -> (u32, u32) {
        let node = &self.nodes[x as usize];
        (node.l, node.r)
    }

    /// Reuse an existing piece as a root. The caller attaches the result
    /// to its parent or clears its parent link at the end of the edit.
    fn branch(&mut self, l: u32, x: u32, r: u32) -> u32 {
        self.nodes[x as usize].l = l;
        self.nodes[x as usize].r = r;
        self.pull(x);
        x
    }

    /// One child grew or shrank by one. Rotate toward the taller side,
    /// using a double rotation if its inner subtree is taller.
    fn balance(&mut self, l: u32, x: u32, r: u32) -> u32 {
        debug_assert!(self.depth(l).abs_diff(self.depth(r)) <= 2);
        if self.depth(l) > self.depth(r) + 1 {
            let (a, b) = self.children(l);
            if self.depth(a) >= self.depth(b) {
                let right = self.branch(b, x, r);
                return self.branch(a, l, right);
            }
            let (bl, br) = self.children(b);
            let left = self.branch(a, l, bl);
            let right = self.branch(br, x, r);
            return self.branch(left, b, right);
        }
        if self.depth(r) > self.depth(l) + 1 {
            let (a, b) = self.children(r);
            if self.depth(b) >= self.depth(a) {
                let left = self.branch(l, x, a);
                return self.branch(left, r, b);
            }
            let (al, ar) = self.children(a);
            let left = self.branch(l, x, al);
            let right = self.branch(ar, r, b);
            return self.branch(left, a, right);
        }
        self.branch(l, x, r)
    }

    /// Concatenate l, one piece x, and r. Descend the taller spine until
    /// x can bridge the two trees, then rebalance on the way back.
    fn join(&mut self, l: u32, x: u32, r: u32) -> u32 {
        if self.depth(l) > self.depth(r) + 1 {
            let (a, b) = self.children(l);
            let right = self.join(b, x, r);
            self.balance(a, l, right)
        } else if self.depth(r) > self.depth(l) + 1 {
            let (a, b) = self.children(r);
            let left = self.join(l, x, a);
            self.balance(left, r, b)
        } else {
            self.branch(l, x, r)
        }
    }

    /// Return the first k rows and the rest. Only a cut inside an
    /// estimated run needs another node. Neither side needs parent links
    /// at its root until the edit's final join.
    fn split(&mut self, x: u32, k: u32) -> (u32, u32) {
        if k == 0 { return (NIL, x); }
        if k >= self.size(x) { return (x, NIL); }
        let (l, r) = self.children(x);
        let ls = self.size(l);
        let c = self.nodes[x as usize].c;
        if k <= ls {
            let (a, b) = self.split(l, k);
            (a, self.join(b, x, r))
        } else if k >= ls + c {
            let (a, b) = self.split(r, k - ls - c);
            (self.join(l, x, a), b)
        } else {
            let keep = k - ls;
            self.nodes[x as usize].c = keep;
            let y = self.alloc(None, 0, c - keep);
            (self.join(l, x, NIL), self.join(NIL, y, r))
        }
    }

    fn take_first(&mut self, x: u32) -> (u32, u32) {
        let (l, r) = self.children(x);
        if l == NIL { return (x, r); }
        let (first, rest) = self.take_first(l);
        (first, self.balance(rest, x, r))
    }

    fn merge(&mut self, a: u32, b: u32) -> u32 {
        if a == NIL { return b; }
        if b == NIL { return a; }
        let (x, rest) = self.take_first(b);
        self.join(a, x, rest)
    }

    fn build(&mut self, xs: &[u32]) -> u32 {
        if xs.is_empty() { return NIL; }
        let mid = xs.len() / 2;
        let left = self.build(&xs[..mid]);
        let right = self.build(&xs[mid + 1..]);
        self.branch(left, xs[mid], right)
    }

    /// Where piece `x`'s first row is, from 0.
    fn place(&self, mut x: u32) -> u32 {
        let mut i = self.size(self.nodes[x as usize].l);
        loop {
            let p = self.nodes[x as usize].p;
            if p == NIL { return i; }
            if self.nodes[p as usize].r == x { i += self.size(self.nodes[p as usize].l) + self.nodes[p as usize].c; }
            x = p;
        }
    }

    /// The piece holding row `i`, and where in it.
    fn piece_at(&self, i: usize) -> Option<(u32, u32)> {
        if i >= self.len() { return None; }
        let (mut x, mut i) = (self.root, i as u32);
        loop {
            let n = &self.nodes[x as usize];
            let ls = self.size(n.l);
            if i < ls { x = n.l; }
            else if i < ls + n.c { return Some((x, i - ls)); }
            else { i -= ls + n.c; x = n.r; }
        }
    }

    /// The first row whose end `holds` (rising: once it holds it holds
    /// for every later row); `len` when none.
    fn first_end(&self, holds: impl Fn(i64) -> bool) -> usize {
        let (mut x, mut base, mut before) = (self.root, 0i64, 0u32);
        while x != NIL {
            let n = &self.nodes[x as usize];
            let left_end = base + self.sum(n.l);
            if n.l != NIL && holds(left_end) { x = n.l; continue; }
            let h = self.row_h(x);
            if holds(left_end + h * n.c as i64) {
                // The first of the piece's rows whose end holds.
                let (mut lo, mut hi) = (0u32, n.c - 1);
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    if holds(left_end + h * (mid as i64 + 1)) { hi = mid; } else { lo = mid + 1; }
                }
                return (before + self.size(n.l) + lo) as usize;
            }
            base = left_end + h * n.c as i64;
            before += self.size(n.l) + n.c;
            x = n.r;
        }
        self.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row of the model: measured (key, height) or estimated.
    type Row = Option<(u32, i64)>;

    fn tops(rows: &[Row], est: i64) -> Vec<i64> {
        let mut t = Vec::with_capacity(rows.len() + 1);
        let mut at = 0;
        t.push(0);
        for r in rows { at += r.map_or(est, |(_, h)| h); t.push(at); }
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

    fn check_tree(m: &Measured<u32>, x: u32, parent: u32) -> (u8, usize) {
        if x == NIL { return (0, 0); }
        let node = &m.nodes[x as usize];
        assert_eq!(node.p, parent);
        assert!(!node.dirty);
        let (l, nl) = check_tree(m, node.l, x);
        let (r, nr) = check_tree(m, node.r, x);
        assert!(l.abs_diff(r) <= 1);
        assert_eq!(node.depth, 1 + l.max(r));
        (node.depth, 1 + nl + nr)
    }

    fn check(m: &Measured<u32>, model: &[Row], next: &mut impl FnMut() -> u64) {
        assert_eq!(check_tree(m, m.root, NIL).1, m.pieces());
        let est = m.estimate();
        assert_eq!(m.len(), model.len());
        let t = tops(model, est);
        assert_eq!(m.total(), t[model.len()]);
        assert_eq!(m.measured_len(), model.iter().flatten().count());
        for (i, r) in model.iter().enumerate() {
            assert_eq!(m.top_at(i), t[i], "top of {i}");
            assert_eq!(m.height_at(i), Some(r.map_or(est, |(_, h)| h)));
            assert_eq!(m.key_at(i), r.as_ref().map(|(k, _)| k));
            if let Some((k, h)) = r {
                assert_eq!(m.index_of(k), Some(i));
                assert_eq!(m.measured(k), Some(*h));
                assert_eq!(m.top_of(k), Some(t[i]));
            }
        }
        for _ in 0..8 {
            let lo = (next() % (t[model.len()] as u64 + 20)) as i64 - 10;
            let hi = lo + (next() % 60) as i64;
            assert_eq!(m.meeting(lo, hi), window(&t, lo, hi), "lo {lo} hi {hi} tops {t:?}");
        }
        let measured: Vec<i64> = model.iter().flatten().map(|(_, h)| *h).collect();
        assert_eq!(m.mean(), (!measured.is_empty()).then(|| measured.iter().sum::<i64>() / measured.len() as i64));
    }

    #[test]
    fn follows_a_plain_list() {
        let mut m = Measured::new();
        let mut model: Vec<Row> = Vec::new();
        let mut seed = 7u64;
        let mut next = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        m.set_estimate(5);
        for step in 0..6000 {
            let len = model.len();
            match next() % 9 {
                0 | 1 => {
                    let i = (next() as usize) % (len + 1);
                    let row = (next() % 2 == 0).then(|| ((next() % 300) as u32, (next() % 5) as i64 * 7));
                    if let Some((k, _)) = row && let Some(j) = model.iter().position(|r| r.is_some_and(|(x, _)| x == k)) { model[j] = None; }
                    model.insert(i, row);
                    m.insert(i, row);
                }
                2 => if len > 0 {
                    let i = (next() as usize) % len;
                    assert_eq!(m.remove(i), model.remove(i));
                },
                3 | 4 => if len > 0 {
                    let i = (next() as usize) % len;
                    let (k, h) = ((next() % 300) as u32, (next() % 9) as i64 * 3);
                    if let Some(j) = model.iter().position(|r| r.is_some_and(|(x, _)| x == k)) && j != i { model[j] = None; }
                    model[i] = Some((k, h));
                    m.set(i, k, h);
                },
                5 => {
                    let i = (next() as usize) % (len + 1);
                    let out = (next() as usize) % (len - i + 1).min(12);
                    let est = (next() as usize) % 6;
                    let gone: Vec<(u32, i64)> = model.splice(i..i + out, core::iter::repeat_n(None, est)).flatten().collect();
                    assert_eq!(m.splice(i, out, est), gone);
                }
                6 => {
                    let i = (next() as usize) % (len + 1);
                    let k = (next() as usize) % 4;
                    model.splice(i..i, core::iter::repeat_n(None, k));
                    m.insert_estimated(i, k);
                }
                7 => if len > 0 && let j = (next() as usize) % len && let Some((k, h)) = model[j] {
                    model[j] = None;
                    assert_eq!(m.forget(&k), Some(h));
                },
                _ => { let e = (next() % 6) as i64 * 4; m.set_estimate(e); }
            }
            if step % 5 == 0 { check(&m, &model, &mut next); }
        }
    }

    #[test]
    fn height_batches_and_ordered_splices_keep_the_tree_balanced() {
        let mut m = Measured::new();
        m.set_estimate(3);
        for i in 0..4096 {
            m.insert(i, Some((i as u32, 1)));
        }
        check_tree(&m, m.root, NIL);
        let mut heights: Vec<_> = (0..4096).rev().map(|i| (i, i as i64)).collect();
        heights.extend([(4096, 12), (18, 42), (4097, 13), (18, 24)]);
        assert_eq!(m.set_measured_batch(heights), [(4096, 12), (4097, 13)]);
        assert_eq!(m.total(), 4095 * 4096 / 2 + 6);
        assert_eq!(m.top_of(&19), Some(18 * 19 / 2 + 6));
        for _ in 0..120 {
            assert_eq!(m.splice(6, 15, 0).len(), 15);
            check_tree(&m, m.root, NIL);
        }
        m.insert_estimated(100, 1_000_000);
        m.set(500_000, 5000, 10);
        assert!(m.set_measured_batch(alloc::vec![(5000, 20), (0, 1)]).is_empty());
        assert_eq!(m.index_of(&5000), Some(500_000));
        assert_eq!(m.height_at(500_000), Some(20));
        assert_eq!(check_tree(&m, m.root, NIL).1, m.pieces());
    }

    #[test]
    fn whole_areas_at_once() {
        let mut m = Measured::<u32>::new();
        m.set_estimate(24);
        m.reset(1_000_000);
        assert_eq!((m.len(), m.total(), m.pieces()), (1_000_000, 24_000_000, 1));
        assert_eq!(m.meeting(24 * 500, 24 * 510), (500, 510));
        m.set(500, 7, 48);
        m.set(501, 8, 12);
        assert_eq!((m.pieces(), m.top_at(502), m.mean()), (4, 24 * 500 + 60, Some(30)));
        m.set_estimate(30);
        assert_eq!(m.total(), 999_998 * 30 + 60);
        // Rows 400..600 filtered out, 10 put in: the measured ones go.
        assert_eq!(m.splice(400, 200, 10), alloc::vec![(7, 48), (8, 12)]);
        assert_eq!((m.len(), m.measured_len(), m.mean()), (999_810, 0, None));
        m.rebuild(50, [(3, 1, 10), (4, 2, 20), (49, 3, 30)]);
        assert_eq!((m.len(), m.pieces(), m.index_of(&3), m.top_at(5)), (50, 5, Some(49), 3 * 30 + 30));
    }
}
