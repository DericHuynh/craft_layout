//! What a panic cuts short in the engine itself.
#![cfg(feature = "std")]
use craft_planes::root;
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind, panic_any};

/// A rule run again because a source changed panics with its own payload.
/// (The engine's took its place, an index out of bounds: it held that a
/// source had panicked.)
#[test]
fn a_rule_found_dirty_panics_with_its_own() {
    root(|cx| {
        let x = cx.input(1);
        let a = cx.derive(move |cx| cx[x]);
        let b = cx.derive(move |cx| if cx[a] == 2 { panic_any("its own") } else { cx[a] });
        assert_eq!(cx[b], 1);
        cx[x] = 2;
        for _ in 0..2 {
            let p = catch_unwind(AssertUnwindSafe(|| cx[b])).unwrap_err();
            assert_eq!(p.downcast_ref::<&str>(), Some(&"its own"));
        }
        cx[x] = 3;
        assert_eq!(cx[b], 3);
    });
}

/// A write that panics as one of a collection's sinks takes a copy of the
/// entry: the cells the others marked are told on, the write not made.
#[cfg(feature = "oracle")]
#[test]
fn a_write_whose_clone_panics_leaves_no_cell_half_told() {
    thread_local!(static BAD: Cell<bool> = const { Cell::new(false) });
    #[derive(PartialEq, Debug)]
    struct V(u32);
    impl Clone for V { fn clone(&self) -> V { if BAD.get() { panic!("a clone") } V(self.0) } }
    root(|cx| {
        let c = cx.keyed::<u32, V>();
        for k in 0..3 { cx.insert(c, k, V(k)); }
        let m = cx.map(c, |_, _, v: &V| v.0 * 2);
        let max = m.incremental_iter().max(cx);
        let most = cx.derive(move |cx| cx[max]);
        let count = c.incremental_iter().filter(|_, _, v| v.0 > 0).count(cx);
        assert_eq!((cx[most], cx[count]), (Some((2, 4)), 2));
        BAD.set(true);
        assert!(catch_unwind(AssertUnwindSafe(|| cx.insert(c, 1, V(9)))).is_err());
        BAD.set(false);
        assert_eq!(cx.__oracle(), Vec::<String>::new());
        assert_eq!((cx[most], cx[count]), (Some((2, 4)), 2));
        cx.insert(c, 1, V(9));
        assert_eq!((cx[most], cx[count]), (Some((1, 18)), 2));
    });
}
