//! The geometry field trial's four frictions, written as an app developer
//! writes them (the trial's own designs), each checked against what the
//! design wanted. `craft_ui_gpu`'s `field_trial` example renders them.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::prelude::*;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum D { Card, Row(u8), Label(u8), Photos, Photo(u8), Chip(u8), Text(u8), Avatar(u8), Initials(u8) }
impl Names<kind::Id> for D {}

fn app(w: f32, h: f32, scene: impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b>) -> WebApp {
    let mut app = WebApp::rx(w, h, scene);
    app.check_frames();
    app.frame(0.0);
    app
}

/// Whether `(x, y)` is inside the box `b` rounded by `r`.
fn inside(b: Bounds, r: f32, x: f32, y: f32) -> bool {
    let (cx, cy) = (x.clamp(b.x + r, b.right() - r), y.clamp(b.y + r, b.bottom() - r));
    (x - cx).hypot(y - cy) <= r + 0.01
}

/// Friction 1: an iOS-style grouped list. A 14 px rounded card with
/// `avoid_corners_by_item()`, rows 44 px tall with 16 px side padding.
pub fn grouped_list<'b>(_: &mut Ui<'b>) -> View<'b> {
    let line = |i: u8, label: &'static str, value: &'static str| row().id(D::Row(i)).h(px(44.0)).px(px(16.0)).items_center().justify_between()
        .bg(rgb(0xffffff))
        .child(craft_ui::rx::label(craft_ui::rx::Text::data(label)).id(D::Label(i)).text_sm()).child(craft_ui::rx::label(craft_ui::rx::Text::data(value)).text_sm().text_color(rgb(0x64748b)));
    column().p(px(16.0)).bg(rgb(0xf1f5f9))
        .child(column().id(D::Card).w(px(320.0)).rounded(px(14.0)).avoid_corners_by_item().gap(px(1.0)).bg(rgb(0xe2e8f0))
            .child(line(0, "Wi-Fi", "Home"))
            .child(line(1, "Bluetooth", "On"))
            .child(line(2, "Cellular", ""))
            .child(line(3, "Personal Hotspot", "Off")))
        .into()
}

#[test]
fn padded_rows_run_flush_to_a_rounded_card() {
    let mut app = app(360.0, 230.0, grouped_list);
    let h = app.harness();
    let card = h.bounds(D::Card);
    for i in 0..4 {
        let row = h.bounds(D::Row(i));
        assert!((row.x - card.x).abs() < 0.01 && (row.right() - card.right()).abs() < 0.01, "row {i} runs edge to edge: {row:?} in {card:?}");
        // Every label starts at the same place, its row's padding in.
        assert!((h.bounds(D::Label(i)).x - card.x - 16.0).abs() < 0.01, "label {i} at the row's padding");
    }
    assert!((h.bounds(D::Row(0)).y - card.y).abs() < 0.01 && (card.bottom() - h.bounds(D::Row(3)).bottom()).abs() < 0.01, "no gutter above or below");
    // Each label, its content, is inside the card's curve.
    for i in [0, 3] {
        let l = h.bounds(D::Label(i));
        for (x, y) in [(l.x, l.y), (l.x, l.bottom())] {
            assert!(inside(card, 14.0, x, y), "label {i} corner ({x}, {y}) is inside the curve");
        }
    }
}

/// Friction 2: four full-width photos in a 24 px rounded card with
/// `avoid_corners_by_item()`.
pub fn photo_stack<'b>(_: &mut Ui<'b>) -> View<'b> {
    let photo = |i: u8, c: u32| column().id(D::Photo(i)).w_full().h(px(40.0)).bg(rgb(c));
    column().p(px(16.0)).bg(rgb(0xf1f5f9))
        .child(column().id(D::Photos).w(px(120.0)).rounded(px(24.0)).avoid_corners_by_item().gap(px(4.0)).bg(rgb(0x1e293b))
            .child(photo(0, 0xf97316)).child(photo(1, 0x22c55e)).child(photo(2, 0x3b82f6)).child(photo(3, 0xa855f7)))
        .into()
}

