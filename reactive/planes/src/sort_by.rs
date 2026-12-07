//! A B-tree sorted by a comparator it owns: what `sort_by` keeps its
//! items in.
//!
//! `BTreeMap` orders keys through `Ord`, which cannot be handed a
//! comparator, so each key points at the comparator. The pointer is safe
//! by this type's interface (as `split_at_mut` is by its signature):
//! - the comparator is boxed, so its address never changes, whatever moves
//!   the `SortedBy`;
//! - keys are made only here, each pointing at this map's own box, and
//!   none leaves (`items` hands out the item's key, never a `ByCmp`);
//! - the map is declared before the box, so it drops first (and dropping
//!   or clearing a `BTreeMap` compares nothing anyway).
//!
//! A comparator that panics or is not a total order leaves the map's order
//! garbled, never memory unsafe (the standard library's guarantee).

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use core::cmp::Ordering;

/// An item and its key, ordered by the comparator `cmp` points at, ties by
/// key.
struct ByCmp<I, K, C> { item: I, key: K, cmp: *const C }

impl<I, K: Ord, C: Fn(&I, &I) -> Ordering> Ord for ByCmp<I, K, C> {
    fn cmp(&self, o: &Self) -> Ordering {
        // SAFETY: every `ByCmp` is made by a `SortedBy` pointing at its own
        // boxed comparator, and compared only by that `SortedBy`'s map,
        // which drops before the box (see the module).
        let compare = unsafe { &*self.cmp };
        compare(&self.item, &o.item).then_with(|| self.key.cmp(&o.key))
    }
}
impl<I, K: Ord, C: Fn(&I, &I) -> Ordering> PartialOrd for ByCmp<I, K, C> { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }
impl<I, K: Ord, C: Fn(&I, &I) -> Ordering> PartialEq for ByCmp<I, K, C> { fn eq(&self, o: &Self) -> bool { self.cmp(o) == Ordering::Equal } }
impl<I, K: Ord, C: Fn(&I, &I) -> Ordering> Eq for ByCmp<I, K, C> {}

/// Items with their keys and values, sorted by `compare` on the items,
/// ties by key.
pub struct SortedBy<I, K, C, T> {
    // Declared first: dropped before the comparator.
    map: BTreeMap<ByCmp<I, K, C>, T>,
    // Boxed: its address stays while the `SortedBy` moves.
    compare: Box<C>,
}

// SAFETY: the keys' pointers point into `compare`'s box, which moves with
// the map (a move of the `SortedBy` moves neither the box nor what is in
// it); nothing else holds them. Sending it sends items, keys, values and
// the comparator: each `Send`.
unsafe impl<I: Send, K: Send, C: Send, T: Send> Send for SortedBy<I, K, C, T> {}

impl<I, K: Ord, C: Fn(&I, &I) -> Ordering, T> SortedBy<I, K, C, T> {
    /// Empty, sorted by `compare`.
    pub fn new(compare: C) -> Self { SortedBy { map: BTreeMap::new(), compare: Box::new(compare) } }
    fn at(&self, item: I, key: K) -> ByCmp<I, K, C> { ByCmp { item, key, cmp: &*self.compare } }
    /// Adds `item` (its key `key`) with `t`.
    pub fn insert(&mut self, item: I, key: K, t: T) { let k = self.at(item, key); self.map.insert(k, t); }
    /// Takes off `item` (its key `key`).
    pub fn remove(&mut self, item: I, key: K) -> Option<T> { let k = self.at(item, key); self.map.remove(&k) }
    /// Takes off everything.
    pub fn clear(&mut self) { self.map.clear() }
    /// How many.
    pub fn len(&self) -> usize { self.map.len() }
    /// The keys and values, in order.
    pub fn items(&self) -> impl DoubleEndedIterator<Item = (&K, &T)> { self.map.iter().map(|(b, t)| (&b.key, t)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    fn keys<C: Fn(&i32, &i32) -> Ordering>(m: &SortedBy<i32, u32, C, ()>) -> Vec<u32> { m.items().map(|(k, _)| *k).collect() }

    /// Moved around (into a box, out, into a vector) it keeps sorting by
    /// its own comparator, captured state included.
    #[test]
    fn sorts_after_moves() {
        let by = alloc::vec![3i32, 1, 2];
        let mut m = SortedBy::new(move |a: &i32, b: &i32| by[*a as usize % 3].cmp(&by[*b as usize % 3]));
        for (i, k) in [(0, 10u32), (1, 11), (2, 12), (3, 13)] { m.insert(i, k, ()); }
        let m = Box::new(m);
        let mut v = alloc::vec![*m];
        let mut m = v.pop().unwrap();
        assert_eq!(keys(&m), [11, 12, 10, 13]);
        assert_eq!(m.remove(0, 10), Some(()));
        assert_eq!(m.remove(0, 10), None);
        m.insert(5, 9, ());
        // Item 5 ties item 2 (both by 2): key 9 first.
        assert_eq!(keys(&m), [11, 9, 12, 13]);
        m.clear();
        assert_eq!(m.len(), 0);
    }

    /// A comparator that panics leaves the map droppable.
    #[test]
    #[cfg(feature = "std")]
    fn a_panicking_comparator_is_safe() {
        let mut m = SortedBy::new(|a: &i32, b: &i32| if *a == 99 || *b == 99 { panic!("99") } else { a.cmp(b) });
        for i in 0..20 { m.insert(i, i as u32, alloc::string::String::from("x")); }
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| m.insert(99, 99, alloc::string::String::new())));
        assert!(r.is_err());
        assert_eq!(m.len(), 20);
        drop(m);
    }

    /// Sent to another thread with its keys.
    #[test]
    #[cfg(feature = "std")]
    fn moves_to_another_thread() {
        let mut m = SortedBy::new(|a: &i32, b: &i32| b.cmp(a));
        for i in 0..50 { m.insert(i, i as u32, ()); }
        let m = std::thread::spawn(move || { let mut m = m; m.remove(3, 3); m }).join().unwrap();
        assert_eq!(keys(&m)[..3], [49, 48, 47]);
        assert_eq!(m.len(), 49);
    }
}
