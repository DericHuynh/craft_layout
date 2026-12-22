//! Paint-time transforms (`docs/history/STYLING.md` §4.4): translate and scale move what
//! an element and its subtree draw, where they are hit and where assistive
//! technology finds them, and not the layout. Every frame here is checked
//! against a full repaint.

use craft_ui::a11y::Role;
use craft_ui::prelude::Placement;
use craft_ui::motion::{Motion, Props};
use craft_ui::render::{corner_radii, within_corners};
use craft_ui::rx::components::Button;
use craft_ui::prelude::*;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Box,
    Child,
    After,
}
impl Names<kind::Id> for Ids {}

fn app(view: impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b> + 'static) -> WebApp {
    let mut app = WebApp::rx(400.0, 300.0, view);
    app.check_frames();
    app.frame(0.0);
    app
}

#[test]
fn translate_moves_drawing_hits_and_bounds_but_not_layout() {
    let clicked = std::rc::Rc::new(std::cell::Cell::new(0));
    let seen = clicked.clone();
    let mut app = app(move |_| {
        let seen = seen.clone();
        column()
            .child(column().id(Ids::Box).w(px(40.0)).h(px(40.0)).bg(rgb(0xff0000)).role(Role::Button).aria_label(Text::untranslated("Moved")).translate(100.0, 20.0).on(Click, move |_, _| seen.set(seen.get() + 1)).child(column().id(Ids::Child).w(px(10.0)).h(px(10.0)).bg(rgb(0x00ff00))))
            .child(column().id(Ids::After).w(px(40.0)).h(px(40.0)))
            .into()
    });
    let moved = app.harness().bounds(Ids::Box);
    assert_eq!((moved.x, moved.y, moved.width, moved.height), (100.0, 20.0, 40.0, 40.0));
    let child = app.harness().bounds(Ids::Child);
    assert_eq!((child.x, child.y), (100.0, 20.0), "the subtree moves with it");
    assert_eq!(app.harness().bounds(Ids::After).y, 40.0, "layout keeps its place: the next box starts below the untransformed one");
    app.harness().click((120.0, 40.0));
    assert_eq!(clicked.get(), 1, "a press where it shows hits it");
    app.harness().click((20.0, 20.0));
    assert_eq!(clicked.get(), 1, "a press where it is laid out does not");
    let node = app.harness().accessibility().into_iter().find(|node| node.name == "Moved").expect("exposed");
    assert_eq!((node.bounds.x, node.bounds.y), (100.0, 20.0), "assistive technology finds it where it shows");
}

#[test]
fn scale_about_the_origin_and_nested_transforms_compose() {
    let mut app = app(|_| {
        column()
            .p(px(50.0))
            .child(column().id(Ids::Box).w(px(100.0)).h(px(100.0)).visual_scale(0.5).child(column().id(Ids::Child).w(px(20.0)).h(px(20.0)).translate(10.0, 0.0)))
            .into()
    });
    let scaled = app.harness().bounds(Ids::Box);
    assert_eq!((scaled.x, scaled.y, scaled.width, scaled.height), (75.0, 75.0, 50.0, 50.0), "half size, about its center");
    let child = app.harness().bounds(Ids::Child);
    assert_eq!((child.x, child.y, child.width), (80.0, 75.0, 10.0), "the child's own translate, then its parent's scale");
    app.frame(16.0);
}

#[test]
fn a_changing_transform_repaints_exactly() {
    let mut app = app(|cx| {
        // Steps every 16 ms, five of them.
        let shift = cx.derive(|cx| ((craft_ui::rx::time(cx) / 16.0) as u32).min(5) as f32 * 30.0);
        column()
            .w(px(300.0))
            .h(px(200.0))
            .child(column().id(Ids::Box).w(px(60.0)).h(px(60.0)).rounded_lg().bg(rgb(0x3366ff)).shadow_md().style_with(move |cx, s| s.translate(cx[shift], cx[shift] / 2.0).visual_scale(1.0 + cx[shift] / 300.0)).child(label(Text::untranslated("moving"))))
            .into()
    });
    // Each frame is compared with a full repaint (`check_frames`).
    for frame in 1..=8 {
        app.harness().advance(16.0);
        app.frame(16.0 * f64::from(frame));
    }
    let last = app.harness().bounds(Ids::Box);
    assert_eq!(last.x, 150.0 - 60.0 * 0.25, "{last:?}");
}

