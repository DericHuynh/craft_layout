//! The developer-feedback workbook's "Rendering and resources" rows
//! (sheet rows 71 to 80), each its row's "Suggested test" run headlessly;
//! row 77 is in `developer_feedback.rs`. `FEEDBACK.md` lists every row.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::app::Wakeup;
use craft_ui::events::MouseButton;
use craft_ui::render::PaintOp;
use craft_ui::rx::components::{Button, DropdownMenu, Popover};
use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum Ids { Doc, Shell, Status, Spinner, Toggle, Text, Field, Row(u32), Badge(u32), Menu, Popup, Moving }
impl Names<kind::Id> for Ids {}

/// Sheet row 71, "Keep mature custom canvases reusable": a document
/// renderer that paints itself and takes pointer input in its own
/// coordinates, hosted in a new shell that moves it; its selection
/// survives the move and new input still lands on the right lines.
#[test]
fn row71_a_custom_document_canvas_keeps_input_and_selection_in_a_new_shell() {
    let inset = HostCell::new(0.0f32);
    let i2 = inset.clone();
    let mut web = WebApp::rx(600.0, 400.0, move |cx| {
        let selection = cx.input(None::<(u32, u32)>);
        let i2 = i2.clone();
        // The document: ten 20-pixel lines; the selected ones drawn blue.
        let doc = div().id(Ids::Doc).w(px(300.0)).h(px(200.0))
            .paint(move |cx, canvas, bounds| {
                for line in 0..10u32 {
                    let selected = cx[selection].is_some_and(|(a, b)| (a.min(b)..=a.max(b)).contains(&line));
                    canvas.rect(0.0, line as f32 * 20.0 + 2.0, bounds.width * 0.8, 16.0).fill(if selected { rgb(0x2563eb).into() } else { rgb(0xd1d5db).into() });
                }
            })
            .on_mouse_down(MouseButton::Left, move |cx, e| { let line = (e.local.1 / 20.0) as u32; cx.ctx()[selection] = Some((line, line)); })
            .on_mouse_move(move |cx, e| if e.pressed { let cx = cx.ctx(); if let Some((a, _)) = cx[selection] { cx[selection] = Some((a, (e.local.1 / 20.0).clamp(0.0, 9.0) as u32)); } });
        // The new shell: a sidebar and padding that move the document.
        craft_ui::rx::row().id(Ids::Shell).size_full()
            .child(column().style_with(move |cx, s| s.w(px(i2.get(cx)))))
            .child(column().p(px(10.0)).child(doc))
            .child(text(move |cx| cx[selection].map_or(String::new(), |(a, b)| format!("{a}-{b}"))).id(Ids::Status))
            .into()
    });
    web.frame(0.0);
    let line = |web: &mut WebApp, n: f32| { let d = web.harness().bounds(Ids::Doc); (d.x + 50.0, d.y + n * 20.0 + 10.0) };
    let (x, y) = line(&mut web, 2.0);
    web.pointer_move(x, y, Modifiers::default());
    web.pointer_down(x, y, MouseButton::Left, Modifiers::default());
    let (x, y) = line(&mut web, 5.0);
    web.pointer_move(x, y, Modifiers::default());
    web.pointer_up(x, y, MouseButton::Left, Modifiers::default());
    assert_eq!(web.harness().text(Ids::Status), "2-5");
    let blue = |web: &mut WebApp| web.harness().paint().ops.iter().filter(|op| matches!(op, PaintOp::Path { .. } | PaintOp::Quad { .. })).count();
    let before = blue(&mut web);
    inset.set(140.0);
    web.frame(16.0);
    assert_eq!(web.harness().text(Ids::Status), "2-5", "the selection survived the shell moving the canvas");
    assert_eq!(blue(&mut web), before, "and is drawn the same");
    let (x, y) = line(&mut web, 7.0);
    web.pointer_move(x, y, Modifiers::default());
    web.pointer_down(x, y, MouseButton::Left, Modifiers::default());
    web.pointer_up(x, y, MouseButton::Left, Modifiers::default());
    assert_eq!(web.harness().text(Ids::Status), "7-7", "new input lands on the right line where the canvas now is");
}

