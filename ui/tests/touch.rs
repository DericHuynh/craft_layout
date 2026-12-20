//! Touch: a finger that moves past the slop scrolls what is under it and
//! does not click; a quick swipe flings on after it lifts; a still tap
//! clicks.

use craft_ui::prelude::*;
use craft_ui::events::{Modifiers, MouseButton};
use craft_ui::web::WebApp;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { List, Row(u32), Wheel }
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
fn the_first_coasting_frame_uses_only_time_after_lift() {
    let mut app = app(Rc::new(Cell::new(0)));
    app.frame(0.0);
    app.touch(1, 150.0, 350.0, 0.0);
    for k in 1..=6 {
        app.touch(0, 150.0, 350.0 - 30.0 * k as f32, 10.0 * k as f64);
    }
    app.frame(60.0);
    app.touch(2, 150.0, 170.0, 74.0);
    let lifted = offset(&mut app);
    app.frame(73.0);
    assert_eq!(offset(&mut app), lifted, "a frame timestamp from before lift cannot advance the fling");
    app.frame(77.0);
    let coasted = offset(&mut app) - lifted;
    assert!((6.0..=9.0).contains(&coasted), "three milliseconds of coasting moved {coasted} pixels");
}

#[test]
fn uneven_frame_intervals_follow_the_same_momentum_curve() {
    let travel = |schedule: &[f64]| {
        let mut app = app(Rc::new(Cell::new(0)));
        app.frame(0.0);
        app.touch(1, 150.0, 350.0, 0.0);
        for k in 1..=6 {
            app.touch(0, 150.0, 350.0 - 30.0 * k as f32, 10.0 * k as f64);
        }
        app.frame(60.0);
        app.touch(2, 150.0, 170.0, 60.0);
        let mut now = 60.0;
        for &interval in schedule {
            now += interval;
            app.frame(now);
        }
        offset(&mut app)
    };
    let fast = travel(&[8.0; 50]);
    let steady = travel(&[16.0; 25]);
    let uneven = travel(&[33.0, 4.0, 9.0, 17.0, 17.0].repeat(5));
    assert!((fast - steady).abs() <= 1.0 && (uneven - steady).abs() <= 1.0, "{fast}, {steady}, {uneven}");
}

#[test]
fn touch_coasts_at_the_chromium_mobile_curve() {
    let mut app = app(Rc::new(Cell::new(0)));
    app.frame(0.0);
    app.touch(1, 150.0, 350.0, 0.0);
    for k in 1..=8 {
        app.touch(0, 150.0, 350.0 - 20.0 * k as f32, 16.0 * k as f64);
    }
    app.touch(2, 150.0, 190.0, 128.0);
    let lifted = offset(&mut app);
    // MobileScroller at 1250 DIP/s, sampled through the pixel-aligned bounds.
    for (elapsed, distance) in [(100.0, 114.2), (400.0, 264.0), (656.0, 286.3)] {
        app.frame(128.0 + elapsed);
        let actual = offset(&mut app) - lifted;
        assert!((actual - distance).abs() < 0.55, "at {elapsed} ms: {actual} vs {distance}");
    }
    assert!(!craft_ui::events::flinging());
}

#[test]
fn lifting_after_a_pause_does_not_replay_an_old_swipe() {
    let mut app = app(Rc::new(Cell::new(0)));
    app.frame(0.0);
    app.touch(1, 150.0, 350.0, 0.0);
    app.touch(0, 150.0, 330.0, 16.0);
    app.touch(0, 150.0, 310.0, 32.0);
    app.touch(2, 150.0, 310.0, 82.0);
    let lifted = offset(&mut app);
    app.frame(200.0);
    assert_eq!(lifted, offset(&mut app));
    assert!(!craft_ui::events::flinging());
}

#[test]
fn a_delayed_frame_dispatches_one_momentum_step() {
    let steps = Rc::new(Cell::new(0));
    let observed = steps.clone();
    let mut app = WebApp::rx(300.0, 400.0, move |_| {
        column().size_full().overflow_y_scroll()
            .on(craft_ui::rx::Wheel, move |_, _| observed.set(observed.get() + 1))
            .child(column().h(px(3000.0)).min_h(px(3000.0))).into()
    });
    app.frame(0.0);
    app.touch(1, 150.0, 300.0, 0.0);
    app.touch(0, 150.0, 270.0, 16.0);
    app.touch(0, 150.0, 240.0, 32.0);
    app.touch(2, 150.0, 240.0, 32.0);
    let before = steps.get();
    app.frame(82.0);
    assert_eq!(steps.get() - before, 1);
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

#[test]
fn a_touch_can_scroll_from_empty_space_in_each_chart_family() {
    use craft_ui::rx::components::{Chart, Sankey};

    for shape in 0..3 {
        let mut app = WebApp::rx(300.0, 260.0, move |_| {
            let chart: View<'_> = match shape {
                0 => Chart::pie(|_| vec![(Text::untranslated("One"), 4.0)], |_, row| row.0.clone(), |row| row.1)
                    .inner_radius(0.7).into(),
                1 => Chart::bars(|_| Vec::<(&str, f32)>::new()).into(),
                _ => Sankey::new(|_| Vec::<(u8, u8, f32)>::new(), |_, id| Text::data(id.to_string())).into(),
            };
            column().id(Ids::List).size_full().overflow_y_scroll()
                .child(div().id(Ids::Row(0)).w_full().h(px(220.0)).flex_shrink_0().child(chart))
                .child(div().h(px(500.0)).flex_shrink_0()).into()
        });
        app.frame(0.0);
        let (x, y) = app.harness().bounds(Ids::Row(0)).center();
        app.wheel(x, y, 0.0, 20.0, Modifiers::default());
        assert_eq!(offset(&mut app), 20.0, "wheel over chart {shape}");
        app.touch(1, x, y, 0.0);
        app.touch(0, x, y - 58.0, 60.0);
        app.touch(2, x, y - 58.0, 190.0);
        assert_eq!(offset(&mut app), 78.0, "touch over chart {shape}");
    }
}

