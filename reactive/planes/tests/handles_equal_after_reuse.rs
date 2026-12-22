//! A handle of a place's next owner is not equal to its last owner's.
#![allow(unused_imports)]
use craft_planes::*;
use std::{cell::{Cell, RefCell}, rc::Rc};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
fn e1_handle_in_cell() {
    root(|cx| {
        let (s1, a) = cx.scope(|cx| cx.input(1u64));
        let current = cx.input(a);
        let shown = cx.derive(move |cx| cx[cx[current]]);
        assert_eq!(cx[shown], 1);
        cx.dispose(s1);
        let (_s2, b) = cx.scope(|cx| cx.input(2u64));
        assert!(a != b);
        cx.set(current, b);
        assert_eq!(cx[shown], 2);
    });
}

#[test]
fn e2_handle_from_rule() {
    root(|cx| {
        let (s1, a) = cx.scope(|cx| cx.input(1u64));
        let tabs = cx.input(vec![a]);
        let current = cx.derive(move |cx| cx[tabs][0]);
        let shown = cx.derive(move |cx| cx[cx[current]]);
        assert_eq!(cx[shown], 1);
        cx.dispose(s1);
        let (_s2, b) = cx.scope(|cx| cx.input(2u64));
        cx[tabs] = vec![b];
        assert_eq!(cx[shown], 2);
    });
}
