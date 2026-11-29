//! Text mounted before its font arrives takes the font when it does
//! (run without the bundled font: `--no-default-features --features std`).
#![cfg(not(feature = "font-inter"))]

use craft_ui::prelude::*;

static INTER: &[u8] = include_bytes!("../assets/fonts/Inter.ttf");

#[test]
fn text_reshapes_when_a_font_arrives_late() {
    let mut app = Harness::new(400.0, 200.0, |_| h_flex().child(div().id("t").child("Hello, world")).into_view());
    let before = app.bounds("#t");
    app.frame();
    assert!(craft_ui::text::add_font(INTER));
    let after = app.bounds("#t");
    assert!(after.width > before.width, "the text kept its old shaping: {before:?} -> {after:?}");
    let frame = app.frame();
    assert!(!frame.damage.is_empty(), "the reshaped text repaints");
}
