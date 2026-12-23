//! A chain whose stage reads a cell that is itself computed (a derived
//! cell, a family member, a projection's entry). Written together with an
//! entry, that cell is still out of date as the chain's run by differences
//! starts: what a stage "gave before" is worked out from its new value, and
//! the entries not written, that read it too, are never folded again.
use craft_planes::root;

/// Entries 4 and 5 both read `twice[2]`; entry 4 is written in the same
/// batch as entry 2.
#[test]
fn an_untouched_entry_sharing_a_cell_is_folded_again() {
    root(|cx| {
        let rows = cx.keyed::<u32, i64>();
        for k in [2, 4, 5] { cx.insert(rows, k, k as i64); }
        let twice = rows.incremental_iter().map(|_, _, v| v * 2).collect(cx);
        let sum = rows.incremental_iter().map(move |cx, k, v| v + cx.get(twice, &(k / 2)).copied().unwrap_or(0)).sum(cx);
        let shown = rows.incremental_iter().map(move |cx, k, v| v + cx.get(twice, &(k / 2)).copied().unwrap_or(0)).collect(cx);
        assert_eq!(cx[sum], 2 + (4 + 4) + (5 + 4));
        assert_eq!(cx.get(shown, &5), Some(&9));
        cx.transaction(|cx| { cx.insert(rows, 4, 40); cx.insert(rows, 2, 100); });
        assert_eq!(cx.get(shown, &5), Some(&205), "collect");
        assert_eq!(cx[sum], 100 + (40 + 200) + (5 + 200), "sum");
    });
}

/// The same with a count: the old item, asked again of the new cells, was
/// never counted, and the count goes below zero (a panic in debug builds).
#[test]
fn a_count_never_goes_below_zero() {
    root(|cx| {
        let rows = cx.keyed::<u32, i64>();
        for k in [2, 4] { cx.insert(rows, k, 0); }
        let twice = rows.incremental_iter().map(|_, _, v| v * 2).collect(cx);
        let big = rows.incremental_iter().filter(move |cx, k, _| cx.get(twice, &(k / 2)).is_some_and(|v| *v > 10)).count(cx);
        assert_eq!(cx[big], 0);
        cx.transaction(|cx| { cx.insert(rows, 4, 1); cx.insert(rows, 2, 100); });
        assert_eq!(cx[big], 1);
        cx.transaction(|cx| { cx.insert(rows, 4, 1); cx.insert(rows, 2, 0); });
        assert_eq!(cx[big], 0);
    });
}

/// The cell a stage reads is a derived one: written together with an entry.
#[test]
fn a_derived_cell_a_stage_reads() {
    root(|cx| {
        let rows = cx.keyed::<u32, i64>();
        for k in 0..3 { cx.insert(rows, k, 1); }
        let rate = cx.input(1i64);
        let double = cx.derive(move |cx| cx[rate] * 2);
        let sum = rows.incremental_iter().map(move |cx, _, v| v * cx[double]).sum(cx);
        assert_eq!(cx[sum], 6);
        cx.transaction(|cx| { cx[rate] = 10; cx.insert(rows, 0, 2); });
        assert_eq!(cx[sum], 80);
    });
}

/// Only an entry not written reads the derived cell: the run by
/// differences never looks at it, and leaves the sink clean over it.
#[test]
fn a_derived_cell_only_another_entry_reads() {
    root(|cx| {
        let rows = cx.keyed::<u32, i64>();
        cx.insert(rows, 0, 1);
        cx.insert(rows, 1, 20);
        let rate = cx.input(1i64);
        let double = cx.derive(move |cx| cx[rate] * 2);
        let sum = rows.incremental_iter().map(move |cx, _, v| if *v > 10 { v * cx[double] } else { *v }).sum(cx);
        assert_eq!(cx[sum], 41);
        cx.transaction(|cx| { cx[rate] = 10; cx.insert(rows, 0, 2); });
        assert_eq!(cx[sum], 402);
    });
}

/// A family's member per entry, computed from that entry.
#[test]
fn a_member_per_entry() {
    root(|cx| {
        let rows = cx.keyed::<u32, i64>();
        for k in 0..3 { cx.insert(rows, k, 1); }
        let double = cx.family(move |cx, k: &u32| cx.get(rows, k).expect("asked of entries there") * 2);
        let sum = rows.incremental_iter().map(move |cx, k, _| *cx.at(double, k)).sum(cx);
        assert_eq!(cx[sum], 6);
        cx.insert(rows, 1, 5);
        assert_eq!(cx[sum], 14, "one entry written");
        cx.remove(rows, &1);
        assert_eq!(cx[sum], 4, "one entry gone");
    });
}
