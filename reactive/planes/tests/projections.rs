//! Collections a cell writes: `project` (a rule through a `Draft`) and a
//! chain's `collect` by key; read as collections, chained again. Ported
//! from craft_reactive's `keyed.rs`, `chains.rs`, `scaling.rs`,
//! `scopes.rs`, `best.rs`.

use craft_planes::{root, Cx, Draft, Keyed};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

fn by_channel(cx: &Cx, out: &mut Draft<'_, char, Vec<u32>>, messages: Keyed<u32, (char, u32)>) {
    let mut groups = BTreeMap::<char, Vec<(u32, u32)>>::new();
    for (&id, &(ch, at)) in cx.iter(messages) { groups.entry(ch).or_default().push((at, id)); }
    out.reconcile(groups.into_iter().map(|(ch, mut v)| { v.sort(); (ch, v.into_iter().map(|(_, id)| id).collect()) }));
}

#[test]
fn a_projection_groups_and_reruns_only_changed_groups() {
    let runs = Rc::new(RefCell::new(Vec::new()));
    root(|cx| {
        let messages = cx.keyed::<u32, (char, u32)>();
        for (id, ch, at) in [(1, 'a', 30), (2, 'a', 10), (3, 'b', 20), (4, 'a', 20)] { cx.insert(messages, id, (ch, at)); }
        let channels = cx.project(move |cx, out| by_channel(cx, out, messages));
        let (r1, r2) = (runs.clone(), runs.clone());
        let a = cx.derive(move |cx| { r1.borrow_mut().push('a'); cx.get(channels, &'a').cloned().unwrap_or_default() });
        let b = cx.derive(move |cx| { r2.borrow_mut().push('b'); cx.get(channels, &'b').cloned().unwrap_or_default() });
        let names = cx.derive(move |cx| cx.keys(channels).copied().collect::<String>());
        assert_eq!((cx[a].clone(), cx[b].clone(), cx[names].clone()), (vec![2, 4, 1], vec![3], "ab".into()));
        runs.borrow_mut().clear();
        cx.insert(messages, 5, ('b', 5));
        assert_eq!((cx[a].clone(), cx[b].clone()), (vec![2, 4, 1], vec![5, 3]));
        assert_eq!(*runs.borrow(), vec!['b'], "channel a did not change");
        cx.get_mut(messages, &1).unwrap().0 = 'c';
        assert_eq!((cx[a].clone(), cx[names].clone()), (vec![2, 4], "abc".into()), "slot order");
        cx.remove(messages, &3);
        cx.remove(messages, &5);
        assert_eq!((cx[b].clone(), cx[names].clone()), (vec![], "ac".into()));
        assert_eq!(cx.get(channels, &'z'), None);
    });
}

/// A selection: one entry for the selected row, so changing it runs two
/// rows, not every row.
#[test]
fn a_projection_is_a_selection() {
    let runs = Rc::new(Cell::new(0));
    root(|cx| {
        let selected = cx.input(Some(3u32));
        let is_selected = cx.project(move |cx, out| out.reconcile(cx[selected].map(|id| (id, ()))));
        let rows: Vec<_> = (0..10u32).map(|i| {
            let runs = runs.clone();
            cx.derive(move |cx| { runs.set(runs.get() + 1); cx.get(is_selected, &i).is_some() })
        }).collect();
        for r in &rows { let _ = cx[*r]; }
        runs.set(0);
        cx.set(selected, Some(7));
        let highlighted: Vec<bool> = rows.iter().map(|r| cx[*r]).collect();
        assert_eq!(highlighted.iter().filter(|&&h| h).count(), 1);
        assert!(highlighted[7]);
        assert_eq!(runs.get(), 2, "rows 3 and 7");
    });
}

#[test]
fn a_fold_over_a_collected_chain() {
    root(|cx| {
        let tasks = cx.keyed::<u32, (bool, u32)>();
        for (id, done, hours) in [(1, false, 3), (2, true, 5), (3, false, 1)] { cx.insert(tasks, id, (done, hours)); }
        let open = tasks.incremental().filter_map(|_: &Cx, _, &(done, h): &(bool, u32)| (!done).then_some(h)).collect(cx);
        let hours = open.incremental().sum(cx);
        assert_eq!(cx[hours], 4);
        cx.get_mut(tasks, &2).unwrap().0 = false;
        assert_eq!(cx[hours], 9);
        cx.remove(tasks, &1);
        assert_eq!((cx[hours], cx.len(open)), (6, 2));
    });
}

