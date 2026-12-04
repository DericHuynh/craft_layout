//! Layout outputs as cells (`ui/REACTIVE.md`, redesign 5): an element's
//! bounds are a cell the frame writes after layout, and a scroll container's
//! offset is a cell the frame writes as the content scrolls and the app
//! writes to scroll it. Scroll-to-item is a write; anchoring a list when
//! items are prepended is a rule over measured positions.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::prelude::*;
use craft_ui::rx::{self, components::Button, div, each, text};

const ROW: f32 = 20.0;
const VIEW: f32 = 200.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Root, List, Offset, Jump, Far, Row(u32), Older }
impl Names<kind::Id> for Ids {}

/// Rows `0..100` in a 200 px scroll container whose offset is a cell.
#[test]
fn the_offset_cell_follows_scrolling_and_writing_it_scrolls_clamped() {
    let mut app = Harness::rx(400.0, 400.0, |_| craft_ui::rx::column().id(Ids::Root).child(craft_ui::rx::view(|cx| {
        let offset = cx.input((0.0f32, 0.0f32));
        let target = cx.bounds_cell();
        div()
            .child(div().id(Ids::List).h(px(VIEW)).w(px(200.0)).scroll_offset(offset)
                .child(each(|_| 0..100u32, |i| *i, move |row| {
                    let i = row.cx.ctx()[row.item];
                    let mut el = div().id(Ids::Row(i)).h(px(ROW)).child(rx::label(craft_ui::rx::Text::data(&format!("row {i}"))));
                    if i == 60 { el = el.bounds_in_content(target); }
                    el.into()
                })))
            .child(div().id(Ids::Offset).child(text(move |cx| format!("{}", cx[offset].1))))
            // Scroll-to-item (sheet row 35) is a write of the item's place
            // in the content.
            .child(Button::new(craft_ui::rx::Text::fixed("Jump to 60")).id(Ids::Jump).on_click(move |cx| cx[offset] = (0.0, cx[target].y)))
            .child(Button::new(craft_ui::rx::Text::fixed("Far")).id(Ids::Far).on_click(move |cx| cx[offset] = (0.0, 1.0e6)))
            .into()
    })).into());
    assert_eq!(app.text(Ids::Offset), "0");
    app.scroll(Ids::List, 50.0);
    assert_eq!(app.text(Ids::Offset), "50", "the frame writes the cell as the content scrolls");

    app.click(Ids::Jump);
    let (row, list) = (app.bounds(Ids::Row(60)), app.bounds(Ids::List));
    assert_eq!(row.y, list.y, "row 60 at the top of the list: {row:?} in {list:?}");
    assert_eq!(app.text(Ids::Offset), format!("{}", 60.0 * ROW));

    app.click(Ids::Far);
    assert_eq!(app.text(Ids::Offset), format!("{}", 100.0 * ROW - VIEW), "clamped, and the clamped offset written back");
    let last = app.bounds(Ids::Row(99));
    assert_eq!(last.bottom(), list.bottom(), "the last row at the bottom");
}

/// A chat log scrolled to a message keeps it in place when older messages
/// are prepended above it (sheet row 34): a rule over the anchor's measured
/// position in the content moves the offset by what was inserted.
#[test]
fn prepending_keeps_the_anchored_row_in_place() {
    let mut app = Harness::rx(400.0, 400.0, |_| craft_ui::rx::column().id(Ids::Root).child(craft_ui::rx::view(|cx| {
        let messages = cx.input((10..60u32).collect::<Vec<_>>());
        let offset = cx.input((0.0f32, 0.0f32));
        // Where the anchor sits in the list's content: unchanged by
        // scrolling, moved by inserts above. `None` until laid out.
        let anchor = cx.bounds_cell();
        let place = cx.derive(move |cx| (cx[anchor].height > 0.0).then(|| cx[anchor].y));
        let last = cx.input(None::<f32>);
        cx.effect(move |cx| cx[place], move |cx, now| {
            let Some(now) = now else { return };
            if let Some(before) = cx[last] && now != before {
                cx[offset].1 += now - before;
            }
            cx[last] = Some(now);
        });
        div()
            .child(div().id(Ids::List).h(px(VIEW)).w(px(200.0)).scroll_offset(offset)
                .child(each(move |cx| cx[messages].clone(), |i| *i, move |row| {
                    let i = row.cx.ctx()[row.item];
                    let mut el = div().id(Ids::Row(i)).h(px(ROW)).child(rx::label(craft_ui::rx::Text::data(&format!("message {i}"))));
                    if i == 30 { el = el.bounds_in_content(anchor); }
                    el.into()
                })))
            .child(Button::new(craft_ui::rx::Text::fixed("Load older")).id(Ids::Older).on_click(move |cx| {
                let first = cx[messages][0];
                let older: Vec<u32> = (first.saturating_sub(5)..first).collect();
                cx[messages].splice(0..0, older);
            }))
            .into()
    })).into());
    // Scroll so message 30 is at the top.
    app.scroll(Ids::List, 20.0 * ROW);
    let list = app.bounds(Ids::List);
    assert_eq!(app.bounds(Ids::Row(30)).y, list.y);
    app.click(Ids::Older);
    assert!(app.exists(Ids::Row(5)), "five older messages above");
    assert_eq!(app.bounds(Ids::Row(30)).y, list.y, "message 30 stayed where it was");
    // Scrolling by hand still scrolls: the rule only answers inserts.
    app.scroll(Ids::List, ROW);
    assert_eq!(app.bounds(Ids::Row(31)).y, list.y);
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Card { Root, Card, Mode }
impl Names<kind::Id> for Card {}

/// A responsive layout reads its own size like any other cell (what a
/// container query did): the card lays out in a row when wide and a column
/// when narrow, following the window.
#[test]
fn a_layout_reads_its_size_as_a_cell() {
    let mut app = Harness::rx(600.0, 300.0, |_| craft_ui::rx::column().id(Card::Root).w_full().child(craft_ui::rx::view(|cx| {
        let size = cx.bounds_cell();
        let wide = cx.derive(move |cx| cx[size].width >= 400.0);
        div().id(Card::Card).w_full().bounds(size)
            .style_with(move |cx, s| if cx[wide] { s.flex_row() } else { s })
            .child(div().w(px(100.0)).h(px(40.0)).child(rx::label(craft_ui::rx::Text::fixed("Avatar"))))
            .child(div().w(px(100.0)).h(px(40.0)).child(rx::label(craft_ui::rx::Text::fixed("Name"))))
            .child(div().id(Card::Mode).child(text(move |cx| String::from(if cx[wide] { "wide" } else { "narrow" }))))
            .into()
    })).into());
    assert_eq!(app.text(Card::Mode), "wide");
    assert_eq!(app.bounds("Avatar").y, app.bounds("Name").y, "side by side");
    app.resize(300.0, 300.0);
    assert_eq!(app.text(Card::Mode), "narrow");
    assert!(app.bounds("Name").y > app.bounds("Avatar").y, "stacked");
    app.resize(600.0, 300.0);
    assert_eq!(app.text(Card::Mode), "wide", "and back");
}
