//! A site that keeps no values (`cx.site(table, false, ..)`): the values
//! computed wait in one list for their deliveries, each found, and the list
//! swept, by passing over all of it. In a round whose effects leave others
//! pending (one wrote what another reads), every changed member's value
//! waits: the next round is quadratic in the rows.
mod steady;
use craft_planes::root;
use std::time::{Duration, Instant};

/// The least time a write read by all of `n` rows takes to deliver.
fn deliver(n: u32, keep: bool) -> Duration {
    root(|cx| {
        let shift = cx.input(0u32);
        let echo = cx.input(0u32);
        cx.effect(move |cx| cx[shift], move |cx, v| cx.set(echo, v));
        cx.effect(move |cx| cx[echo], |_, _| {});
        let table = cx.row_table();
        let site = cx.site::<u32, u32>(table, keep, move |cx, row, _| row + cx[shift], |_, shown, v| *shown = *v);
        cx.transaction(|cx| for _ in 0..n { let row = cx.add_row(table, |_| {}); cx.put_member(site, row, 0); });
        let mut least = Duration::MAX;
        for round in 1..4 {
            let t = Instant::now();
            cx.transaction(|cx| cx[shift] = round);
            least = least.min(t.elapsed());
        }
        least
    })
}

#[test]
fn rows_deliver_in_linear_time() {
    steady::grows_less(200, || deliver(1_000, false), || deliver(32_000, false));
}
