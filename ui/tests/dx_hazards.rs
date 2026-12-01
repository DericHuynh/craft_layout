//! What the API makes impossible or harmless: each hazard a reactive UI
//! commonly hits, and what happens here. (Using a handle after its scope is
//! gone does not compile: see the `compile_fail` examples in
//! `craft_ui::reactive`.)

use craft_ui::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    L,
}

impl craft_ui::name::IdKey for Ids {}


#[test]
fn a_self_feeding_effect_cannot_hang_a_flush() {
    let (done, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (_root, n) = root(|cx| {
            let n = cx.signal(0u64);
            cx.effect(move || n.get(), move |v, _| n.set(*v + 1));
            let _h = Harness::mount(cx, 100.0, 100.0, text(move || n.get().to_string()).into_view());
            settle();
            n.get_untracked()
        });
        done.send(n).unwrap();
    });
    let n = rx.recv_timeout(std::time::Duration::from_secs(if cfg!(miri) { 900 } else { 10 })).expect("a self-feeding effect hung the flush");
    assert!(n > 0, "it ran");
    assert!(n < 10_000, "each flush ran it a bounded number of times: {n}");
}

#[test]
fn an_effect_that_converges_settles() {
    let (_root, ()) = root(|cx| {
        let n = cx.signal(0);
        cx.effect(move || n.get(), move |v, _| if *v < 10 { n.set(*v + 1) });
        let _h = Harness::mount(cx, 100.0, 100.0, text(move || n.get().to_string()).into_view());
        settle();
        assert_eq!(n.get_untracked(), 10);
    });
}

#[test]
fn repeated_keys_keep_their_own_rows() {
    let (_root, ()) = root(|cx| {
        let items = cx.signal(vec![1, 1, 2]);
        let renders = cx.alloc(Cell::new(0));
        let view = column()
            .id(Ids::L)
            .child(for_each(
                move || items.get(),
                |x| *x,
                move |_, x, _| {
                    renders.set(renders.get() + 1);
                    text(move || x.get().to_string()).into_view()
                },
            ))
            .into_view();
        let h = Harness::mount(cx, 100.0, 100.0, view);
        assert_eq!(h.text(Ids::L), "1 1 2");
        items.set(vec![2, 1, 1, 1]);
        settle();
        assert_eq!(h.text(Ids::L), "2 1 1 1");
        assert_eq!(renders.get(), 4, "the existing rows were kept; only the new 1 was made");
    });
}

#[test]
fn a_missing_context_says_which() {
    struct Missing;
    let result = std::panic::catch_unwind(|| {
        let _h = Harness::new(100.0, 100.0, |cx| {
            let _: &Missing = cx.expect_context();
            column().into_view()
        });
    });
    let message = result.expect_err("a missing context is an error");
    let message = message.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(message.contains("Missing"), "{message}");
}

#[test]
fn a_task_ends_with_its_component() {
    let finished = Rc::new(Cell::new(false));
    let f = finished.clone();
    let (_root, ()) = root(move |cx| {
        let shown = cx.signal(true);
        let view = show(
            move || shown.get(),
            move |cx| {
                let local = cx.signal(1);
                let f = f.clone();
                cx.spawn(async move {
                    sleep(50.0).await;
                    let _ = local.get();
                    f.set(true);
                });
                column().into_view()
            },
        )
        .into_view();
        let mut h = Harness::mount(cx, 100.0, 100.0, view);
        h.advance(10.0);
        shown.set(false);
        h.advance(100.0);
    });
    assert!(!finished.get(), "the task ran after its component was gone");
}

#[test]
fn writes_batch_until_the_flush() {
    let (_root, ()) = root(|cx| {
        let n = cx.signal(1);
        n.set(2);
        assert_eq!(n.get(), 1, "a read before the flush sees the old value");
        n.set_with(|latest| latest * 10);
        flush();
        assert_eq!(n.get(), 20, "the function form saw the latest write");
    });
}