#[test]
fn full_width_photos_are_equal_and_flush() {
    let mut app = app(160.0, 220.0, photo_stack);
    let h = app.harness();
    let card = h.bounds(D::Photos);
    for i in 0..4 {
        let p = h.bounds(D::Photo(i));
        assert!((p.x - card.x).abs() < 0.01 && (p.width - card.width).abs() < 0.01, "photo {i} is the card's width: {p:?} in {card:?}");
    }
    assert!((h.bounds(D::Photo(0)).y - card.y).abs() < 0.01, "the first photo starts at the top; the card's corners clip it");
}

/// Friction 3: filter chips, `rounded_full().avoid_corners()`, 4 px side
/// padding and 6 px above and below, height left to their labels.
pub fn chips<'b>(_: &mut Ui<'b>) -> View<'b> {
    let chip = |i: u8, label: &'static str| row().id(D::Chip(i)).items_center().rounded_full().avoid_corners().px(px(4.0)).py(px(6.0))
        .bg(rgb(0xe0e7ff)).text_color(rgb(0x3730a3)).child(craft_ui::rx::label(craft_ui::rx::Text::data(label)).id(D::Text(i)).text_sm());
    column().p(px(16.0)).bg(rgb(0xffffff))
        .child(row().gap(px(8.0)).child(chip(0, "Design")).child(chip(1, "Engineering")).child(chip(2, "Q3")).child(chip(3, "Quarterly planning review")))
        .into()
}

#[test]
fn content_sized_pills_pad_their_ends_evenly() {
    let mut app = app(520.0, 80.0, chips);
    let h = app.harness();
    let ends: Vec<f32> = (0..4u8).map(|i| h.bounds(D::Text(i)).x - h.bounds(D::Chip(i)).x).collect();
    for (i, e) in (0..4u8).zip(&ends) {
        assert!((e - ends[0]).abs() < 0.51, "chip {i}'s end padding {e} is chip 0's {}: {ends:?}", ends[0]);
        let (chip, label) = (h.bounds(D::Chip(i)), h.bounds(D::Text(i)));
        let r = chip.height.min(chip.width) / 2.0;
        for (x, y) in [(label.x, label.y), (label.x, label.bottom()), (label.right(), label.y), (label.right(), label.bottom())] {
            assert!(inside(chip, r, x, y), "chip {i}: label corner ({x}, {y}) inside the pill {chip:?}");
        }
    }
}

/// Friction 4: a round avatar sized by its initials,
/// `rounded_full().avoid_corners()` with no size, beside a fixed 48 px one.
pub fn avatars<'b>(_: &mut Ui<'b>) -> View<'b> {
    let avatar = |i: u8, label: &'static str| column().id(D::Avatar(i)).rounded_full().avoid_corners().items_center().justify_center()
        .bg(rgb(0x8b5cf6)).text_color(rgb(0xffffff)).child(craft_ui::rx::label(craft_ui::rx::Text::data(label)).id(D::Initials(i)).font_bold());
    row().p(px(16.0)).gap(px(16.0)).items_center().bg(rgb(0xffffff))
        .child(column().w(px(48.0)).h(px(48.0)).rounded_full().avoid_corners().items_center().justify_center().bg(rgb(0x0ea5e9))
            .child(label(craft_ui::rx::Text::fixed("JD")).text_color(rgb(0xffffff)).font_bold()))
        .child(avatar(0, "JD"))
        .child(avatar(1, "+128"))
        .child(avatar(2, "W"))
        .into()
}

/// Initials no wider than they are tall make a circle; wider ones a pill,
/// never one taller than it is wide.
#[test]
fn a_content_sized_round_avatar_is_a_circle() {
    let mut app = app(320.0, 100.0, avatars);
    let h = app.harness();
    for i in 0..3 {
        let (a, t) = (h.bounds(D::Avatar(i)), h.bounds(D::Initials(i)));
        if t.width <= t.height {
            assert!((a.width - a.height).abs() < 0.01, "avatar {i} is round: {a:?}");
        } else {
            assert!(a.width > a.height, "avatar {i} is a pill, wider than tall: {a:?}");
        }
        let r = a.width.min(a.height) / 2.0;
        for (x, y) in [(t.x, t.y), (t.x, t.bottom()), (t.right(), t.y), (t.right(), t.bottom())] {
            assert!(inside(a, r, x, y), "avatar {i}: initials corner ({x}, {y}) inside the circle {a:?}");
        }
    }
}
