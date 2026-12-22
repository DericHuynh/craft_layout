use craft_planes::*;
use std::sync::{Arc, Mutex};
use std::future::poll_fn; use std::task::{Poll, Waker};
/// What a cell under a hold shows outside rules, `settle` or not.
fn shown(settle: u8) -> Vec<(u32, u32)> {
    let gate: Arc<Mutex<(u32, Vec<Waker>)>> = Default::default();
    let mut cx: Cx<Shared> = Cx::new();
    let cx = &mut cx;
    let x = cx.input(1u32);
    let g = gate.clone();
    let a = cx.resource(move |cx| cx[x], move |q| { let g = g.clone(); poll_fn(move |cx| { let mut g = g.lock().unwrap(); if g.0 >= q { Poll::Ready(q * 10) } else { g.1.push(cx.waker().clone()); Poll::Pending } }) });
    let d = cx.derive(move |cx| (cx[x], cx[a]));
    if settle == 2 { cx.effect(move |cx| cx[d], |_, _| {}); }
    let open = |cx: &mut Cx<Shared>, n| { let ws = { let mut g = gate.lock().unwrap(); g.0 = n; std::mem::take(&mut g.1) }; for w in ws { w.wake() } cx.poll_ready(); };
    open(cx, 1);
    let mut out = vec![cx[d]];
    cx[x] = 2;
    // The threads, for few cells too.
    if settle == 2 { cx.__flush_with(2, 1); } else { cx.flush(); }
    if settle == 1 { cx.__settle_with(2, 1); }
    if settle == 3 { cx.settle_in(&Pool::new(2)); }
    out.push(cx[d]);
    open(cx, 2);
    out.push(cx[d]);
    out
}
const SHOWN: [(u32, u32); 3] = [(1, 10), (1, 10), (2, 20)];
#[test] fn flush_keeps_what_is_held() { assert_eq!(shown(0), SHOWN); }
#[test] fn settle_on_threads_keeps_what_is_held() { assert_eq!(shown(1), SHOWN); }
/// (`settle_under_a_hold.patch` does not mend this one: `flush_in` computes
/// before the resource's driver has asked, so before the hold is open.)
#[test] fn flush_in_keeps_what_is_held() { assert_eq!(shown(2), SHOWN); }
#[test] fn settle_in_keeps_what_is_held() { assert_eq!(shown(3), SHOWN); }