fn opacity_of(app: &Harness, id: Ids) -> f32 {
    let report = app.inspect(id);
    let line = report.lines().find(|line| line.contains("style display")).unwrap_or_default();
    line.rsplit("opacity ").next().and_then(|v| v.trim().parse().ok()).unwrap_or(f32::NAN)
}

#[test]
fn declared_transitions_ease_and_land() {
    env::set(env::ReducedMotion, false);
    let shown = HostCell::new(true);
    let on = shown.clone();
    let mut app = Harness::rx(300.0, 100.0, move |_| column()
        .id(Ids::Box)
        .w(px(40.0))
        .h(px(40.0))
        .bg(rgb(0x000000))
        .transition(Props::OPACITY | Props::COLORS | Props::TRANSFORM, Motion::Normal)
        .style_with(move |cx, s| if on.get(cx) { s } else { s.opacity(0.0).bg(rgb(0xffffff)).translate_x(80.0).w(px(10.0)) })
        .into());
    assert_eq!(opacity_of(&app, Ids::Box), 1.0, "the first style shows at once");
    shown.set(false);
    assert_eq!(app.bounds(Ids::Box).width, 10.0, "a property it does not ease changes at once");
    app.advance(Motion::Normal.ms() / 3.0);
    let mid = opacity_of(&app, Ids::Box);
    assert!(mid > 0.0 && mid < 1.0, "on its way: {mid}");
    let x = app.bounds(Ids::Box).x;
    assert!(x > 0.0 && x < 80.0, "the transform eases too, and hit testing follows it: {x}");
    app.advance(Motion::Normal.ms());
    assert_eq!(opacity_of(&app, Ids::Box), 0.0, "and lands");
    assert_eq!(app.bounds(Ids::Box).x, 80.0);
    // Turned around mid-way, it starts from where it shows.
    shown.set(true);
    app.advance(Motion::Normal.ms() / 3.0);
    let back = opacity_of(&app, Ids::Box);
    assert!(back > 0.0 && back < 1.0, "{back}");
    app.advance(Motion::Normal.ms());
    assert_eq!(opacity_of(&app, Ids::Box), 1.0);
}

#[test]
fn an_active_style_transition_finishes_when_reduced_motion_is_enabled() {
    env::set(env::ReducedMotion, false);
    let shifted = HostCell::new(false);
    let shift = shifted.clone();
    let mut app = Harness::rx(300.0, 100.0, move |_| {
        column().id(Ids::Box).size_8().bg(rgb(0xe00000))
            .transition(Props::OPACITY | Props::COLORS | Props::TRANSFORM, Motion::Normal)
            .style_with(move |cx, style| if shift.get(cx) {
                style.opacity(0.4).bg(rgb(0x100000)).translate_x(80.0)
            } else { style })
            .into()
    });

    let at_shifted_target = |app: &Harness| {
        let rest = app.bounds(Ids::Box);
        assert_eq!(rest.x, 80.0);
        assert_eq!(opacity_of(app, Ids::Box), 0.4);
        assert!(app.paint().ops.iter().any(|op| matches!(op,
            craft_ui::render::PaintOp::Quad { bounds, background: Some(craft_ui::style::Background::Solid(fill)), .. }
                if *bounds == rest && *fill == Rgba::from(rgb(0x100000))
        )), "the final fill is exact");
    };
    shifted.set(true);
    app.advance(0.0);
    app.advance(40.0);
    let halfway = app.bounds(Ids::Box).x;
    assert!(halfway > 0.0 && halfway < 80.0, "{halfway}");
    env::set(env::ReducedMotion, true);
    app.advance(0.0);
    at_shifted_target(&app);
    env::set(env::ReducedMotion, false);

    shifted.set(false);
    app.advance(0.0);
    assert_eq!(app.bounds(Ids::Box).x, 80.0, "a new transition starts from the previous target");
    app.advance(Motion::Normal.ms() + 1.0);
    assert_eq!(app.bounds(Ids::Box).x, 0.0, "the new transition removes the transform");
    assert_eq!(opacity_of(&app, Ids::Box), 1.0);

    shifted.set(true);
    app.advance(0.0);
    app.advance(Motion::Normal.ms() + 1.0);
    at_shifted_target(&app);
}

