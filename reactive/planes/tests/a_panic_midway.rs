//! What a panic cuts short in the engine itself.
#![cfg(feature = "std")]
use craft_planes::root;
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
