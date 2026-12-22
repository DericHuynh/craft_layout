//! A rule that catches cycles, run when only to be checked, is seen to be running.
#![cfg(feature = "std")]
#![allow(unused_imports)]
use craft_planes::*;
use std::{cell::{Cell, RefCell}, rc::Rc};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
fn c1_loop_through_checked_catcher() {
    root(|cx| {
        let closed = cx.input(false);
        let link = cx.input(None::<Derived<u32>>);
        let b = cx.derive(move |cx| if cx[closed] { cx[cx[link].unwrap()] + 1 } else { 1 });
        let a = cx.derive(move |cx| cx.catch_cycle(|cx| cx[b]).unwrap_or(7));
        cx[link] = Some(a);
        assert_eq!(cx[a], 1);
        cx[closed] = true;
        let r = cx.catch_cycle(|cx| cx[a]);
        assert!(r.is_err(), "{r:?}");
    });
}
