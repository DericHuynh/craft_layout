//! A ranked set of sorted blocks. AVL rotations touch only the search path.
//! Subtree counts give both key-to-rank and rank-to-key lookup. Splitting or
//! removing a block never shifts unrelated blocks or rebuilds a directory.
use super::rank_step::{Step, step};
use alloc::{boxed::Box, vec::Vec};

#[cfg(not(kani))]
const BLOCK: usize = 128;
#[cfg(kani)]
const BLOCK: usize = 4;

type Link<T> = Option<Box<Node<T>>>;
#[derive(Clone, Debug)]
struct Node<T> {
    items: Vec<T>,
    left: Link<T>,
    right: Link<T>,
    count: usize,
    height: u8,
}

fn count<T>(n: &Link<T>) -> usize {
    n.as_ref().map_or(0, |n| n.count)
}
fn height<T>(n: &Link<T>) -> u8 {
    n.as_ref().map_or(0, |n| n.height)
}

impl<T> Node<T> {
    fn new(items: Vec<T>, left: Link<T>, right: Link<T>) -> Box<Self> {
        let mut n = Box::new(Self {
            items,
            left,
            right,
            count: 0,
            height: 0,
        });
        n.pull();
        n
    }
    fn pull(&mut self) {
        self.count = count(&self.left) + self.items.len() + count(&self.right);
        self.height = 1 + height(&self.left).max(height(&self.right));
    }
    fn rotate_left(root: &mut Link<T>) {
        let mut a = root.take().unwrap();
        let mut b = a.right.take().unwrap();
        a.right = b.left.take();
        a.pull();
        b.left = Some(a);
        b.pull();
        *root = Some(b);
    }
    fn rotate_right(root: &mut Link<T>) {
        let mut a = root.take().unwrap();
        let mut b = a.left.take().unwrap();
        a.left = b.right.take();
        a.pull();
        b.right = Some(a);
        b.pull();
        *root = Some(b);
    }
    fn balance(root: &mut Link<T>) {
        let n = root.as_mut().unwrap();
        if height(&n.left) > height(&n.right) + 1 {
            let l = n.left.as_ref().unwrap();
            if height(&l.left) < height(&l.right) {
                Self::rotate_left(&mut n.left);
            }
            Self::rotate_right(root);
        } else if height(&n.right) > height(&n.left) + 1 {
            let r = n.right.as_ref().unwrap();
            if height(&r.right) < height(&r.left) {
                Self::rotate_right(&mut n.right);
            }
            Self::rotate_left(root);
        } else {
            n.pull();
        }
    }
    fn prepend(root: &mut Link<T>, items: Vec<T>) {
        if let Some(n) = root {
            Self::prepend(&mut n.left, items);
            Self::balance(root);
        } else {
            *root = Some(Self::new(items, None, None));
        }
    }
    fn pop_first(root: &mut Link<T>) -> Vec<T> {
        let n = root.as_mut().unwrap();
        if n.left.is_none() {
            let mut first = root.take().unwrap();
            *root = first.right.take();
            return first.items;
        }
        let items = Self::pop_first(&mut n.left);
        Self::balance(root);
        items
    }
    fn build(blocks: &mut impl Iterator<Item = Vec<T>>, len: usize) -> Link<T> {
        if len == 0 {
            return None;
        }
        let left = Self::build(blocks, len / 2);
        let items = blocks.next().unwrap();
        let right = Self::build(blocks, len - len / 2 - 1);
        Some(Self::new(items, left, right))
    }
}
impl<T: Ord> Node<T> {
    fn insert(root: &mut Link<T>, item: T) -> bool {
        let Some(n) = root else {
            *root = Some(Self::new(alloc::vec![item], None, None));
            return true;
        };
        if n.left.is_some() && item < n.items[0] {
            let previous = height(&n.left);
            if !Self::insert(&mut n.left, item) {
                return false;
            }
            if previous == height(&n.left) {
                n.count += 1;
                return true;
            }
        } else if n.right.is_some() && item > *n.items.last().unwrap() {
            let previous = height(&n.right);
            if !Self::insert(&mut n.right, item) {
                return false;
            }
            if previous == height(&n.right) {
                n.count += 1;
                return true;
            }
        } else {
            let Err(pos) = n.items.binary_search(&item) else {
                return false;
            };
            n.items.insert(pos, item);
            if n.items.len() <= BLOCK {
                n.count += 1;
                return true;
            }
            Self::prepend(&mut n.right, n.items.split_off(BLOCK / 2));
        }
        Self::balance(root);
        true
    }
    fn remove(root: &mut Link<T>, item: &T) -> bool {
        let Some(n) = root else {
            return false;
        };
        if item < &n.items[0] {
            let previous = height(&n.left);
            if !Self::remove(&mut n.left, item) {
                return false;
            }
            if previous == height(&n.left) {
                n.count -= 1;
                return true;
            }
        } else if item > n.items.last().unwrap() {
            let previous = height(&n.right);
            if !Self::remove(&mut n.right, item) {
                return false;
            }
            if previous == height(&n.right) {
                n.count -= 1;
                return true;
            }
        } else {
            let Ok(pos) = n.items.binary_search(item) else {
                return false;
            };
            n.items.remove(pos);
            if n.items.len() < BLOCK / 4 && n.right.is_some() {
                // Combine small neighbors when possible. Otherwise keep
                // both blocks. The successor is leftmost in the right tree.
                let mut first = n.right.as_deref().unwrap();
                while let Some(next) = first.left.as_deref() {
                    first = next;
                }
                if n.items.len() + first.items.len() <= BLOCK {
                    n.items.extend(Self::pop_first(&mut n.right));
                }
            }
            if n.items.is_empty() {
                *root = n.left.take();
                return true;
            }
        }
        Self::balance(root);
        true
    }
}