/// Stages run per entry into the collected collection; a chain over it
/// folds again.
#[test]
fn collect_composes_and_reads_cells() {
    let runs = Rc::new(Cell::new(0));
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..10 { cx.insert(items, k, k); }
        let factor = cx.input(2u32);
        let r = runs.clone();
        let out = items.incremental()
            .map(move |cx: &Cx, _, &v: &u32| { r.set(r.get() + 1); v * cx[factor] })
            .filter(|_, &k, _| k % 2 == 0)
            .filter_map(|_, _, &v| (v != 8).then_some(v + 1))
            .collect(cx);
        let total = out.incremental().sum(cx);
        // Keys 0, 2, 6, 8 (4 gives 8, left out): 1 + 5 + 13 + 17.
        assert_eq!(cx[total], 36);
        assert_eq!(runs.get(), 10, "each entry's stages once");
        *cx.get_mut(items, &3).unwrap() = 30;
        assert_eq!(cx[total], 36, "an odd key is filtered out");
        assert_eq!(runs.get(), 11, "one entry ran");
        cx[factor] = 3;
        assert_eq!(cx[total], 1 + 7 + 13 + 19 + 25);
        assert_eq!(runs.get(), 21, "every entry read the factor");
        assert_eq!(cx.get(out, &4).copied(), Some(13));
    });
}

/// A projection's rule may read other cells, and projections compose.
#[test]
fn projections_read_cells_and_compose() {
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..10 { cx.insert(items, k, k); }
        let threshold = cx.input(5u32);
        let above = items.incremental().filter_map(move |cx: &Cx, _, &v: &u32| (v >= cx[threshold]).then_some(v)).collect(cx);
        let even = above.incremental().filter_map(|_: &Cx, _, &v: &u32| (v % 2 == 0).then_some(v)).collect(cx);
        let count = cx.derive(move |cx| (cx.len(above), cx.len(even)));
        assert_eq!(cx[count], (5, 2));
        cx[threshold] = 8;
        assert_eq!(cx[count], (2, 1));
        cx.insert(items, 20, 9);
        assert_eq!(cx[count], (3, 1));
    });
}

#[test]
fn a_projection_matches_a_from_scratch_grouping() {
    let mut seed = 0x853c49e6748fea9bu64;
    let mut next = move |n: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % n };
    for _ in 0..60 {
        // Read one random group per step, so groups go stale between reads.
        let steps: Vec<(u64, u64, u64, u64)> = (0..50).map(|_| (next(3), next(15), next(40), next(4))).collect();
        root(|cx| {
            let mut model = BTreeMap::<u64, u64>::new();
            let items = cx.keyed::<u64, u64>();
            let by_tens = cx.project(move |cx, out| {
                let mut groups = BTreeMap::<u64, Vec<(u64, u64)>>::new();
                for (&k, &v) in cx.iter(items) { groups.entry(v / 10).or_default().push((v, k)); }
                out.reconcile(groups.into_iter().map(|(g, mut v)| { v.sort(); (g, v.into_iter().map(|(_, k)| k).collect::<Vec<_>>()) }));
            });
            let readers: Vec<_> = (0..4u64).map(|g| cx.derive(move |cx| cx.get(by_tens, &g).cloned().unwrap_or_default())).collect();
            for &(op, key, value, g) in &steps {
                match op {
                    0 | 1 => { cx.insert(items, key, value); model.insert(key, value); }
                    _ => { cx.remove(items, &key); model.remove(&key); }
                }
                let mut want: Vec<(u64, u64)> = model.iter().filter(|(_, v)| *v / 10 == g).map(|(k, v)| (*v, *k)).collect();
                want.sort();
                assert_eq!(cx[readers[g as usize]], want.into_iter().map(|(_, k)| k).collect::<Vec<_>>());
            }
        });
    }
}