#[test]
fn a_transition_uses_the_motion_duration_in_its_theme_scope() {
    env::set(env::ReducedMotion, false);
    let instant = HostCell::new(true);
    let shifted = HostCell::new(false);
    let (scope, shift) = (instant.clone(), shifted.clone());
    let mut app = Harness::rx(300.0, 100.0, move |_| {
        env::provide_rule(env::Theme, move |cx| {
            let mut theme = Theme::light();
            theme.motion.normal = if scope.get(cx) { 0.0 } else { 250.0 };
            std::rc::Rc::new(theme)
        }, move |_| {
            column().id(Ids::Box).size_8().bg(rgb(0x100000))
                .transition(Props::TRANSFORM, Motion::Normal)
                .style_with(move |cx, style| if shift.get(cx) { style.translate_x(80.0) } else { style })
        })
    });

    shifted.set(true);
    app.advance(0.0);
    assert_eq!(app.bounds(Ids::Box).x, 80.0, "zero duration in the scope applies on the first frame");
    instant.set(false);
    shifted.set(false);
    app.advance(0.0);
    app.advance(40.0);
    let halfway = app.bounds(Ids::Box).x;
    assert!(halfway > 0.0 && halfway < 80.0, "{halfway}");
    instant.set(true);
    app.advance(0.0);
    assert_eq!(app.bounds(Ids::Box).x, 0.0, "switching to an instant theme finishes the active transition");
}

#[test]
fn a_rotated_bar_is_hit_where_it_shows_not_across_its_bounds() {
    let clicked = std::rc::Rc::new(std::cell::Cell::new(0));
    let seen = clicked.clone();
    let mut app = app(move |_| {
        let seen = seen.clone();
        column()
            .p(px(100.0))
            .child(column().id(Ids::Box).role(Role::Button).aria_label(Text::untranslated("Bar")).w(px(200.0)).h(px(20.0)).bg(rgb(0x334155)).visual_rotate(45.0).on(Click, move |_, _| seen.set(seen.get() + 1)))
            .into()
    });
    // A 200 x 20 bar centered at (200, 110), turned 45 degrees.
    app.harness().click((200.0, 110.0));
    assert_eq!(clicked.get(), 1, "its center");
    app.harness().click((250.0, 160.0));
    assert_eq!(clicked.get(), 2, "along the diagonal it now lies on");
    app.harness().click((290.0, 110.0));
    assert_eq!(clicked.get(), 2, "where it was laid out, but no longer shows");
    app.harness().click((260.0, 60.0));
    assert_eq!(clicked.get(), 2, "inside its bounding box, off the bar");
    let shown = app.harness().bounds(Ids::Box);
    let side = (200.0 + 20.0) * core::f32::consts::FRAC_1_SQRT_2;
    assert!((shown.width - side).abs() < 0.01 && (shown.height - side).abs() < 0.01, "the bounds of its rotated corners: {shown:?}");
    let node = app.harness().accessibility().into_iter().find(|node| node.name == "Bar").expect("exposed");
    assert!((node.bounds.width - side).abs() < 0.01);
}

#[test]
fn rotations_nest_and_children_turn_with_their_parent() {
    let clicked = std::rc::Rc::new(std::cell::Cell::new(0));
    let seen = clicked.clone();
    let mut app = app(move |_| {
        let seen = seen.clone();
        column()
            .p(px(100.0))
            .child(
                column().w(px(100.0)).h(px(100.0)).bg(rgb(0xe2e8f0)).visual_rotate(90.0).child(
                    column().id(Ids::Child).w(px(20.0)).h(px(20.0)).bg(rgb(0xdc2626)).visual_rotate(30.0).on(Click, move |_, _| seen.set(seen.get() + 1)),
                ),
            )
            .into()
    });
    // Turned a quarter about (150, 150), the child's corner (100, 100)
    // moves to (200, 100): its center from (110, 110) to (190, 110).
    app.harness().click((190.0, 110.0));
    assert_eq!(clicked.get(), 1, "the child turned with its parent");
    app.harness().click((110.0, 110.0));
    assert_eq!(clicked.get(), 1, "not where it was laid out");
    app.frame(16.0);
}