/// Sheet rows 73, "Differentiate idle work from animation work", and 74,
/// "Give animations an independent wakeup schedule": a still window asks
/// for no frames; a spinner alone asks for frames and turns while nothing
/// else changes; unmounted, the frames stop; a timer asks for its deadline
/// only.
#[test]
fn row73_74_a_still_window_sleeps_and_a_spinner_wakes_it_alone() {
    let spinning = HostCell::new(false);
    let s = spinning.clone();
    let mut web = WebApp::rx(400.0, 300.0, move |_| column()
        .child(craft_ui::rx::Text::fixed("A still window"))
        .child(show(move |cx| s.get(cx), |_| div().id(Ids::Spinner).size_4().bg(rgb(0x2563eb))
            .style_with(|cx, st| st.visual_rotate(((craft_ui::rx::time(cx) / 1000.0) * 360.0) as f32 % 360.0)).into()))
        .into());
    web.frame(0.0);
    web.frame(8.0);
    assert_eq!(web.next_wakeup(), Wakeup::Idle, "still: no frames asked for");
    assert!(web.frame(16.0).is_none(), "and a frame would draw nothing");
    spinning.set(true);
    web.frame(24.0);
    assert_eq!(web.next_wakeup(), Wakeup::Frame, "a spinner asks for frames");
    let mut drawn = 0;
    for i in 1..=10 { if web.frame(24.0 + i as f64 * 8.33).is_some() { drawn += 1; } }
    assert_eq!(drawn, 10, "and turns every frame at 120 Hz with nothing else changing");
    spinning.set(false);
    web.frame(200.0);
    web.frame(208.0);
    assert_eq!(web.next_wakeup(), Wakeup::Idle, "unmounted, the frames stop");
    let mut timed = WebApp::rx(400.0, 300.0, |cx| {
        let done = cx.input(false);
        cx.task(async { craft_ui::tasks::sleep(500.0).await; }, move |cx, ()| cx.ctx()[done] = true);
        text(move |cx| String::from(if cx[done] { "done" } else { "waiting" })).into()
    });
    timed.frame(0.0);
    match timed.next_wakeup() {
        Wakeup::At(t) => assert!((t - craft_ui::tasks::now() - 500.0).abs() < 1.0, "a timer asks for its deadline: {t}"),
        other => panic!("a pending timer should ask for its deadline, not {other:?}"),
    }
}

/// Sheet row 75, "Make cache reuse correct under relevant input changes":
/// a label measured and wrapped, then its font size and the display scale
/// change; its wrapping and caret positions match a window built fresh
/// with the new settings.
#[test]
fn row75_wrapping_and_caret_follow_font_and_scale_changes() {
    let text_body = "Measure twice, cut once: the label wraps across lines in this narrow column of text";
    let size = HostCell::new(14.0f32);
    let s = size.clone();
    let mut warm = WebApp::rx(400.0, 400.0, move |cx| {
        let v = cx.input(String::from(text_body));
        let s = s.clone();
        column().w(px(180.0)).child(label(craft_ui::rx::Text::data(text_body)).id(Ids::Text).style_with(move |cx, st| st.text_size(px(s.get(cx)))))
            .child(TextInput::new(v).id(Ids::Field)).into()
    });
    warm.frame(0.0);
    warm.harness().click(Ids::Field);
    warm.key_down(Key::End, Modifiers::default());
    let _ = (warm.harness().bounds(Ids::Text), warm.ime_rect());
    size.set(20.0);
    warm.set_pixel_scale(2.0);
    warm.frame(16.0);
    let (warm_text, warm_caret) = (warm.harness().bounds(Ids::Text), warm.ime_rect());
    drop(warm);
    let mut fresh = WebApp::rx(400.0, 400.0, move |cx| {
        let v = cx.input(String::from(text_body));
        column().w(px(180.0)).child(label(craft_ui::rx::Text::data(text_body)).id(Ids::Text).text_size(px(20.0)))
            .child(TextInput::new(v).id(Ids::Field)).into()
    });
    fresh.set_pixel_scale(2.0);
    fresh.frame(0.0);
    fresh.harness().click(Ids::Field);
    fresh.key_down(Key::End, Modifiers::default());
    assert_eq!(warm_text, fresh.harness().bounds(Ids::Text), "the label rewraps as a fresh one at the new size and scale");
    // Within a fraction of a device pixel (half a logical pixel at 2x):
    // the field's sideways scroll was rounded at each scale it passed.
    let (a, b) = (warm_caret.expect("a caret"), fresh.ime_rect().expect("a caret"));
    assert!((a.x - b.x).abs() < 0.1 && (a.y - b.y).abs() < 0.1 && a.height == b.height, "and the caret is where a fresh field puts it: {a:?} vs {b:?}");
}

