//! Bounds feedback: a container query settles quietly; a real loop is
//! bounded per frame and keeps going.

use craft_ui::prelude::*;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Grid,
    Grow,
}

impl craft_ui::name::IdKey for Ids {}


#[test]
fn a_container_query_settles_on_the_next_frame() {
    let mut app = Harness::new(1000.0, 600.0, |_| {
        grid()
            .id(Ids::Grid)
            .gap_4()
            .container_query(|bounds, s| s.grid_cols(if bounds.width > 860.0 { 4 } else { 1 }))
            .children((0..8).map(|i| column().h(px(40.0)).child(format!("tile {i}"))))
            .into_view()
    });
    app.advance(16.0);
    // Four columns of 40px rows: two rows and a gap.
    assert_eq!(app.bounds(Ids::Grid).height, 96.0);
}

#[test]
fn a_size_that_follows_its_own_bounds_keeps_growing_a_frame_at_a_time() {
    let (_root, ()) = root(|cx| {
        let grow = cx.node_ref();
        let view = column().child(column().id(Ids::Grow).node_ref(grow).reactive(move |s| {
            let width = grow.get().map_or(10.0, |el| el.bounds().width);
            s.w(px((width + 10.0).min(500.0))).h_4()
        }));
        let mut app = Harness::mount(cx, 800.0, 100.0, view.into_view());
        let first = app.bounds(Ids::Grow).width;
        app.advance(16.0);
        let second = app.bounds(Ids::Grow).width;
        assert!(first < 500.0 && second > first, "{first} then {second}");
    });
}
