//! Sum trees: a child sequence measured in a monoid (`docs/history/FRAMEWORK.md` §5.3).
//!
//! A B+ tree over item ids, in order, each with a summary in a monoid
//! (`Summary`). Every internal entry keeps its subtree's summary and item
//! count, so changing, inserting or removing one item costs O(log n), and
//! so do the prefix of the first `i` items and a seek by a monotone
//! predicate over prefixes. An item is found from its id through `leaf_of`.
//!
//! The summary of a node is the fold of its items in order, whatever the
//! tree's shape (`attribute_grammar::fold_splits`): so the operation must be
//! associative on its machine values (integers, maxima), which is why
//! additive layout quantities enter it in exact units (§7).

#[allow(unused_imports)]
use alloc::vec::Vec;

/// A monoid: `ZERO` and an associative `add`, in sequence order (`a.add(b)`
/// is `a` then `b`; it need not commute).
pub(crate) trait Summary: Copy {
    const ZERO: Self;
    fn add(self, other: Self) -> Self;
}

/// Entries per node.
const CAP: usize = 16;
/// A node with fewer entries merges with a neighbor when they fit together.
const LOW: usize = CAP / 4;
const NONE: u32 = u32::MAX;

#[derive(Clone)]
struct Node<S> {
    parent: u32,
    leaf: bool,
    len: usize,
    /// Item ids (leaf) or child nodes (internal).
    keys: [u32; CAP],
    /// Each entry's summary: its item's, or its child's subtree's.
    sums: [S; CAP],
    /// Each entry's item count: 1, or its child's subtree's.
    counts: [u32; CAP],
}

impl<S: Summary> Node<S> {
    fn new(leaf: bool) -> Self {
        Node { parent: NONE, leaf, len: 0, keys: [NONE; CAP], sums: [S::ZERO; CAP], counts: [0; CAP] }
    }

    fn total(&self) -> S {
        let mut total = S::ZERO;
        for i in 0..self.len { total = total.add(self.sums[i]); }
        total
    }

    fn count(&self) -> u32 {
        self.counts[..self.len].iter().sum()
    }

    fn position(&self, key: u32) -> usize {
        self.keys[..self.len].iter().position(|&k| k == key).expect("a child is listed by its parent")
    }

    fn insert(&mut self, at: usize, key: u32, sum: S, count: u32) {
        debug_assert!(self.len < CAP && at <= self.len);
        self.keys.copy_within(at..self.len, at + 1);
        self.sums.copy_within(at..self.len, at + 1);
        self.counts.copy_within(at..self.len, at + 1);
        self.keys[at] = key;
        self.sums[at] = sum;
        self.counts[at] = count;
        self.len += 1;
    }

    fn remove(&mut self, at: usize) {
        self.keys.copy_within(at + 1..self.len, at);
        self.sums.copy_within(at + 1..self.len, at);
        self.counts.copy_within(at + 1..self.len, at);
        self.len -= 1;
    }
}

/// A sequence of item ids, each measured in `S`.
#[derive(Clone)]
pub(crate) struct SumTree<S> {
    nodes: Vec<Node<S>>,
    free: Vec<u32>,
    root: u32,
    /// The leaf holding each id, or `NONE`.
    leaf_of: Vec<u32>,
}

impl<S: Summary> Default for SumTree<S> {
    fn default() -> Self { Self::new() }
}

impl<S: Summary> SumTree<S> {
    pub(crate) fn new() -> Self {
        SumTree { nodes: alloc::vec![Node::new(true)], free: Vec::new(), root: 0, leaf_of: Vec::new() }
    }

    /// How many items.
    pub(crate) fn len(&self) -> usize { self.nodes[self.root as usize].count() as usize }

    /// The fold of every item's summary, in order.
    pub(crate) fn total(&self) -> S { self.nodes[self.root as usize].total() }

    pub(crate) fn contains(&self, id: u32) -> bool {
        self.leaf_of.get(id as usize).is_some_and(|&leaf| leaf != NONE)
    }

    fn alloc(&mut self, node: Node<S>) -> u32 {
        match self.free.pop() {
            Some(i) => { self.nodes[i as usize] = node; i }
            None => { self.nodes.push(node); (self.nodes.len() - 1) as u32 }
        }
    }

    fn adopt(&mut self, node: u32, at: usize) {
        let n = &self.nodes[node as usize];
        let key = n.keys[at];
        if n.leaf {
            if self.leaf_of.len() <= key as usize { self.leaf_of.resize(key as usize + 1, NONE); }
            self.leaf_of[key as usize] = node;
        } else {
            self.nodes[key as usize].parent = node;
        }
    }

