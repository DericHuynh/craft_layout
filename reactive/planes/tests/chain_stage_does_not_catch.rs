//! A chain's stage catches a loop that forms after its first fold.
#![cfg(feature = "std")]
#![allow(unused_imports)]
use craft_planes::*;
use std::{cell::{Cell, RefCell}, rc::Rc};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
fn c2_chain_stage_catches() {
    root(|cx| {
        let closed = cx.input(false);
        let link = cx.input(None::<Derived<i32>>);
        let b = cx.derive(move |cx| if cx[closed] { cx[cx[link].unwrap()] + 1 } else { 1 });
        let c = cx.derive(move |cx| cx[b] + 1);
        cx[link] = Some(c);
        let items = cx.keyed::<u32, i32>();
        for k in 0..3 { cx.insert(items, k, 10); }
        let sum = items.incremental_iter().map(move |cx, _, v| v + cx.catch_cycle(|cx| cx[c]).unwrap_or(-1)).sum(cx);
        assert_eq!(cx[sum], 36);
        cx[closed] = true;
        assert_eq!(cx[sum], 27);
        cx[closed] = false;
        assert_eq!(cx[sum], 36);
    });
}