#[test]
fn a_pan_keeps_its_original_scrollport_when_the_content_moves_before_the_slop() {
    let cover = HostCell::new(false);
    let reveal = cover.clone();
    let mut app = WebApp::rx(300.0, 240.0, move |_| {
        let scroll = column().id(Ids::List).size_full().overflow_y_scroll()
            .child(div().id(Ids::Row(0)).h(px(650.0)).flex_shrink_0());
        let cover = div().style_with(move |cx, s| if reveal.get(cx) { s } else { s.hidden() })
            .place(At::overlay(|at| at.inset_0()));
        div().size_full().child(scroll).child(cover).into()
    });
    app.frame(0.0);
    app.touch(1, 140.0, 150.0, 0.0);
    cover.set(true);
    app.frame(20.0);
    app.touch(0, 140.0, 90.0, 60.0);
    app.touch(2, 140.0, 90.0, 190.0);
    assert_eq!(offset(&mut app), 60.0);
}

#[test]
fn a_color_wheel_keeps_hue_drags_and_passes_pans_from_its_center() {
    use craft_ui::rx::components::ColorWheel;
    use craft_ui::style::Hsla;

    let hue = Rc::new(Cell::new(0.0));
    let seen = hue.clone();
    let mut app = WebApp::rx(300.0, 240.0, move |cx| {
        let color = cx.input(Hsla { h: 0.0, s: 1.0, l: 0.5, a: 1.0 });
        let seen = seen.clone();
        cx.effect(move |cx| cx[color].h, move |_, value| seen.set(value));
        column().id(Ids::List).size_full().overflow_y_scroll()
            .child(div().id(Ids::Row(0)).h(px(220.0)).flex_shrink_0()
                .child(ColorWheel::new(color).id(Ids::Wheel)))
            .child(div().h(px(500.0)).flex_shrink_0()).into()
    });
    app.frame(0.0);
    // The wheel exposes its thumb as its named slider. At zero degrees
    // that thumb is at 90% of the wheel's width.
    let (thumb_x, y) = app.harness().bounds(Ids::Wheel).center();
    let x = thumb_x - 0.4 * 128.0;
    app.touch(1, thumb_x, y, 0.0);
    app.touch(0, x, y - 51.0, 60.0);
    app.touch(2, x, y - 51.0, 190.0);
    assert_eq!(offset(&mut app), 0.0);
    assert!((hue.get() - 270.0).abs() <= 1.0);

    app.touch(1, x, y, 200.0);
    app.touch(0, x, y - 42.0, 260.0);
    app.touch(2, x, y - 42.0, 390.0);
    assert_eq!(offset(&mut app), 42.0);
    assert!((hue.get() - 270.0).abs() <= 1.0);
}

#[test]
fn a_horizontal_carousel_allows_vertical_pans_and_keeps_diagonal_swipes_along_its_axis() {
    use craft_ui::rx::components::Carousel;

    let index = Rc::new(Cell::new(0));
    let selected = index.clone();
    let mut app = WebApp::rx(300.0, 260.0, move |cx| {
        let item = cx.input(0usize);
        let selected = selected.clone();
        column().id(Ids::List).size_full().overflow_y_scroll()
            .child(div().id(Ids::Row(0)).w_full().h(px(220.0)).flex_shrink_0()
                .child(Carousel::new(item).slide(label(Text::untranslated("First"))).slide(label(Text::untranslated("Second")))
                    .on_change(move |_, value| selected.set(value))))
            .child(div().h(px(500.0)).flex_shrink_0()).into()
    });
    app.frame(0.0);

    app.touch(1, 225.0, 125.0, 0.0);
    app.touch(0, 215.0, 75.0, 60.0);
    app.touch(2, 215.0, 75.0, 190.0);
    assert_eq!(offset(&mut app), 50.0);
    assert_eq!(index.get(), 0);

    app.touch(1, 225.0, 70.0, 200.0);
    app.touch(0, 55.0, 60.0, 260.0);
    app.touch(2, 55.0, 60.0, 390.0);
    assert_eq!(offset(&mut app), 50.0);
    assert_eq!(index.get(), 1);
}
