//! Chains of cells none of which has run, read from their far end.
use craft_planes::{Derived, Family, root, root_shared};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// What `f` panicked with.
fn panic_of(f: impl FnOnce()) -> String {
    let p = catch_unwind(AssertUnwindSafe(f)).expect_err("it panics");
    p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).expect("a message")
}

#[test]
fn a_recursive_family_of_any_depth() {
    const N: u32 = 100_000;
    root(|cx| {
        let base = cx.input(0u64);
        let sum = cx.recursive_family(move |cx, sum: Family<u32, u64>, &k: &u32| if k == 0 { cx[base] } else { cx.at(sum, &(k - 1)) + k as u64 });
        let all = N as u64 * (N as u64 + 1) / 2;
        assert_eq!(*cx.at(sum, &N), all);
        cx[base] = 5;
        assert_eq!(*cx.at(sum, &N), all + 5);
    });
}

#[test]
fn cells_read_from_the_far_end() {
    root(|cx| {
        let first = cx.input(1u64);
        let mut cells: Vec<Derived<u64>> = vec![cx.derive(move |cx| cx[first])];
        for i in 1..50_000 { let before = cells[i - 1]; cells.push(cx.derive(move |cx| cx[before] + 1)); }
        assert_eq!(cx[*cells.last().unwrap()], 50_000);
    });
}

#[cfg(feature = "std")]
#[test]
fn a_long_chain_on_the_threads_of_settle() {
    craft_planes::__always_on_threads();
    root_shared(|cx| {
        let sum = cx.recursive_family(move |cx, sum: Family<u32, u64, _>, &k: &u32| if k == 0 { 0 } else { cx.at(sum, &(k - 1)) + 1 });
        let ends: Vec<_> = (0..8u32).map(|i| cx.derive(move |cx| *cx.at(sum, &(30_000 + i)))).collect();
        cx.settle();
        for (i, &e) in ends.iter().enumerate() { assert_eq!(cx[e], 30_000 + i as u64); }
    });
}

/// A panic at the bottom unwinds through every piece of stack, and the
/// graph works on.
#[test]
fn a_panic_from_the_bottom_of_a_long_chain() {
    root(|cx| {
        let bad = cx.input(true);
        let depth = cx.recursive_family(move |cx, depth: Family<u32, u32>, &k: &u32| if k == 0 { assert!(!cx[bad], "the bottom"); 0 } else { cx.at(depth, &(k - 1)) + 1 });
        // (Each rule passed names itself on stderr: not too many.)
        assert_eq!(panic_of(|| { cx.at(depth, &2_000); }), "the bottom");
        cx[bad] = false;
        assert_eq!(*cx.at(depth, &2_000), 2_000);
    });
}

/// A stop (an async cell with no answer) unwinds a long chain too.
#[test]
fn a_stop_from_the_bottom_of_a_long_chain() {
    root(|cx| {
        let gate = cx.input(false);
        let late = cx.derive(move |cx| { let open = cx[gate]; async move { if open { 7u32 } else { std::future::pending().await } } });
        let depth = cx.recursive_family(move |cx, depth: Family<u32, u32>, &k: &u32| if k == 0 { cx[late] } else { cx.at(depth, &(k - 1)) + 1 });
        assert_eq!(cx.try_read(|cx| *cx.at(depth, &20_000)), None);
        cx[gate] = true;
        assert_eq!(cx.try_read(|cx| *cx.at(depth, &20_000)), Some(20_007));
    });
}
