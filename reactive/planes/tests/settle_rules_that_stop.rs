//! Rules on `settle`'s threads that may not go on there are stopped by an
//! unwinding and run again alone. Three ways that goes wrong:
//! - `try_read`, `latest`, `is_pending`, `is_loading`, `unheld` are not
//!   stopped: they write the graph all threads share (a data race, below
//!   under Miri or ThreadSanitizer), and what `is_pending` probes is not
//!   recorded, so a settled value stays wrong;
//! - a rule that catches panics catches the stop, and what it then returns
//!   is kept as its value;
//! - `derive_in_place`'s rule has edited its value before the stop, and
//!   edits it again when run alone.
#![cfg(feature = "std")]
use craft_planes::{Async, Cx, Derived, Input, Shared};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Twin contexts, one settled on two threads, one read: equal at each step.
fn twins(what: &str, build: impl Fn(&mut Cx<Shared>, Input<u64>) -> Derived<String>) {
    let make = || { let mut cx = Cx::<Shared>::new(); let x = cx.input(1u64); let d = [build(&mut cx, x), build(&mut cx, x)]; (cx, x, d) };
    let ((mut a, xa, da), (mut b, xb, db)) = (make(), make());
    for v in 1..4 {
        a.set(xa, v);
        b.set(xb, v);
        a.__settle_with(2, 0);
        for (p, q) in da.iter().zip(&db) { assert_eq!(a[*p], b[*q], "{what}, x = {v}"); }
    }
}

#[test]
fn catching_reads() {
    twins("try_read", |cx, x| { let a: Async<u64> = cx.derive(move |cx| { let v = cx[x]; async move { v } }); cx.derive(move |cx| format!("{:?}", cx.try_read(|cx| cx[a]))) });
    twins("latest", |cx, x| { let a: Async<u64> = cx.derive(move |cx| { let v = cx[x]; async move { v } }); cx.derive(move |cx| format!("{:?}", cx.latest(a))) });
}

#[test]
fn probes() {
    twins("is_pending", |cx, x| { let a: Async<u64> = cx.derive(move |cx| { let v = cx[x]; async move { v } }); cx.derive(move |cx| format!("{:?}", cx.is_pending(a))) });
    twins("is_loading", |cx, x| { let a: Async<u64> = cx.derive(move |cx| { let v = cx[x]; async move { v } }); cx.derive(move |cx| format!("{:?}", cx.is_loading(a))) });
    twins("unheld", |cx, x| { let a = cx.derive(move |cx| cx[x] + 1); cx.derive(move |cx| format!("{:?}", cx.unheld(|cx| cx[a]))) });
}

/// The verdict changes after the settle: the rule that asked must hear.
#[test]
fn a_probe_settled_hears_the_answer() {
    let mut cx = Cx::<Shared>::new();
    let x = cx.input(1u64);
    let a: Async<u64> = cx.derive(move |cx| { let v = cx[x]; async move { v } });
    let asks: Vec<Derived<bool>> = (0..4).map(|_| cx.derive(move |cx| cx.is_pending(a))).collect();
    cx.__settle_with(2, 0);
    assert_eq!(cx.latest(a), Some(&1));
    assert!(!cx.is_pending(a));
    for &d in &asks { assert!(!cx[d], "answered, and a rule still says pending"); }
}

#[test]
fn a_rule_that_catches_panics() {
    twins("a caught stop", |cx, x| {
        let c = cx.keyed::<u64, u64>();
        cx.derive(move |cx| format!("{:?}", catch_unwind(AssertUnwindSafe(|| (cx.get(c, &cx[x]).copied(), cx[x]))).map_err(|_| "caught")))
    });
}

#[test]
fn an_in_place_rule_stopped_midway() {
    twins("in place", |cx, x| {
        let c = cx.keyed::<u64, u64>();
        let log = cx.derive_in_place(Vec::new(), move |cx, v: &mut Vec<u64>| { v.push(cx[x]); let _ = cx.get(c, &(100 + cx[x])); true });
        cx.derive(move |cx| format!("{:?}", cx[log]))
    });
}
