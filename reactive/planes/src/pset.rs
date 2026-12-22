//! `PersistentSet`: a set that is cheap to copy and to compare with its own
//! earlier copies, for a [`Members`](crate::Members) source that changes a
//! few keys at a time in a large set (a diff's changed lines, a parse's new
//! nodes, a large selection).
//!
//! A `Members` family keeps the set it last settled to and compares the
//! new one with it. With a plain `BTreeSet` each new version is a copy of
//! the whole set, and the comparison walks both. Here the set is a
//! persistent treap: an insert or removal copies one path (O(log n)), a
//! copy shares everything, and since each key's priority is a hash of the
//! key, a set has one shape whatever its history. So two versions are
//! compared by walking down to where they stop sharing nodes, and the keys
//! in one and not the other are found in O(changes · log n), not O(n)
//! ([`MemberSet::changes_since`]).

use crate::members::MemberSet;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::hash::{Hash, Hasher};

struct Node<K> { key: K, prio: u64, size: usize, left: Tree<K>, right: Tree<K> }
type Tree<K> = Option<Rc<Node<K>>>;

/// A set of keys (see the module docs).
pub struct PersistentSet<K> { root: Tree<K> }

impl<K> Clone for PersistentSet<K> { fn clone(&self) -> Self { PersistentSet { root: self.root.clone() } } }
impl<K> Default for PersistentSet<K> { fn default() -> Self { PersistentSet { root: None } } }

/// A key's priority: a hash, the same in every set and every run.
struct Mix(u64);
impl Hasher for Mix {
    fn finish(&self) -> u64 {
        let mut x = self.0 ^ 0x2545_f491_4f6c_dd1d;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ (x >> 31)
    }
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut w = [0u8; 8];
            w[..chunk.len()].copy_from_slice(chunk);
            self.write_u64(u64::from_le_bytes(w));
        }
    }
    fn write_u64(&mut self, x: u64) { self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x51_7cc1_b727_220a_95); }
    fn write_u32(&mut self, x: u32) { self.write_u64(x as u64) }
    fn write_usize(&mut self, x: usize) { self.write_u64(x as u64) }
}

fn priority<K: Hash>(key: &K) -> u64 {
    let mut h = Mix(0);
    key.hash(&mut h);
    h.finish()
}

#[inline]
fn size<K>(t: &Tree<K>) -> usize { t.as_ref().map_or(0, |n| n.size) }

/// Whether `a` goes above `b`: by priority, ties by key (a total order, so
/// a set's shape is one).
#[inline]
fn above<K: Ord>(a: (u64, &K), b: (u64, &K)) -> bool { a > b }

fn node<K: Clone>(key: K, prio: u64, left: Tree<K>, right: Tree<K>) -> Tree<K> {
    Some(Rc::new(Node { size: 1 + size(&left) + size(&right), key, prio, left, right }))
}

/// The keys below `key` and those above it (`key` itself dropped).
fn split<K: Ord + Clone>(t: &Tree<K>, key: &K) -> (Tree<K>, Tree<K>) {
    match t {
        None => (None, None),
        Some(n) if n.key < *key => { let (l, r) = split(&n.right, key); (node(n.key.clone(), n.prio, n.left.clone(), l), r) }
        Some(n) if n.key > *key => { let (l, r) = split(&n.left, key); (l, node(n.key.clone(), n.prio, r, n.right.clone())) }
        Some(n) => (n.left.clone(), n.right.clone()),
    }
}

/// Every key of `a` below every key of `b`.
fn merge<K: Ord + Clone>(a: Tree<K>, b: Tree<K>) -> Tree<K> {
    match (a, b) {
        (None, t) | (t, None) => t,
        (Some(x), Some(y)) => {
            if above((x.prio, &x.key), (y.prio, &y.key)) { node(x.key.clone(), x.prio, x.left.clone(), merge(x.right.clone(), Some(y))) }
            else { node(y.key.clone(), y.prio, merge(Some(x), y.left.clone()), y.right.clone()) }
        }
    }
}

fn insert<K: Ord + Clone>(t: &Tree<K>, key: K, prio: u64) -> Tree<K> {
    match t {
        Some(n) if above((n.prio, &n.key), (prio, &key)) => {
            if key < n.key { node(n.key.clone(), n.prio, insert(&n.left, key, prio), n.right.clone()) } else { node(n.key.clone(), n.prio, n.left.clone(), insert(&n.right, key, prio)) }
        }
        _ => { let (l, r) = split(t, &key); node(key, prio, l, r) }
    }
}

fn remove<K: Ord + Clone>(t: &Tree<K>, key: &K) -> Tree<K> {
    match t {
        None => None,
        Some(n) if *key < n.key => node(n.key.clone(), n.prio, remove(&n.left, key), n.right.clone()),
        Some(n) if *key > n.key => node(n.key.clone(), n.prio, n.left.clone(), remove(&n.right, key)),
        Some(n) => merge(n.left.clone(), n.right.clone()),
    }
}

/// Whether two trees hold the same keys: the same shape, so node by node,
/// shared nodes skipped.
fn same<K: PartialEq>(a: &Tree<K>, b: &Tree<K>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => Rc::ptr_eq(x, y) || (x.size == y.size && x.key == y.key && same(&x.left, &y.left) && same(&x.right, &y.right)),
        _ => false,
    }
}

