//! What a change costs grows with what it changes, not with what exists:
//! a [`Which`](craft_reactive::Which)'s rows, a projection's keys, and a
//! collection's length.

use craft_reactive::Chain;
use craft_reactive::root;
use std::cell::Cell;

/// A new choice runs the old and the new key's rows, and asking about
/// keys outside any rule makes no nodes.
#[test]
fn a_choice_runs_two_rows_of_many() {
    let runs: Vec<Cell<u32>> = (0..500).map(|_| Cell::new(0)).collect();
    root(|cx| {
        let runs = &runs;
        let chosen = cx.input(0u32);
        let selected = cx.which(move |cx| cx[chosen]);
        let rows: Vec<_> = (0..500u32).map(|id| cx.derive(move |cx| { runs[id as usize].set(runs[id as usize].get() + 1); selected.is(cx, &id) })).collect();
        macro_rules! read { ($cx:expr) => { rows.iter().map(|r| $cx[*r]).filter(|b| *b).count() } }
        assert_eq!(read!(cx), 1);
        for step in 1..50u32 {
            let before: Vec<u32> = runs.iter().map(Cell::get).collect();
            cx.transaction(|cx| cx[chosen] = step * 7 % 500);
            assert_eq!(read!(cx), 1);
            let ran = runs.iter().zip(&before).filter(|(r, b)| r.get() != **b).count();
            assert_eq!(ran, 2, "the old and the new row");
            assert!(cx[rows[(step * 7 % 500) as usize]]);
        }
        let nodes = cx.__node_count();
        for key in 1000..1100u32 { assert!(!selected.is(cx, &key)); }
        assert_eq!(cx.__node_count(), nodes, "no node for a key asked about outside a rule");
        assert_eq!(*selected.get(cx), 49 * 7 % 500);
    });
}

/// A scope's `which` frees its key nodes with the scope.
#[test]
fn a_scoped_choices_key_nodes_go_with_its_scope() {
    root(|cx| {
        let chosen = cx.input(0u32);
        let mut nodes = None;
        for round in 0..20u32 {
            let (child, ()) = cx.scope(|cx| {
                let selected = cx.which(move |cx| cx[chosen]);
                for id in 0..30u32 { let _ = cx.derive(move |cx| selected.is(cx, &(id + round))); }
            });
            cx.transaction(|cx| cx[chosen] = round);
            cx.dispose_scope(child);
            let now = cx.__node_count();
            assert!(nodes.is_none_or(|n| now <= n), "freed ids are reused: {now} after {nodes:?}");
            nodes.get_or_insert(now);
        }
    });
}

/// A projection's run marks the keys it changed: a reader of a key the
/// run left alone does not run, however many keys the projection holds or
/// has held.
#[test]
fn a_projection_marks_only_the_keys_it_changed() {
    let (near, far) = (Cell::new(0), Cell::new(0));
    root(|cx| {
        let at = cx.input(0u32);
        // A window of 100 keys moving through 1,000.
        let window = cx.project(move |cx, out| {
            let n = cx[at];
            out.remove(&((n + 900) % 1000));
            out.insert(n % 1000, n);
        });
        let newest = cx.derive(|cx| { near.set(near.get() + 1); cx.get(window, &(cx[at] % 1000)).copied() });
        let fixed = cx.derive(|cx| { far.set(far.get() + 1); cx.get(window, &999).copied() });
        let absent = cx.derive(|cx| cx.get(window, &5000).copied());
        assert_eq!((cx[newest], cx[fixed], cx[absent]), (Some(0), None, None));
        for n in 1..998u32 {
            cx[at] = n;
            assert_eq!(cx[newest], Some(n));
            assert_eq!(cx[fixed], None);
        }
        assert_eq!(far.get(), 1, "key 999 never changed");
        assert_eq!(near.get(), 998);
        assert_eq!(cx.len(window), 100);
        cx[at] = 999;
        assert_eq!(cx[fixed], Some(999));
        assert_eq!(far.get(), 2);
        assert_eq!(cx[absent], None);
    });
}

/// A filter_map over a projection: its entries follow the projection's
/// keys, which read the projection's driver.
#[test]
fn a_filter_map_of_a_projection_follows_its_keys() {
    root(|cx| {
        let at = cx.input(1u32);
        let window = cx.project(move |cx, out| { let n = cx[at]; out.clear(); for k in n..n + 5 { out.insert(k, k * 10); } });
        let even = window.incremental().filter_map(|_, &k, &v| (k % 2 == 0).then_some(v)).collect(cx);
        let four = cx.derive(|cx| cx.get(even, &4).copied());
        assert_eq!((cx[four], cx.len(even)), (Some(40), 2));
        cx[at] = 5;
        assert_eq!((cx[four], cx.len(even)), (None, 2));
        assert_eq!(cx.get(even, &6).copied(), Some(60));
        cx[at] = 3;
        assert_eq!((cx[four], cx.len(even)), (Some(40), 2));
    });
}

/// `len` is a count kept as keys come and go, through every way they do.
#[test]
fn len_follows_inserts_removals_and_projections() {
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        let len = cx.derive(|cx| cx.len(items));
        assert_eq!(cx[len], 0);
        for k in 0..50 { cx.insert(items, k, k); }
        cx.insert(items, 3, 30);
        assert_eq!(cx[len], 50);
        for k in (0..50).step_by(3) { cx.remove(items, &k); }
        cx.remove(items, &0);
        assert_eq!(cx[len], 33);
        let odd = items.incremental().filter_map(|_, _, &v| (v % 2 == 1).then_some(v)).collect(cx);
        let odd_len = cx.derive(|cx| cx.len(odd));
        macro_rules! odd { ($cx:expr) => { $cx.iter(items).filter(|(_, v)| **v % 2 == 1).count() } }
        assert_eq!(cx[odd_len], odd!(cx));
        *cx.get_mut(items, &1).unwrap() = 2;
        cx.insert(items, 0, 7);
        assert_eq!(cx[odd_len], odd!(cx));
        let bound = cx.input(10u32);
        let below = cx.project(move |cx, out| out.reconcile(cx.iter(items).filter(|(_, v)| **v < cx[bound]).map(|(k, v)| (*k, *v))));
        let below_len = cx.derive(|cx| cx.len(below));
        macro_rules! below { ($cx:expr, $b:expr) => { $cx.iter(items).filter(|(_, v)| **v < $b).count() } }
        assert_eq!(cx[below_len], below!(cx, 10));
        cx[bound] = 40;
        assert_eq!(cx[below_len], below!(cx, 40));
        cx[bound] = 0;
        assert_eq!(cx[below_len], 0);
    });
}
