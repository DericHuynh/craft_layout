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

impl Names<kind::Id> for Ids {}


#[test]
fn a_container_query_settles_on_the_next_frame() {
    let mut app = Harness::rx(1000.0, 600.0, |cx| {
        // A container query is a rule over the grid's own bounds cell.
        let size = cx.bounds_cell();
        grid()
            .id(Ids::Grid)
            .gap_4()
            .bounds(size)
            .style_with(move |cx, s| s.grid_cols(if cx[size].width > 860.0 { 4 } else { 1 }))
            .children((0..8).map(|i| column().h(px(40.0)).child(Text::data(format!("tile {i}")))))
            .into()
    });
    app.advance(16.0);
    // Four columns of 40px rows: two rows and a gap.
    assert_eq!(app.bounds(Ids::Grid).height, 96.0);
}

/// Layout reads are not delayed: a size that follows its own bounds grows
/// round after round in the frame that started it, to its cap.
#[test]
fn a_size_that_follows_its_own_bounds_settles_in_its_frame() {
    let mut app = Harness::rx(800.0, 100.0, |cx| {
        let size = cx.bounds_cell();
        column().child(column().id(Ids::Grow).bounds(size).style_with(move |cx, s| {
            let width = if cx[size].width > 0.0 { cx[size].width } else { 10.0 };
            s.w(px((width + 10.0).min(500.0))).h_4()
        })).into()
    });
    let first = app.bounds(Ids::Grow).width;
    app.advance(16.0);
    let second = app.bounds(Ids::Grow).width;
    assert!(first == 500.0 && second == 500.0, "{first} then {second}");
}
