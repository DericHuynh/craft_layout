//! Dynamic children: `.each(items, key, row)` over any iterator, rows that
//! keep their state while their key stays, and edits written to the list
//! the items come from.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::rx::components::Button;
use craft_ui::prelude::*;
use craft_ui::rx::Row;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { More, Row(u32), Done(u32), Bump(u32) }
impl Names<kind::Id> for Ids {}

#[derive(Clone, PartialEq, Debug)]
struct Task { id: u32, title: &'static str, done: bool }

#[test]
fn a_range_gives_a_row_per_number() {
    let mut app = Harness::rx(300.0, 300.0, |cx| {
        let n = cx.input(2u32);
        column()
            .child(Button::new(craft_ui::rx::Text::fixed("More")).id(Ids::More).on_click(move |cx| cx[n] += 1))
            .each(move |cx| 0..cx[n], |i| *i, |Row { cx, item, .. }| label(craft_ui::rx::Text::data(&format!("row {}", cx[item]))).id(Ids::Row(cx[item])).into())
            .into()
    });
    assert!(app.exists(Ids::Row(1)) && !app.exists(Ids::Row(2)));
    app.click(Ids::More);
    assert_eq!(app.text(Ids::Row(2)), "row 2");
}

#[test]
fn rows_keep_their_state_and_edits_go_to_the_list() {
    let mut app = Harness::rx(400.0, 300.0, |cx| {
        let tasks = cx.input(vec![
            Task { id: 1, title: "Write", done: false },
            Task { id: 2, title: "Test", done: false },
            Task { id: 3, title: "Ship", done: false },
        ]);
        column()
            // A filtered iterator: only open tasks.
            .each(
                move |cx| cx[tasks].iter().filter(|t| !t.done).cloned().collect::<Vec<_>>(),
                |t| t.id,
                move |Row { cx, item, .. }| {
                    let id = cx[item].id;
                    // The row's own state: kept while its key is listed.
                    let clicks = cx.input(0u32);
                    row()
                        .id(Ids::Row(id))
                        .child(text(move |cx| format!("{} {}", cx[item].title, cx[clicks])))
                        .child(Button::new(craft_ui::rx::Text::fixed("+")).id(Ids::Bump(id)).on_click(move |cx| cx[clicks] += 1))
                        // An edit goes to the list, not to the row's copy.
                        .child(Button::new(craft_ui::rx::Text::fixed("Done")).id(Ids::Done(id)).on_click(move |cx| {
                            if let Some(t) = cx[tasks].iter_mut().find(|t| t.id == id) { t.done = true; }
                        }))
                        .into()
                },
            )
            .into()
    });
    app.click(Ids::Bump(3)).click(Ids::Bump(3));
    app.click(Ids::Done(2));
    assert!(!app.exists(Ids::Row(2)), "a done task leaves the open list");
    assert!(app.texts().iter().any(|t| t == "Ship 2"), "the row after it kept its state: {:?}", app.texts());
}
