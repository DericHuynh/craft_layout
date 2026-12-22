//! Ending a parent's child scopes one at a time (a list's rows, each its own
//! scope) searches the parent's list of children for each: quadratic.
mod steady;
use craft_planes::root;
use std::time::{Duration, Instant};

fn time(n: usize) -> Duration {
    (0..3).map(|_| root(|cx| {
        let (parent, _) = cx.scope(|_| ());
        let rows: Vec<_> = (0..n).map(|i| cx.scope_in(parent, |cx| { cx.input(i); }).0).collect();
        let t = Instant::now();
        for row in rows { cx.dispose(row); }
        t.elapsed()
    })).min().unwrap()
}

#[test]
fn each_child_costs_the_same_to_end() {
    steady::grows_less(300, || time(2_000), || time(64_000));
}
