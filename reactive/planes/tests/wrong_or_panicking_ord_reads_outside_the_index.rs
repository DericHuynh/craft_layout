//! The key index (`src/sorted.rs`) trusts the key type: an `Ord` that is
//! not a total order (a float wrapper treating NaN as equal to everything,
//! which is safe code), or a `Clone` that panics while a block of keys is
//! split, has a lookup read past the end of a block (`get_unchecked`):
//! undefined behaviour; a build with debug assertions aborts.
use craft_planes::root;
use std::cell::Cell;
use std::cmp::Ordering;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// NaN "equal" to every number, as `partial_cmp().unwrap_or(Equal)` makes it.
#[derive(Clone, Copy, Debug)]
struct F(f64);
impl Ord for F { fn cmp(&self, o: &Self) -> Ordering { self.0.partial_cmp(&o.0).unwrap_or(Ordering::Equal) } }
impl PartialOrd for F { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }
impl PartialEq for F { fn eq(&self, o: &Self) -> bool { self.0 == o.0 } }
impl Eq for F {}

#[test]
fn an_order_with_a_nan_stays_in_bounds() {
    root(|cx| {
        let rows = cx.keyed::<F, u32>();
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        for n in 0..20_000u32 {
            let k = if next() % 8 == 0 { f64::NAN } else { (next() % 2_000) as f64 };
            match next() % 4 { 0 => { cx.remove(rows, &F(k)); } 1 => { cx.get(rows, &F(k)); } _ => cx.insert(rows, F(k), n) }
        }
    });
}

thread_local!(static FUSE: Cell<u32> = const { Cell::new(0) });
#[derive(PartialEq, Eq, PartialOrd, Ord, Debug)]
struct K(u32);
impl Clone for K {
    fn clone(&self) -> K {
        let n = FUSE.get();
        if n == 1 { FUSE.set(0); panic!("clone") }
        FUSE.set(n.saturating_sub(1));
        K(self.0)
    }
}

/// A clone panicking at any point of an insert: the insert is as if it had
/// not been, or done; every other entry is found.
#[test]
fn a_clone_that_panics_leaves_the_index_whole() {
    for fuse in 1..8 {
        root(|cx| {
            let rows = cx.keyed::<K, u32>();
            // Even keys: the 129th, among them, splits their block.
            for k in 0..128 { cx.insert(rows, K(k * 2), k * 2); }
            FUSE.set(fuse);
            let _ = catch_unwind(AssertUnwindSafe(|| cx.insert(rows, K(41), 41)));
            FUSE.set(0);
            for k in 0..128 { assert_eq!(cx.get(rows, &K(k * 2)), Some(&(k * 2)), "fuse {fuse}, key {}", k * 2); }
            assert!(cx.get(rows, &K(41)).is_none_or(|v| *v == 41));
            cx.insert(rows, K(43), 43);
            assert!(cx.get(rows, &K(41)).is_none_or(|v| *v == 41), "another key's value");
            assert_eq!(cx.get(rows, &K(300)), None);
        });
    }
}

/// The last key of a block removed, its clone panicking.
#[test]
fn a_clone_that_panics_in_a_removal_leaves_the_index_whole() {
    root(|cx| {
        let rows = cx.keyed::<K, u32>();
        for k in 0..200 { cx.insert(rows, K(k), k); }
        for k in 0..200 { cx.remove(rows, &K(k)); }
        for round in 0..400u32 {
            FUSE.set(1 + round % 5);
            let _ = catch_unwind(AssertUnwindSafe(|| cx.insert(rows, K(1_000 + round), round)));
            FUSE.set(0);
            for k in (0..200).step_by(7) { assert_eq!(cx.get(rows, &K(k)), None); }
        }
    });
}
