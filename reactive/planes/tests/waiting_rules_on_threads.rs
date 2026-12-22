//! On `settle`'s threads (and `flush_in`'s) a rule that calls `loading`,
//! `latest`, `try_read`, `is_pending` or `unheld` writes the graph's
//! records of waiting and probing rules with no lock: a data race on
//! `Tasks::catching` (debug: "attempt to subtract with overflow"; Miri
//! reports the race), and `is_pending` records nothing, so the cell
//! keeps its first verdict for ever.
#![cfg(feature = "std")]
use craft_planes::{Cx, Shared};
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};

#[test]
fn a_probe_settled_on_threads_runs_again() {
    let mut cx: Cx<Shared> = Cx::new();
    let waker: Arc<Mutex<(Option<Waker>, bool)>> = Default::default();
    let w = waker.clone();
    let r = cx.resource(|_| (), move |()| { let w = w.clone(); std::future::poll_fn(move |ctx| { let mut w = w.lock().unwrap(); if w.1 { Poll::Ready(1u32) } else { w.0 = Some(ctx.waker().clone()); Poll::Pending } }) });
    let pending: Vec<_> = (0..64).map(|_| cx.derive(move |cx| cx.is_pending(r))).collect();
    cx.__settle_with(2, 1);
    assert!(pending.iter().all(|&p| cx[p]));
    let woken = { let mut w = waker.lock().unwrap(); w.1 = true; w.0.take().unwrap() };
    woken.wake();
    cx.poll_ready();
    assert!(!cx.is_pending(r));
    let stale = pending.iter().filter(|&&p| cx[p]).count();
    assert_eq!(stale, 0, "of 64 cells still say pending");
}

#[test]
fn boundaries_on_threads() {
    let rounds = if cfg!(miri) { 2 } else { 2000 };
    let mut cx: Cx<Shared> = Cx::new();
    let r = cx.resource(|_| (), |()| std::future::pending::<u32>());
    let x = cx.input(0u32);
    let shown: Vec<_> = (0..if cfg!(miri) { 16 } else { 512 }).map(|i| cx.loading(move |cx| cx[x] + cx[r], move |cx| cx[x] + i)).collect();
    for n in 0..rounds {
        cx[x] = n;
        cx.__settle_with(2, 1);
        for (i, &s) in shown.iter().enumerate() { assert_eq!(cx[s], n + i as u32); }
    }
}