    /// Bring the entries above `node` up to date, to the root.
    fn refresh(&mut self, mut node: u32) {
        loop {
            let parent = self.nodes[node as usize].parent;
            if parent == NONE { return; }
            let (sum, count) = { let n = &self.nodes[node as usize]; (n.total(), n.count()) };
            let p = &mut self.nodes[parent as usize];
            let at = p.position(node);
            p.sums[at] = sum;
            p.counts[at] = count;
            node = parent;
        }
    }

    /// Insert `id` with summary `sum` so that it becomes item `index`.
    pub(crate) fn insert(&mut self, index: usize, id: u32, sum: S) {
        debug_assert!(index <= self.len() && !self.contains(id));
        let mut node = self.root;
        let mut index = index as u32;
        while !self.nodes[node as usize].leaf {
            let n = &self.nodes[node as usize];
            let mut at = n.len - 1;
            for i in 0..n.len {
                if index <= n.counts[i] { at = i; break; }
                index -= n.counts[i];
            }
            node = n.keys[at];
        }
        self.insert_entry(node, index as usize, id, sum, 1);
    }

    /// Insert an entry into `node`, splitting it first when full, and bring
    /// the summaries above up to date.
    fn insert_entry(&mut self, node: u32, at: usize, key: u32, sum: S, count: u32) {
        if self.nodes[node as usize].len < CAP {
            self.nodes[node as usize].insert(at, key, sum, count);
            self.adopt(node, at);
            self.refresh(node);
            return;
        }
        // Split: the upper half moves to a new right sibling.
        let leaf = self.nodes[node as usize].leaf;
        let mut right = Node::new(leaf);
        let half = CAP / 2;
        {
            let n = &self.nodes[node as usize];
            right.len = CAP - half;
            right.keys[..right.len].copy_from_slice(&n.keys[half..CAP]);
            right.sums[..right.len].copy_from_slice(&n.sums[half..CAP]);
            right.counts[..right.len].copy_from_slice(&n.counts[half..CAP]);
        }
        self.nodes[node as usize].len = half;
        let right = self.alloc(right);
        for i in 0..self.nodes[right as usize].len { self.adopt(right, i); }
        if at <= half {
            self.nodes[node as usize].insert(at, key, sum, count);
            self.adopt(node, at);
        } else {
            self.nodes[right as usize].insert(at - half, key, sum, count);
            self.adopt(right, at - half);
        }
        let parent = self.nodes[node as usize].parent;
        let (right_sum, right_count) = { let r = &self.nodes[right as usize]; (r.total(), r.count()) };
        if parent == NONE {
            // A new root above the two halves.
            let mut root = Node::new(false);
            let (left_sum, left_count) = { let l = &self.nodes[node as usize]; (l.total(), l.count()) };
            root.insert(0, node, left_sum, left_count);
            root.insert(1, right, right_sum, right_count);
            let root = self.alloc(root);
            self.nodes[node as usize].parent = root;
            self.nodes[right as usize].parent = root;
            self.root = root;
        } else {
            let after = self.nodes[parent as usize].position(node) + 1;
            self.refresh(node);
            self.insert_entry(parent, after, right, right_sum, right_count);
        }
    }

    /// Remove `id`; returns whether it was there.
    pub(crate) fn remove(&mut self, id: u32) -> bool {
        if !self.contains(id) { return false; }
        let leaf = self.leaf_of[id as usize];
        self.leaf_of[id as usize] = NONE;
        let at = self.nodes[leaf as usize].position(id);
        self.nodes[leaf as usize].remove(at);
        self.shrink(leaf);
        true
    }

    /// After `node` lost an entry: drop it if empty, merge it with a
    /// neighbor if both fit in one, and keep the root above one child.
    fn shrink(&mut self, node: u32) {
        let parent = self.nodes[node as usize].parent;
        if parent == NONE {
            // The root: an internal root with one child gives way to it.
            let n = &self.nodes[node as usize];
            if !n.leaf && n.len == 1 {
                let child = n.keys[0];
                self.nodes[child as usize].parent = NONE;
                self.root = child;
                self.free.push(node);
            }
            return;
        }
        let len = self.nodes[node as usize].len;
        if len == 0 {
            let at = self.nodes[parent as usize].position(node);
            self.nodes[parent as usize].remove(at);
            self.free.push(node);
            self.shrink(parent);
            return;
        }
        if len < LOW {
            let p = &self.nodes[parent as usize];
            let at = p.position(node);
            // Merge into the left neighbor, or take the right one in.
            let (left, right) = if at > 0 { (p.keys[at - 1], node) } else if at + 1 < p.len { (node, p.keys[at + 1]) } else { (node, NONE) };
            if right != NONE && self.nodes[left as usize].len + self.nodes[right as usize].len <= CAP {
                let moved = self.nodes[right as usize].clone();
                let start = self.nodes[left as usize].len;
                {
                    let l = &mut self.nodes[left as usize];
                    l.keys[start..start + moved.len].copy_from_slice(&moved.keys[..moved.len]);
                    l.sums[start..start + moved.len].copy_from_slice(&moved.sums[..moved.len]);
                    l.counts[start..start + moved.len].copy_from_slice(&moved.counts[..moved.len]);
                    l.len += moved.len;
                }
                for i in start..start + moved.len { self.adopt(left, i); }
                let right_at = self.nodes[parent as usize].position(right);
                self.nodes[parent as usize].remove(right_at);
                self.free.push(right);
                self.refresh(left);
                self.shrink(parent);
                return;
            }
        }
        self.refresh(node);
    }

