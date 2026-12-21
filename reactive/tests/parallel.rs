//! Group consumers whose rebuilds sweep across threads (`Chain::par`,
//! FAMILIES.md step 6): the same results as on one thread, batch after
//! batch. Needs the `parallel` feature: `cargo test --features parallel`.
#![cfg(feature = "parallel")]

use craft_reactive::{root, Chain};

#[test]
fn parallel_sweeps_match_sequential_ones() {
    root(|cx| {
        let items = cx.keyed::<u32, u64>();
        let n = if cfg!(miri) { 300 } else { 200_000u32 };
        for k in 0..n { cx.insert(items, k, k as u64); }
        let (sum, par_sum) = (items.incremental().sum(cx), items.incremental().par().sum(cx));
        let (count, par_count) = (items.incremental().filter(|_, _, &v| v % 3 == 0).count(cx), items.incremental().filter(|_, _, &v| v % 3 == 0).par().count(cx));
        let (any, par_any) = (items.incremental().any(cx, |_, _, &v| v == 7), items.incremental().par().any(cx, |_, _, &v| v == 7));
        let (all, par_all) = (items.incremental().all(cx, |_, _, &v| v < 1_000_000), items.incremental().par().all(cx, |_, _, &v| v < 1_000_000));
        for round in 0..6u64 {
            cx.transaction(|cx| for k in 0..n { *cx.get_mut(items, &k).unwrap() = (k as u64 * 31 + round) % 1_000_003; });
            assert_eq!(cx[sum], cx[par_sum], "round {round}");
            assert_eq!(cx[count], cx[par_count]);
            assert_eq!(cx[any], cx[par_any]);
            assert_eq!(cx[all], cx[par_all]);
            // And a change of one, the O(1) path.
            *cx.get_mut(items, &5).unwrap() += 1;
            assert_eq!(cx[sum], cx[par_sum]);
        }
    });
}