/// A projection's run marks the keys it changed: a reader of a key the
/// run left alone does not run, however many keys it holds or has held.
#[test]
fn a_projection_marks_only_the_keys_it_changed() {
    let (near, far) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    root(|cx| {
        let at = cx.input(0u32);
        // A window of 100 keys moving through 1,000.
        let window = cx.project(move |cx, out| {
            let n = cx[at];
            out.remove(&((n + 900) % 1000));
            out.insert(n % 1000, n);
        });
        let (n2, f2) = (near.clone(), far.clone());
        let newest = cx.derive(move |cx| { n2.set(n2.get() + 1); cx.get(window, &(cx[at] % 1000)).copied() });
        let fixed = cx.derive(move |cx| { f2.set(f2.get() + 1); cx.get(window, &999).copied() });
        let absent = cx.derive(move |cx| cx.get(window, &5000).copied());
        assert_eq!((cx[newest], cx[fixed], cx[absent]), (Some(0), None, None));
        for n in 1..998u32 {
            cx[at] = n;
            assert_eq!(cx[newest], Some(n));
            assert_eq!(cx[fixed], None);
        }
        assert_eq!(near.get(), 998);
        assert_eq!(cx.len(window), 100);
        cx[at] = 999;
        assert_eq!(cx[fixed], Some(999));
        assert_eq!(cx[absent], None);
    });
}

/// A filter_map over a projection: its entries follow the projection's
/// keys.
#[test]
fn a_filter_map_of_a_projection_follows_its_keys() {
    root(|cx| {
        let at = cx.input(1u32);
        let window = cx.project(move |cx, out| { let n = cx[at]; out.clear(); for k in n..n + 5 { out.insert(k, k * 10); } });
        let even = window.incremental().filter_map(|_: &Cx, &k: &u32, &v: &u32| (k % 2 == 0).then_some(v)).collect(cx);
        let four = cx.derive(move |cx| cx.get(even, &4).copied());
        assert_eq!((cx[four], cx.len(even)), (Some(40), 2));
        cx[at] = 5;
        assert_eq!((cx[four], cx.len(even)), (None, 2));
        assert_eq!(cx.get(even, &6).copied(), Some(60));
        cx[at] = 3;
        assert_eq!((cx[four], cx.len(even)), (Some(40), 2));
    });
}

#[test]
fn len_follows_inserts_removals_and_projections() {
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        let len = cx.derive(move |cx| cx.len(items));
        assert_eq!(cx[len], 0);
        for k in 0..50 { cx.insert(items, k, k); }
        cx.insert(items, 3, 30);
        assert_eq!(cx[len], 50);
        for k in (0..50).step_by(3) { cx.remove(items, &k); }
        cx.remove(items, &0);
        assert_eq!(cx[len], 33);
        let odd = items.incremental().filter_map(|_: &Cx, _, &v: &u32| (v % 2 == 1).then_some(v)).collect(cx);
        let odd_len = cx.derive(move |cx| cx.len(odd));
        macro_rules! odd { ($cx:expr) => { $cx.iter(items).filter(|(_, v)| **v % 2 == 1).count() } }
        assert_eq!(cx[odd_len], odd!(cx));
        *cx.get_mut(items, &1).unwrap() = 2;
        cx.insert(items, 0, 7);
        assert_eq!(cx[odd_len], odd!(cx));
        let bound = cx.input(10u32);
        let below = cx.project(move |cx, out| out.reconcile(cx.iter(items).filter(|(_, v)| **v < cx[bound]).map(|(k, v)| (*k, *v))));
        let below_len = cx.derive(move |cx| cx.len(below));
        macro_rules! below { ($cx:expr, $b:expr) => { $cx.iter(items).filter(|(_, v)| **v < $b).count() } }
        assert_eq!(cx[below_len], below!(cx, 10));
        cx[bound] = 40;
        assert_eq!(cx[below_len], below!(cx, 40));
        cx[bound] = 0;
        assert_eq!(cx[below_len], 0);
    });
}

