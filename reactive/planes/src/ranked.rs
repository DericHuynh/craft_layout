//! A sorted set that knows where each item stands: an order kept per
//! changed entry (a selection's, a group's) that a windowed list asks
//! "which key is row `i`" and "which row is key `k`" without a pass over
//! it.
//!
//! Sorted blocks of at most `BLOCK` items, every item of one before every
//! item of the next, and a Fenwick tree over the blocks' lengths: a
//! lookup finds its block by halving over the blocks' last items, its
//! place in the block the same way, and the items before the block from
//! the Fenwick tree. An item's rank, the item at a rank, an insert and a
//! removal are each O(log n + BLOCK); a block that splits or empties
//! counts the blocks again (O(n / BLOCK), once in `BLOCK / 2` inserts at
//! most).

use alloc::vec::Vec;

/// Items a block, at most.
#[cfg(not(kani))]
const BLOCK: usize = 128;
#[cfg(kani)]
const BLOCK: usize = 4;

/// Items in order, each with its rank.
#[derive(Clone, Debug)]
pub struct Ranked<T> {
    blocks: Vec<Vec<T>>,
    /// Fenwick tree over the blocks' lengths, from 1.
    counts: Vec<usize>,
    len: usize,
}

impl<T> Default for Ranked<T> {
    fn default() -> Self { Ranked { blocks: Vec::new(), counts: alloc::vec![0], len: 0 } }
}

impl<T: Ord> Ranked<T> {
    pub fn new() -> Self { Self::default() }

    /// From items already sorted, with no repeats: O(n).
    pub fn from_sorted(items: impl IntoIterator<Item = T>) -> Self {
        let mut blocks: Vec<Vec<T>> = Vec::new();
        let fill = BLOCK * 3 / 4;
        let mut block = Vec::with_capacity(BLOCK);
        let mut len = 0;
        for t in items {
            debug_assert!(block.last().or_else(|| blocks.last().and_then(|b: &Vec<T>| b.last())).is_none_or(|l| *l < t), "sorted, no repeats");
            block.push(t);
            len += 1;
            if block.len() == fill { blocks.push(core::mem::replace(&mut block, Vec::with_capacity(BLOCK))); }
        }
        if !block.is_empty() { blocks.push(block); }
        let mut r = Ranked { blocks, counts: Vec::new(), len };
        r.count();
        r
    }

    pub fn len(&self) -> usize { self.len }
    pub fn is_empty(&self) -> bool { self.len == 0 }

    /// Whether it holds `t`.
    pub fn contains(&self, t: &T) -> bool { self.rank_of(t).is_some() }

    /// Puts `t` in; whether it was not there.
    pub fn insert(&mut self, t: T) -> bool {
        if self.blocks.is_empty() {
            self.blocks.push(alloc::vec![t]);
            self.len = 1;
            self.count();
            return true;
        }
        let b = self.block_of(&t).min(self.blocks.len() - 1);
        let Err(p) = self.blocks[b].binary_search(&t) else { return false };
        self.blocks[b].insert(p, t);
        self.len += 1;
        if self.blocks[b].len() > BLOCK {
            let rest = self.blocks[b].split_off(BLOCK / 2);
            self.blocks.insert(b + 1, rest);
            self.count();
        } else {
            self.add(b, 1);
        }
        true
    }

    /// Takes `t` out; whether it was there.
    pub fn remove(&mut self, t: &T) -> bool {
        let b = self.block_of(t);
        if b == self.blocks.len() { return false; }
        let Ok(p) = self.blocks[b].binary_search(t) else { return false };
        self.blocks[b].remove(p);
        self.len -= 1;
        let n = self.blocks[b].len();
        if n == 0 {
            self.blocks.remove(b);
            self.count();
        } else if n < BLOCK / 4 && b + 1 < self.blocks.len() && n + self.blocks[b + 1].len() <= BLOCK {
            let next = self.blocks.remove(b + 1);
            self.blocks[b].extend(next);
            self.count();
        } else {
            self.sub(b, 1);
        }
        true
    }

    /// How many items come before `t`, if it is there.
    pub fn rank_of(&self, t: &T) -> Option<usize> {
        let b = self.block_of(t);
        if b == self.blocks.len() { return None; }
        self.blocks[b].binary_search(t).ok().map(|p| self.before(b) + p)
    }

    /// How many items come before `t`, whether it is there or not.
    pub fn rank_before(&self, t: &T) -> usize {
        let b = self.block_of(t);
        if b == self.blocks.len() { return self.len; }
        self.before(b) + self.blocks[b].partition_point(|x| x < t)
    }

