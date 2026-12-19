//! Touch: a finger that moves past the slop scrolls what is under it and
//! does not click; a quick swipe flings on after it lifts; a still tap
//! clicks.

use craft_ui::prelude::*;
use craft_ui::events::{Modifiers, MouseButton};
use craft_ui::web::WebApp;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { List, Row(u32) }
impl Names<kind::Id> for Ids {}

fn app(clicks: Rc<Cell<u32>>) -> WebApp {
    WebApp::rx(300.0, 400.0, move |_| {
        let clicks = clicks.clone();
        column().id(Ids::List).size_full().overflow_y_scroll()
            .children((0..100).map(move |i| {
                let clicks = clicks.clone();
                row().id(Ids::Row(i)).h(px(40.0)).min_h(px(40.0)).on(Click, move |_, _| clicks.set(clicks.get() + 1)).child(Text::data(format!("Row {i}")))
            }))
            .into()
    })
}

fn offset(app: &mut WebApp) -> f32 {
    -app.harness().bounds(Ids::Row(0)).y
}

#[test]
fn a_drag_scrolls_and_does_not_click() {
    let clicks = Rc::new(Cell::new(0));
    let mut app = app(clicks.clone());
    app.frame(0.0);
    app.touch(1, 150.0, 300.0, 0.0);
    for (k, y) in [295.0, 280.0, 250.0, 200.0, 150.0].into_iter().enumerate() {
        app.touch(0, 150.0, y, 50.0 * (k as f64 + 1.0));
    }
    // Hold still before lifting: no fling.
    app.touch(0, 150.0, 150.0, 400.0);
    app.touch(2, 150.0, 150.0, 410.0);
    assert!((offset(&mut app) - 150.0).abs() < 1.0, "the content followed the finger: {}", offset(&mut app));
    assert_eq!(clicks.get(), 0, "a pan is not a click");
    app.frame(500.0);
    assert!((offset(&mut app) - 150.0).abs() < 1.0, "held still, it does not fling");
}

#[test]
fn a_swipe_flings_on() {
    let clicks = Rc::new(Cell::new(0));
    let mut app = app(clicks.clone());
    app.frame(0.0);
    app.touch(1, 150.0, 350.0, 0.0);
    for k in 1..=6 {
        app.touch(0, 150.0, 350.0 - 30.0 * k as f32, 10.0 * k as f64);
    }
    app.touch(2, 150.0, 170.0, 60.0);
    let lifted = offset(&mut app);
    let mut now = 60.0;
    for _ in 0..30 {
        now += 16.0;
        app.frame(now);
    }
    let after = offset(&mut app);
    assert!(after > lifted + 100.0, "a 3 px/ms swipe flings on: {lifted} then {after}");
    for _ in 0..300 {
        now += 16.0;
        app.frame(now);
    }
    let settled = offset(&mut app);
    now += 500.0;
    app.frame(now);
    assert_eq!(settled, offset(&mut app), "the fling stops");
}

#[test]
fn a_mouse_press_stops_a_touch_fling() {
    let mut app = app(Rc::new(Cell::new(0)));
    app.frame(0.0);
    app.touch(1, 150.0, 350.0, 0.0);
    for k in 1..=6 {
        app.touch(0, 150.0, 350.0 - 30.0 * k as f32, 10.0 * k as f64);
    }
    app.touch(2, 150.0, 170.0, 60.0);
    let lifted = offset(&mut app);
    app.frame(76.0);
    let coasting = offset(&mut app);
    assert!(coasting > lifted, "touch scrolling must still be coasting");

    app.pointer_down(150.0, 170.0, MouseButton::Left, Modifiers::default());
    app.frame(476.0);
    assert_eq!(offset(&mut app), coasting);
    app.pointer_up(150.0, 170.0, MouseButton::Left, Modifiers::default());
}

#[test]
fn a_tap_clicks() {
    let clicks = Rc::new(Cell::new(0));
    let mut app = app(clicks.clone());
    app.frame(0.0);
    app.touch(1, 150.0, 60.0, 0.0);
    app.touch(0, 151.0, 62.0, 30.0);
    app.touch(2, 151.0, 62.0, 60.0);
    assert_eq!(clicks.get(), 1);
    assert_eq!(offset(&mut app), 0.0);
}
