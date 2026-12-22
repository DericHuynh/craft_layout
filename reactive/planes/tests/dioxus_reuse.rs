#![cfg(feature = "dioxus")]
//! A cell in the place of a disposed one has readers of its own.
use craft_planes::dioxus::{Store, SyncStore};
use dioxus_core::{ReactiveContext, ScopeId, VNode, VirtualDom};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

fn context() -> (ReactiveContext, Arc<AtomicU32>) {
    let n = Arc::new(AtomicU32::new(0));
    let w = n.clone();
    (ReactiveContext::new_with_callback(move || { w.fetch_add(1, Ordering::Relaxed); }, ScopeId::ROOT, std::panic::Location::caller()), n)
}

#[test]
fn a_store_wakes_the_reader_of_a_cell_in_a_reused_place() {
    let dom = VirtualDom::new(|| VNode::empty());
    dom.in_scope(ScopeId::ROOT, || {
        let store = Store::new();
        let (old, a) = store.write(|cx| cx.scope(|cx| cx.input(1u64)));
        let (ra, _) = context();
        assert_eq!(ra.run_in(|| store.get(a)), 1);
        // The row goes, another comes: its cell takes the place.
        store.write(|cx| cx.dispose(old));
        let (_, b) = store.write(|cx| cx.scope(|cx| cx.input(2u64)));
        let (rb, woken) = context();
        assert_eq!(rb.run_in(|| store.get(b)), 2);
        store.write(|cx| cx[b] = 3);
        assert_eq!(woken.load(Ordering::Relaxed), 1);
    });
}

#[test]
fn a_sync_store_wakes_the_reader_of_a_cell_in_a_reused_place() {
    let dom = VirtualDom::new(|| VNode::empty());
    dom.in_scope(ScopeId::ROOT, || {
        let store = SyncStore::new();
        let (old, a) = store.write(|cx| cx.scope(|cx| cx.input(1u64)));
        let (ra, _) = context();
        assert_eq!(ra.run_in(|| store.get(a)), 1);
        store.write(|cx| cx.dispose(old));
        let (_, b) = store.write(|cx| cx.scope(|cx| cx.input(2u64)));
        let (rb, woken) = context();
        assert_eq!(rb.run_in(|| store.get(b)), 2);
        store.write(|cx| cx[b] = 3);
        assert_eq!(woken.load(Ordering::Relaxed), 1);
    });
}

#[test]
fn watchers_of_disposed_cells_go() {
    let dom = VirtualDom::new(|| VNode::empty());
    dom.in_scope(ScopeId::ROOT, || {
        let store = Store::new();
        for i in 0..2000u64 {
            let (scope, a) = store.write(|cx| cx.scope(|cx| cx.input(i)));
            let hold = store.write(|cx| cx.scope(|cx| cx.input(i)));
            let (rc, woken) = context();
            assert_eq!(rc.run_in(|| store.get(a)), i);
            // Another place each time, so no watcher is reused.
            store.write(|cx| cx[a] += 1);
            assert_eq!(woken.load(Ordering::Relaxed), 1, "row {i}");
            store.write(|cx| { cx.dispose(scope); cx.dispose(hold.0); });
        }
        assert!(store.write(|cx| cx.__census().effects) < 100);
    });
}

#[test]
fn a_cell_written_and_disposed_at_once() {
    let dom = VirtualDom::new(|| VNode::empty());
    dom.in_scope(ScopeId::ROOT, || {
        let store = Store::new();
        let (scope, (a, d)) = store.write(|cx| cx.scope(|cx| { let a = cx.input(1u64); (a, cx.derive(move |cx| cx[a] + 1)) }));
        let (rc, _) = context();
        assert_eq!(rc.run_in(|| store.get(a) + store.get(d)), 3);
        store.write(|cx| { cx[a] = 2; cx.dispose(scope); });
        store.write(|_| ());
    });
}

#[test]
fn a_cell_first_read_inside_another_cells_read_wakes_its_reader() {
    let dom = VirtualDom::new(|| VNode::empty());
    dom.in_scope(ScopeId::ROOT, || {
        let store = Store::new();
        let (rows, cells) = store.write(|cx| { let cells = [cx.input(1u64), cx.input(2)]; (cx.input(cells.to_vec()), cells) });
        let (rc, woken) = context();
        // A list component: its rows' cells read as it goes over the list.
        let total = || store.read(rows, |rows| rows.iter().map(|&c| store.get(c)).sum::<u64>());
        assert_eq!(rc.run_in(total), 3);
        store.write(|cx| cx[cells[1]] = 5);
        assert_eq!(woken.load(Ordering::Relaxed), 1);
        assert_eq!(rc.run_in(total), 6);
        store.write(|cx| cx[cells[0]] = 5);
        store.write(|cx| cx[cells[1]] = 6);
        assert_eq!(woken.load(Ordering::Relaxed), 3);
        assert_eq!(rc.run_in(total), 11);
    });
}
