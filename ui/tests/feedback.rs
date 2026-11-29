//! Bounds feedback: a container query settles quietly; a real loop is
//! bounded per frame and keeps going.

use craft_ui::prelude::*;

#[test]
fn a_container_query_settles_on_the_next_frame() {
    let mut app = Harness::new(1000.0, 600.0, |_| {
        div()
            .id("grid")
            .grid()
            .gap_4()
            .container_query(|bounds, s| s.grid_cols(if bounds.width > 860.0 { 4 } else { 1 }))
            .children((0..8).map(|i| div().h(px(40.0)).child(format!("tile {i}"))))
            .into_view()
    });
    app.advance(16.0);
    // Four columns of 40px rows: two rows and a gap.
    assert_eq!(app.bounds("#grid").height, 96.0);
}

#[test]
fn a_size_that_follows_its_own_bounds_keeps_growing_a_frame_at_a_time() {
    let (_root, ()) = root(|cx| {
        let grow = cx.node_ref();
        let view = div().child(div().id("grow").node_ref(grow).reactive(move |s| {
            let width = grow.get().map_or(10.0, |el| el.bounds().width);
            s.w(px((width + 10.0).min(500.0))).h_4()
        }));
        let mut app = Harness::mount(cx, 800.0, 100.0, view.into_view());
        let first = app.bounds("#grow").width;
        app.advance(16.0);
        let second = app.bounds("#grow").width;
        assert!(first < 500.0 && second > first, "{first} then {second}");
    });
}