    /// Change `id`'s summary.
    pub(crate) fn update(&mut self, id: u32, sum: S) {
        let leaf = self.leaf_of[id as usize];
        let at = self.nodes[leaf as usize].position(id);
        self.nodes[leaf as usize].sums[at] = sum;
        self.refresh(leaf);
    }

    /// `id`'s summary.
    pub(crate) fn get(&self, id: u32) -> Option<S> {
        if !self.contains(id) { return None; }
        let leaf = &self.nodes[self.leaf_of[id as usize] as usize];
        Some(leaf.sums[leaf.position(id)])
    }

    /// `id`'s position in the sequence.
    pub(crate) fn index_of(&self, id: u32) -> Option<usize> {
        if !self.contains(id) { return None; }
        let mut node = self.leaf_of[id as usize];
        let mut index = self.nodes[node as usize].position(id) as u32;
        loop {
            let parent = self.nodes[node as usize].parent;
            if parent == NONE { return Some(index as usize); }
            let p = &self.nodes[parent as usize];
            let at = p.position(node);
            index += p.counts[..at].iter().sum::<u32>();
            node = parent;
        }
    }

    /// The fold of the first `index` items' summaries.
    pub(crate) fn prefix(&self, index: usize) -> S {
        let mut acc = S::ZERO;
        let mut node = self.root;
        let mut left = index as u32;
        loop {
            let n = &self.nodes[node as usize];
            if n.leaf {
                for i in 0..(left as usize).min(n.len) { acc = acc.add(n.sums[i]); }
                return acc;
            }
            let mut next = NONE;
            for i in 0..n.len {
                if left < n.counts[i] { next = n.keys[i]; break; }
                acc = acc.add(n.sums[i]);
                left -= n.counts[i];
            }
            if next == NONE { return acc; }
            node = next;
        }
    }

    /// The first item whose prefix through it satisfies `reached` (which must
    /// stay true once true along the sequence), and that prefix before it:
    /// a scroll offset to its row, a point to the child under it.
    pub(crate) fn seek(&self, reached: impl Fn(S) -> bool) -> Option<(usize, S)> {
        let mut acc = S::ZERO;
        let mut node = self.root;
        let mut index = 0u32;
        loop {
            let n = &self.nodes[node as usize];
            let mut next = NONE;
            for i in 0..n.len {
                let through = acc.add(n.sums[i]);
                if reached(through) {
                    if n.leaf { return Some((index as usize, acc)); }
                    next = n.keys[i];
                    break;
                }
                acc = through;
                index += n.counts[i];
            }
            if next == NONE { return None; }
            node = next;
        }
    }

    /// The id at `index`.
    pub(crate) fn id_at(&self, index: usize) -> Option<u32> {
        if index >= self.len() { return None; }
        let mut node = self.root;
        let mut left = index as u32;
        loop {
            let n = &self.nodes[node as usize];
            if n.leaf { return Some(n.keys[left as usize]); }
            let mut next = NONE;
            for i in 0..n.len {
                if left < n.counts[i] { next = n.keys[i]; break; }
                left -= n.counts[i];
            }
            if next == NONE { return None; }
            node = next;
        }
    }

    /// The ids in order.
    pub(crate) fn ids(&self) -> Vec<u32> {
        let mut out = Vec::with_capacity(self.len());
        self.collect(self.root, &mut out);
        out
    }

    fn collect(&self, node: u32, out: &mut Vec<u32>) {
        let n = &self.nodes[node as usize];
        for i in 0..n.len {
            if n.leaf { out.push(n.keys[i]); } else { self.collect(n.keys[i], out); }
        }
    }

    /// The tree's height (1 for a single leaf).
    #[cfg(test)]
    fn height(&self) -> usize {
        let mut h = 1;
        let mut node = self.root;
        while !self.nodes[node as usize].leaf { node = self.nodes[node as usize].keys[0]; h += 1; }
        h
    }

