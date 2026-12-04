#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::Button;
use std::cell::Cell;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    List,
    Name,
    Spinner,
    Pending,
    Retry,
    Trigger,
    Menu,
    Viewport,
    Box,
}

impl Names<kind::Id> for Ids {}


#[derive(Clone, PartialEq, Debug)]
struct Todo {
    id: u32,
    title: String,
    done: bool,
}

#[test]
fn keyed_lists_keep_rows_and_follow_order() {
    let renders = std::rc::Rc::new(Cell::new(0));
    let counted = renders.clone();
    let mut app = Harness::rx(300.0, 300.0, move |cx| {
        let state = cx.input(vec![
            Todo { id: 1, title: "a".into(), done: false },
            Todo { id: 2, title: "b".into(), done: false },
            Todo { id: 3, title: "c".into(), done: false },
        ]);
        column()
            .id(Ids::List)
            .child(for_each(move |cx| cx[state].clone()).key(|todo: &Todo| todo.id).row(move |row| {
                counted.set(counted.get() + 1);
                let todo = row.item;
                text(move |cx| Text::data(format!("{}{}", cx[todo].title, if cx[todo].done { "!" } else { "" }))).into()
            }))
            .child(Button::new(Text::fixed("edit")).id(Ids::Retry).on_click(move |cx| {
                let todos = &mut cx[state];
                todos.reverse();
                todos[0].done = true;
                todos.remove(1);
                todos.push(Todo { id: 4, title: "d".into(), done: false });
            }))
            .into()
    });
    assert_eq!(app.text(Ids::List), "a b c edit");
    app.click(Ids::Retry);
    assert_eq!(app.text(Ids::List), "c! a d edit");
    assert_eq!(renders.get(), 4, "rows are created once per key");
    let c = app.bounds("c!");
    let a = app.bounds("a");
    assert!(c.y < a.y, "rows follow the new order");
}

#[test]
fn loading_holds_until_async_values_land() {
    let mut harness = Harness::rx(300.0, 200.0, |cx| {
        let id = cx.input(1u32);
        let user = cx.resource(move |cx| cx[id], |id| async move {
            craft_ui::tasks::sleep(100.0).await;
            format!("user {id}")
        });
        let (value, pending) = (user.value, user.pending);
        column()
            .child(show(move |cx| cx[value].is_some()).then(move |_| text(move |cx| Text::data(cx[value].clone().unwrap_or_default())).id(Ids::Name).into()))
            .child(show(move |cx| cx[value].is_none()).then(|_| label(Text::fixed("loading...")).id(Ids::Spinner).into()))
            .child(text(move |cx| Text::data(String::from(if cx[pending] { "refreshing" } else { "idle" }))).id(Ids::Pending))
            .child(Button::new(Text::fixed("next")).id(Ids::Box).on_click(move |cx| cx[id] = 2))
            .into()
    });
    assert!(harness.exists("loading..."));
    assert!(!harness.exists("user 1"));
    harness.advance(100.0);
    assert!(harness.exists("user 1"));
    assert!(!harness.exists("loading..."));
    harness.click(Ids::Box);
    harness.advance(10.0);
    assert!(harness.exists("user 1"), "a refetch keeps the content");
    assert_eq!(harness.text(Ids::Pending), "refreshing");
    harness.advance(100.0);
    assert!(harness.exists("user 2"));
    assert_eq!(harness.text(Ids::Pending), "idle");
}

/// A failure is a value (`Result`): the view shows it with a retry, and
/// retrying is a write.
#[test]
fn errors_show_and_retry() {
    let mut app = Harness::rx(300.0, 200.0, |cx| {
        let fail = cx.input(true);
        let result = cx.derive(move |cx| if cx[fail] { Err(String::from("boom")) } else { Ok(String::from("fine")) });
        column()
            .child(show(move |cx| cx[result].is_err()).then(move |_| {
                row().items_center()
                    .child(text(move |cx| Text::data(format!("error: {}", cx[result].clone().err().unwrap_or_default()))))
                    .child(Button::new(Text::fixed("retry")).id(Ids::Retry).on_click(move |cx| cx[fail] = false))
                    .into()
            }))
            .child(show(move |cx| cx[result].is_ok()).then(move |_| text(move |cx| Text::data(cx[result].clone().unwrap_or_default())).into()))
            .into()
    });
    assert!(app.exists("error: boom"));
    app.click(Ids::Retry);
    assert!(app.exists("fine"));
}

#[test]
fn portals_anchor_to_their_trigger() {
    let app = Harness::rx(400.0, 300.0, |cx| {
        let anchor = cx.node_ref();
        column()
            .p_8()
            .child(rx::button().id(Ids::Trigger).w(px(80.)).h(px(30.)).node_ref(anchor).child(Text::fixed("open")))
            .child(portal(column().id(Ids::Menu).w(px(120.)).h(px(60.)).bg(colors().popover).place(At::anchored(anchor, Placement::BottomStart).gap(px(4.0)))))
            .into()
    });
    let trigger = app.bounds(Ids::Trigger);
    let menu = app.bounds(Ids::Menu);
    assert_eq!((menu.x, menu.y), (trigger.x, trigger.bottom() + 4.0));
}

#[test]
fn scroll_containers_scroll() {
    let mut app = Harness::rx(300.0, 300.0, |_| column().id(Ids::Viewport).h(px(100.)).overflow_y_scroll().children((0..20).map(|i| label(Text::data(&format!("row {i}"))).h(px(20.)))).into());
    let before = app.bounds("row 0");
    app.scroll(Ids::Viewport, 50.0);
    let after = app.bounds("row 0");
    assert_eq!(after.y, before.y - 50.0);
    app.scroll(Ids::Viewport, 10_000.0);
    assert_eq!(app.bounds("row 19").bottom(), app.bounds(Ids::Viewport).bottom());
}

#[test]
fn theme_switches_restyle() {
    let app = Harness::rx(200.0, 100.0, |_| column().id(Ids::Box).size_10().bg(colors().primary).into());
    let light = app.paint();
    env::set(env::Theme, Theme::dark().into());
    let dark = app.paint();
    assert_ne!(light, dark);
    env::set(env::Theme, Theme::light().into());
}
