//! Update flashes (`debug::set_flash_updates`): each frame records the
//! elements that repainted, around what they repainted, and nothing else.

use craft_ui::debug;
use craft_ui::prelude::*;
use craft_ui::rx::{self, text};
use craft_ui::web::WebApp;

#[test]
fn flashes_cover_what_repainted_and_only_while_on() {
    let count = HostCell::new(0u32);
    let c = count.clone();
    let mut app = WebApp::rx(300.0, 200.0, move |cx| {
        let n = cx.derive(move |cx| c.get(cx));
        rx::column()
            // Never changes: never flashes.
            .child(rx::div().h(px(40.0)).child(text(|_| Text::untranslated("Static"))))
            .child(rx::div().h(px(60.0)))
            // Changes with the count, 100 px down.
            .child(rx::div().h(px(40.0)).child(text(move |cx| Text::data(format!("Count {}", cx[n])))))
            .into()
    });
    app.frame(0.0);
    debug::take_updates();

    // Off: nothing is recorded.
    debug::set_flash_updates(false);
    count.set(1);
    app.frame(16.0);
    assert!(debug::take_updates().is_empty(), "nothing recorded while off");

    debug::set_flash_updates(true);
    count.set(2);
    app.frame(32.0);
    let updates = debug::take_updates();
    assert!(!updates.is_empty(), "the count's change is recorded");
    for u in &updates {
        let r = &u.rect;
        if u.kind != debug::UpdateKind::Paint { continue; }
        assert!(r.x0 < r.x1 && r.y0 < r.y1, "{r:?} is not empty");
        assert!(r.y0 >= 100 && r.y1 <= 140, "{r:?} is the count's row, not the static text");
        assert!(r.x0 >= 0 && r.x1 <= 300, "{r:?} is on the canvas");
    }
    // Taken: the next call has none until something repaints again.
    assert!(debug::take_updates().is_empty());
    app.frame(48.0);
    assert!(debug::take_updates().is_empty(), "a frame with no change records nothing");
    debug::set_flash_updates(false);
}

/// A box that grows pushes what follows down: layout flashes mark what
/// moved, where it was and where it is now; a full repaint flashes the
/// canvas.
#[test]
fn layout_moves_and_full_repaints_flash_as_such() {
    let tall = HostCell::new(40.0f32);
    let t = tall.clone();
    let mut app = WebApp::rx(300.0, 300.0, move |cx| {
        let h = cx.derive(move |cx| t.get(cx));
        rx::column()
            .child(rx::div().bg(rgb(0xe0e7ff)).style_with(move |cx, s| s.h(px(cx[h]))))
            .child(rx::div().h(px(30.0)).bg(rgb(0xfef3c7)).child(text(|_| Text::untranslated("Below"))))
            .into()
    });
    app.frame(0.0);
    debug::set_flash_updates(true);
    debug::take_updates();
    tall.set(100.0);
    app.frame(16.0);
    let updates = debug::take_updates();
    let layout: Vec<_> = updates.iter().filter(|u| u.kind == debug::UpdateKind::Layout).collect();
    assert!(layout.iter().any(|u| u.rect.y0 == 40 && u.rect.y1 == 130), "the row below moved from 40..70 to 100..130: {updates:?}");
    assert!(updates.iter().all(|u| u.kind != debug::UpdateKind::Full), "{updates:?}");
    app.repaint_all();
    app.frame(32.0);
    let updates = debug::take_updates();
    assert!(updates.iter().any(|u| u.kind == debug::UpdateKind::Full && u.rect.x1 == 300 && u.rect.y1 == 300), "{updates:?}");
    debug::set_flash_updates(false);
}