    /// Every invariant: parents, counts, summaries, `leaf_of`.
    #[cfg(test)]
    fn check(&self) where S: PartialEq + core::fmt::Debug {
        fn walk<S: Summary + PartialEq + core::fmt::Debug>(t: &SumTree<S>, node: u32) -> (S, u32) {
            let n = &t.nodes[node as usize];
            if node != t.root { assert!(n.len > 0, "no empty node below the root"); }
            let mut total = S::ZERO;
            let mut count = 0;
            for i in 0..n.len {
                let (s, c) = if n.leaf {
                    assert_eq!(t.leaf_of[n.keys[i] as usize], node);
                    (n.sums[i], 1)
                } else {
                    assert_eq!(t.nodes[n.keys[i] as usize].parent, node);
                    walk(t, n.keys[i])
                };
                assert_eq!(n.sums[i], s);
                assert_eq!(n.counts[i], c);
                total = total.add(s);
                count += c;
            }
            (total, count)
        }
        assert_eq!(self.nodes[self.root as usize].parent, NONE);
        walk(self, self.root);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Affine maps `x ↦ a·x + b` under composition (first, then second), in
    /// wrapping integers: associative and not commutative, so any loss of
    /// order shows; and a count, for seeking.
    #[derive(Clone, Copy, PartialEq, Debug)]
    struct Affine { a: u64, b: u64, n: u64 }

    impl Summary for Affine {
        const ZERO: Self = Affine { a: 1, b: 0, n: 0 };
        fn add(self, o: Self) -> Self {
            Affine { a: o.a.wrapping_mul(self.a), b: o.a.wrapping_mul(self.b).wrapping_add(o.b), n: self.n + o.n }
        }
    }

    fn item(id: u32) -> Affine { Affine { a: (id as u64).wrapping_mul(2) | 1, b: id as u64 * 7 + 3, n: 1 + id as u64 % 3 } }

    fn fold(items: &[(u32, Affine)]) -> Affine { items.iter().fold(Affine::ZERO, |acc, (_, s)| acc.add(*s)) }

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
        fn below(&mut self, n: usize) -> usize { (self.next() % n as u64) as usize }
    }

    #[test]
    fn random_edits_match_a_vector() {
        for seed in 1..=8u64 {
            let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
            let mut tree = SumTree::<Affine>::new();
            let mut model: Vec<(u32, Affine)> = Vec::new();
            let mut next = 0u32;
            for step in 0..4000 {
                match rng.below(10) {
                    0..=4 => {
                        let at = rng.below(model.len() + 1);
                        let s = item(next);
                        tree.insert(at, next, s);
                        model.insert(at, (next, s));
                        next += 1;
                    }
                    5..=7 if !model.is_empty() => {
                        let at = rng.below(model.len());
                        let (id, _) = model.remove(at);
                        assert!(tree.remove(id));
                    }
                    8 if !model.is_empty() => {
                        let at = rng.below(model.len());
                        let s = item(rng.next() as u32 % 1000);
                        model[at].1 = s;
                        tree.update(model[at].0, s);
                    }
                    _ => {
                        // Move: a remove and an insert.
                        if model.is_empty() { continue; }
                        let (id, s) = model.remove(rng.below(model.len()));
                        tree.remove(id);
                        let to = rng.below(model.len() + 1);
                        model.insert(to, (id, s));
                        tree.insert(to, id, s);
                    }
                }
                if step % 97 == 0 || step == 3999 {
                    tree.check();
                    assert_eq!(tree.len(), model.len());
                    assert_eq!(tree.total(), fold(&model), "seed {seed} step {step}");
                    assert_eq!(tree.ids(), model.iter().map(|(id, _)| *id).collect::<Vec<_>>());
                    for i in (0..=model.len()).step_by(7) {
                        assert_eq!(tree.prefix(i), fold(&model[..i]));
                    }
                    for (i, (id, s)) in model.iter().enumerate().step_by(5) {
                        assert_eq!(tree.index_of(*id), Some(i));
                        assert_eq!(tree.get(*id), Some(*s));
                    }
                    // Seek by the running count.
                    let total = fold(&model).n;
                    for target in (0..total).step_by(11) {
                        let want = model.iter().scan(0u64, |acc, (_, s)| { *acc += s.n; Some(*acc) }).position(|c| c > target);
                        let got = tree.seek(|s| s.n > target).map(|(i, _)| i);
                        assert_eq!(got, want);
                    }
                }
            }
        }
    }

    #[test]
    fn height_is_logarithmic() {
        let mut tree = SumTree::<Affine>::new();
        for id in 0..100_000u32 { tree.insert(id as usize, id, item(id)); }
        // CAP 16, half-full nodes after appends: base 8.
        assert!(tree.height() <= 7, "height {}", tree.height());
        for id in (0..100_000u32).step_by(2) { tree.remove(id); }
        tree.check();
        assert!(tree.height() <= 7);
        assert_eq!(tree.len(), 50_000);
    }
}