/// Sheet row 76, "Measure real sparse edits and structural changes
/// separately": changing one label and filtering live rows are measured
/// apart (layout and paint work), and each frame is checked equal to a
/// full repaint before it counts.
#[test]
fn row76_sparse_and_structural_changes_measured_apart_and_checked() {
    let filter = HostCell::new(None::<u32>);
    let badge = HostCell::new(0u32);
    let (f, b) = (filter.clone(), badge.clone());
    let mut web = WebApp::rx(400.0, 4000.0, move |_| {
        let (f, b) = (f.clone(), b.clone());
        column().child(each(move |cx| (0..200u32).filter(|i| f.get(cx).is_none_or(|m| i % m == 0)).collect::<Vec<_>>(), |i: &u32| *i, move |row| {
            let i = row.cx.ctx()[row.item];
            let b = b.clone();
            craft_ui::rx::row().id(Ids::Row(i)).h(px(18.0)).gap_2().child(label(craft_ui::rx::Text::data(&format!("Row {i}"))))
                .child(text(move |cx| if i == 7 { format!("{}", b.get(cx)) } else { String::from("0") }).id(Ids::Badge(i))).into()
        })).into()
    });
    web.check_frames();
    web.frame(0.0);
    let _ = web.harness().work();
    badge.set(5);
    web.frame(16.0);
    let sparse = web.harness().work();
    assert_eq!(web.harness().text(Ids::Badge(7)), "5");
    filter.set(Some(3));
    web.frame(32.0);
    let structural = web.harness().work();
    assert!(!web.harness().exists(Ids::Row(7)) && web.harness().exists(Ids::Row(9)), "the filter applied");
    assert!(sparse.painted < 5 && sparse.layout < structural.layout, "a label costs little; filtering costs more: {sparse:?} vs {structural:?}");
    assert!(structural.painted > sparse.painted, "{sparse:?} vs {structural:?}");
}