/// Composited, a scroll container paints to a layer of its own (the GPU
/// renderer's way): what changes in it still flashes, where it shows.
#[test]
fn updates_in_composited_layers_flash() {
    debug::set_clips_cut(true);
    debug::set_compositing(true);
    let count = HostCell::new(0u32);
    let c = count.clone();
    let mut app = WebApp::rx(300.0, 300.0, move |cx| {
        let n = cx.derive(move |cx| c.get(cx));
        rx::column().size_full()
            .child(rx::column().size_full().overflow_y_scroll().bg(rgb(0xf5f5f5))
                .child(rx::div().h(px(50.0)))
                .child(rx::div().h(px(30.0)).child(text(move |cx| Text::data(format!("Count {}", cx[n])))))
                .children((0..30).map(|i| rx::div().h(px(40.0)).child(Text::data(format!("Row {i}"))))))
            .into()
    });
    for i in 0..4 { app.frame(i as f64 * 16.0); }
    debug::set_flash_updates(true);
    debug::take_updates();
    count.set(1);
    app.frame(100.0);
    let updates = debug::take_updates();
    let paint: Vec<_> = updates.iter().filter(|u| u.kind == debug::UpdateKind::Paint).collect();
    assert!(!paint.is_empty(), "the count in the scroll layer flashes: {updates:?}");
    assert!(paint.iter().all(|u| u.rect.y0 >= 50 && u.rect.y1 <= 80), "only the count's row: {updates:?}");
    debug::set_flash_updates(false);
    debug::set_compositing(false);
    debug::set_clips_cut(false);
}

/// `Element::flash_updates` scopes flashes to a subtree: on for a
/// component, only it flashes (the window's switch off); inside an app-wide
/// scope, `flash_updates(false)` takes a part out; elements mounted later
/// under a scope are in it.
#[test]
fn flash_scopes_hold_for_their_subtree() {
    let count = HostCell::new(0u32);
    let scope = HostCell::new(0u8); // 0: the component; 1: the app minus the component
    let more = HostCell::new(false);
    let (c, s, m) = (count.clone(), scope.clone(), more.clone());
    let mut app = WebApp::rx(300.0, 300.0, move |cx| {
        let n = cx.derive(move |cx| c.get(cx));
        let which = cx.derive(move |cx| s.get(cx));
        let shown = cx.derive(move |cx| m.get(cx));
        rx::column()
            .flash_updates_with(move |cx| cx[which] == 1)
            // Outside the component: 0..40.
            .child(rx::div().h(px(40.0)).child(text(move |cx| Text::data(format!("Out {}", cx[n])))))
            // The component: 40..80.
            .child(rx::div().h(px(40.0)).flash_updates_with(move |cx| cx[which] == 0).child(text(move |cx| Text::data(format!("In {}", cx[n])))))
            // Mounted later, under the root: 80..120.
            .child(rx::show(move |cx| cx[shown]).then(move |_| rx::div().h(px(40.0)).child(text(move |cx| Text::data(format!("Late {}", cx[n])))).into()))
            .into()
    });
    app.frame(0.0);
    debug::take_updates();
    let next = core::cell::Cell::new(0u32);
    let painted = |app: &mut WebApp, now: f64| -> Vec<(i32, i32)> {
        next.set(next.get() + 1);
        count.set(next.get());
        app.frame(now);
        debug::take_updates().into_iter().filter(|u| u.kind == debug::UpdateKind::Paint).map(|u| (u.rect.y0, u.rect.y1)).collect()
    };
    // The component alone.
    let rows = painted(&mut app, 16.0);
    assert!(!rows.is_empty() && rows.iter().all(|&(y0, y1)| y0 >= 40 && y1 <= 80), "only the component: {rows:?}");
    // The app, the component taken out.
    scope.set(1);
    app.frame(32.0);
    debug::take_updates();
    let rows = painted(&mut app, 48.0);
    assert!(rows.iter().any(|&(_, y1)| y1 <= 40), "outside flashes: {rows:?}");
    assert!(rows.iter().all(|&(y0, y1)| y1 <= 40 || y0 >= 80), "the component is out: {rows:?}");
    // Mounted later under the app's scope: in it.
    more.set(true);
    app.frame(64.0);
    debug::take_updates();
    let rows = painted(&mut app, 80.0);
    assert!(rows.iter().any(|&(y0, _)| y0 >= 80), "the late row flashes: {rows:?}");
    // Neither the switch nor a scope: nothing.
    scope.set(2);
    app.frame(96.0);
    debug::take_updates();
    assert!(painted(&mut app, 112.0).is_empty());
}

/// A flash follows its element: scrolling the container it is in, or one
/// around that, reports where the element is now (`Track`), and an empty
/// rectangle once it is scrolled out of sight.
#[test]
fn flashes_follow_their_elements_through_nested_scrolls() { follow(false) }

