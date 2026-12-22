//! A rule that caught a cycle runs again whenever something under it was
//! written (`catch_cycle`): the cells of the loop may come back to the very
//! values they had before it, which tells the rule nothing. The threads of
//! `settle` took it for clean there, and it says "goes round" for ever.
#![cfg(feature = "std")]
use craft_planes::{Cx, Shared, root_shared};

fn run(settle: impl Fn(&mut Cx<Shared>)) {
    root_shared(|cx| {
        let next = cx.keyed::<u32, u32>();
        for (k, to) in [(1, 2), (2, 3), (3, 0)] { cx.insert(next, k, to); }
        let steps = cx.recursive_family(move |cx, steps, k: &u32| match cx.get(next, k) { Some(to) => 1 + *cx.at(steps, to), None => 0u32 });
        let shown = cx.derive(move |cx| cx.catch_cycle(|cx| *cx.at(steps, &1)).ok());
        // Several shapes over it.
        let over = cx.derive(move |cx| format!("{:?}", cx[shown]));
        for round in 0..3 {
            settle(cx);
            assert_eq!(cx[over], "Some(3)", "round {round}");
            cx.insert(next, 3, 1);
            settle(cx);
            assert_eq!(cx[over], "None", "round {round}");
            cx.insert(next, 3, 0);
            settle(cx);
            assert_eq!(cx[over], "Some(3)", "round {round}: the loop is gone");
        }
    });
}
#[test] fn read_only() { run(|_| {}) }
#[test] fn settled_on_two_threads() { run(|cx| { let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.__settle_with(2, 0))); }) }
#[test] fn settled_on_this_thread() { run(|cx| { let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.__settle_with(1, 0))); }) }
