//! A filter after a window (`take(3).filter(..)`) was applied before it:
//! the first three that pass, not those of the first three that pass, as
//! the same words mean of an `Iterator`. (Then it was refused.)
//! `random_windows.rs` tries every mixture.
use craft_planes::{Cx, Keyed, Shared, root};
use std::cell::Cell;
use std::collections::BTreeMap;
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
        let even = rows.incremental_iter().sort_by_key(|_, _, v| *v).take(3).filter(|_, _, v| v % 2 == 0).collect(cx);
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
        let half = rows.incremental_iter().skip(3).filter_map(|_, _, v| (v % 2 == 0).then_some(v / 2)).collect(cx);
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
        let chain = || rows.incremental_iter().sort_by_key(|_, _, v| *v).filter(|_, k, _| *k != 5).skip(2).filter(|_, _, v| v % 4 != 0).take(4).map(|_, _, v| v - 90).filter(|_, _, v| v % 3 != 0).rev();
        // 93 to 100 without 95; without 96 100; four; less 90, without 3.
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
            let sorted = rows.incremental_iter().sort_by(|a, b| a.cmp(b));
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
        let kept = rows.incremental_iter().filter(|_, k, _| *k > 1).collect(cx);
        let m = more.incremental_iter().take(4).filter(move |cx, _, v| v % cx[by] == 0).collect(cx);
        let p = kept.incremental_iter().rev().take(4).filter(move |cx, _, v| v % cx[by] == 0).last(cx);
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
        let even = rows.incremental_iter().take(3).filter(move |_, _, v| { a.set(a.get() + 1); v % 2 == 0 }).inspect(move |_, _, _| p.set(p.get() + 1)).collect(cx);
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
        let even = rows.incremental_iter().take(3).filter(move |cx, k, v| { assert!(!cx[bad] || *k != 8, "8"); v % 2 == 0 }).collect(cx);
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
        let e = rows.incremental_iter().sort_by_key(|_, _, n| core::cmp::Reverse(*n)).take(4).filter(|_, _, n| n.contains('e')).collect(cx);
        assert_eq!(cx[e], [(4, "eel"), (1, "bee")]);
    });
    let mut cx = Cx::<Shared>::new();
    let rows = cx.keyed::<usize, String>();
    for (i, n) in names.iter().enumerate() { cx.insert(rows, i, n.clone()); }
    let long = rows.incremental_iter().sort_by(|a, b| b.cmp(a)).skip(1).filter_map(|_, _, n| (!n.contains('c')).then(|| n.repeat(2))).collect(&mut cx);
    assert_eq!(cx[long].len(), 3);
    std::thread::spawn(move || {
        cx.remove(rows, &4);
        cx.insert(rows, 2, String::from("cow"));
        assert_eq!(cx[long], [(1, String::from("beebee")), (0, String::from("antant"))]);
    }).join().unwrap();
}

/// No entries, items of no size, and windows wider than any order.
#[test]
fn empty_and_wide() {
    root(|cx| {
        let rows = cx.keyed::<u32, ()>();
        let even = |_: &Cx, k: &u32, _: &()| k % 2 == 0;
        let none = rows.incremental_iter().skip(usize::MAX).filter(even).skip(usize::MAX).skip(usize::MAX).rev().collect(cx);
        let all = rows.incremental_iter().take(usize::MAX).filter(even).take(usize::MAX).rev().skip(1).filter(even).last(cx);
        let far = rows.incremental_iter().take(usize::MAX).filter(even).nth(cx, usize::MAX);
        let nothing = rows.incremental_iter().take(0).filter(even).first(cx);
        for _ in 0..3 {
            assert_eq!((cx[none].len(), cx[all], cx[far], cx[nothing]), (0, None, None, None));
            for k in 0..9 { cx.insert(rows, k, ()); }
            assert_eq!((cx[none].len(), cx[all], cx[far], cx[nothing]), (0, Some((0, ())), None, None));
            cx.retain(rows, |_, _| false);
        }
    });
}

/// Every closure asks the rows it goes over for keys they do not have,
/// which gives those a place.
#[test]
fn closures_ask_for_missing_keys() {
    let name = |k: u64| format!("a name too long for anything inline {k}");
    root(|cx| {
        let rows = cx.keyed::<String, String>();
        for k in 0..20 { cx.insert(rows, name(k), name(k)); }
        let none = move |cx: &Cx, by: &str, k: &String| (0..8).all(|n| cx.get(rows, &format!("{by} {n} {k}")).is_none());
        let shown = rows.incremental_iter().sort_by_key(move |cx, k, v| (none(cx, "sort", k), v.clone())).skip(2)
            .filter(move |cx, k, v| none(cx, "filter", k) && !v.ends_with('3')).take(9)
            .filter_map(move |cx, k, v| (none(cx, "map", k) && !v.ends_with('5')).then(|| v.clone())).collect(cx);
        for i in 0..10 {
            let mut want: Vec<_> = cx.iter(rows).map(|(_, v)| v.clone()).collect();
            want.sort();
            let want: Vec<_> = want.into_iter().skip(2).filter(|v| !v.ends_with('3')).take(9).filter(|v| !v.ends_with('5')).collect();
            assert_eq!(cx[shown].iter().map(|e| e.1.clone()).collect::<Vec<_>>(), want);
            cx.insert(rows, name(i * 7 % 31), name(i + 20));
            cx.remove(rows, &name(i * 3 % 23));
        }
    });
}

/// Many of them settled on threads, over a projection of a map, reading
/// computed cells.
#[test]
#[cfg(feature = "std")]
fn settled_on_threads() {
    let mut cx = Cx::<Shared>::new();
    let rows = cx.keyed::<u32, i64>();
    let x = cx.input(1i64);
    let half = cx.derive(move |cx| cx[x] / 2);
    let more = cx.map(rows, move |cx, _, v| v + cx[half]);
    let kept = more.incremental_iter().filter(|_, _, v| v % 7 != 0).collect(&mut cx);
    let chains: Vec<_> = (0..12usize).map(|i| {
        kept.incremental_iter().sort_by_key(move |cx, _, v| (v * cx[half]) % 11).skip(i % 3).filter(move |cx, _, v| (v + cx[x]) % 3 != 0)
            .take(6).filter_map(move |_, k, v| (v % (2 + i as i64) != 0).then_some(v * *k as i64)).rev().collect(&mut cx)
    }).collect();
    let mut model = BTreeMap::new();
    for step in 0..if cfg!(miri) { 6 } else { 200u32 } {
        for i in 0..step % 9 {
            let k = (step * 5 + i * 11) % 40;
            if i % 3 == 2 { cx.remove(rows, &k); model.remove(&k); } else { let v = (step * 31 + i * 17) as i64 % 100; cx.insert(rows, k, v); model.insert(k, v); }
        }
        let n = step as i64 / 4 % 9;
        cx.set(x, n);
        if step % 5 != 0 { cx.__settle_with(4, 1); }
        for (i, shown) in chains.iter().enumerate() {
            let mut items: Vec<(u32, i64)> = model.iter().map(|(k, v)| (*k, v + n / 2)).filter(|e| e.1 % 7 != 0).collect();
            items.sort_by_key(|e| e.1 * (n / 2) % 11);
            let mut want: Vec<_> = items.into_iter().skip(i % 3).filter(|e| (e.1 + n) % 3 != 0).take(6).filter(|e| e.1 % (2 + i as i64) != 0).map(|(k, v)| (k, v * k as i64)).collect();
            want.reverse();
            assert_eq!(cx[*shown], want, "step {step}, chain {i}");
        }
    }
}
