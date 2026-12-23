use craft_planes::{
    reducers::{FoldWith, Reducer, Retract, count, sum},
    root,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[test]
fn one_shot_borrows_noncopy_items_in_order() {
    struct Concat;
    impl Reducer for Concat {
        type Item = String;
        type State = String;
        fn start(&self) -> String {
            String::new()
        }
        fn push(&self, state: &mut String, item: &String) {
            state.push_str(item);
        }
    }
    let calls = Cell::new(0);
    let stats = ["a", "", "c", "b"]
        .into_iter()
        .map(|s| {
            calls.set(calls.get() + 1);
            s.to_owned()
        })
        .filter(|s| !s.is_empty())
        .fold_with(Concat.fanout(count().fanout(Concat)));
    assert_eq!(stats, ("acb".to_owned(), (3, "acb".to_owned())));
    assert_eq!(calls.get(), 4);
    assert_eq!(
        std::iter::empty::<i64>().fold_with(sum().fanout(count())),
        (0, 0)
    );
}

#[test]
fn signed_rows_match_a_fresh_fold_after_every_batch() {
    let calls = Cell::new(0usize);
    let mut live = sum().fanout(count()).maintain(|&x: &i64| {
        calls.set(calls.get() + 1);
        (x > 0).then_some(x)
    });
    let mut slots = [None; 257];
    let mut seed = 19u32;
    for len in (0..35).cycle().take(500) {
        let mut edits = Vec::new();
        let mut signed = 0;
        for _ in 0..len {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let i = seed as usize % slots.len();
            let new = (seed % 5 != 0).then_some((seed >> 12) as i64 % 101 - 50);
            let old = slots[i];
            slots[i] = new;
            signed += usize::from(old.is_some()) + usize::from(new.is_some());
            edits.push((old, new));
        }
        calls.set(0);
        let got = live.apply(edits.iter().map(|(a, b)| (a.as_ref(), b.as_ref())));
        assert_eq!(calls.get(), signed);
        let accepted = slots.iter().copied().flatten().filter(|&x| x > 0);
        assert_eq!(got, (accepted.clone().sum(), accepted.count()));
        assert_eq!(got, live.value());
    }
}

#[test]
fn a_panicking_batch_never_publishes_a_prefix() {
    let mut live = sum()
        .fanout(count())
        .maintain(|s: &str| Some(s.parse::<i64>().unwrap()));
    live.apply([(None, Some("3")), (None, Some("7"))]);
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        live.apply([(Some("7"), None), (None, Some("invalid"))])
    }));
    assert!(failed.is_err());
    assert_eq!(live.value(), (10, 2));
}

#[test]
fn one_reactive_result_and_one_parse_per_signed_row() {
    root(|cx| {
        let rows = cx.keyed::<u32, &'static str>();
        cx.insert(rows, 1, "3");
        cx.insert(rows, 2, "7");
        let calls = Rc::new(Cell::new(0));
        let seen = calls.clone();
        let stats = rows
            .incremental_iter()
            .map(move |_, _, s| {
                seen.set(seen.get() + 1);
                s.parse::<i64>().unwrap()
            })
            .filter(|_, _, x| *x > 0)
            .fold_with(cx, sum().fanout(count()));
        let published = Rc::new(RefCell::new(Vec::new()));
        let log = published.clone();
        cx.effect(
            move |cx| cx[stats],
            move |_, pair| log.borrow_mut().push(pair),
        );
        cx.flush();
        assert_eq!(calls.get(), 2);
        cx.transaction(|cx| {
            cx.insert(rows, 2, "8");
            cx.insert(rows, 2, "-2");
        });
        assert_eq!(calls.get(), 4);
        assert_eq!(&*published.borrow(), &[(10, 2), (3, 1)]);
        cx.transaction(|cx| {
            cx.remove(rows, &1);
            cx.insert(rows, 3, "3");
        });
        assert_eq!(cx[stats], (3, 1));
        assert_eq!(calls.get(), 6);
        assert_eq!(published.borrow().len(), 2);
        #[cfg(feature = "oracle")]
        assert!(cx.__oracle().is_empty());
    });
}

#[test]
fn reactive_reads_rebuild_a_chain_and_invalidate_cached_members() {
    root(|cx| {
        let rows = cx.keyed::<u32, i64>();
        for k in 0..128 {
            cx.insert(rows, k, 1);
        }
        let factor = cx.input(2i64);
        let direct = rows
            .incremental_iter()
            .map(move |cx, _, x| x * cx[factor])
            .fold_with(cx, sum().fanout(count()));
        let hits = Rc::new(Cell::new(0));
        let count_hits = hits.clone();
        let mapped = cx.map(rows, move |cx, k: &u32, x: &i64| {
            count_hits.set(count_hits.get() + 1);
            if *k == 0 { x * cx[factor] } else { *x }
        });
        let cached = mapped.incremental_iter().fold_with(cx, sum().fanout(count()));
        assert_eq!(cx[direct], (256, 128));
        assert_eq!(cx[cached], (129, 128));
        hits.set(0);
        cx[factor] = 5;
        assert_eq!(cx[direct], (640, 128));
        assert_eq!(cx[cached], (132, 128));
        assert_eq!(hits.get(), 1);
        cx.remove(rows, &0);
        assert_eq!(cx[cached], (127, 127));
    });
}

