//! A filter after a window (`take(3).filter(..)`) was applied before it:
//! the first three that pass, not those of the first three that pass, as
//! the same words mean of an `Iterator`. (Then it was refused.)
//! `random_windows.rs` tries every mixture.
use craft_planes::{Cx, Keyed, Shared, root};
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

/// Key 9 has the least value, 91.
fn rows(cx: &mut Cx) -> Keyed<u32, u32> {
    let rows = cx.keyed::<u32, u32>();
    for k in 0..10 { cx.insert(rows, k, 100 - k); }
    rows
}

#[test]
fn those_of_the_first_three_that_pass() {
    root(|cx| {
        let rows = rows(cx);
        let even = rows.incremental().sort_by_key(|_, _, v| *v).take(3).filter(|_, _, v| v % 2 == 0).collect(cx);
        assert_eq!(cx[even], [(8, 92)]);
        // One that fails moves in, and one that passes out.
        cx.insert(rows, 0, 1);
        assert_eq!(cx[even], [(8, 92)]);
        cx.insert(rows, 1, 3);
        assert_eq!(cx[even], []);
        // It passes in its place; then leaves it.
        cx.insert(rows, 1, 4);
        assert_eq!(cx[even], [(1, 4)]);
        cx.remove(rows, &0);
        assert_eq!(cx[even], [(1, 4), (8, 92)]);
        cx.remove(rows, &1);
        cx.remove(rows, &9);
        assert_eq!(cx[even], [(8, 92), (6, 94)]);
        cx.retain(rows, |_, _| false);
        assert_eq!(cx[even], []);
    });
}

#[test]
fn a_filter_map_after_a_skip() {
    root(|cx| {
        let rows = rows(cx);
        let half = rows.incremental().skip(3).filter_map(|_, _, v| (v % 2 == 0).then_some(v / 2)).collect(cx);
        assert_eq!(cx[half], [(4, 48), (6, 47), (8, 46)]);
        cx.remove(rows, &1);
        assert_eq!(cx[half], [(4, 48), (6, 47), (8, 46)]);
        cx.remove(rows, &3);
        assert_eq!(cx[half], [(6, 47), (8, 46)]);
    });
}

#[test]
fn filters_and_windows_by_turns() {
    root(|cx| {
        let rows = rows(cx);
        let chain = || rows.incremental().sort_by_key(|_, _, v| *v).filter(|_, k, _| *k != 5).skip(1).filter(|_, _, v| v % 4 != 0).take(4).map(|_, _, v| v - 90).filter(|_, _, v| v % 3 != 0).rev();
        // 92 to 100 without 95; without 92 96 100; four; less 90, without 3 and 9.
        let all = chain().collect(cx);
        let first = chain().first(cx);
        let last = chain().last(cx);
        let second = chain().nth(cx, 1);
        let places: Vec<_> = (0..10).map(|k| chain().position_of(cx, k)).collect();
        assert_eq!(cx[all], [(2, 8), (3, 7), (6, 4)]);
        assert_eq!((cx[first], cx[last], cx[second]), (Some((2, 8)), Some((6, 4)), Some((3, 7))));
        assert_eq!(places.iter().map(|p| cx[*p]).collect::<Vec<_>>(), [None, None, Some(0), Some(1), None, None, Some(2), None, None, None]);
    });
}

/// Windows chosen as it runs keep one type.
#[test]
fn a_window_or_none() {
    root(|cx| {
        let rows = rows(cx);
        for (short, want) in [(true, 1), (false, 5)] {
            let sorted = rows.incremental().sort_by(|a, b| a.cmp(b));
            let sorted = if short { sorted.take(3) } else { sorted };
            let n = sorted.filter(|_, _, v| v % 2 == 0).collect(cx);
            assert_eq!(cx[n].len(), want);
        }
    });
}

/// The filter reads a cell, over a map and over what a chain collects.
#[test]
fn it_reads_cells() {
    root(|cx| {
        let rows = rows(cx);
        let by = cx.input(2);
        let more = cx.map(rows, |_, _, v| v + 1);
        let kept = rows.incremental().filter(|_, k, _| *k > 1).collect(cx);
        let m = more.incremental().take(4).filter(move |cx, _, v| v % cx[by] == 0).collect(cx);
        let p = kept.incremental().rev().take(4).filter(move |cx, _, v| v % cx[by] == 0).last(cx);
        assert_eq!((cx[m].clone(), cx[p]), (vec![(1, 100), (3, 98)], Some((6, 94))));
        cx[by] = 9;
        assert_eq!((cx[m].clone(), cx[p]), (vec![(2, 99)], None));
        cx.insert(rows, 9, 90);
        assert_eq!((cx[m].clone(), cx[p]), (vec![(2, 99)], Some((9, 90))));
    });
}

/// Which entries the closures are called for: all, but those a filter
/// before them left out.
#[test]
fn closures_are_called_outside_the_window() {
    root(|cx| {
        let rows = rows(cx);
        let (asked, passed) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (a, p) = (asked.clone(), passed.clone());
        let even = rows.incremental().take(3).filter(move |_, _, v| { a.set(a.get() + 1); v % 2 == 0 }).inspect(move |_, _, _| p.set(p.get() + 1)).collect(cx);
        assert_eq!(cx[even].len(), 2);
        assert_eq!((asked.get(), passed.get()), (10, 5));
        // Before and after.
        cx.insert(rows, 9, 2);
        assert_eq!(cx[even].len(), 2);
        assert_eq!((asked.get(), passed.get()), (12, 6));
    });
}

/// A panic there is the read's, and the next one works.
#[test]
fn a_panicking_filter() {
    root(|cx| {
        let rows = rows(cx);
        let bad = cx.input(false);
        let even = rows.incremental().take(3).filter(move |cx, k, v| { assert!(!cx[bad] || *k != 8, "8"); v % 2 == 0 }).collect(cx);
        assert_eq!(cx[even], [(0, 100), (2, 98)]);
        cx.insert(rows, 0, 7);
        cx[bad] = true;
        assert!(catch_unwind(AssertUnwindSafe(|| cx[even].len())).is_err());
        cx.insert(rows, 1, 8);
        cx[bad] = false;
        assert_eq!(cx[even], [(1, 8), (2, 98)]);
    });
}

/// Items that own memory and are borrowed, and another thread's context.
#[test]
fn owned_borrowed_and_sent() {
    let names = ["ant", "bee", "cat", "dog", "eel"].map(String::from);
    craft_planes::fresh(|cx| {
        let rows = cx.keyed::<usize, &str>();
        for (i, n) in names.iter().enumerate() { cx.insert(rows, i, n); }
        let e = rows.incremental().sort_by_key(|_, _, n| core::cmp::Reverse(*n)).take(4).filter(|_, _, n| n.contains('e')).collect(cx);
        assert_eq!(cx[e], [(4, "eel"), (1, "bee")]);
    });
    let mut cx = Cx::<Shared>::new();
    let rows = cx.keyed::<usize, String>();
    for (i, n) in names.iter().enumerate() { cx.insert(rows, i, n.clone()); }
    let long = rows.incremental().sort_by(|a, b| b.cmp(a)).skip(1).filter_map(|_, _, n| (!n.contains('c')).then(|| n.repeat(2))).collect(&mut cx);
    assert_eq!(cx[long].len(), 3);
    std::thread::spawn(move || {
        cx.remove(rows, &4);
        cx.insert(rows, 2, String::from("cow"));
        assert_eq!(cx[long], [(1, String::from("beebee")), (0, String::from("antant"))]);
    }).join().unwrap();
}
