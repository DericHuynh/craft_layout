//! `flush_in` with an effect waiting on an async cell with no answer (a
//! first load, any app's first frame): each settle runs it again, it stops
//! again, and is queued again: 100,000 rounds, then the panic "effects keep
//! writing what they read". `flush` waits, as documented.
#![cfg(feature = "std")]
use craft_planes::{Cx, Shared};

#[test]
fn a_waiting_effect_has_no_new_turn() {
    let mut cx: Cx<Shared> = Cx::new();
    let answer = cx.derive(|_| std::future::pending::<u32>());
    cx.effect(move |cx| cx[answer], |_, _| {});
    cx.__flush_with(1, 1);
}
#[test]
fn nor_with_a_resource_on_threads() {
    let mut cx: Cx<Shared> = Cx::new();
    let answer = cx.resource(|_| 1u32, |_| std::future::pending::<u32>());
    cx.effect(move |cx| cx[answer], |_, _| {});
    cx.__flush_with(2, 1);
}
