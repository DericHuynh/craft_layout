//! A panic out of a nested flush does not lose the effect that failed in the outer one.
#![allow(unused_imports)]
use craft_planes::*;
use std::{cell::{Cell, RefCell}, rc::Rc};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
fn n1_nested_flush_loses_failed() {
    root(|cx| {
        let x = cx.input(1);
        let boom = Rc::new(Cell::new(true));
        let seen = Rc::new(RefCell::new(vec![]));
        let (b, s) = (boom.clone(), seen.clone());
        cx.effect(move |cx| { if b.get() { panic!("first") } cx[x] }, move |_, v| s.borrow_mut().push(v));
        let spin = cx.input(0u64);
        let go = Rc::new(Cell::new(true));
        let g = go.clone();
        cx.effect(move |cx| cx[x], move |cx, _| { if g.replace(false) { cx.effect(move |cx| cx[spin], move |cx, v| if v < 200 { cx[spin] = v + 1 }); cx.flush(); } });
        assert!(catch_unwind(AssertUnwindSafe(|| cx.flush())).is_err());
        boom.set(false);
        cx.flush();
        assert_eq!(*seen.borrow(), [1]);
    });
}
