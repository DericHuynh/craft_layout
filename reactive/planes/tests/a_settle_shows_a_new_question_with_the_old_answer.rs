//! A cell under an open hold (its question changed, the answer on its way)
//! shows its last value to reads outside rules. `settle` runs it all the same,
//! and it then shows the new question with the old answer: a torn value that
//! no read, effect or `flush_in` gives.
#![cfg(feature = "std")]
use craft_planes::{Cx, Pool, Shared};
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};

type Gate = Arc<Mutex<(u32, Option<Waker>)>>;

fn shown(effect: bool, settle: impl Fn(&mut Cx<Shared>)) {
    let mut cx = Cx::<Shared>::new();
    let cx = &mut cx;
    let id = cx.input(1u32);
    let gate: Gate = Default::default();
    let g = gate.clone();
    let user = cx.resource(move |cx| cx[id], move |id| { let g = g.clone(); std::future::poll_fn(move |c| { let mut g = g.lock().unwrap(); if g.0 >= id { Poll::Ready(id) } else { g.1 = Some(c.waker().clone()); Poll::Pending } }) });
    let answer = |cx: &mut Cx<Shared>, n| { let w = { let mut g = gate.lock().unwrap(); g.0 = n; g.1.take() }; if let Some(w) = w { w.wake(); } cx.poll_ready(); cx.flush(); };
    let both = cx.derive(move |cx| (cx[id], cx[user]));
    // (Enough cells for the threads.)
    let more: Vec<_> = (0..1000u32).map(|i| cx.derive(move |cx| cx[id] + i)).collect();
    if effect { cx.effect(move |cx| cx[both], |_, (id, user)| assert_eq!(id, user)); cx.flush(); }
    let _ = cx.try_read(|cx| cx[both]);
    answer(cx, 1);
    settle(cx);
    assert_eq!((cx[both], cx[more[3]]), ((1, 1), 4));
    cx[id] = 2;
    cx.flush();
    settle(cx);
    assert!(cx.is_pending(user));
    assert_eq!(cx[both], (1, 1), "id 2 with the answer for 1 is no state of the program");
    answer(cx, 2);
    settle(cx);
    assert_eq!(cx[both], (2, 2));
}

#[test] fn read() { shown(false, |_| {}) }
#[test] fn flushed_in() { let pool = Pool::new(2); shown(false, |cx| cx.flush_in(&pool)) }
#[test] fn settled() { let pool = Pool::new(2); shown(false, |cx| cx.settle_in(&pool)) }
#[test] fn settled_on_this_thread() { shown(false, |cx| cx.settle_on(1)) }
#[test] fn flushed_in_with_an_effect() { let pool = Pool::new(2); shown(true, |cx| cx.flush_in(&pool)) }
#[test] fn settled_for_it() { let pool = Pool::new(2); shown(true, |cx| cx.settle_in(&pool)) }
