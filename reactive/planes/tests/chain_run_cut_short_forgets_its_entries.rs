//! A chain's run by differences that does not finish (a stage stops at an
//! async cell with no answer, or panics in a context that has an async
//! cell): the entries it had noted are forgotten with the run, and what it
//! had folded of them stays. The result is wrong for good.
use craft_planes::{Async, Keyed, root};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// A new entry's own async cell has not answered when the chain first
/// meets it.
#[test]
fn an_entry_whose_cell_answers_later() {
    root(|cx| {
        let rows: Keyed<u32, (i64, Async<i64>)> = cx.keyed();
        let gate = cx.input(None::<i64>);
        let now = cx.derive(|_| async { 1i64 });
        let later = cx.derive(move |cx| { let g = cx[gate]; async move { match g { Some(g) => g, None => std::future::pending().await } } });
        for k in 0..3 { cx.insert(rows, k, (10, now)); }
        let sum = rows.incremental_iter().map(|cx, _, v| v.0 * cx[v.1]).sum(cx);
        let shown = rows.incremental_iter().map(|cx, _, v| v.0 * cx[v.1]).collect(cx);
        let total = cx.derive(move |cx| cx[sum]);
        assert_eq!(cx.try_read(|cx| cx[total]), Some(30));
        assert_eq!(cx.try_read(|cx| cx.iter(shown).count()), Some(3));
        cx.transaction(|cx| {
            cx.insert(rows, 0, (100, now));
            cx.insert(rows, 3, (5, later));
            cx.insert(rows, 1, (1_000, now));
        });
        assert_eq!(cx.try_read(|cx| cx[total]), None);
        assert_eq!(cx.try_read(|cx| cx.iter(shown).count()), None);
        cx[gate] = Some(2);
        assert_eq!(cx.try_read(|cx| cx[total]), Some(100 + 1_000 + 10 + 10));
        let mut items = cx.try_read(|cx| cx.iter(shown).map(|(_, v)| *v).collect::<Vec<_>>()).unwrap();
        items.sort();
        assert_eq!(items, [10, 10, 100, 1_000]);
    });
}

/// The same, the entry removed before its cell answers.
#[test]
fn an_entry_gone_before_its_cell_answers() {
    root(|cx| {
        let rows: Keyed<u32, (i64, Async<i64>)> = cx.keyed();
        let now = cx.derive(|_| async { 1i64 });
        let never = cx.derive(|_| std::future::pending::<i64>());
        for k in 0..3 { cx.insert(rows, k, (10, now)); }
        let sum = rows.incremental_iter().map(|cx, _, v| v.0 * cx[v.1]).sum(cx);
        let shown = rows.incremental_iter().map(|cx, _, v| v.0 * cx[v.1]).collect(cx);
        let total = cx.derive(move |cx| cx[sum]);
        let all = cx.derive(move |cx| { let mut v: Vec<i64> = cx.iter(shown).map(|(_, v)| *v).collect(); v.sort(); v });
        assert_eq!(cx.try_read(|cx| (cx[total], cx[all].clone())), Some((30, vec![10, 10, 10])));
        cx.transaction(|cx| {
            cx.insert(rows, 0, (100, now));
            cx.insert(rows, 3, (5, never));
            cx.insert(rows, 1, (1_000, now));
        });
        assert_eq!(cx.try_read(|cx| cx[total]), None);
        assert_eq!(cx.try_read(|cx| cx[all].clone()), None);
        cx.remove(rows, &3);
        assert_eq!(cx.try_read(|cx| cx[total]), Some(1_110), "sum");
        assert_eq!(cx.try_read(|cx| cx[all].clone()), Some(vec![10, 100, 1_000]), "collect");
    });
}

/// No async cell read: only one somewhere in the context.
#[test]
fn a_stage_that_panics_once() {
    root(|cx| {
        let _unrelated = cx.derive(|_| async { 1i64 });
        let rows = cx.keyed::<u32, i64>();
        for k in 0..3 { cx.insert(rows, k, 10); }
        let bad = cx.input(false);
        let sum = rows.incremental_iter().map(move |cx, k, v| { assert!(!(*k == 1 && cx.untrack(|cx| cx[bad])), "stage"); *v }).sum(cx);
        assert_eq!(cx[sum], 30);
        cx[bad] = true;
        cx.transaction(|cx| for k in 0..3 { cx.insert(rows, k, 1); });
        assert!(catch_unwind(AssertUnwindSafe(|| cx[sum])).is_err());
        cx[bad] = false;
        assert_eq!(cx[sum], 3);
    });
}