/// A scope's projection goes with it; the source it read stays whole.
#[test]
fn a_scopes_projection_is_freed_with_it() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    root(|cx| {
        let source = cx.keyed::<u32, u32>();
        cx.transaction(|cx| for k in 0..5 { cx.insert(source, k, k * 10); });
        for round in 0..200u32 {
            let s = seen.clone();
            let (child, ()) = cx.scope(|cx| {
                let evens = source.incremental().filter_map(|_: &Cx, _, v: &u32| (v % 20 == 0).then_some(v + 1)).collect(cx);
                cx.effect(move |cx| (cx.get(evens, &2).copied(), cx.get(evens, &6).copied(), cx.len(evens)), move |_, v| s.borrow_mut().push(v));
            });
            cx.flush();
            if round == 0 {
                cx.transaction(|cx| { cx.insert(source, 6, 60); });
                assert_eq!(*seen.borrow(), [(Some(21), None, 3), (Some(21), Some(61), 4)], "the absent key arrived");
            }
            cx.dispose(child);
            if round == 0 { cx.transaction(|cx| { cx.remove(source, &6); }); }
        }
        assert_eq!(cx.len(source), 5, "the source stays whole");
        assert_eq!(seen.borrow().len(), 201, "each round's effect once, and round 0's insert");
    });
}

/// Extremes over a collected chain, and a scoped sink.
#[test]
fn over_a_projection_and_in_a_scope() {
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..20 { cx.insert(items, k, k * 3 % 11); }
        let even = items.incremental().filter_map(|_: &Cx, &k: &u32, &v: &u32| (k % 2 == 0).then_some(v)).collect(cx);
        let top = even.incremental().max(cx);
        let reference = |items: &BTreeMap<u32, u32>| items.iter().filter(|(k, _)| *k % 2 == 0).map(|(&k, &v)| (v, k)).max().map(|(v, k)| (k, v));
        let mut model: BTreeMap<u32, u32> = (0..20).map(|k| (k, k * 3 % 11)).collect();
        assert_eq!(cx[top], reference(&model));
        for k in [4, 10, 12] { cx.remove(items, &k); model.remove(&k); assert_eq!(cx[top], reference(&model)); }
        let (child, first) = cx.scope(|cx| { let low = even.incremental().min(cx); cx[low] });
        assert_eq!(first, model.iter().filter(|(k, _)| *k % 2 == 0).map(|(&k, &v)| (v, k)).min().map(|(v, k)| (k, v)));
        cx.dispose(child);
        cx.insert(items, 2, 0);
        model.insert(2, 0);
        assert_eq!(cx[top], reference(&model));
    });
}

/// A projection read in an effect: delivered once per change of what the
/// effect reads, in a transaction.
#[test]
fn a_projection_in_effects() {
    let shown = Rc::new(RefCell::new(Vec::new()));
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        let big = items.incremental().filter(|_: &Cx, _, &v: &u32| v >= 10).collect(cx);
        let s = shown.clone();
        cx.effect(move |cx| cx.iter(big).map(|(&k, _)| k).collect::<Vec<_>>(), move |_, v| s.borrow_mut().push(v));
        cx.flush();
        cx.transaction(|cx| { cx.insert(items, 1, 5); cx.insert(items, 2, 15); });
        cx.transaction(|cx| { cx.insert(items, 1, 6); });
        cx.transaction(|cx| { cx.insert(items, 1, 16); cx.remove(items, &2); });
        assert_eq!(*shown.borrow(), [vec![], vec![2], vec![1]]);
    });
}

/// A collected chain reading another projection by key, both changed
/// before a read: the outer one runs first (an item changed: just that
/// entry) and, reading the inner one, brings it up to date (a cell it
/// read changed: every entry). The inner one's new entries change keys
/// the outer one did not note; it folds them too.
#[test]
fn a_chain_over_a_projection_it_reads_by_key_sees_its_whole_refold() {
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..20 { cx.insert(items, k, k); }
        let cut = cx.input(10u32);
        let kept = items.incremental().filter_map(move |cx: &Cx, _: &u32, &v: &u32| (v < cx[cut]).then_some(())).collect(cx);
        let shown = items.incremental().filter_map(move |cx: &Cx, k: &u32, &v: &u32| cx.get(kept, k).map(|_| v)).collect(cx);
        let keys = cx.derive(move |cx| cx.keys(shown).copied().collect::<Vec<_>>());
        assert_eq!(cx[keys], (0..10).collect::<Vec<_>>());
        cx[cut] = 15;
        *cx.get_mut(items, &3).unwrap() = 30;
        assert_eq!(cx[keys], (0..15).filter(|&k| k != 3).collect::<Vec<_>>());
        cx[cut] = 5;
        *cx.get_mut(items, &3).unwrap() = 3;
        assert_eq!(cx[keys], (0..5).collect::<Vec<_>>());
    });
}
