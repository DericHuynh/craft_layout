//! Regression checks against the actual Planes dirty queue. The live gallery
//! additionally exercises the CLI, loader, compiler spans and the renderer.
use super::*;
use crate::{Cx, Shared};
use alloc::{rc::Rc, sync::Arc, vec};
use core::cell::Cell;
use core::sync::atomic::AtomicUsize;

fn install() {
    watch(env!("CARGO_MANIFEST_DIR"), || &[(file!(), "")]);
}

fn key<M: crate::Mode>(cx: &mut Cx<M>, slot: Id) -> Site {
    cx.g.get_mut().code_sites.locations[&slot]
}

#[test]
fn a_code_edit_follows_edges_across_owners_and_stops_at_equality() {
    install();
    let mut cx: Cx = Cx::new();
    let left = cx.input(10);
    let right = cx.input(10);
    let switch = Rc::new(Cell::new(false));
    let switched = switch.clone();
    let reads = Rc::new(Cell::new(0));
    let count = reads.clone();
    let root = cx.derive(move |cx| {
        count.set(count.get() + 1);
        if switched.get() { cx[right] } else { cx[left] }
    });
    let unrelated = Rc::new(Cell::new(0));
    let count = unrelated.clone();
    let sibling = cx.derive(move |cx| {
        count.set(count.get() + 1);
        cx[left]
    });
    let mounts = Rc::new(Cell::new(0));
    let mounted = mounts.clone();
    let downstream = Rc::new(Cell::new(0));
    let deliveries = Rc::new(Cell::new(0));
    let (computes, sends) = (downstream.clone(), deliveries.clone());
    cx.live_scope(move |cx| {
        mounted.set(mounted.get() + 1);
        let (computes, sends) = (computes.clone(), sends.clone());
        cx.effect(
            move |cx| {
                computes.set(computes.get() + 1);
                cx[root] + cx[sibling]
            },
            move |_, value| sends.set(value),
        );
    });
    cx.flush();
    let site = key(&mut cx, root.id);
    switch.set(true);
    publish(Some(vec![site]));
    cx.flush();
    assert_eq!(
        (reads.get(), downstream.get(), unrelated.get(), mounts.get()),
        (2, 1, 1, 1)
    );
    // An equal result still replaces the dependency edge.
    cx[left] = 11;
    cx.flush();
    assert_eq!((reads.get(), unrelated.get(), deliveries.get()), (2, 2, 21));
    cx[right] = 12;
    cx.flush();
    assert_eq!(deliveries.get(), 23);
    // Changing the code back now changes the value. Downstream work runs
    // once even when two patches arrived before this graph could flush.
    switch.set(false);
    publish(Some(vec![site]));
    publish(Some(vec![site]));
    cx.flush();
    assert_eq!(
        (reads.get(), downstream.get(), unrelated.get(), mounts.get()),
        (4, 4, 2, 1)
    );
    assert_eq!(deliveries.get(), 22);
}

#[test]
fn all_instances_of_a_site_refresh_lazily_and_retired_slots_are_forgotten() {
    install();
    let mut cx: Cx = Cx::new();
    let offset = Rc::new(Cell::new(0));
    let reads = Rc::new(Cell::new(0));
    let create = |cx: &mut Cx, n: i32| {
        let (offset, reads) = (offset.clone(), reads.clone());
        cx.scope(|cx| {
            cx.derive(move |_| {
                reads.set(reads.get() + 1);
                n + offset.get()
            })
        })
    };
    let (owner, retired) = create(&mut cx, 0);
    let (_, first) = create(&mut cx, 1);
    let (_, second) = create(&mut cx, 2);
    assert_eq!((cx[retired], cx[first], cx[second]), (0, 1, 2));
    let site = key(&mut cx, first.id);
    assert_eq!(key(&mut cx, second.id), site);
    cx.dispose(owner);
    cx.flush();
    assert!(
        !cx.g
            .get_mut()
            .code_sites
            .locations
            .contains_key(&retired.id)
    );
    offset.set(10);
    publish(Some(vec![site]));
    cx.flush();
    assert_eq!(reads.get(), 3);
    assert_eq!((cx[first], cx[second]), (11, 12));
    let (_, reused) = create(&mut cx, 3);
    assert_eq!(cx[reused], 13);
    offset.set(20);
    publish(Some(vec![site]));
    cx.flush();
    assert_eq!((cx[first], cx[second], cx[reused]), (21, 22, 23));
}

#[test]
fn parallel_flush_and_settle_consume_edits_from_distinct_sites() {
    install();
    let mut cx: Cx<Shared> = Cx::new();
    let revision = Arc::new(AtomicUsize::new(0));
    let result = Arc::new(AtomicUsize::new(0));
    let r = revision.clone();
    let a = cx.derive_in_place(0, move |_, out| {
        let value = r.load(Ordering::Relaxed);
        let changed = *out != value;
        *out = value;
        changed
    });
    let (r, sent) = (revision.clone(), result.clone());
    let effect = cx.effect(
        move |cx| cx[a] + r.load(Ordering::Relaxed),
        move |_, value| {
            sent.store(value, Ordering::Relaxed);
        },
    );
    cx.__flush_with(3, 0);
    let source = key(&mut cx, a.id);
    let sink = key(&mut cx, effect.id);
    revision.store(1, Ordering::Relaxed);
    publish(Some(vec![sink]));
    cx.__flush_with(3, 0);
    assert_eq!(result.load(Ordering::Relaxed), 1);
    assert_eq!(cx[a], 0);
    revision.store(2, Ordering::Relaxed);
    publish(Some(vec![source]));
    cx.__settle_with(3, 0);
    assert_eq!(cx[a], 2);
    cx.__flush_with(3, 0);
    assert_eq!(result.load(Ordering::Relaxed), 4);
}

#[test]
fn a_sleeping_graph_catches_up_after_another_window_closes() {
    install();
    let revision = Rc::new(Cell::new(0));
    let window = || {
        let mut cx: Cx = Cx::new();
        let (l, r) = (revision.clone(), revision.clone());
        let left = cx.derive(move |_| l.get());
        let right = cx.derive(move |_| r.get() * 2);
        let pair = Rc::new(Cell::new((0, 0)));
        let delivered = pair.clone();
        cx.effect(
            move |cx| (cx[left], cx[right]),
            move |_, value| delivered.set(value),
        );
        cx.flush();
        let sites = (key(&mut cx, left.id), key(&mut cx, right.id));
        (cx, pair, sites)
    };
    let (mut foreground, visible, (left, right)) = window();
    let (mut background, old, sites) = window();
    assert_eq!((left, right), sites);
    revision.set(1);
    publish(Some(vec![left]));
    foreground.flush();
    assert_eq!(visible.get(), (1, 0));
    revision.set(2);
    publish(Some(vec![right]));
    foreground.flush();
    assert_eq!(visible.get(), (1, 4));
    drop(foreground);
    assert_eq!(old.get(), (0, 0));
    background.flush();
    assert_eq!(old.get(), (2, 4));
    drop(background);
    let registry = REGISTRY.lock().unwrap();
    for site in [left, right] {
        assert!(!registry.live.contains_key(&site));
        assert!(!registry.edited.contains_key(&site));
    }
}
