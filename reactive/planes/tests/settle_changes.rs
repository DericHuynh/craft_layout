#![cfg(all(feature = "diagnostics", feature = "std"))]
//! `explain_since` after `settle`: what the threads ran and changed is
//! reported, as after a pull on one thread.
use craft_planes::root_shared;

#[test]
fn a_settled_cell_nothing_reads_is_reported_changed() {
    craft_planes::__always_on_threads();
    root_shared(|cx| {
        let a = cx.input(1u64);
        let cells: Vec<_> = (0..256).map(|i| cx.derive(move |cx| cx[a] * (i % 2))).collect();
        cx.settle_on(4);
        let start = cx.checkpoint();
        cx.set(a, 2);
        cx.settle_on(4);
        for (i, &cell) in cells.iter().enumerate() {
            assert_eq!(cx[cell], 2 * (i as u64 % 2));
            let report = cx.explain_since(cell, start);
            assert_eq!(report.nodes[&report.target].changed, Some(i % 2 == 1), "cell {i}");
        }
    });
}
