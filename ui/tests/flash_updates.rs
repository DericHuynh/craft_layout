//! Update flashes (`debug::set_flash_updates`): each frame records the
//! elements that repainted, around what they repainted, and nothing else.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test.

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
            .child(rx::div().h(px(40.0)).child(text(|_| Text::fixed("Static"))))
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
/// moved, where it is now; a full repaint flashes the canvas.
#[test]
fn layout_moves_and_full_repaints_flash_as_such() {
    let tall = HostCell::new(40.0f32);
    let t = tall.clone();
    let mut app = WebApp::rx(300.0, 300.0, move |cx| {
        let h = cx.derive(move |cx| t.get(cx));
        rx::column()
            .child(rx::div().bg(rgb(0xe0e7ff)).style_with(move |cx, s| s.h(px(cx[h]))))
            .child(rx::div().h(px(30.0)).bg(rgb(0xfef3c7)).child(text(|_| Text::fixed("Below"))))
            .into()
    });
    app.frame(0.0);
    debug::set_flash_updates(true);
    debug::take_updates();
    tall.set(100.0);
    app.frame(16.0);
    let updates = debug::take_updates();
    let layout: Vec<_> = updates.iter().filter(|u| u.kind == debug::UpdateKind::Layout).collect();
    assert!(layout.iter().any(|u| u.rect.y0 == 100 && u.rect.y1 == 130), "the row below moved to 100..130: {updates:?}");
    assert!(updates.iter().all(|u| u.kind != debug::UpdateKind::Full), "{updates:?}");
    app.repaint_all();
    app.frame(32.0);
    let updates = debug::take_updates();
    assert!(updates.iter().any(|u| u.kind == debug::UpdateKind::Full && u.rect.x1 == 300 && u.rect.y1 == 300), "{updates:?}");
    debug::set_flash_updates(false);
}