/// As the GPU renderer composites: the scroll containers are layers.
#[test]
fn flashes_follow_their_elements_through_composited_scrolls() {
    debug::set_clips_cut(true);
    debug::set_compositing(true);
    follow(true);
    debug::set_compositing(false);
    debug::set_clips_cut(false);
}

fn follow(_composited: bool) {
    let count = HostCell::new(0u32);
    let c = count.clone();
    let mut app = WebApp::rx(300.0, 300.0, move |cx| {
        let n = cx.derive(move |cx| c.get(cx));
        // An outer scroll container (300 tall) holding a spacer and an
        // inner one (150 tall) whose content is 600 tall.
        rx::column().size_full().overflow_y_scroll()
            .child(rx::div().h(px(100.0)))
            .child(rx::column().h(px(150.0)).overflow_y_scroll()
                .child(rx::div().h(px(40.0)))
                .child(rx::div().h(px(30.0)).child(text(move |cx| Text::data(format!("Count {}", cx[n])))))
                .child(rx::div().h(px(530.0))))
            .child(rx::div().h(px(600.0)))
            .into()
    });
    for i in 0..3 { app.frame(i as f64 * 16.0); }
    debug::set_flash_updates(true);
    debug::take_updates();
    count.set(1);
    app.frame(100.0);
    let updates = debug::take_updates();
    let flash = *updates.iter().find(|u| u.kind == debug::UpdateKind::Paint && u.el != 0).expect("the count flashed");
    // The count's row starts at 100 + 40 = 140.
    assert!(flash.rect.y0 >= 140 && flash.rect.y1 <= 170, "{flash:?}");
    let tracked = |updates: &[debug::Update]| updates.iter().filter(|u| u.kind == debug::UpdateKind::Track && u.el == flash.el).map(|u| u.rect).last();
    // The inner container scrolls by 20: the flash moves up 20.
    app.wheel(150.0, 180.0, 0.0, 20.0, Default::default());
    for i in 0..10 { app.frame(120.0 + i as f64 * 16.0); }
    let r = tracked(&debug::take_updates()).expect("the flash follows the inner scroll");
    assert_eq!((r.y0, r.y1), (flash.rect.y0 - 20, flash.rect.y1 - 20), "{r:?}");
    // The outer one scrolls by 30 (over the spacer, outside the inner):
    // the flash moves up 30 more.
    app.wheel(150.0, 40.0, 0.0, 30.0, Default::default());
    for i in 0..10 { app.frame(300.0 + i as f64 * 16.0); }
    let r = tracked(&debug::take_updates()).expect("the flash follows the outer scroll");
    assert_eq!((r.y0, r.y1), (flash.rect.y0 - 50, flash.rect.y1 - 50), "{r:?}");
    // The inner one scrolls the count out of its view: nothing shows.
    app.wheel(150.0, 120.0, 0.0, 200.0, Default::default());
    for i in 0..10 { app.frame(500.0 + i as f64 * 16.0); }
    let r = tracked(&debug::take_updates()).expect("the flash hides");
    assert!(r.x0 >= r.x1 || r.y0 >= r.y1, "scrolled out: {r:?}");
    debug::set_flash_updates(false);
}

