//! `LineSet`: a set of line keys that is cheap to copy and to compare with
//! its own earlier copies, for `Members`.
//!
//! A `Members` family keeps the set it last settled to and compares the new
//! one with it. Each edit makes a new set; with a plain `BTreeSet` that is a
//! copy of every changed line. Here the set is a persistent treap: an
//! insert or removal copies one path (O(log n)), a copy shares everything,
//! and since each key's priority is a hash of the key, a set has one shape
//! whatever the history. So two versions are compared by walking down to
//! where they stop sharing nodes: O(changes · log n), not O(n).

use crate::intern::mix;
use alloc::rc::Rc;
use craft_planes::MemberSet;

struct Node { key: u64, size: usize, left: Tree, right: Tree }
type Tree = Option<Rc<Node>>;

/// A set of line keys (see the module docs).
#[derive(Clone, Default)]
pub struct LineSet { root: Tree }

#[inline]
fn priority(key: u64) -> u64 { mix(key ^ 0x2545_f491_4f6c_dd1d) }
#[inline]
fn size(t: &Tree) -> usize { t.as_ref().map_or(0, |n| n.size) }

fn node(key: u64, left: Tree, right: Tree) -> Tree {
    Some(Rc::new(Node { key, size: 1 + size(&left) + size(&right), left, right }))
}

/// The keys below `key` and those above it (`key` itself dropped).
fn split(t: &Tree, key: u64) -> (Tree, Tree) {
    match t {
        None => (None, None),
        Some(n) if n.key < key => { let (l, r) = split(&n.right, key); (node(n.key, n.left.clone(), l), r) }
        Some(n) if n.key > key => { let (l, r) = split(&n.left, key); (l, node(n.key, r, n.right.clone())) }
        Some(n) => (n.left.clone(), n.right.clone()),
    }
}

/// Every key of `a` below every key of `b`.
fn merge(a: Tree, b: Tree) -> Tree {
    match (a, b) {
        (None, t) | (t, None) => t,
        (Some(x), Some(y)) => {
            if priority(x.key) > priority(y.key) { node(x.key, x.left.clone(), merge(x.right.clone(), Some(y))) }
            else { node(y.key, merge(Some(x), y.left.clone()), y.right.clone()) }
        }
    }
}

fn insert(t: &Tree, key: u64) -> Tree {
    match t {
        Some(n) if priority(n.key) > priority(key) => {
            if key < n.key { node(n.key, insert(&n.left, key), n.right.clone()) } else { node(n.key, n.left.clone(), insert(&n.right, key)) }
        }
        _ => { let (l, r) = split(t, key); node(key, l, r) }
    }
}

fn remove(t: &Tree, key: u64) -> Tree {
    match t {
        None => None,
        Some(n) if key < n.key => node(n.key, remove(&n.left, key), n.right.clone()),
        Some(n) if key > n.key => node(n.key, n.left.clone(), remove(&n.right, key)),
        Some(n) => merge(n.left.clone(), n.right.clone()),
    }
}

/// Whether two trees hold the same keys: the same shape, so node by node,
/// shared nodes skipped.
fn same(a: &Tree, b: &Tree) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => Rc::ptr_eq(x, y) || (x.key == y.key && x.size == y.size && same(&x.left, &y.left) && same(&x.right, &y.right)),
        _ => false,
    }
}

impl LineSet {
    pub fn new() -> Self { Self::default() }
    pub fn len(&self) -> usize { size(&self.root) }
    pub fn is_empty(&self) -> bool { self.root.is_none() }

    pub fn contains(&self, key: u64) -> bool {
        let mut t = &self.root;
        while let Some(n) = t {
            if key == n.key { return true; }
            t = if key < n.key { &n.left } else { &n.right };
        }
        false
    }

    /// Adds `key`; whether it was new.
    pub fn insert(&mut self, key: u64) -> bool {
        if self.contains(key) { return false; }
        self.root = insert(&self.root, key);
        true
    }

    /// Takes `key` out; whether it was in.
    pub fn remove(&mut self, key: u64) -> bool {
        if !self.contains(key) { return false; }
        self.root = remove(&self.root, key);
        true
    }

    /// Adds or takes out `key`.
    pub fn set(&mut self, key: u64, on: bool) { if on { self.insert(key); } else { self.remove(key); } }

    /// The keys, ascending.
    pub fn iter(&self) -> Iter<'_> {
        let mut it = Iter { stack: alloc::vec::Vec::new() };
        it.descend(&self.root);
        it
    }
}

impl PartialEq for LineSet { fn eq(&self, other: &Self) -> bool { same(&self.root, &other.root) } }
impl Eq for LineSet {}

impl core::fmt::Debug for LineSet {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result { f.debug_set().entries(self.iter()).finish() }
}

impl FromIterator<u64> for LineSet {
    fn from_iter<I: IntoIterator<Item = u64>>(keys: I) -> Self {
        let mut s = LineSet::new();
        for k in keys { s.insert(k); }
        s
    }
}

/// The keys of a [`LineSet`], ascending.
pub struct Iter<'s> { stack: alloc::vec::Vec<&'s Node> }

impl<'s> Iter<'s> {
    fn descend(&mut self, mut t: &'s Tree) {
        while let Some(n) = t { self.stack.push(n); t = &n.left; }
    }
}

impl<'s> Iterator for Iter<'s> {
    type Item = &'s u64;
    fn next(&mut self) -> Option<&'s u64> {
        let n = self.stack.pop()?;
        self.descend(&n.right);
        Some(&n.key)
    }
}

impl MemberSet<u64> for LineSet {
    #[inline]
    fn has(&self, key: &u64) -> bool { self.contains(*key) }
    fn listed<'s>(&'s self) -> Option<(usize, impl Iterator<Item = &'s u64>)> where u64: 's { Some((self.len(), self.iter())) }
}
