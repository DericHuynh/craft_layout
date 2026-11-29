//! Absolute elements placed from the far edges (CSS `right`, `bottom`).

use craft_ui::prelude::*;

#[test]
fn absolute_right_and_bottom_insets() {
    let app = Harness::new(800.0, 600.0, |_| {
        div()
            .relative()
            .size_full()
            .child(div().id("fixed").absolute().right(px(16.0)).bottom(px(16.0)).w(px(100.0)).h(px(50.0)))
            .child(portal(v_flex().id("content-sized").absolute().right(px(16.0)).bottom(px(16.0)).child(div().w(px(100.0)).h(px(50.0)))))
            .child(div().id("fraction").absolute().right(relative(0.25)).top_0().w(px(100.0)).h(px(10.0)))
            .into_view()
    });
    for id in ["#fixed", "#content-sized"] {
        let b = app.bounds(id);
        assert_eq!((b.x, b.y, b.width, b.height), (684.0, 534.0, 100.0, 50.0), "{id}");
    }
    let b = app.bounds("#fraction");
    assert_eq!(b.x + b.width, 600.0, "a quarter of the width in from the right");
}