/// An element swapped in (a `show` branch) whose style comes from a rule
/// is laid out once, with that style: a flush that reads the layout (here
/// a bounds cell) waits for the styles waiting to deliver, so the rows
/// below it never move away and back.
#[test]
fn a_swapped_element_lays_out_once_with_its_style() {
    let on = HostCell::new(true);
    let o = on.clone();
    let mut app = WebApp::rx(300.0, 300.0, move |cx| {
        let on = cx.derive(move |cx| o.get(cx));
        let tall = cx.derive(move |_| 40.0f32);
        let seen = cx.bounds_cell();
        // A reader of the layout: the flush lays out for it.
        cx.effect(move |cx| cx[seen], |_, _| {});
        rx::column()
            .child(rx::div().bounds(seen)
                .child(rx::show(move |cx| cx[on]).then(move |_| rx::div().bg(rgb(0xe0e7ff)).style_with(move |cx, s| s.h(px(cx[tall]))).into()))
                .child(rx::show(move |cx| !cx[on]).then(move |_| rx::div().bg(rgb(0xfef3c7)).style_with(move |cx, s| s.h(px(cx[tall]))).into())))
            .child(rx::div().h(px(30.0)).bg(rgb(0xdcfce7)).child(text(|_| Text::untranslated("Below"))))
            .into()
    });
    app.frame(0.0);
    debug::set_flash_updates(true);
    debug::take_updates();
    on.set(false);
    app.frame(16.0);
    let updates = debug::take_updates();
    let layout: Vec<_> = updates.iter().filter(|u| u.kind == debug::UpdateKind::Layout).collect();
    assert!(layout.iter().all(|u| u.rect.y1 <= 40), "only the swapped element lays out; the row below stays at 40..70: {updates:?}");
    assert!(updates.iter().all(|u| u.kind != debug::UpdateKind::Full), "{updates:?}");
    debug::set_flash_updates(false);
}

/// Under the frame checker, flashes scoped to a component cover what the
/// component changes and nothing else is asked of them: the app around it
/// changing, scrolling the component along, hiding it, or turning the
/// scopes over in the same frame as a change.
#[test]
fn scoped_flashes_pass_the_frame_checker() {
    let (outside, inside, hidden, which) = (HostCell::new(0u32), HostCell::new(0u32), HostCell::new(false), HostCell::new(1u8));
    let (o, i, h, w) = (outside.clone(), inside.clone(), hidden.clone(), which.clone());
    let mut app = WebApp::rx(300.0, 300.0, move |cx| {
        let (o, i, h, w) = (cx.derive(move |cx| o.get(cx)), cx.derive(move |cx| i.get(cx)), cx.derive(move |cx| h.get(cx)), cx.derive(move |cx| w.get(cx)));
        // `which`: 0 nothing flashes, 1 the component, 2 the app around it.
        rx::column().size_full().overflow_y_scroll().flash_updates_with(move |cx| cx[w] == 2)
            .child(rx::div().h(px(40.0)).child(text(move |cx| Text::data(format!("Outside {}", cx[o])))))
            .child(rx::div().style_with(move |cx, s| if cx[h] { s.hidden() } else { s })
                .child(rx::div().h(px(60.0)).bg(rgb(0xe0e7ff)).flash_updates_with(move |cx| cx[w] == 1)
                    .child(text(move |cx| Text::data(format!("Inside {}", cx[i]))))))
            .children((0..20).map(|n| rx::div().h(px(40.0)).child(Text::data(format!("Row {n}")))))
            .into()
    });
    app.check_frames();
    let mut now = 0.0;
    let mut frame = |app: &mut WebApp| { now += 16.0; app.frame(now); debug::take_updates() };
    frame(&mut app);
    // The component changes: it flashes, where it is.
    inside.set(1);
    let updates = frame(&mut app);
    assert!(!updates.is_empty() && updates.iter().all(|u| u.rect.y0 >= 40 && u.rect.y1 <= 100), "the component's change flashes: {updates:?}");
    // The app around it changes: nothing flashes, and nothing need.
    outside.set(1);
    assert!(frame(&mut app).is_empty(), "the app's change does not flash");
    // The app hides the component.
    hidden.set(true);
    frame(&mut app);
    hidden.set(false);
    frame(&mut app);
    // The scopes turn over in the frame that changes both.
    which.set(2);
    outside.set(2);
    inside.set(3);
    let turned = frame(&mut app);
    outside.set(3);
    let updates = frame(&mut app);
    assert!(!updates.is_empty(), "the app's scope flashes now: {updates:?} (in the frame it turned: {turned:?})");
    which.set(0);
    outside.set(4);
    inside.set(4);
    frame(&mut app);
    // The app scrolls the component along: the app's move, not the
    // component's, so no flash is asked of it.
    which.set(1);
    frame(&mut app);
    app.wheel(150.0, 150.0, 0.0, 20.0, Modifiers::default());
    frame(&mut app);
    frame(&mut app);
    inside.set(5);
    assert!(!frame(&mut app).is_empty(), "scrolled, the component still flashes");
}
