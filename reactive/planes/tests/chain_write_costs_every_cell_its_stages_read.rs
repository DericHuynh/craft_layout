//! A chain whose stage reads a cell of each entry (a row holding cells): a
//! write of one entry, run by differences, copies and sorts the list of
//! every cell the chain reads. 10,000 rows: about 260 microseconds a write
//! in a release build, where a chain that reads none takes 0.1.
mod steady;
use craft_planes::{Input, root};
use std::time::{Duration, Instant};

/// The least time one write and one read take, over `n` entries.
fn write(n: u32) -> Duration {
    root(|cx| {
        let rows = cx.keyed::<u32, (i64, Input<i64>)>();
        for k in 0..n { let c = cx.input(1i64); cx.insert(rows, k, (1, c)); }
        let sum = rows.incremental_iter().map(|cx, _, v| v.0 * cx[v.1]).sum(cx);
        assert_eq!(cx[sum], n as i64);
        let mut least = Duration::MAX;
        for round in 0..30i64 {
            let t = Instant::now();
            for k in 0..20 { cx.get_mut(rows, &k).unwrap().0 = round; std::hint::black_box(cx[sum]); }
            least = least.min(t.elapsed() / 20);
        }
        assert_eq!(cx[sum], (n - 20) as i64 + 20 * 29);
        least
    })
}

#[test]
fn one_write_does_not_cost_every_entry() {
    steady::grows_less(16, || write(500), || write(20_000));
}
