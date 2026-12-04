//! The new API's virtual list: a window of mounted rows over cells (its
//! offset, its viewport, its measured heights).
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::prelude::*;
use craft_ui::rx::{self, components::Button, div, text};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Root, List, Jump, Row(usize), Offset }
impl Names<kind::Id> for Ids {}

/// 10,000 rows, a few dozen mounted; scrolling mounts what comes into view;
/// scroll-to-row is a write of its top (sheet row 35).
#[test]
fn ten_thousand_rows_mount_a_window_and_jump_to_a_row() {
    let mut app = Harness::rx(400.0, 400.0, |_| craft_ui::rx::column().id(Ids::Root).child(craft_ui::rx::view(|cx| {
        let list = rx::virtual_list(cx, |_| 10_000, 30.0, |row| {
            let i = row.cx.ctx()[row.item];
            div().id(Ids::Row(i)).h(px(30.0)).child(rx::label(craft_ui::rx::Text::data(&format!("row {i}")))).into()
        }).id(Ids::List).h(px(300.0));
        let (offset, tops) = (list.offset, list.tops());
        div()
            .child(Button::new(craft_ui::rx::Text::fixed("jump")).id(Ids::Jump).on_click(move |cx| cx[offset] = (0.0, rx::top(cx.cx(), tops, 6000))))
            .child(div().id(Ids::Offset).child(text(move |cx| format!("{}", cx[offset].1))))
            .child(list)
            .into()
    })).into());
    let mounted = |app: &Harness| (0..10_000).filter(|&i| app.exists(Ids::Row(i))).count();
    let n = mounted(&app);
    assert!(n > 0 && n < 40, "a window: {n} rows mounted");
    assert!(app.exists(Ids::Row(0)) && !app.exists(Ids::Row(100)));
    app.scroll(Ids::List, 3000.0);
    assert!(app.exists(Ids::Row(100)) && !app.exists(Ids::Row(0)), "scrolled to row 100");
    app.click(Ids::Jump);
    let (row, list) = (app.bounds(Ids::Row(6000)), app.bounds(Ids::List));
    assert_eq!(row.y, list.y, "row 6000 at the top: {row:?} {list:?}");
    assert!(mounted(&app) < 40);
}

/// Rows taller than the estimate above the viewport: once measured, the
/// offset moves by the difference and the first visible row stays put.
#[test]
fn measured_rows_above_keep_the_visible_row_in_place() {
    let mut app = Harness::rx(400.0, 400.0, |_| craft_ui::rx::column().id(Ids::Root).child(craft_ui::rx::view(|cx| {
        rx::virtual_list(cx, |_| 1000, 30.0, |row| {
            let i = row.cx.ctx()[row.item];
            // Every tenth row is twice the estimate.
            div().id(Ids::Row(i)).h(px(if i % 10 == 0 { 60.0 } else { 30.0 })).child(rx::label(craft_ui::rx::Text::data(&format!("row {i}")))).into()
        }).id(Ids::List).h(px(300.0)).into()
    })).into());
    app.scroll(Ids::List, 30.0 * 50.0);
    let list = app.bounds(Ids::List);
    let top_row = (0..1000).find(|&i| app.exists(Ids::Row(i)) && app.bounds(Ids::Row(i)).bottom() > list.y).unwrap();
    let at = app.bounds(Ids::Row(top_row)).y;
    // Scrolling up brings a taller row (a tenth) into the measured window
    // above: the content moves by what was scrolled, not by that too.
    app.scroll(Ids::List, -100.0);
    assert_eq!(app.bounds(Ids::Row(top_row)).y, at + 100.0, "row {top_row} moved by the scroll alone");
}
