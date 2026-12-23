//! A user's `Clone` or `PartialEq` that panics once (caught) while a change
//! is noted leaves a consumer wrong for good: the entry or the set stays
//! marked as noted, with nothing noted.
use craft_planes::root;
use std::cell::Cell;
use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};

thread_local! { static CLONE: Cell<bool> = const { Cell::new(false) }; static EQ: Cell<u32> = const { Cell::new(0) }; }
#[derive(Debug, PartialOrd, Eq, Ord)]
struct V(u32);
impl Clone for V { fn clone(&self) -> V { if CLONE.replace(false) { panic!("clone") } V(self.0) } }
impl PartialEq for V { fn eq(&self, o: &V) -> bool { let n = EQ.get(); EQ.set(n.saturating_sub(1)); if n == 1 { panic!("eq") } self.0 == o.0 } }

/// A sink clones an entry's old value as it is written.
#[test]
fn a_sum_hears_of_an_entry_again() {
    root(|cx| {
        let rows = cx.keyed::<u32, V>();
        for k in 0..3 { cx.insert(rows, k, V(1)); }
        let sum = rows.incremental_iter().map(|_, _, v| v.0).sum(cx);
        assert_eq!(cx[sum], 3);
        CLONE.set(true);
        assert!(catch_unwind(AssertUnwindSafe(|| cx.insert(rows, 0, V(10)))).is_err());
        assert_eq!(cx.get(rows, &0).unwrap().0, 1, "not written");
        cx.insert(rows, 0, V(20));
        cx.insert(rows, 1, V(5));
        assert_eq!(cx[sum], 26);
        cx.insert(rows, 0, V(1));
        assert_eq!(cx[sum], 7);
    });
}

/// `members` compares the set with the one it had, once: any of the
/// comparisons may be the one that panics.
#[test]
fn members_hear_of_a_set_again() {
    for fuse in 1..12 {
        root(|cx| {
            let set = cx.input(2u32);
            let m = cx.members(move |cx| (0..2).chain((cx[set] == 5).then_some(3)).map(V).collect::<BTreeSet<V>>());
            let asks: Vec<_> = [0, 3].map(|k| cx.derive(move |cx| m.is(cx, &V(k)))).into();
            assert_eq!((cx[asks[0]], cx[asks[1]]), (true, false));
            cx[set] = 5;
            // Any read settles the family.
            EQ.set(fuse);
            let _ = catch_unwind(AssertUnwindSafe(|| cx[asks[1]]));
            EQ.set(0);
            assert_eq!((cx[asks[0]], cx[asks[1]]), (true, true), "comparison {fuse}");
        });
    }
}

#[test]
fn which_hears_of_a_choice_again() {
    for fuse in 1..12 {
        root(|cx| {
            let choice = cx.input(0u32);
            let w = cx.which(move |cx| V(cx[choice]));
            let asks: Vec<_> = (0..2u32).map(|k| cx.derive(move |cx| w.is(cx, &V(k)))).collect();
            assert_eq!((cx[asks[0]], cx[asks[1]]), (true, false));
            cx[choice] = 1;
            EQ.set(fuse);
            let _ = catch_unwind(AssertUnwindSafe(|| cx[asks[1]]));
            EQ.set(0);
            assert_eq!((cx[asks[0]], cx[asks[1]]), (false, true), "comparison {fuse}");
        });
    }
}