    /// The item of rank `i`.
    pub fn nth(&self, i: usize) -> Option<&T> {
        let (b, p) = self.find(i)?;
        Some(&self.blocks[b][p])
    }

    /// Every item, in order.
    pub fn iter(&self) -> impl Iterator<Item = &T> + '_ { self.blocks.iter().flatten() }

    /// The items from rank `i` on, in order.
    pub fn iter_from(&self, i: usize) -> impl Iterator<Item = &T> + '_ {
        let (b, p) = self.find(i).unwrap_or((self.blocks.len(), 0));
        self.blocks.get(b).into_iter().flat_map(move |x| x[p..].iter()).chain(self.blocks.iter().skip(b + 1).flatten())
    }

    /// The first block whose last item is at or after `t` (the block count
    /// when none is).
    fn block_of(&self, t: &T) -> usize { self.blocks.partition_point(|b| b.last().is_some_and(|l| l < t)) }

    /// The items in the blocks before block `b`.
    fn before(&self, b: usize) -> usize {
        let (mut i, mut s) = (b, 0);
        while i > 0 { s += self.counts[i]; i &= i - 1; }
        s
    }

    /// The block and the place in it of rank `i`.
    fn find(&self, i: usize) -> Option<(usize, usize)> {
        if i >= self.len { return None; }
        let n = self.blocks.len();
        let (mut at, mut rest) = (0, i);
        let mut step = n.next_power_of_two();
        while step > 0 {
            let next = at + step;
            if next <= n && self.counts[next] <= rest { at = next; rest -= self.counts[next]; }
            step >>= 1;
        }
        Some((at, rest))
    }

    fn add(&mut self, b: usize, d: usize) {
        let mut i = b + 1;
        while i < self.counts.len() { self.counts[i] += d; i += i & i.wrapping_neg(); }
    }

    fn sub(&mut self, b: usize, d: usize) {
        let mut i = b + 1;
        while i < self.counts.len() { self.counts[i] -= d; i += i & i.wrapping_neg(); }
    }

    /// The Fenwick tree over the blocks, built again: O(blocks).
    fn count(&mut self) {
        let n = self.blocks.len();
        self.counts.clear();
        self.counts.resize(n + 1, 0);
        for b in 0..n {
            let i = b + 1;
            self.counts[i] += self.blocks[b].len();
            let up = i + (i & i.wrapping_neg());
            if up <= n { let c = self.counts[i]; self.counts[up] += c; }
        }
    }
}

impl<T: Ord> FromIterator<T> for Ranked<T> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> Self {
        let mut v: Vec<T> = items.into_iter().collect();
        v.sort();
        v.dedup();
        Self::from_sorted(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::collections::BTreeSet;

    #[test]
    fn follows_a_btree_set() {
        let mut seed = 5u64;
        let mut next = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        let mut r = Ranked::new();
        let mut model = BTreeSet::new();
        for step in 0..30_000 {
            let k = (next() % 2000) as u32;
            match next() % 5 {
                0..=2 => assert_eq!(r.insert(k), model.insert(k)),
                _ => assert_eq!(r.remove(&k), model.remove(&k)),
            }
            assert_eq!(r.len(), model.len());
            if step % 997 == 0 || step < 300 {
                let v: Vec<u32> = model.iter().copied().collect();
                assert_eq!(r.iter().copied().collect::<Vec<_>>(), v);
                for (i, k) in v.iter().enumerate() {
                    assert_eq!(r.rank_of(k), Some(i));
                    assert_eq!(r.nth(i), Some(k));
                }
                assert_eq!(r.nth(v.len()), None);
                for _ in 0..20 {
                    let k = (next() % 2100) as u32;
                    assert_eq!(r.rank_before(&k), v.partition_point(|x| *x < k));
                    if !model.contains(&k) { assert_eq!(r.rank_of(&k), None); }
                }
                let i = (next() as usize) % (v.len() + 1);
                assert_eq!(r.iter_from(i).copied().collect::<Vec<_>>(), v[i..]);
            }
        }
        let built: Ranked<u32> = model.iter().copied().collect();
        assert_eq!(built.iter().collect::<Vec<_>>(), r.iter().collect::<Vec<_>>());
        assert_eq!(built.rank_of(model.iter().nth(model.len() / 2).unwrap()), Some(model.len() / 2));
    }
}
