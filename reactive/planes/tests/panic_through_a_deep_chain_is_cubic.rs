//! A panic in the last of a chain of rules reaches the first in time linear
//! in the chain, as its reads do.
use craft_planes::*;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

fn time(n: u32) -> Duration {
    root(|cx| {
        let cells: Vec<_> = (0..n).map(|k| cx.input(k)).collect();
        let sum = cx.recursive_family(move |cx, sum: Family<u32, u32>, k: &u32| { let v = cx[cells[*k as usize]]; if *k + 1 == n { panic!("the last") } v + *cx.at(sum, &(k + 1)) });
        let t = Instant::now();
        assert!(catch_unwind(AssertUnwindSafe(|| *cx.at(sum, &0))).is_err());
        t.elapsed()
    })
}

#[test]
fn a_panic_goes_through_a_chain_in_linear_time() {
    time(100);
    let best = |n| (0..3).map(|_| time(n)).min().unwrap();
    let (few, many) = (best(250), best(2000));
    eprintln!("250: {few:?}, 2000: {many:?}");
    // Eight times as many: 500 times as long before.
    assert!(many < few * 40, "250: {few:?}, 2000: {many:?}");
}