/// Items in order, each with its rank.
#[derive(Clone, Debug)]
pub struct Ranked<T> {
    root: Link<T>,
}
impl<T> Default for Ranked<T> {
    fn default() -> Self {
        Self { root: None }
    }
}
impl<T: Ord> Ranked<T> {
    /// No items.
    pub fn new() -> Self {
        Self::default()
    }

    /// From items already sorted, with no repeats: O(n).
    pub fn from_sorted(items: impl IntoIterator<Item = T>) -> Self {
        let mut blocks: Vec<Vec<T>> = Vec::new();
        let mut block = Vec::with_capacity(BLOCK);
        for t in items {
            debug_assert!(
                block
                    .last()
                    .or_else(|| blocks.last().and_then(|b| b.last()))
                    .is_none_or(|l| *l < t),
                "sorted, no repeats"
            );
            block.push(t);
            if block.len() == BLOCK * 3 / 4 {
                blocks.push(core::mem::replace(&mut block, Vec::with_capacity(BLOCK)));
            }
        }
        if !block.is_empty() {
            blocks.push(block);
        }
        let n = blocks.len();
        Self {
            root: Node::build(&mut blocks.into_iter(), n),
        }
    }
    /// How many items there are.
    pub fn len(&self) -> usize {
        count(&self.root)
    }
    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.root.is_none()
    }
    /// Whether `t` is one of them.
    pub fn contains(&self, t: &T) -> bool {
        self.rank_of(t).is_some()
    }
    /// Insert once. Returns whether the item was absent.
    pub fn insert(&mut self, t: T) -> bool {
        Node::insert(&mut self.root, t)
    }
    /// Remove an item. Returns whether it was present.
    pub fn remove(&mut self, t: &T) -> bool {
        Node::remove(&mut self.root, t)
    }

    fn search(&self, t: &T) -> Result<usize, usize> {
        let mut node = self.root.as_deref();
        let mut base = 0;
        while let Some(n) = node {
            if t < &n.items[0] {
                node = n.left.as_deref();
                continue;
            }
            base += count(&n.left);
            if t <= n.items.last().unwrap() {
                return match n.items.binary_search(t) {
                    Ok(i) => Ok(base + i),
                    Err(i) => Err(base + i),
                };
            }
            base += n.items.len();
            node = n.right.as_deref();
        }
        Err(base)
    }
    /// How many come before `t`, if it is there: O(log n).
    pub fn rank_of(&self, t: &T) -> Option<usize> {
        self.search(t).ok()
    }
    /// How many come before `t`, there or not.
    pub fn rank_before(&self, t: &T) -> usize {
        self.search(t).unwrap_or_else(|i| i)
    }
    /// The item `i` others come before: O(log n).
    pub fn nth(&self, mut i: usize) -> Option<&T> {
        let mut node = self.root.as_deref();
        while let Some(n) = node {
            match step(i, count(&n.left), n.items.len()) {
                Step::Left => node = n.left.as_deref(),
                Step::Item(j) => return Some(&n.items[j]),
                Step::Right(j) => {
                    i = j;
                    node = n.right.as_deref();
                }
            }
        }
        None
    }
    /// The items in order.
    pub fn iter(&self) -> impl Iterator<Item = &T> + '_ {
        self.iter_from(0)
    }
    /// Seek once, then visit successive blocks in order.
    pub fn iter_from(&self, mut i: usize) -> impl Iterator<Item = &T> + '_ {
        let mut stack = Vec::new();
        let mut node = self.root.as_deref();
        while let Some(n) = node {
            match step(i, count(&n.left), n.items.len()) {
                Step::Left => {
                    stack.push(n);
                    node = n.left.as_deref();
                }
                Step::Item(j) => {
                    i = j;
                    stack.push(n);
                    break;
                }
                Step::Right(j) => {
                    i = j;
                    node = n.right.as_deref();
                }
            }
        }
        core::iter::from_fn(move || {
            let n = stack.pop()?;
            let mut next = n.right.as_deref();
            while let Some(r) = next {
                stack.push(r);
                next = r.left.as_deref();
            }
            Some(n.items[core::mem::take(&mut i)..].iter())
        })
        .flatten()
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

    fn validate(n: &Link<u32>) -> (usize, u8) {
        let Some(n) = n else { return (0, 0) };
        let (l, hl) = validate(&n.left);
        let (r, hr) = validate(&n.right);
        assert!((1..=BLOCK).contains(&n.items.len()));
        assert!(hl.abs_diff(hr) <= 1);
        assert_eq!(n.count, l + n.items.len() + r);
        assert_eq!(n.height, 1 + hl.max(hr));
        (n.count, n.height)
    }

    #[test]
    fn splits_and_merges_preserve_counts_and_prefixes() {
        let mut set = Ranked::from_sorted((0..16384).map(|i| i * 2));
        for i in (0..16384).rev() {
            assert!(set.insert(2 * i + 1));
        }
        assert!(set.iter().copied().eq(0..32768));
        validate(&set.root);
        for i in 0..16384 {
            assert!(set.remove(&i));
            assert!(set.remove(&(32767 - i)));
            if i % 37 == 0 {
                let n = 32766 - 2 * i;
                assert_eq!(validate(&set.root).0, n as usize);
                assert_eq!(set.rank_before(&(i + 1)), 0);
                assert_eq!(set.nth(n as usize), None);
                assert_eq!(set.iter_from(n as usize).count(), 0);
                assert_eq!(set.iter_from(usize::MAX).count(), 0);
                assert!(
                    set.iter_from((n / 2) as usize)
                        .copied()
                        .eq((i + 1 + n / 2)..(32767 - i))
                );
            }
        }
        assert!(set.is_empty());
    }

    #[test]
    fn follows_a_btree_set() {
        let mut seed = 5u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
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
                    if !model.contains(&k) {
                        assert_eq!(r.rank_of(&k), None);
                    }
                }
                let i = (next() as usize) % (v.len() + 1);
                assert_eq!(r.iter_from(i).copied().collect::<Vec<_>>(), v[i..]);
            }
        }
        let built: Ranked<u32> = model.iter().copied().collect();
        assert_eq!(
            built.iter().collect::<Vec<_>>(),
            r.iter().collect::<Vec<_>>()
        );
        assert_eq!(
            built.rank_of(model.iter().nth(model.len() / 2).unwrap()),
            Some(model.len() / 2)
        );
    }
}
