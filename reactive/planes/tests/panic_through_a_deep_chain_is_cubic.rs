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
    // Eight times as many take some eight times as long; before, 500. Each
    // is the best of up to 20 tries, taken in turn, for a machine that is
    // busy with something else.
    let (mut few, mut many) = (Duration::MAX, Duration::MAX);
    for _ in 0..20 {
        (few, many) = (few.min(time(250)), many.min(time(2000)));
        if many < few * 40 { return }
    }
    panic!("250: {few:?}, 2000: {many:?}");
}
