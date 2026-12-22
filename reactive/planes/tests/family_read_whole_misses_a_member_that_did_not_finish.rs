//! `depend_on(family)`: a member whose first run did not finish (it
//! panicked, or stopped at an async cell with no answer) is never seen by
//! the rules that depend on the whole family.
use craft_planes::root;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::{cell::Cell, rc::Rc};

#[test]
fn a_member_that_panicked_first() {
    root(|cx| {
        let n = cx.input(7u32);
        let f = cx.family(move |cx, k: &u32| { assert!(cx[n] != 7, "no such member"); cx[n] + k });
        let ran = Rc::new(Cell::new(0));
        let r = ran.clone();
        cx.effect(move |cx| { cx.depend_on(f); r.set(r.get() + 1); r.get() }, |_, _| {});
        cx.flush();
        assert!(catch_unwind(AssertUnwindSafe(|| *cx.at(f, &1))).is_err());
        cx[n] = 1;
        assert_eq!(*cx.at(f, &1), 2);
        cx.flush();
        let before = ran.get();
        cx[n] = 2;
        cx.flush();
        assert_eq!(ran.get(), before + 1);
    });
}

#[test]
fn a_member_that_waited_first() {
    root(|cx| {
        let n = cx.input(1u32);
        let gate = cx.input(None::<u32>);
        let later = cx.derive(move |cx| { let g = cx[gate]; async move { match g { Some(g) => g, None => std::future::pending().await } } });
        let f = cx.family(move |cx, k: &u32| cx[later] + cx[n] + k);
        let ran = Rc::new(Cell::new(0));
        let r = ran.clone();
        cx.effect(move |cx| { cx.depend_on(f); r.set(r.get() + 1); r.get() }, |_, _| {});
        cx.flush();
        let one = cx.derive(move |cx| *cx.at(f, &1));
        let seen = Rc::new(Cell::new(0));
        let s = seen.clone();
        cx.effect(move |cx| cx[one], move |_, v| s.set(v));
        cx.flush();
        assert_eq!(seen.get(), 0);
        cx[gate] = Some(10);
        cx.flush();
        assert_eq!(seen.get(), 12);
        let before = ran.get();
        cx[n] = 2;
        cx.flush();
        assert_eq!(seen.get(), 13);
        assert_eq!(ran.get(), before + 1);
    });
}