/// Sheet row 79, "Respect reduced-motion preferences throughout the
/// interface": with reduced motion, a menu shows at once, a fling stops
/// where the finger lifts, and a transition lands at once; without it,
/// each moves.
#[test]
fn row79_reduced_motion_reaches_menus_scrolling_and_transitions() {
    for reduced in [false, true] {
        craft_ui::motion::set_reduced_motion(reduced);
        let wide = HostCell::new(false);
        let w = wide.clone();
        let mut web = WebApp::rx(400.0, 400.0, move |_| column()
            .child(DropdownMenu::new().trigger(Button::new(craft_ui::rx::Text::fixed("Menu")).id(Ids::Menu)).menu(|m| m.item(craft_ui::rx::Text::fixed("One"), |_| {})))
            .child(div().id(Ids::Toggle).h(px(20.0)).bg(rgb(0x2563eb)).transition(craft_ui::motion::Props::TRANSFORM, craft_ui::motion::Motion::Slow)
                .w(px(50.0)).style_with({ let w = w.clone(); move |cx, s| s.translate_x(if w.get(cx) { 250.0 } else { 0.0 }) }))
            .child(column().id(Ids::Popup).h(px(200.0)).overflow_y_scroll().children((0..60).map(|i| column().h(px(30.0)).child(craft_ui::rx::Text::data(format!("Item {i}"))))))
            .into());
        web.frame(0.0);
        web.harness().click(Ids::Menu);
        web.frame(16.0);
        let menu_opacity = web.harness().paint().ops.iter().find_map(|op| match op { PaintOp::Quad { bounds, opacity, .. } if bounds.width >= 150.0 && bounds.y > 30.0 && bounds.y < 60.0 => Some(*opacity), _ => None }).unwrap_or(0.0);
        assert_eq!(menu_opacity >= 0.99, reduced, "menus: shown at once only with reduced motion ({menu_opacity})");
        web.harness().press(Key::Escape);
        wide.set(true);
        web.frame(32.0);
        let moved = web.harness().paint().ops.iter().find_map(|op| match op { PaintOp::Quad { bounds, background: Some(craft_ui::style::Background::Solid(c)), .. } if *c == craft_ui::style::Rgba::from(rgb(0x2563eb)) => Some(bounds.x), _ => None }).unwrap_or(0.0);
        assert_eq!((moved - 250.0).abs() < 0.5, reduced, "transitions: landed at once only with reduced motion ({moved})");
        let list = web.harness().bounds(Ids::Popup);
        let (x, mut t) = (list.x + 100.0, 100.0);
        web.touch(1, x, list.y + 180.0, t);
        for step in 1..=5 { t += 10.0; web.touch(0, x, list.y + 180.0 - step as f32 * 30.0, t); }
        web.touch(2, x, list.y + 30.0, t + 5.0);
        let lifted = web.harness().bounds("Item 0").y;
        web.frame(t + 300.0);
        let coasted = (web.harness().bounds("Item 0").y - lifted).abs();
        assert_eq!(coasted < 0.5, reduced, "scrolling: a fling coasts only without reduced motion ({coasted})");
    }
    craft_ui::motion::set_reduced_motion(false);
}

/// Sheet row 80, "Offer sufficient visual effects for product-specific
/// design": a translucent popover over moving content keeps its text
/// readable over what moves under it, and costs only the area that moves.
#[test]
fn row80_a_translucent_popover_over_moving_content_stays_readable_and_cheap() {
    let mut web = WebApp::rx(500.0, 400.0, |cx| {
        let open = cx.input(true);
        column().size_full()
            .child(div().id(Ids::Moving).h(px(120.0)).w(px(40.0)).bg(rgb(0x111827)).style_with(|cx, s| s.translate_x(((craft_ui::rx::time(cx) / 10.0) % 400.0) as f32)))
            .child(Popover::new().open(open).trigger(Button::new(craft_ui::rx::Text::fixed("Info")).id(Ids::Popup))
                .content(|_| column().p(px(12.0)).bg(rgb(0xffffff).with_alpha(230.0 / 255.0)).shadow_lg().rounded(px(8.0)).child(craft_ui::rx::Text::fixed("Translucent, still readable")).into()))
            .into()
    });
    web.frame(0.0);
    for i in 1..=20 { web.frame(i as f64 * 16.0); }
    for c in web.harness().text_contrasts() {
        if c.text.contains("Translucent") { assert!(c.ratio >= 4.5, "readable over what moves under it: {}", c.ratio); }
    }
    let _ = web.harness().work();
    web.frame(400.0);
    let work = web.harness().work();
    assert!(work.layout == 0 && work.painted <= 4, "a frame of motion repaints only what moves: {work:?}");
}