#[test]
fn a_turning_element_repaints_exactly() {
    let mut app = app(|cx| {
        // Steps every 16 ms, eight of them; the yellow bar goes at the fifth.
        let step = cx.derive(|cx| ((craft_ui::rx::time(cx) / 16.0) as u32).min(8));
        column()
            .size_full()
            .p(px(60.0))
            .child(
                column()
                    .w(px(120.0))
                    .h(px(60.0))
                    .rounded_lg()
                    .bg(rgb(0x2563eb))
                    .shadow_md()
                    .style_with(move |cx, s| s.visual_rotate(cx[step] as f32 * 17.0))
                    .child(label(Text::untranslated("turning")))
                    .child(show(move |cx| cx[step] < 5).then(|_| column().w(px(30.0)).h(px(10.0)).bg(rgb(0xfacc15)).into()))
                    .child(column().w(px(40.0)).h(px(40.0)).rounded_full().overflow_hidden().bg(rgb(0x16a34a)).child(column().w(px(80.0)).h(px(10.0)).bg(rgb(0x000000)))),
            )
            .child(column().w(px(50.0)).h(px(50.0)).bg(rgb(0xf97316)))
            .into()
    });
    // Each frame is compared with a full repaint (`check_frames`).
    for frame in 1..=10 {
        app.harness().advance(16.0);
        app.frame(16.0 * f64::from(frame));
    }
}

