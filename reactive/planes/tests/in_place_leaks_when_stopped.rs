//! `derive_in_place`'s first run writes the first value, then runs the
//! rule. Where the rule stops (it reads an async cell with no answer) or
//! panics, the slot is left without a value and the one written leaks: one
//! per run until the answer lands.
use craft_planes::{Async, Cx};
use std::sync::Arc;

#[test]
fn a_first_run_that_stops_leaves_nothing() {
    let mut cx: Cx = Cx::new();
    let never: Async<u64> = cx.derive(|_| std::future::pending());
    let x = cx.input(0u64);
    let first = Arc::new(());
    let d = cx.derive_in_place(first.clone(), move |cx, _| { let _ = (cx[x], cx[never]); true });
    let before = Arc::strong_count(&first);
    for i in 1..100 {
        cx[x] = i;
        assert!(cx.try_read(|cx| Arc::strong_count(&cx[d])).is_none());
    }
    assert_eq!(Arc::strong_count(&first), before, "a value left behind by each run");
}
