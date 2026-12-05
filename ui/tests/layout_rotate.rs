//! Layout transforms (`Styled::layout_rotate`, `layout_scale`,
//! `GEOMETRY.md` §2), WPF's `LayoutTransform`: a transformed element takes
//! its footprint in its parent, so its neighbours make room for it, and it
//! is drawn, hit and found transformed. A quarter turn is exact. Every
//! frame is checked against a full repaint.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::prelude::*;
use craft_ui::web::WebApp;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Turned,
    Corner,
    After,
}
impl Names<kind::Id> for Ids {}

#[test]
fn a_quarter_turn_takes_its_turned_box_and_is_drawn_and_hit_turned() {
    let clicks = Rc::new(Cell::new(0));
    let seen = clicks.clone();
    let mut app = WebApp::rx(400.0, 300.0, move |_| {
        let seen = seen.clone();
        row()
            .child(column().w(px(40.0)).h(px(20.0)))
            .child(column().id(Ids::Turned).w(px(100.0)).h(px(30.0)).bg(rgb(0x2563eb)).layout_rotate(90.0).on(Click, move |_, _| seen.set(seen.get() + 1))
                .child(column().id(Ids::Corner).w(px(10.0)).h(px(10.0)).bg(rgb(0xf59e0b))))
            .child(column().id(Ids::After).w(px(40.0)).h(px(20.0)))
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    let t = app.harness().bounds(Ids::Turned);
    assert_eq!((t.x, t.y, t.width, t.height), (40.0, 0.0, 30.0, 100.0), "its 100 × 30 box shows 30 wide and 100 tall");
    assert_eq!(app.harness().bounds(Ids::After).x, 70.0, "the next sibling follows its 30 px slot");
    // Its own top-left corner turns a quarter clockwise to the slot's top right.
    let c = app.harness().bounds(Ids::Corner);
    assert_eq!((c.x, c.y, c.width, c.height), (60.0, 0.0, 10.0, 10.0));
    app.harness().click((55.0, 90.0));
    assert_eq!(clicks.get(), 1, "low in its slot, outside its unturned box: a hit");
    app.harness().click((100.0, 50.0));
    assert_eq!(clicks.get(), 1, "in its unturned box, outside its slot: no hit");
}

/// Turning and unturning live relays out its neighbours as a fresh mount of
/// each state does.
#[test]
fn turning_live_matches_a_fresh_mount() {
    fn build(turn: HostCell<u8>) -> impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b> {
        move |_| row()
            .child(column().id(Ids::Turned).w(px(100.0)).h(px(30.0)).bg(rgb(0x16a34a)).style_with(move |cx, s| match turn.get(cx) {
                0 => s,
                quarters => s.layout_rotate(90.0 * quarters as f32),
            }))
            .child(column().id(Ids::After).w(px(40.0)).h(px(20.0)))
            .into()
    }
    let turn = HostCell::new(0u8);
    let mut app = WebApp::rx(300.0, 300.0, build(turn.clone()));
    app.check_frames();
    app.frame(0.0);
    for (step, quarters) in [1u8, 2, 3, 0, 1].into_iter().enumerate() {
        turn.set(quarters);
        app.frame(16.0 * (step + 1) as f64);
        let fresh = Harness::rx(300.0, 300.0, build(HostCell::new(quarters).clone()));
        for id in [Ids::Turned, Ids::After] {
            assert_eq!(app.harness().bounds(id), fresh.bounds(id), "{id:?} after turning {quarters} quarters");
        }
        let after = app.harness().bounds(Ids::After).x;
        assert_eq!(after, if quarters % 2 == 1 { 30.0 } else { 100.0 }, "{quarters} quarters");
    }
}

#[test]
fn an_arbitrary_rotation_takes_its_footprint_and_is_hit_on_its_shape() {
    let clicks = Rc::new(Cell::new(0));
    let seen = clicks.clone();
    let mut app = WebApp::rx(400.0, 300.0, move |_| {
        let seen = seen.clone();
        row()
            .child(column().id(Ids::Turned).w(px(100.0)).h(px(20.0)).bg(rgb(0x2563eb)).layout_rotate(30.0).on(Click, move |_, _| seen.set(seen.get() + 1)))
            .child(column().id(Ids::After).w(px(40.0)).h(px(20.0)))
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    let linear = craft_layout::Linear::rotation(craft_layout::Factor::whole(30));
    let fx = craft_layout::footprint(craft_layout::Outline::Rect, linear, [craft_layout::Lu::px(100), craft_layout::Lu::px(20)], false).to_px() as f32;
    let fy = craft_layout::footprint(craft_layout::Outline::Rect, linear, [craft_layout::Lu::px(100), craft_layout::Lu::px(20)], true).to_px() as f32;
    let after = app.harness().bounds(Ids::After);
    assert!((after.x - fx).abs() < 0.51, "the next sibling follows the footprint: {} vs {fx}", after.x);
    let t = app.harness().bounds(Ids::Turned);
    assert!((t.width - fx).abs() < 1.01 && (t.height - fy).abs() < 1.01, "shown over its footprint: {t:?} vs [{fx}, {fy}]");
    // Its centre is on the shape; its footprint's corner is not.
    let (cx, cy) = (t.x + t.width / 2.0, t.y + t.height / 2.0);
    app.harness().click((cx, cy));
    assert_eq!(clicks.get(), 1, "its centre");
    app.harness().click((t.x + 2.0, t.y + 2.0));
    assert_eq!(clicks.get(), 1, "the footprint's corner is outside the rotated bar");
    // Along its length, 40 px out from the centre at 30°.
    let (sin, cos) = (30f32.to_radians().sin(), 30f32.to_radians().cos());
    app.harness().click((cx + 40.0 * cos, cy + 40.0 * sin));
    assert_eq!(clicks.get(), 2, "along the rotated bar");
}

#[test]
fn a_layout_scale_takes_its_scaled_box() {
    let mut app = WebApp::rx(400.0, 300.0, |_| {
        row()
            .child(column().id(Ids::Turned).w(px(50.0)).h(px(20.0)).bg(rgb(0x9333ea)).layout_scale(2.0)
                .child(column().id(Ids::Corner).w(px(10.0)).h(px(10.0)).bg(rgb(0xf59e0b))))
            .child(column().id(Ids::After).w(px(40.0)).h(px(20.0)))
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    let t = app.harness().bounds(Ids::Turned);
    assert_eq!((t.x, t.y, t.width, t.height), (0.0, 0.0, 100.0, 40.0), "drawn at twice its size in its slot");
    assert_eq!(app.harness().bounds(Ids::After).x, 100.0, "the next sibling follows its 100 px slot");
    let c = app.harness().bounds(Ids::Corner);
    assert_eq!((c.x, c.y, c.width, c.height), (0.0, 0.0, 20.0, 20.0), "its children scale with it");
}

#[test]
fn a_scale_fit_rotates_fixed_aspect_content_into_its_parent() {
    let mut app = WebApp::rx(400.0, 300.0, |_| {
        column().w(px(200.0)).h(px(100.0))
            .child(column().id(Ids::Turned).w_full().aspect_ratio(2.0).bg(rgb(0x0891b2)).layout_rotate(30.0).layout_fit(craft_layout::Fit::Scale))
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    let linear = craft_layout::Linear::rotation(craft_layout::Factor::whole(30));
    let [w, h] = craft_layout::aspect_area(linear, craft_layout::Factor::whole(2), [craft_layout::Lu::px(200), craft_layout::Lu::px(100)]);
    let fx = craft_layout::footprint(craft_layout::Outline::Rect, linear, [w, h], false).to_px() as f32;
    let fy = craft_layout::footprint(craft_layout::Outline::Rect, linear, [w, h], true).to_px() as f32;
    let t = app.harness().bounds(Ids::Turned);
    assert!((t.width - fx).abs() < 1.01 && (t.height - fy).abs() < 1.01, "shown over its footprint: {t:?} vs [{fx}, {fy}]");
    assert!(t.width <= 200.5 && t.height <= 100.5, "inside its parent: {t:?}");
    assert!(t.width >= 199.0 || t.height >= 99.0, "touching it on one side: {t:?}");
}

#[test]
fn reflowed_text_wraps_to_fit_its_parent_when_rotated() {
    let mut app = WebApp::rx(400.0, 300.0, |_| {
        column().w(px(300.0)).h(px(240.0))
            .child(label(Text::fixed("A rotated label reflows to fit the space its parent gives."))
                .id(Ids::Turned).w_full().layout_rotate(30.0).layout_fit(craft_layout::Fit::Reflow))
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    let t = app.harness().bounds(Ids::Turned);
    assert!(t.x >= -0.51 && t.y >= -0.51 && t.right() <= 300.51 && t.bottom() <= 240.51, "its rotated box fits: {t:?}");
    let inks = app.harness().text_inks();
    let (_, ink) = inks.iter().find(|(s, _)| s.starts_with("A rotated label")).expect("the label");
    assert!(ink.height > 1.5 * 20.0, "it wraps onto several lines: {ink:?}");
}
