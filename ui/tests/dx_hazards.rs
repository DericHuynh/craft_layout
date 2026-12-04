//! What the API makes impossible or harmless: each hazard a reactive UI
//! commonly hits, and what happens here. (Using a handle after its scope is
//! gone does not compile: a handle borrows its scope, `&'b Input<..>`.)
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::rx::button;
use craft_ui::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    L,
    N,
    Add,
    Hide,
}

impl Names<kind::Id> for Ids {}

#[test]
fn a_self_feeding_effect_cannot_hang_a_settle() {
    let (done, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let h = Harness::rx(100.0, 100.0, |cx| {
            let n = cx.input(0u64);
            cx.effect(move |cx| cx[n], move |cx, v| cx[n] = v + 1);
            text(move |cx| Text::data(cx[n].to_string())).id(Ids::N).into()
        });
        settle();
        done.send(h.text(Ids::N).parse::<u64>().unwrap_or(0)).unwrap();
    });
    let n = rx.recv_timeout(std::time::Duration::from_secs(if cfg!(miri) { 900 } else { 10 })).expect("a self-feeding effect hung the settle");
    assert!(n > 0, "it ran");
    assert!(n < 10_000, "each settle ran it a bounded number of times: {n}");
}

#[test]
fn an_effect_that_converges_settles() {
    let h = Harness::rx(100.0, 100.0, |cx| {
        let n = cx.input(0);
        cx.effect(move |cx| cx[n], move |cx, v| if v < 10 { cx[n] = v + 1 });
        text(move |cx| Text::data(cx[n].to_string())).id(Ids::N).into()
    });
    settle();
    assert_eq!(h.text(Ids::N), "10");
}

#[test]
fn repeated_keys_keep_their_own_rows() {
    let renders = Rc::new(Cell::new(0));
    let counted = renders.clone();
    let mut h = Harness::rx(100.0, 100.0, move |cx| {
        let items = cx.input(vec![1, 1, 2]);
        let counted = counted.clone();
        column()
            .child(column().id(Ids::L).child(for_each(move |cx| cx[items].clone()).key(|x: &i32| *x).row(move |row| {
                counted.set(counted.get() + 1);
                let item = row.item;
                text(move |cx| Text::data(cx[item].to_string())).into()
            })))
            .child(button().id(Ids::Add).on(Click, move |cx, _| cx[items] = vec![2, 1, 1, 1]).child(Text::fixed("go")))
            .into()
    });
    assert_eq!(h.text(Ids::L), "1 1 2");
    h.click(Ids::Add);
    assert_eq!(h.text(Ids::L), "2 1 1 1");
    assert_eq!(renders.get(), 4, "the existing rows were kept; only the new 1 was made");
}

/// An environment key nobody provides reads its default: a missing value
/// is a value to handle (`None` here), not a panic deep in a build. What a
/// subtree must have is passed as an argument instead, so its absence does
/// not compile.
#[test]
fn a_key_nobody_provides_reads_its_default() {
    struct Missing;
    impl env::EnvKey for Missing { type Value = Option<u32>; fn default() -> Option<u32> { None } }
    let seen = Rc::new(Cell::new(Some(0)));
    let s = seen.clone();
    let _h = Harness::rx(100.0, 100.0, move |cx| {
        s.set(env::get(cx.ctx(), Missing));
        column().into()
    });
    assert_eq!(seen.get(), None, "nothing provided it");
}

#[test]
fn a_task_ends_with_its_component() {
    let finished = Rc::new(Cell::new(false));
    let f = finished.clone();
    let mut h = Harness::rx(100.0, 100.0, move |cx| {
        let shown = cx.input(true);
        let f = f.clone();
        column()
            .child(show(move |cx| cx[shown]).then(move |Row { cx, .. }| {
                let local = cx.input(1);
                let f = f.clone();
                cx.task(craft_ui::tasks::sleep(50.0), move |cx, ()| {
                    let _ = cx[local];
                    f.set(true);
                });
                column().into()
            }))
            .child(button().id(Ids::Hide).on(Click, move |cx, _| cx[shown] = false).child(Text::fixed("hide")))
            .into()
    });
    h.advance(10.0);
    h.click(Ids::Hide);
    h.advance(100.0);
    assert!(!finished.get(), "the task ran after its component was gone");
}

/// A handler's writes are one transaction: it reads its own writes, and
/// rules see them all at once when it ends, never half of them.
#[test]
fn a_handlers_writes_land_together() {
    let seen = Rc::new(core::cell::RefCell::new(Vec::new()));
    let s = seen.clone();
    let mut h = Harness::rx(100.0, 100.0, move |cx| {
        let (a, b) = (cx.input(1), cx.input(1));
        let (s, s2) = (s.clone(), s.clone());
        cx.effect(move |cx| (cx[a], cx[b]), move |_, pair| s.borrow_mut().push(pair));
        button().id(Ids::Add).on(Click, move |cx, _| {
            cx[a] = 2;
            s2.borrow_mut().push((cx[a], -1));
            cx[b] = cx[a] * 10;
        }).child(Text::fixed("go")).into()
    });
    h.click(Ids::Add);
    assert_eq!(*seen.borrow(), [(1, 1), (2, -1), (2, 20)], "the handler read its own write; the effect saw both writes, once");
}
