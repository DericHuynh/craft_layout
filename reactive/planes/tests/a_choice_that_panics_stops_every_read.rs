//! A `which` whose choice panics, or waits, stops no read and no effect that does not ask it.
#![allow(unused_imports)]
use craft_planes::*;
use std::{cell::{Cell, RefCell}, rc::Rc};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
fn h1_which_panicking_source() {
    root(|cx| {
        let bad = cx.input(false);
        let other = cx.input(1);
        let d = cx.derive(move |cx| cx[other] + 1);
        let w = cx.which(move |cx| { if cx[bad] { panic!("boom") } 1u32 });
        assert!(w.is(cx, &1));
        cx[bad] = true;
        assert!(catch_unwind(AssertUnwindSafe(|| cx[d])).is_ok());
        let row = |cx: &mut Cx, k: u32| { let r = cx.derive(move |cx| w.is(cx, &k)); r };
        let (r1, r2) = (row(cx, 1), row(cx, 2));
        assert!(catch_unwind(AssertUnwindSafe(|| cx[r1])).is_err());
        cx[bad] = false;
        assert!(cx[r1] && !cx[r2]);
        cx[bad] = true;
        assert!(catch_unwind(AssertUnwindSafe(|| cx[r1])).is_err());
        assert!(catch_unwind(AssertUnwindSafe(|| cx[r2])).is_err());
        assert_eq!(cx[d], 2);
        cx[bad] = false;
        assert!(cx[r1] && !cx[r2]);
        cx.effect(move |cx| cx[r1], |_, _| ());
        cx.flush();
        cx[bad] = true;
        assert!(catch_unwind(AssertUnwindSafe(|| cx.flush())).is_err());
        cx[bad] = false;
        cx.flush();
    });
}

#[test]
fn h2_which_panicking_source_flush() {
    root(|cx| {
        let bad = cx.input(false);
        let other = cx.input(1);
        let seen = Rc::new(RefCell::new(vec![]));
        let s = seen.clone();
        cx.effect(move |cx| cx[other], move |_, v| s.borrow_mut().push(v));
        cx.which(move |cx| { if cx[bad] { panic!("boom") } 1u32 });
        cx.flush();
        cx[bad] = true;
        cx[other] = 2;
        let _ = catch_unwind(AssertUnwindSafe(|| cx.flush()));
        let got = seen.borrow().clone();
        cx[bad] = false;
        assert_eq!(got, [1, 2]);
    });
}

#[test]
fn h3_which_async() {
    root(|cx| {
        let on = cx.input(false);
        let other = cx.input(1);
        let d = cx.derive(move |cx| cx[other] + 1);
        let a = cx.derive(move |_| async move { std::future::pending::<u32>().await });
        let seen = Rc::new(RefCell::new(vec![]));
        let s = seen.clone();
        cx.effect(move |cx| cx[other], move |_, v| s.borrow_mut().push(v));
        let w = cx.which(move |cx| if cx[on] { cx[a] } else { 0 });
        cx.flush();
        cx[on] = true;
        cx[other] = 2;
        assert_eq!(catch_unwind(AssertUnwindSafe(|| cx[d])).ok(), Some(3));
        let r = catch_unwind(AssertUnwindSafe(|| cx.flush()));
        assert!(r.is_ok());
        assert_eq!(*seen.borrow(), [1, 2]);
        let _ = w;
    });
}
