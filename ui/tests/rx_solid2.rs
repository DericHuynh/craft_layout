//! Solid 2.0's newer primitives on `craft_ui::rx`: a row's index, `repeat`,
//! the `errored` boundary, `on_settled`, and actions with optimistic values.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::rx::components::Button;
use craft_ui::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Row(u32),
    Star(usize),
    Shown,
    Retry,
    Fail,
    Add,
    Count,
    Panel,
}

impl Names<kind::Id> for Ids {}

/// A row's index follows the list as rows move, and only rows whose place
/// changed re-run what reads it.
#[test]
fn a_row_index_follows_its_place() {
    // Counts its rules' runs: the audit's extra run would count.
    craft_ui::app::__counts_rule_runs();
    let list = HostCell::new(vec![10u32, 20, 30]);
    let reads = Rc::new(Cell::new(0));
    let (l, r) = (list.clone(), reads.clone());
    let mut app = Harness::rx(300.0, 300.0, move |_| {
        let (l, r) = (l.clone(), r.clone());
        column().child(for_each(move |cx| l.get(cx)).key(|n| *n).row(move |Row { cx, item, index, .. }| {
            let id = *cx.untracked(item);
            let r = r.clone();
            text(move |cx| Text::data({ r.set(r.get() + 1); format!("{}. {}", cx[index] + 1, id) })).id(Ids::Row(id)).into()
        })).into()
    });
    assert_eq!(app.text(Ids::Row(30)), "3. 30");
    let before = reads.get();
    list.set(vec![30, 10, 20]);
    app.advance(0.0);
    assert_eq!(app.text(Ids::Row(30)), "1. 30");
    assert_eq!(app.text(Ids::Row(10)), "2. 10");
    assert_eq!(app.text(Ids::Row(20)), "3. 20");
    assert_eq!(reads.get() - before, 3, "every row moved, each re-ran once");
    let before = reads.get();
    list.set(vec![30, 10, 20, 40]);
    app.advance(0.0);
    assert_eq!(app.text(Ids::Row(40)), "4. 40");
    assert_eq!(reads.get() - before, 1, "appending re-runs only the new row");
}

/// `repeat` makes rows by position: growing adds rows after the others,
/// which keep their state; shrinking drops the last.
#[test]
fn repeat_makes_rows_by_position() {
    let count = HostCell::new(3usize);
    let built = Rc::new(Cell::new(0));
    let (c, b) = (count.clone(), built.clone());
    let mut app = Harness::rx(300.0, 300.0, move |_| {
        let (c, b) = (c.clone(), b.clone());
        row().child(for_each(move |cx| 0..c.get(cx)).row(move |r| { let i = *r.cx.untracked(r.item); b.set(b.get() + 1); label(Text::fixed("*")).id(Ids::Star(i)).into() })).into()
    });
    assert!(app.exists(Ids::Star(2)) && !app.exists(Ids::Star(3)));
    assert_eq!(built.get(), 3);
    count.set(5);
    app.advance(0.0);
    assert!(app.exists(Ids::Star(4)));
    assert_eq!(built.get(), 5, "only the new rows are built");
    count.set(1);
    app.advance(0.0);
    assert!(app.exists(Ids::Star(0)) && !app.exists(Ids::Star(1)));
}

/// `errored` shows the failure with its error, and the content again once
/// a retry succeeds.
#[test]
fn errored_shows_a_failure_and_recovers() {
    let mut app = Harness::rx(300.0, 300.0, |cx| {
        let attempt = cx.input(0u32);
        let result = cx.resource(move |cx| cx[attempt], |n| async move {
            craft_ui::tasks::sleep(10.0).await;
            if n == 0 { Err(String::from("offline")) } else { Ok(format!("data {n}")) }
        });
        column().child(show(move |cx| cx[result.value].clone().unwrap_or(Ok(String::from("…")))).then(|Row { item, .. }| text(move |cx| Text::data(cx[item].clone())).id(Ids::Shown).into()).otherwise(move |Row { item, .. }| column()
                .child(text(move |cx| Text::data(format!("failed: {}", cx[item]))).id(Ids::Fail))
                .child(Button::new(Text::fixed("retry")).id(Ids::Retry).on_click(move |cx| cx[attempt] += 1))
                .into())).into()
    });
    assert_eq!(app.text(Ids::Shown), "…");
    app.advance(10.0);
    assert_eq!(app.text(Ids::Fail), "failed: offline");
    assert!(!app.exists(Ids::Shown));
    app.click(Ids::Retry);
    app.advance(10.0);
    assert_eq!(app.text(Ids::Shown), "data 1");
    assert!(!app.exists(Ids::Fail));
}

/// `on_settled` runs once, after the layout that placed the component.
#[test]
fn on_settled_runs_once_after_layout() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s = seen.clone();
    let mut app = Harness::rx(300.0, 300.0, move |cx| {
        let s = s.clone();
        let bounds = cx.bounds_cell();
        cx.on_settled(move |cx| s.borrow_mut().push(cx[bounds].width));
        column().child(div().id(Ids::Panel).w(px(120.0)).h(px(40.0)).bounds(bounds)).into()
    });
    assert_eq!(*seen.borrow(), [120.0], "laid out before it ran");
    app.advance(16.0);
    assert_eq!(seen.borrow().len(), 1, "once");
}

/// An action's optimistic value shows at once, holds while the reload it
/// asked for is in flight, and gives way to the server's value with no
/// step back to the old one.
#[test]
fn an_action_shows_its_optimistic_value_until_the_reload_lands() {
    let server = Rc::new(RefCell::new(vec![String::from("milk")]));
    let shown_log = Rc::new(RefCell::new(Vec::new()));
    let (srv, log) = (server.clone(), shown_log.clone());
    let mut app = Harness::rx(300.0, 300.0, move |cx| {
        let (srv, log) = (srv.clone(), log.clone());
        let fetch_from = srv.clone();
        let todos = cx.resource(|_| (), move |()| { let srv = fetch_from.clone(); async move { craft_ui::tasks::sleep(10.0).await; srv.borrow().clone() } });
        let shown = cx.optimistic(move |cx| cx[todos.value].clone().unwrap_or_default());
        cx.effect(move |cx| cx[shown].len(), move |_, n| log.borrow_mut().push(n));
        column()
            .child(text(move |cx| Text::data(cx[shown].len().to_string())).id(Ids::Count))
            .child(Button::new(Text::fixed("add")).id(Ids::Add).on_click(move |cx| {
                let srv = srv.clone();
                cx.action(move |cx| {
                    let mut next = cx[shown].clone();
                    next.push(String::from("eggs"));
                    cx.set_optimistic(shown, next);
                    async move { craft_ui::tasks::sleep(20.0).await; srv.borrow_mut().push(String::from("eggs")); }
                }, move |cx, ()| todos.reload(cx));
            }))
            .into()
    });
    app.advance(10.0);
    assert_eq!(app.text(Ids::Count), "1");
    app.click(Ids::Add);
    assert_eq!(app.text(Ids::Count), "2", "shown at once");
    app.advance(20.0);
    assert_eq!(app.text(Ids::Count), "2", "the mutation is done; the reload is in flight");
    app.advance(10.0);
    assert_eq!(app.text(Ids::Count), "2", "the server's list");
    assert_eq!(server.borrow().len(), 2);
    let log = shown_log.borrow().clone();
    assert!(!log.windows(2).any(|w| w[0] == 2 && w[1] == 1), "never back to the old list: {log:?}");
}
