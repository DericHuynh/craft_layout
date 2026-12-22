//! A rule asks `is_pending` of an async cell nothing has read, then reads it,
//! and its future has the answer at once (a cache): the probe says "pending" of
//! a cell not started, the read starts and answers it, and the rule, running,
//! is not told: it says "pending" for ever.
use craft_planes::{Async, root};

#[test]
fn an_answer_at_once() {
    root(|cx| {
        let x = cx.input(1i64);
        let user: Async<i64> = cx.derive(move |cx| { let v = cx[x]; async move { v } });
        let shown = cx.derive(move |cx| (cx.is_pending(user), cx.latest(user).copied()));
        let _ = cx[shown];
        for _ in 0..3 { cx.poll_ready(); cx.flush(); }
        assert!(!cx.is_pending(user));
        assert_eq!(cx[shown], (false, Some(1)));
    });
}