#[test]
fn retained_integer_pair_has_no_row_storage_and_accepts_boundary_values() {
    let mut live = sum()
        .fanout(count())
        .maintain(|&v: &i32| Some(i64::from(v)));
    assert_eq!(
        std::mem::size_of_val(&live),
        std::mem::size_of::<(i64, usize)>()
    );
    let (min, max) = (i32::MIN, i32::MAX);
    assert_eq!(
        live.apply([(None, Some(&min)), (None, Some(&max))]),
        (-1, 2)
    );
    assert_eq!(
        live.apply([(Some(&min), Some(&max))]),
        (2 * i64::from(max), 2)
    );
    assert_eq!(live.apply([(Some(&max), None), (Some(&max), None)]), (0, 0));
}

#[test]
fn paired_chain_matches_a_dashboard_after_every_transaction() {
    root(|cx| {
        let table = cx.keyed::<u32, i64>();
        let stats = table
            .incremental_iter()
            .filter(|_, _, x| *x > 0)
            .fold_with(cx, sum().fanout(count()));
        let mut model = [None; 131];
        let mut seed = 13u32;
        for round in 0..200 {
            cx.transaction(|cx| {
                for _ in 0..(round % 19) {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    let k = seed as usize % model.len();
                    if seed % 4 == 0 {
                        cx.remove(table, &(k as u32));
                        model[k] = None;
                    } else {
                        let x = ((seed >> 12) % 201) as i64 - 100;
                        cx.insert(table, k as u32, x);
                        model[k] = Some(x);
                    }
                }
            });
            let values = model.iter().flatten().copied().filter(|&x| x > 0);
            assert_eq!(cx[stats], (values.clone().sum(), values.count()));
        }
    });
}

#[test]
fn incremental_chains_and_snapshot_iterators_have_distinct_roles() {
    root(|cx| {
        let rows = cx.keyed::<u32, i64>();
        cx.insert(rows, 1, 3);
        let positives = rows.incremental_iter().filter(|_, _, v| *v > 0).collect(cx);
        let mapped = cx.map(positives, |_, _, v| 2 * v);
        let live = mapped.incremental_iter().fold_with(cx, sum().fanout(count()));
        let total = positives.incremental_iter().sum(cx);
        let snapshot: Vec<_> = cx.iter(positives).map(|(_, v)| *v).collect();
        assert_eq!(cx[live], (6, 1));
        cx.insert(rows, 2, 7);
        assert_eq!(cx[live], (20, 2));
        assert_eq!(cx[total], 10);
        assert_eq!(snapshot.iter().copied().sum::<i64>(), 3);
    });
}

#[test]
fn bulk_edits_wake_once_per_pull_and_keep_per_key_readers_live() {
    root(|cx| {
        let rows = cx.keyed_dense::<u32, i64>(|&k| k);
        for k in 0..256 {
            cx.insert(rows, k, 1);
        }
        let visits = Rc::new(Cell::new(0));
        let calls = visits.clone();
        let stats = rows
            .incremental_iter()
            .inspect(move |_, _, _| calls.set(calls.get() + 1))
            .fold_with(cx, sum().fanout(count()));
        let key = cx.derive(move |cx| cx.get(rows, &255).copied());
        let missing = cx.derive(move |cx| cx.get(rows, &256).copied());
        let published = Rc::new(RefCell::new(Vec::new()));
        let log = published.clone();
        cx.effect(
            move |cx| cx[stats],
            move |_, pair| log.borrow_mut().push(pair),
        );
        cx.flush();
        assert_eq!((cx[key], cx[missing]), (Some(1), None));
        visits.set(0);
        cx.transaction(|cx| {
            cx.update_keys(rows, &[256, 512, 0, 255, 255], |_, v| *v += 1);
            assert_eq!(cx[key], Some(3));
            assert_eq!(cx[stats], (259, 256));
            assert_eq!(visits.get(), 4);
            let all: Vec<_> = (0..256).collect();
            cx.update_keys(rows, &all, |_, v| *v += 1);
            assert_eq!(cx[stats], (515, 256));
            assert_eq!(visits.get(), 516);
            cx.update_keys(rows, &[255, 0], |_, v| *v -= 1);
            assert_eq!(published.borrow().len(), 1);
        });
        assert_eq!(visits.get(), 520);
        assert_eq!(&*published.borrow(), &[(256, 256), (513, 256)]);
        assert_eq!((cx[key], cx[missing]), (Some(3), None));
        #[cfg(feature = "oracle")]
        assert!(cx.__oracle().is_empty());
    });
}

#[test]
fn bulk_edits_reach_independently_pulled_folds_maps_and_snapshots() {
    root(|cx| {
        let rows = cx.keyed::<u32, i64>();
        for k in 1..=3 {
            cx.insert(rows, k, i64::from(k));
        }
        let total = rows.incremental_iter().sum(cx);
        let positives = rows.incremental_iter().filter(|_, _, v| *v > 0).count(cx);
        let doubled = cx.map(rows, |_, _, v| 2 * v).incremental_iter().sum(cx);
        let snapshot = cx.derive(move |cx| cx.iter(rows).map(|(_, v)| v * v).sum::<i64>());
        assert_eq!(
            (cx[total], cx[positives], cx[doubled], cx[snapshot]),
            (6, 3, 12, 14)
        );
        cx.update_keys(rows, &[1, 2, 2], |_, v| *v -= 2);
        assert_eq!(cx[total], 0);
        cx.update_keys(rows, &[2, 3, 4], |_, v| *v += 1);
        assert_eq!(
            (cx[total], cx[positives], cx[doubled], cx[snapshot]),
            (2, 1, 4, 18)
        );
        #[cfg(feature = "oracle")]
        assert!(cx.__oracle().is_empty());
    });
}
