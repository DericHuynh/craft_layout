//! The Dioxus bridge: a component reruns when a cell it read changes, and
//! only then (a derived value recomputed to the same result reruns
//! nothing); a context is woken by the cells it read, not others.

use craft_planes::dioxus::{use_store, Store};
use craft_planes::{Derived, Input};
use dioxus_core::{Element, NoOpMutations, ReactiveContext, ScopeId, VNode, VirtualDom, use_hook};
use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

thread_local! {
    static RENDERS: Cell<u32> = const { Cell::new(0) };
    static HANDLES: RefCell<Option<(Store, Input<u64>, Derived<u64>)>> = const { RefCell::new(None) };
}

fn app() -> Element {
    let store = use_store();
    let (count, parity) = use_hook(|| store.write(|cx| {
        let count = cx.input(1u64);
        let parity = cx.derive(move |cx| cx[count] % 2);
        (count, parity)
    }));
    HANDLES.with(|h| *h.borrow_mut() = Some((store.clone(), count, parity)));
    RENDERS.with(|r| r.set(r.get() + 1));
    // The component reads the parity only.
    let _ = store.get(parity);
    VNode::empty()
}

fn settle(dom: &mut VirtualDom) {
    dom.process_events();
    dom.render_immediate(&mut NoOpMutations);
}

#[test]
fn a_component_reruns_only_when_what_it_read_changed() {
    let mut dom = VirtualDom::new(app);
    dom.rebuild_in_place();
    let renders = || RENDERS.with(|r| r.get());
    assert_eq!(renders(), 1);
    let (store, count, _) = HANDLES.with(|h| h.borrow().clone()).unwrap();
    // 1 -> 3: the parity stays odd, the component does not rerun.
    store.write(|cx| cx[count] = 3);
    settle(&mut dom);
    assert_eq!(renders(), 1, "the parity did not change");
    // 3 -> 4: it does.
    store.write(|cx| cx[count] = 4);
    settle(&mut dom);
    assert_eq!(renders(), 2, "the parity changed");
    // Several writes in one go: one rerun, for the value at the end.
    store.write(|cx| { cx[count] = 5; cx[count] = 7; });
    settle(&mut dom);
    assert_eq!(renders(), 3);
}

#[test]
fn a_reactive_context_is_woken_by_what_it_read() {
    let dom = VirtualDom::new(|| VNode::empty());
    dom.in_scope(ScopeId::ROOT, || {
        let store = Store::new();
        let (a, b) = store.write(|cx| (cx.input(1u64), cx.input(2u64)));
        let woken = |n: &Arc<AtomicU32>| n.load(Ordering::Relaxed);
        let (na, nb) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
        let (ca, cb) = (na.clone(), nb.clone());
        let ra = ReactiveContext::new_with_callback(move || { ca.fetch_add(1, Ordering::Relaxed); }, ScopeId::ROOT, std::panic::Location::caller());
        let rb = ReactiveContext::new_with_callback(move || { cb.fetch_add(1, Ordering::Relaxed); }, ScopeId::ROOT, std::panic::Location::caller());
        assert_eq!(ra.run_in(|| store.get(a)), 1);
        assert_eq!(rb.run_in(|| store.get(b)), 2);
        store.write(|cx| cx[a] = 10);
        assert_eq!((woken(&na), woken(&nb)), (1, 0));
        store.write(|cx| cx[b] = 20);
        assert_eq!((woken(&na), woken(&nb)), (1, 1));
        // Written to the same value: a `u64`'s old value was kept and
        // compared, so it wakes nothing.
        store.write(|cx| cx[a] = 10);
        assert_eq!(woken(&na), 1);
    });
}

#[test]
fn a_sync_store_written_on_another_thread_wakes_its_reader() {
    use craft_planes::dioxus::SyncStore;
    let dom = VirtualDom::new(|| VNode::empty());
    dom.in_scope(ScopeId::ROOT, || {
        let store = SyncStore::new();
        let (a, doubled) = store.write(|cx| { let a = cx.input(1u64); (a, cx.derive(move |cx| cx[a] * 2)) });
        let woken = Arc::new(AtomicU32::new(0));
        let w = woken.clone();
        let rc = ReactiveContext::new_with_callback(move || { w.fetch_add(1, Ordering::Relaxed); }, ScopeId::ROOT, std::panic::Location::caller());
        assert_eq!(rc.run_in(|| store.get(doubled)), 2);
        let writer = store.clone();
        std::thread::spawn(move || writer.write(|cx| cx[a] = 5)).join().unwrap();
        assert_eq!(woken.load(Ordering::Relaxed), 1);
        assert_eq!(store.get(doubled), 10);
    });
}

#[test]
fn writing_the_same_value_wakes_nothing() {
    let dom = VirtualDom::new(|| VNode::empty());
    dom.in_scope(ScopeId::ROOT, || {
        let store = Store::new();
        let a = store.write(|cx| cx.input(1u64));
        let woken = Arc::new(AtomicU32::new(0));
        let w = woken.clone();
        let rc = ReactiveContext::new_with_callback(move || { w.fetch_add(1, Ordering::Relaxed); }, ScopeId::ROOT, std::panic::Location::caller());
        rc.run_in(|| store.get(a));
        store.write(|cx| cx.set(a, 1));
        assert_eq!(woken.load(Ordering::Relaxed), 0, "the same value");
        store.write(|cx| cx.set(a, 2));
        assert_eq!(woken.load(Ordering::Relaxed), 1);
        // `cx[a] = v` with the value it has: a `u64` is `Copy`, its old value
        // was kept and compared when the watcher pulled: no change.
        store.write(|cx| cx[a] = 2);
        assert_eq!(woken.load(Ordering::Relaxed), 1);
        // There and back between two pulls: no change either.
        store.write(|cx| { cx[a] = 3; cx[a] = 2; });
        assert_eq!(woken.load(Ordering::Relaxed), 1);
        store.write(|cx| cx[a] = 3);
        assert_eq!(woken.load(Ordering::Relaxed), 2);
    });
}

#[test]
fn a_value_that_is_not_copy_counts_every_write() {
    let dom = VirtualDom::new(|| VNode::empty());
    dom.in_scope(ScopeId::ROOT, || {
        let store = Store::new();
        let s = store.write(|cx| cx.input(String::from("a")));
        let woken = Arc::new(AtomicU32::new(0));
        let w = woken.clone();
        let rc = ReactiveContext::new_with_callback(move || { w.fetch_add(1, Ordering::Relaxed); }, ScopeId::ROOT, std::panic::Location::caller());
        rc.run_in(|| store.get(s));
        // Its old value could only be kept by a clone: the write is a change.
        store.write(|cx| cx[s] = String::from("a"));
        assert_eq!(woken.load(Ordering::Relaxed), 1);
        // `set` compares (the new value against the one there): no change.
        store.write(|cx| cx.set(s, String::from("a")));
        assert_eq!(woken.load(Ordering::Relaxed), 1);
    });
}
