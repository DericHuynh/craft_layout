//! A long chain, settled once and stale again (its first cell dirty, the rest
//! to be checked), and a rule on a pool thread that reads its end for the first
//! time: the thread looks at each cell's source in a call within the last's
//! (`par::pull`), on its own stack, which overflows: the process aborts. A
//! read checks a chain in a loop, and a first run gets more stack
//! (`src/stack.rs`).
#![cfg(feature = "std")]
use craft_planes::{Cx, Pool, Shared};
use std::time::Duration;

const N: u64 = 100_000;

#[test]
fn a_rule_that_reads_its_end_for_the_first_time() {
    let mut cx = Cx::<Shared>::new();
    let (x, on) = (cx.input(1u64), cx.input(false));
    let end = cx.input(None);
    // Slow ones first: settle looks at one, and wants the threads.
    let slow: Vec<_> = (0..4u64).map(|i| cx.derive(move |cx| { std::thread::sleep(Duration::from_millis(1)); cx[x] + i })).collect();
    let late = cx.derive(move |cx| if cx[on] { cx[cx.untracked(end).unwrap()] } else { 0 });
    let mut last = cx.derive(move |cx| cx[x]);
    for _ in 0..N { let p = last; last = cx.derive(move |cx| cx[p] + 1); }
    cx.set(end, Some(last));
    assert_eq!((cx[last], cx[late], cx[slow[3]]), (N + 1, 0, 4));
    cx.transaction(|cx| { cx[x] = 2; cx[on] = true; });
    cx.settle_in(&Pool::new(2));
    assert_eq!((cx[last], cx[late]), (N + 2, N + 2));
}