#[test]
fn a_change_inside_a_still_rotated_element_repaints_exactly() {
    let mut app = app(|cx| {
        // Steps every 16 ms, six of them.
        let step = cx.derive(|cx| ((craft_ui::rx::time(cx) / 16.0) as u32).min(6));
        column()
            .size_full()
            .p(px(80.0))
            .child(
                column()
                    .w(px(160.0))
                    .h(px(80.0))
                    .bg(rgb(0xe2e8f0))
                    .visual_rotate(30.0)
                    // A child that grows past its parent, moves and goes.
                    // (Moved by a wrapper's padding: a row's place is its own.)
                    .child(column().style_with(move |cx, s| s.pl(px(10.0 * cx[step] as f32))).child(show(move |cx| cx[step] % 3 != 2).then(move |_| {
                        column().style_with(move |cx, s| s.w(px(40.0 + 30.0 * cx[step] as f32)).h(px(20.0))).bg(rgb(0xdc2626)).into()
                    }))),
            )
            .into()
    });
    for frame in 1..=8 {
        app.harness().advance(16.0);
        app.frame(16.0 * f64::from(frame));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Rows {
    List,
    Row(u32),
}
impl Names<kind::Id> for Rows {}

/// A scrolling list inside a rotated card scrolls along the card's axis:
/// rows move with the turned list, are hit and repaint where they show.
#[test]
fn a_scroll_container_inside_a_rotation_scrolls_along_it() {
    let clicked = std::rc::Rc::new(std::cell::Cell::new(None::<u32>));
    let seen = clicked.clone();
    let mut app = app(move |_| {
        let seen = seen.clone();
        column()
            .size_full()
            .p(px(100.0))
            .child(
                column().w(px(100.0)).h(px(100.0)).visual_rotate(90.0).child(
                    column()
                        .id(Rows::List)
                        .w(px(100.0))
                        .h(px(100.0))
                        .overflow_y_scroll()
                        .children((0..10).map(move |n| {
                            let seen = seen.clone();
                            column().id(Rows::Row(n)).h(px(25.0)).w_full().bg(if n % 2 == 0 { rgb(0x93c5fd) } else { rgb(0x1e3a8a) }).on(Click, move |_, _| seen.set(Some(n)))
                        })),
                ),
            )
            .into()
    });
    // Turned a quarter about (150, 150): the list's top edge is on the
    // right, so row 0 shows at x 175..200 and row 1 at x 150..175.
    app.harness().click((187.0, 150.0));
    assert_eq!(clicked.get(), Some(0));
    // Scrolling down 50 moves rows "up" the list: leftward on screen.
    app.harness().scroll(Rows::List, 50.0);
    app.frame(16.0);
    app.harness().click((187.0, 150.0));
    assert_eq!(clicked.get(), Some(2), "row 2 now shows where row 0 did");
    app.harness().click((112.0, 150.0));
    assert_eq!(clicked.get(), Some(5), "and row 5 at the far end");
    let row = app.harness().bounds(Rows::Row(2));
    assert!((row.x - 175.0).abs() < 1e-3 && (row.width - 25.0).abs() < 1e-3 && (row.height - 100.0).abs() < 1e-3, "where it shows, turned: {row:?}");
    // Each frame, also after scrolling, matches a full repaint.
    app.harness().scroll(Rows::List, 30.0);
    app.frame(32.0);
}

/// The scroll container itself rotated: its content scrolls along its
/// own turned axis.
#[test]
fn a_rotated_scroll_container_scrolls_along_its_own_axis() {
    let clicked = std::rc::Rc::new(std::cell::Cell::new(None::<u32>));
    let seen = clicked.clone();
    let mut app = app(move |_| {
        let seen = seen.clone();
        column()
            .size_full()
            .p(px(100.0))
            .child(
                column().id(Rows::List).w(px(100.0)).h(px(100.0)).visual_rotate(-90.0).overflow_y_scroll().children((0..10).map(move |n| {
                    let seen = seen.clone();
                    column().id(Rows::Row(n)).h(px(25.0)).w_full().bg(if n % 2 == 0 { rgb(0xfca5a5) } else { rgb(0x7f1d1d) }).on(Click, move |_, _| seen.set(Some(n)))
                })),
            )
            .into()
    });
    // Turned back a quarter about (150, 150): its top edge is on the left,
    // so row 0 shows at x 100..125.
    app.harness().click((112.0, 150.0));
    assert_eq!(clicked.get(), Some(0));
    app.harness().scroll(Rows::List, 75.0);
    app.frame(16.0);
    app.harness().click((112.0, 150.0));
    assert_eq!(clicked.get(), Some(3), "three rows on, along the turned axis");
    let row = app.harness().bounds(Rows::Row(3));
    assert!((row.x - 100.0).abs() < 1e-3 && (row.width - 25.0).abs() < 1e-3, "{row:?}");
    app.harness().scroll(Rows::List, -40.0);
    app.frame(32.0);
}

/// Which of `hits` (the element's, then its parent's) a click at `at` counts.
fn clicks(app: &mut WebApp, at: (f32, f32), hits: &[std::rc::Rc<std::cell::Cell<u32>>]) -> Vec<u32> {
    let before: Vec<u32> = hits.iter().map(|c| c.get()).collect();
    app.harness().click(at);
    hits.iter().zip(before).map(|(c, b)| c.get() - b).collect()
}

fn counters(n: usize) -> Vec<std::rc::Rc<std::cell::Cell<u32>>> {
    (0..n).map(|_| std::rc::Rc::new(std::cell::Cell::new(0))).collect()
}

#[test]
fn rounded_corners_are_not_hit() {
    let hits = counters(2);
    let seen = hits.clone();
    let mut app = app(move |_| {
        let (button, around) = (seen[0].clone(), seen[1].clone());
        column()
            .size_full()
            .p(px(100.0))
            .on(Click, move |_, _| around.set(around.get() + 1))
            .child(column().id(Ids::Box).w(px(40.0)).h(px(40.0)).rounded_full().bg(rgb(0x2563eb)).on(Click, move |_, event| {
                button.set(button.get() + 1);
                event.stop_propagation();
            }))
            .into()
    });
    // A circle of radius 20 about (120, 120).
    assert_eq!(clicks(&mut app, (120.0, 120.0), &hits), [1, 0], "its center");
    assert_eq!(clicks(&mut app, (138.0, 120.0), &hits), [1, 0], "near its edge, inside the circle");
    assert_eq!(clicks(&mut app, (103.0, 103.0), &hits), [0, 1], "its bounding box's corner, outside the circle: what is under it");
    assert_eq!(clicks(&mut app, (137.0, 137.0), &hits), [0, 1], "and the opposite corner");
}

#[test]
fn a_rounded_clip_cuts_what_is_hit_inside_it() {
    let hits = counters(2);
    let seen = hits.clone();
    let mut app = app(move |_| {
        let (child, around) = (seen[0].clone(), seen[1].clone());
        column()
            .size_full()
            .p(px(100.0))
            .on(Click, move |_, _| around.set(around.get() + 1))
            .child(
                column().w(px(40.0)).h(px(40.0)).rounded_full().overflow_hidden().child(column().id(Ids::Child).w(px(40.0)).h(px(40.0)).bg(rgb(0x16a34a)).on(Click, move |_, event| {
                    child.set(child.get() + 1);
                    event.stop_propagation();
                })),
            )
            .into()
    });
    assert_eq!(clicks(&mut app, (120.0, 120.0), &hits), [1, 0], "inside the round clip");
    assert_eq!(clicks(&mut app, (103.0, 103.0), &hits), [0, 1], "the square child's corner, clipped off: not hit");
}

#[test]
fn a_rotated_pill_is_hit_on_its_round_ends() {
    let hits = counters(2);
    let seen = hits.clone();
    let mut app = app(move |_| {
        let (pill, around) = (seen[0].clone(), seen[1].clone());
        column()
            .size_full()
            .p(px(100.0))
            .on(Click, move |_, _| around.set(around.get() + 1))
            .child(column().id(Ids::Box).w(px(200.0)).h(px(20.0)).rounded_full().bg(rgb(0x334155)).visual_rotate(45.0).on(Click, move |_, event| {
                pill.set(pill.get() + 1);
                event.stop_propagation();
            }))
            .into()
    });
    // Laid out at (100, 100), 200 x 20, turned 45 degrees about its center
    // (200, 110). A point `(x, y)` of its layout shows at `turn(x, y)`.
    let turn = |x: f32, y: f32| {
        let (c, s) = (core::f32::consts::FRAC_1_SQRT_2, core::f32::consts::FRAC_1_SQRT_2);
        let (dx, dy) = (x - 200.0, y - 110.0);
        (200.0 + dx * c - dy * s, 110.0 + dx * s + dy * c)
    };
    assert_eq!(clicks(&mut app, turn(200.0, 110.0), &hits), [1, 0], "its center");
    assert_eq!(clicks(&mut app, turn(105.0, 110.0), &hits), [1, 0], "inside its left end's half circle");
    assert_eq!(clicks(&mut app, turn(102.0, 101.5), &hits), [0, 1], "its rectangle's corner, outside the round end");
    assert_eq!(clicks(&mut app, turn(298.0, 118.5), &hits), [0, 1], "and the far end's");
}

/// A button turned 30 degrees with 16 px corners: its rounded corners turn
/// with it. Points just outside a corner's arc, in the button's own frame,
/// are inside its turned rectangle (a rectangle test would hit them) and in
/// no corner of its unturned shape (a corner test that ignored the turn
/// would hit them too): only corners tested in the turned frame miss them.
#[test]
fn a_rotated_rounded_button_is_not_hit_on_its_turned_corners() {
    let hits = counters(2);
    let seen = hits.clone();
    let mut app = app(move |_| {
        let (button, around) = (seen[0].clone(), seen[1].clone());
        column()
            .size_full()
            .p(px(100.0))
            .on(Click, move |_, _| around.set(around.get() + 1))
            .child(Button::new(Text::untranslated("Turned")).w(px(120.0)).h(px(60.0)).rounded_2xl().visual_rotate(30.0).on_click_event(move |_, event| {
                button.set(button.get() + 1);
                event.stop_propagation();
            }))
            .into()
    });
    // Laid out at (100, 100), 120 x 60, turned about its center (160, 130).
    let (c, s) = (30.0f32.to_radians().cos(), 30.0f32.to_radians().sin());
    let turn = |(x, y): (f32, f32)| (160.0 + (x - 160.0) * c - (y - 130.0) * s, 130.0 + (x - 160.0) * s + (y - 130.0) * c);
    let layout = [100.0, 100.0, 120.0, 60.0];
    let radii = corner_radii(120.0, 60.0, [16.0; 4]);
    let outside_arcs = [(103.0, 103.0), (217.0, 103.0), (217.0, 157.0), (103.0, 157.0)];
    let inside_arcs = [(110.0, 108.0), (210.0, 108.0), (214.0, 153.0), (106.0, 152.0)];
    for (corner, local) in outside_arcs.into_iter().enumerate() {
        assert!(!within_corners(layout, radii, local.0, local.1), "corner {corner}: outside its arc, in the button's frame");
        let shown = turn(local);
        assert!(within_corners(layout, radii, shown.0, shown.1), "corner {corner}: in no corner of the unturned shape");
        assert_eq!(clicks(&mut app, shown, &hits), [0, 1], "corner {corner}: outside the turned arc, the click goes to what is under it");
    }
    for (corner, local) in inside_arcs.into_iter().enumerate() {
        assert!(within_corners(layout, radii, local.0, local.1));
        assert_eq!(clicks(&mut app, turn(local), &hits), [1, 0], "corner {corner}: inside the turned arc");
    }
    assert_eq!(clicks(&mut app, turn((160.0, 102.0)), &hits), [1, 0], "along its turned top edge");
    assert_eq!(clicks(&mut app, (160.0, 130.0), &hits), [1, 0], "its center");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Frames {
    Card,
    Badge,
}
impl Names<kind::Id> for Frames {}

/// An element's own frame maps to the window as it is painted and hit
/// (`ElementRef::to_window`, `from_window`): its corners land on its
/// bounds, the inverse undoes it, a point mapped from its own frame hits
/// it, and an outline anchor follows the rotated corner.
#[test]
fn own_frames_map_to_the_window_through_rotations() {
    let hits = counters(1);
    let seen = hits[0].clone();
    let mut app = app(move |cx| {
        let seen = seen.clone();
        let card = cx.node_ref();
        column()
            .p_8()
            .child(column().h(px(120.0)).overflow_y_scroll().child(column().h(px(40.0))).child(
                column().id(Frames::Card).w(px(120.0)).h(px(60.0)).bg(rgb(0x334155)).translate(10.0, 0.0).visual_rotate(30.0).node_ref(card).on(Click, move |_, _| seen.set(seen.get() + 1)),
            ).child(column().h(px(200.0))))
            .child(portal(column().id(Frames::Badge).w(px(10.0)).h(px(10.0)).bg(rgb(0x22c55e)).place(At::anchored(card, Placement::OutlineTopRight))))
            .into()
    });
    let element = app.harness().element(Frames::Card).expect("mounted");
    let bounds = app.harness().bounds(Frames::Card);
    let corners = [(0.0, 0.0), (120.0, 0.0), (0.0, 60.0), (120.0, 60.0)].map(|(x, y)| element.to_window(x, y).expect("laid out"));
    let (x0, x1) = corners.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| (lo.min(p.0), hi.max(p.0)));
    let (y0, y1) = corners.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| (lo.min(p.1), hi.max(p.1)));
    assert!((x0 - bounds.x).abs() < 0.01 && (y0 - bounds.y).abs() < 0.01 && (x1 - bounds.right()).abs() < 0.01 && (y1 - bounds.bottom()).abs() < 0.01, "corners {corners:?}, bounds {bounds:?}");
    for (x, y) in [(5.0, 5.0), (60.0, 30.0), (115.0, 55.0)] {
        let (wx, wy) = element.to_window(x, y).unwrap();
        let (bx, by) = element.from_window(wx, wy).unwrap();
        assert!((bx - x).abs() < 0.01 && (by - y).abs() < 0.01, "round trip of ({x}, {y}): ({bx}, {by})");
    }
    // A point well inside its own frame, mapped out, is where it is hit.
    let (wx, wy) = element.to_window(100.0, 10.0).unwrap();
    assert_eq!(clicks(&mut app, (wx, wy), &hits), [1]);
    // Outside the rotated shape but inside its bounding box: not hit.
    let (ox, oy) = (bounds.x + 3.0, bounds.y + 3.0);
    let (lx, ly) = element.from_window(ox, oy).unwrap();
    assert!(!(0.0..=120.0).contains(&lx) || !(0.0..=60.0).contains(&ly), "({lx}, {ly}) is outside its own frame");
    assert_eq!(clicks(&mut app, (ox, oy), &hits), [0]);
    // The badge is centred on the rotated top-right corner.
    let corner = element.to_window(120.0, 0.0).unwrap();
    let badge = app.harness().bounds(Frames::Badge);
    let centre = (badge.x + 5.0, badge.y + 5.0);
    assert!((centre.0 - corner.0).abs() <= 0.5 && (centre.1 - corner.1).abs() <= 0.5, "badge centre {centre:?}, rotated corner {corner:?}");
}

#[test]
fn removing_the_last_transform_between_down_and_up_preserves_the_hit() {
    let mut web = app(|cx| {
        let count = cx.input(0);
        row().size_full()
            .child(div().w(px(180.0)).h(px(40.0)).focusable().id(Ids::Box)
                .when(craft_ui::a11y::State::Focus, |s| s.translate_x(4.0)))
            .child(column().child(Button::new(Text::untranslated("Click"))
                .id(Ids::Child).on_click(move |cx| cx[count] += 1))
                .child(text(move |cx| Text::data(cx[count].to_string()))))
            .into()
    });
    web.harness().focus(Ids::Box);
    web.frame(16.0);
    // The first hit changes focus. The release must use the new coordinate
    // system even though another paint has not run.
    let h = web.harness();
    let at = h.bounds(Ids::Child).center();
    h.pointer_down(at).pointer_up(at);
    assert!(h.exists("1"));
    web.frame(32.0);
}
