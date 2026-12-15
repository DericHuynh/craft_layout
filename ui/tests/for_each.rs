//! `for_each` (REDESIGN 3.3): one list builder, by position or by key,
//! with an empty state and rows that ease in and out.

use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Item(u32), Empty, Add, Remove }
impl Names<kind::Id> for Ids {}

fn list<'b>(cx: &mut Ui<'b>, presence: bool) -> View<'b> {
    let items = cx.input(vec![1u32, 2, 3]);
    let mut list = for_each(move |cx| cx[items].clone())
        .key(|n| *n)
        .empty(|_| label(Text::untranslated("Nothing here")).id(Ids::Empty).into());
    if presence { list = list.presence(Motion::Normal); }
    column()
        .child(column().id(Ids::Add).w(px(40.0)).h(px(20.0)).on(Click, move |cx, _| { let n = cx[items].len() as u32 + 1; cx[items].push(n) }))
        .child(column().id(Ids::Remove).w(px(40.0)).h(px(20.0)).on(Click, move |cx, _| { cx[items].retain(|&n| n != 2) }))
        .child(list.row(|Row { cx, item, .. }| {
            let n = *cx.untracked(item);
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
            .child(for_each(move |cx| cx[items].clone()).empty(|_| label(Text::untranslated("Nothing here")).id(Ids::Empty).into()).row(|Row { cx, item, .. }| {
                let n = *cx.untracked(item);
                label(Text::untranslated("row")).id(Ids::Item(n)).into()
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
                let n = *cx.untracked(item);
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

/// A selection's row that eased out and finished leaving is kept, hidden,
/// while its entry is in the collection: shown again, it is the same row
/// (its own state kept), easing back in.
#[test]
fn a_selection_row_that_left_comes_back_the_same_row() {
    let mut app = Harness::rx(300.0, 300.0, |cx| {
        let items = cx.keyed::<u32, bool>();
        for k in 1..=3u32 { cx.insert(items, k, true); }
        let shown = cx.filter(items, |_, on| *on);
        column()
            .child(column().id(Ids::Remove).w(px(40.0)).h(px(20.0)).on(Click, move |cx, _| { if let Some(on) = cx.get_mut(items, &2) { *on = !*on } }))
            .child(for_each_in(shown).presence(Motion::Normal).row(|EntryRow { cx, item, .. }| {
                let n = *item.key();
                let clicks = cx.input(0u32);
                text(move |cx| Text::data(format!("item {n} {}", cx[clicks]))).id(Ids::Item(n)).on(Click, move |cx, _| cx[clicks] += 1).into()
            }))
            .into()
    });
    app.click(Ids::Item(2)).click(Ids::Item(2));
    assert_eq!(app.text(Ids::Item(2)), "item 2 2");
    app.click(Ids::Remove);
    app.advance(1000.0);
    assert!(!app.exists(Ids::Item(2)), "gone from view once its exit lands");
    app.click(Ids::Remove);
    app.advance(1000.0);
    assert_eq!(app.text(Ids::Item(2)), "item 2 2", "the same row, its clicks kept");
}

#[test]
fn a_page_row_paged_away_and_back_is_the_same_row() {
    let mut app = Harness::rx(300.0, 300.0, |cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 1..=6u32 { cx.insert(items, k, k); }
        let sorted = cx.sort_by(items, |_, v| *v);
        let page = cx.input(0usize);
        let shown = cx.window(sorted, move |cx| cx[page], 2);
        column()
            .child(column().id(Ids::Remove).w(px(40.0)).h(px(20.0)).on(Click, move |cx, _| { let p = cx[page]; cx[page] = if p == 0 { 2 } else { 0 } }))
            .child(column().id(Ids::Item(100)).w(px(40.0)).h(px(20.0)).on(Click, move |cx, _| { if cx.get(items, &2).is_some() { cx.remove(items, &2); } else { cx.insert(items, 2, 2); } }))
            .child(for_each_in(shown).row(|EntryRow { cx, item, .. }| {
                let n = *item.key();
                let clicks = cx.input(0u32);
                text(move |cx| Text::data(format!("item {n} {}", cx[clicks]))).id(Ids::Item(n)).on(Click, move |cx, _| cx[clicks] += 1).into()
            }))
            .into()
    });
    app.click(Ids::Item(2)).click(Ids::Item(2));
    assert_eq!(app.text(Ids::Item(2)), "item 2 2");
    app.click(Ids::Remove);
    assert!(!app.exists(Ids::Item(2)), "paged away");
    assert_eq!(app.text(Ids::Item(3)), "item 3 0");
    app.click(Ids::Remove);
    assert_eq!(app.text(Ids::Item(2)), "item 2 2", "the same row, its clicks kept");
    assert_eq!(app.text(Ids::Item(1)), "item 1 0");
    // Its entry gone while paged away, it comes back a new row.
    app.click(Ids::Remove).click(Ids::Item(100)).click(Ids::Item(100)).click(Ids::Remove);
    assert_eq!(app.text(Ids::Item(2)), "item 2 0", "a new row for a new entry");
}
