//! `for_each` (REDESIGN 3.3): one list builder, by position or by key,
//! with an empty state and rows that ease in and out.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test.

use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Item(u32), Empty, Add, Remove }
impl Names<kind::Id> for Ids {}

fn list<'b>(cx: &mut Ui<'b>, presence: bool) -> View<'b> {
    let items = cx.input(vec![1u32, 2, 3]);
    let mut list = for_each(move |cx| cx[items].clone())
        .key(|n| *n)
        .empty(|_| label(Text::fixed("Nothing here")).id(Ids::Empty).into());
    if presence { list = list.presence(Motion::Normal); }
    column()
        .child(column().id(Ids::Add).w(px(40.0)).h(px(20.0)).on(Click, move |cx, _| { let n = cx[items].len() as u32 + 1; cx[items].push(n) }))
        .child(column().id(Ids::Remove).w(px(40.0)).h(px(20.0)).on(Click, move |cx, _| { cx[items].retain(|&n| n != 2) }))
        .child(list.row(|Row { cx, item, .. }| {
            let n = *cx.ctx().untracked(item);
            text(move |cx| Text::data(format!("item {}", cx[item]))).id(Ids::Item(n)).into()
        }))
        .into()
}

#[test]
fn an_empty_list_shows_its_empty_state() {
    let mut app = Harness::rx(300.0, 300.0, |cx| {
        let items = cx.input(Vec::<u32>::new());
        column()
            .child(column().id(Ids::Add).w(px(40.0)).h(px(20.0)).on(Click, move |cx, _| cx[items].push(7)))
            .child(for_each(move |cx| cx[items].clone()).empty(|_| label(Text::fixed("Nothing here")).id(Ids::Empty).into()).row(|Row { cx, item, .. }| {
                let n = *cx.ctx().untracked(item);
                label(Text::fixed("row")).id(Ids::Item(n)).into()
            }))
            .into()
    });
    assert!(app.exists(Ids::Empty));
    app.click(Ids::Add);
    assert!(!app.exists(Ids::Empty) && app.exists(Ids::Item(7)), "a row, and the empty state gone");
}

#[test]
fn pairs_key_rows_by_the_pairs_key() {
    let app = Harness::rx(300.0, 300.0, |_| for_each(|_| [(10u32, "a"), (20, "b")]).pairs().row(|Row { cx, item, .. }| {
        text(move |cx| Text::data(format!("value {}", cx[item]))).into()
    }));
    assert_eq!(app.texts(), ["value a", "value b"]);
}

#[test]
fn a_row_eases_out_before_it_goes_and_a_returning_key_keeps_it() {
    let mut app = Harness::rx(300.0, 300.0, |cx| list(cx, true));
    app.click(Ids::Remove);
    assert!(app.exists(Ids::Item(2)), "still mounted while it leaves");
    app.advance(1000.0);
    assert!(!app.exists(Ids::Item(2)), "gone once its exit lands");
    // Without presence a removed row goes at once.
    let mut plain = Harness::rx(300.0, 300.0, |cx| list(cx, false));
    plain.click(Ids::Remove);
    assert!(!plain.exists(Ids::Item(2)));
}

#[test]
fn rows_read_their_presence() {
    let mut app = Harness::rx(300.0, 300.0, |cx| {
        let items = cx.input(vec![1u32, 2]);
        column()
            .child(column().id(Ids::Remove).w(px(40.0)).h(px(20.0)).on(Click, move |cx, _| { cx[items].retain(|&n| n != 2) }))
            .child(column().id(Ids::Add).w(px(40.0)).h(px(20.0)).on(Click, move |cx, _| cx[items].push(2)))
            .child(for_each(move |cx| cx[items].clone()).key(|n| *n).presence(Motion::Normal).row(|Row { cx, item, presence, .. }| {
                let n = *cx.ctx().untracked(item);
                text(move |cx| Text::data(format!("{} {}", n, if presence.leaving(cx) { "leaving" } else { "here" }))).id(Ids::Item(n)).into()
            }))
            .into()
    });
    assert_eq!(app.text(Ids::Item(2)), "2 here");
    app.click(Ids::Remove);
    assert_eq!(app.text(Ids::Item(2)), "2 leaving");
    assert_eq!(app.text(Ids::Item(1)), "1 here");
    // Back before its exit lands: the same row stays, here again.
    app.click(Ids::Add);
    app.advance(1000.0);
    assert_eq!(app.text(Ids::Item(2)), "2 here", "a returning key keeps its row");
}