fn each<K>(t: &Tree<K>, f: &mut dyn FnMut(&K)) {
    if let Some(n) = t { each(&n.left, f); f(&n.key); each(&n.right, f); }
}

/// Calls `f` with each key in exactly one of `a` and `b`. Both have the
/// shape their keys give, so where the roots differ, the root of higher
/// priority is not in the other tree (else it would be that tree's root);
/// the other tree is split at it and each side compared. Shared subtrees
/// are skipped whole.
fn differ<K: Ord + Clone>(a: &Tree<K>, b: &Tree<K>, f: &mut dyn FnMut(&K)) {
    match (a, b) {
        (None, None) => {}
        (t, None) | (None, t) => each(t, f),
        (Some(x), Some(y)) => {
            if Rc::ptr_eq(x, y) { return; }
            if x.key == y.key {
                differ(&x.left, &y.left, f);
                differ(&x.right, &y.right, f);
            } else if above((x.prio, &x.key), (y.prio, &y.key)) {
                f(&x.key);
                let (l, r) = split(b, &x.key);
                differ(&x.left, &l, f);
                differ(&x.right, &r, f);
            } else {
                f(&y.key);
                let (l, r) = split(a, &y.key);
                differ(&l, &y.left, f);
                differ(&r, &y.right, f);
            }
        }
    }
}

impl<K: Ord + Clone + Hash> PersistentSet<K> {
    /// An empty set.
    pub fn new() -> Self { Self::default() }
    /// How many keys it has.
    pub fn len(&self) -> usize { size(&self.root) }
    /// Whether it has none.
    pub fn is_empty(&self) -> bool { self.root.is_none() }

    /// Whether `key` is in it.
    pub fn contains(&self, key: &K) -> bool {
        let mut t = &self.root;
        while let Some(n) = t {
            if *key == n.key { return true; }
            t = if *key < n.key { &n.left } else { &n.right };
        }
        false
    }

    /// Adds `key`; whether it was new.
    pub fn insert(&mut self, key: K) -> bool {
        if self.contains(&key) { return false; }
        let prio = priority(&key);
        self.root = insert(&self.root, key, prio);
        true
    }

    /// Takes `key` out; whether it was in.
    pub fn remove(&mut self, key: &K) -> bool {
        if !self.contains(key) { return false; }
        self.root = remove(&self.root, key);
        true
    }

    /// Adds or takes out `key`.
    pub fn set(&mut self, key: K, on: bool) { if on { self.insert(key); } else { self.remove(&key); } }

    /// The keys, ascending.
    pub fn iter(&self) -> Iter<'_, K> {
        let mut it = Iter { stack: Vec::new() };
        it.descend(&self.root);
        it
    }

    /// Calls `f` with each key in exactly one of `self` and `other`:
    /// O(differences · log n) between versions of one set.
    pub fn difference_with(&self, other: &Self, mut f: impl FnMut(&K)) { differ(&self.root, &other.root, &mut f) }

    /// Whether the two share their whole tree (a copy, not changed since).
    pub fn ptr_eq(&self, other: &Self) -> bool {
        match (&self.root, &other.root) { (Some(a), Some(b)) => Rc::ptr_eq(a, b), (None, None) => true, _ => false }
    }
}

impl<K: PartialEq> PartialEq for PersistentSet<K> { fn eq(&self, other: &Self) -> bool { same(&self.root, &other.root) } }
impl<K: Eq> Eq for PersistentSet<K> {}

impl<K: Ord + Clone + Hash + core::fmt::Debug> core::fmt::Debug for PersistentSet<K> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result { f.debug_set().entries(self.iter()).finish() }
}

impl<K: Ord + Clone + Hash> FromIterator<K> for PersistentSet<K> {
    fn from_iter<I: IntoIterator<Item = K>>(keys: I) -> Self {
        let mut s = PersistentSet::new();
        for k in keys { s.insert(k); }
        s
    }
}

/// The keys of a [`PersistentSet`], ascending.
pub struct Iter<'s, K> { stack: Vec<&'s Node<K>> }

impl<'s, K> Iter<'s, K> {
    fn descend(&mut self, mut t: &'s Tree<K>) {
        while let Some(n) = t { self.stack.push(n); t = &n.left; }
    }
}

impl<'s, K> Iterator for Iter<'s, K> {
    type Item = &'s K;
    fn next(&mut self) -> Option<&'s K> {
        let n = self.stack.pop()?;
        self.descend(&n.right);
        Some(&n.key)
    }
}

impl<K: Ord + Clone + Hash> MemberSet<K> for PersistentSet<K> {
    #[inline]
    fn has(&self, key: &K) -> bool { self.contains(key) }
    fn listed<'s>(&'s self) -> Option<(usize, impl Iterator<Item = &'s K>)> where K: 's { Some((self.len(), self.iter())) }
    fn changes_since(&self, old: &Self, f: &mut dyn FnMut(&K)) -> bool {
        differ(&old.root, &self.root, f);
        true
    }
}
