//! A cell that panics as a rule's sources are looked at is for the rule to
//! meet: it may catch the panic (`catch_unwind` round the read), at any run as
//! in its first, or read the cell no more.
use craft_planes::root;
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
fn caught_each_time() {
    root(|cx| {
        let x = cx.input(0u32);
        let bad = cx.derive(move |cx| { assert!(cx[x] % 2 == 0, "odd"); cx[x] });
        let safe = cx.derive(move |cx| catch_unwind(AssertUnwindSafe(|| cx[bad])).ok());
        cx[x] = 1;
        assert_eq!(cx[safe], None, "the first run");
        cx[x] = 2;
        assert_eq!(cx[safe], Some(2));
        cx[x] = 3;
        let got = catch_unwind(AssertUnwindSafe(|| cx[safe]));
        assert_eq!(got.ok(), Some(None), "the same state as with x = 1");
    });
}

/// Past eight sources they are looked at in the order of their places.
#[test]
fn a_source_not_read_any_more() {
    root(|cx| {
        let opt = cx.input(Some(1u32));
        let p = cx.derive(move |cx| cx[opt].expect("only read when there is one"));
        let has = cx.derive(move |cx| cx[opt].is_some());
        let others: Vec<_> = (0..8u32).map(|i| cx.input(i)).collect();
        let n = cx.derive(move |cx| { let mut s = if cx[has] { cx[p] } else { 0 }; for o in &others { s += cx[*o]; } s });
        assert_eq!(cx[n], 29);
        cx[opt] = None;
        assert_eq!(cx[n], 28);
    });
}

/// A sum whose entry names another cell now does not meet the one it named.
#[test]
fn a_cell_no_entry_names_any_more() {
    root(|cx| {
        let bad = cx.input(None::<u32>);
        let halves = cx.family(move |cx, k: &u32| { assert!(cx[bad] != Some(*k), "bad"); k * 10 });
        let items = cx.keyed::<u32, u32>();
        cx.insert(items, 1, 1);
        cx.insert(items, 2, 2);
        let sum = items.incremental_iter().map(move |cx, _, n| *cx.at(halves, n)).sum(cx);
        assert_eq!(cx[sum], 30);
        cx.set(bad, Some(2));
        cx.insert(items, 2, 3);
        assert_eq!(cx[sum], 40);
    });
}

/// Down a deep chain: each rule once more, and the panic at its end.
#[test]
fn through_a_deep_chain() {
    root(|cx| {
        let x = cx.input(0u32);
        let runs = std::rc::Rc::new(std::cell::Cell::new(0));
        let mut last = cx.derive(move |cx| { assert!(cx[x] % 2 == 0, "odd"); cx[x] });
        for _ in 0..500 { let (from, runs) = (last, runs.clone()); last = cx.derive(move |cx| { runs.set(runs.get() + 1); cx[from] + 1 }); }
        let safe = cx.derive(move |cx| catch_unwind(AssertUnwindSafe(|| cx[last])).ok());
        assert_eq!(cx[safe], Some(500));
        runs.set(0);
        cx[x] = 1;
        assert_eq!(cx[safe], None);
        assert_eq!(runs.get(), 500);
        cx[x] = 4;
        assert_eq!(cx[safe], Some(504));
    });
}
