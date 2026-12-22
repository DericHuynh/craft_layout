//! A rule reads `d`, which asks `is_pending` of an async cell, and then the
//! async cell itself, which that read starts: the verdict changes and `d` is
//! marked stale, but the rule running, which has read `d`, ends clean over it.
//! `d`'s later changes never reach the rule.
use craft_planes::{Async, root};
use std::{cell::RefCell, rc::Rc, task::{Poll, Waker}};

#[test]
fn pending_read_by_way_of_another_cell() {
    root(|cx| {
        let x = cx.input(1i64);
        let gate: Rc<RefCell<(i64, Vec<Waker>)>> = Rc::default();
        let g = gate.clone();
        let user: Async<i64> = cx.derive(move |cx| {
            let (v, g) = (cx[x], g.clone());
            std::future::poll_fn(move |c| { let mut g = g.borrow_mut(); if g.0 >= v { Poll::Ready(v) } else { g.1.push(c.waker().clone()); Poll::Pending } })
        });
        let pending = cx.derive(move |cx| cx.is_pending(user));
        let shown = cx.derive(move |cx| (cx[pending], cx.latest(user).copied()));
        let answer = |cx: &mut craft_planes::Cx, n| { let w = { let mut g = gate.borrow_mut(); g.0 = n; std::mem::take(&mut g.1) }; for w in w { w.wake() } cx.poll_ready(); cx.flush(); };
        let _ = cx[shown];
        answer(cx, 1);
        for v in 2..5 {
            assert_eq!(cx[shown], (false, Some(v - 1)));
            cx[x] = v;
            assert_eq!(cx[shown], (true, Some(v - 1)), "a newer answer is on its way");
            assert!(cx[pending]);
            answer(cx, v);
        }
        assert_eq!(cx[shown], (false, Some(4)));
    });
}

/// The same with a future that has its answer at once.
#[test]
fn answered_at_once() {
    root(|cx| {
        let (x, other) = (cx.input(1i64), cx.input(0i64));
        let user: Async<i64> = cx.derive(move |cx| { let v = cx[x]; async move { v } });
        let pending = cx.derive(move |cx| (cx.is_pending(user), cx[other]));
        let shown = cx.derive(move |cx| (cx[pending].1, cx.latest(user).copied()));
        for v in 1..5 {
            cx[x] = v;
            assert_eq!(cx[shown], (cx[other], Some(v)));
            cx[other] = v;
            assert_eq!(cx[shown], (v, Some(v)));
        }
    });
}

/// The answer changes with the first read after the write, the probe asked
/// before it.
#[test]
fn asked_again() {
    root(|cx| {
        let (x, y) = (cx.input(1i64), cx.input(0i64));
        let user: Async<i64> = cx.derive(move |cx| { let v = cx[x]; async move { v } });
        let d = cx.derive(move |cx| { let _ = cx.is_pending(user); cx[y] });
        let shown = cx.derive(move |cx| (cx[d], cx.latest(user).copied()));
        assert_eq!(cx[shown], (0, Some(1)));
        for v in 2..6 {
            cx.transaction(|cx| { cx[x] = v; cx[y] = v; });
            assert_eq!(cx[shown], (v, Some(v)));
            cx[y] = -v;
            assert_eq!(cx[shown], (-v, Some(v)));
        }
    });
}
