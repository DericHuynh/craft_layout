//! A box sized to its text is snapped to device pixels and may end a
//! fraction of one short of the text; with `text_ellipsis` that is no
//! overflow, and the text is drawn whole (at 1.25, a table's cells showed
//! "#000…").

use craft_ui::prelude::*;
use craft_ui::web::WebApp;

fn glyphs(app: &mut WebApp) -> usize {
    app.harness().paint().ops.iter().map(|op| match op { craft_ui::render::PaintOp::Glyphs { start, end, .. } => (end - start) as usize, _ => 0 }).sum()
}

#[test]
fn a_text_sized_to_itself_is_not_cut_at_a_fractional_scale() {
    for scale in [1.0, 1.25, 1.5, 1.75] {
        let mut app = WebApp::rx(400.0, 200.0, |_| {
            row().child(row().px_3().min_w_0().overflow_hidden()
                .child(div().min_w_0().text_no_wrap().overflow_hidden().text_ellipsis().child(label(Text::data("#00001")))))
                .into()
        });
        app.set_pixel_scale(scale);
        app.frame(0.0);
        assert_eq!(glyphs(&mut app), 6, "all of #00001 at {scale}");
    }
}

#[test]
fn a_text_wider_than_its_box_is_still_cut() {
    let mut app = WebApp::rx(400.0, 200.0, |_| {
        row().child(div().w(px(30.0)).text_no_wrap().overflow_hidden().text_ellipsis().child(label(Text::data("#00001 and more")))).into()
    });
    app.set_pixel_scale(1.25);
    app.frame(0.0);
    assert!(glyphs(&mut app) < 15, "cut with an ellipsis");
}
