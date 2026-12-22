//! A value whose `Drop` panics while the graph replaces it is dropped twice
//! (undefined behaviour): `Cx::insert`, a projection's write,
//! `Cx::forget`, a family member's reuse and a state cell all drop a slot's
//! value while the slot is still marked as holding it.
use craft_planes::{Cx, Draft, root};
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};

thread_local! {
    static ARMED: Cell<bool> = const { Cell::new(false) };
    static LIVE: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    static TWICE: Cell<u32> = const { Cell::new(0) };
    static NEXT: Cell<u32> = const { Cell::new(0) };
}
/// Knows whether it was dropped; panics in its first drop when armed.
#[derive(Debug)]
struct V { n: u32, id: u32 }
impl V { fn new(n: u32) -> V { let id = NEXT.get(); NEXT.set(id + 1); LIVE.with_borrow_mut(|l| l.push(id)); V { n, id } } }
impl Default for V { fn default() -> V { V::new(0) } }
impl PartialEq for V { fn eq(&self, o: &V) -> bool { self.n == o.n } }
impl Clone for V { fn clone(&self) -> V { V::new(self.n) } }
impl Drop for V {
    fn drop(&mut self) {
        if !LIVE.with_borrow_mut(|l| { let at = l.iter().position(|i| *i == self.id); at.map(|at| l.swap_remove(at)).is_some() }) { TWICE.set(TWICE.get() + 1); return; }
        if ARMED.replace(false) { panic!("drop") }
    }
}
fn armed(f: impl FnOnce()) { ARMED.set(true); assert!(catch_unwind(AssertUnwindSafe(f)).is_err(), "a value was dropped"); ARMED.set(false); }

#[test]
fn an_entry_replaced() {
    root(|cx| {
        let rows = cx.keyed::<u32, V>();
        cx.insert(rows, 1, V::new(1));
        armed(|| cx.insert(rows, 1, V::new(2)));
        assert!(cx.get(rows, &1).is_none_or(|v| LIVE.with_borrow(|l| l.contains(&v.id))), "the entry reads a dropped value");
        cx.insert(rows, 1, V::new(3));
        assert_eq!(cx.get(rows, &1).unwrap().n, 3);
    });
    assert_eq!(TWICE.get(), 0, "dropped twice");
}

#[test]
fn a_projection_entry_replaced() {
    root(|cx| {
        let n = cx.input(1u32);
        let p = cx.project(move |cx, out: &mut Draft<'_, u32, V, _, _>| { let n = cx[n]; if n == 9 { out.remove(&1) } else { out.insert(1, V::new(n)) } });
        assert_eq!(cx.get(p, &1).unwrap().n, 1);
        cx[n] = 2;
        armed(|| { cx.get(p, &1); });
        assert_eq!(cx.get(p, &1).unwrap().n, 2);
        cx[n] = 9;
        armed(|| { cx.get(p, &1); });
        assert!(cx.get(p, &1).is_none());
    });
    assert_eq!(TWICE.get(), 0, "dropped twice");
}

#[test]
fn a_member_forgotten_or_reused() {
    root(|cx| {
        let f = cx.family(|_: &Cx, k: &u32| V::new(*k));
        cx.at(f, &1);
        armed(|| { cx.forget(f, &1); });
        assert_eq!(cx.at(f, &1).n, 1);
        assert_eq!(cx.at(f, &2).n, 2);
    });
    assert_eq!(TWICE.get(), 0, "dropped twice");
}

/// `State` cells sit packed: a value taken out with its bit still set, the
/// cells after it in the block read each other's values.
#[test]
fn a_state_cell_back_at_its_default() {
    root(|cx| {
        let cells: Vec<_> = (0..4).map(|_| cx.state::<V>()).collect();
        for (i, c) in cells.iter().enumerate() { cx.set(*c, V::new(i as u32 + 1)); }
        // Its default, dropped after the value: the value's drop panics.
        ARMED.set(true);
        let _ = catch_unwind(AssertUnwindSafe(|| cx.set(cells[1], V::new(0))));
        ARMED.set(false);
        let got: Vec<u32> = cells.iter().map(|c| cx[*c].n).collect();
        assert_eq!((got[0], got[2], got[3]), (1, 3, 4), "cells not written");
    });
    assert_eq!(TWICE.get(), 0, "dropped twice");
}

/// A key whose drop panics as it takes a place in the index: the slot it
/// was to have, not made, went to the next key (two keys, one value), and a
/// family's member read memory never written.
mod keys {
    use super::{AssertUnwindSafe, Cell, Cx, catch_unwind, root};
    thread_local!(static FUSE: Cell<u32> = const { Cell::new(0) });
    #[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Debug)]
    struct K(u32);
    impl Drop for K { fn drop(&mut self) { let n = FUSE.get(); FUSE.set(n.saturating_sub(1)); if n == 1 && !std::thread::panicking() { panic!("drop") } } }

    #[test]
    fn a_collection_key() {
        for fuse in 1..6 {
            root(|cx| {
                let rows = cx.keyed::<K, u32>();
                for k in 0..3 { cx.insert(rows, K(k), k); }
                FUSE.set(fuse);
                let _ = catch_unwind(AssertUnwindSafe(|| cx.insert(rows, K(10), 10)));
                FUSE.set(0);
                cx.insert(rows, K(11), 11);
                assert!(cx.get(rows, &K(10)).is_none_or(|v| *v == 10), "drop {fuse}: {:?}", cx.get(rows, &K(10)));
            });
        }
    }

    #[test]
    fn a_family_key() {
        for fuse in 1..6 {
            root(|cx| {
                let f = cx.family(|_: &Cx, k: &K| k.0);
                for k in 0..3 { cx.at(f, &K(k)); }
                FUSE.set(fuse);
                let _ = catch_unwind(AssertUnwindSafe(|| *cx.at(f, &K(10))));
                FUSE.set(0);
                assert_eq!(*cx.at(f, &K(11)), 11);
                assert_eq!(*cx.at(f, &K(10)), 10, "drop {fuse}");
            });
        }
    }
}
