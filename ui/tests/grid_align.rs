//! Items in grid cells: stretched down their row by default, or placed at
//! their alignment with their content height (CSS `align-items` and
//! `align-self` in a grid).

use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Tall,
    Short,
    End,
}
impl Names<kind::Id> for Ids {}

fn cells<'a>(grid: Element<'a>) -> View<'a> {
    grid.grid_cols(3)
        .w(px(300.0))
        .child(column().id(Ids::Tall).h(px(40.0)))
        .child(column().id(Ids::Short).child(column().h(px(10.0))))
        .child(column().id(Ids::End).child(column().h(px(10.0))).self_end())
        .into()
}

#[test]
fn grid_items_stretch_down_their_row() {
    let app = Harness::rx(400.0, 200.0, |_| cells(grid()));
    let short = app.bounds(Ids::Short);
    assert_eq!((short.y, short.height), (0.0, 40.0), "stretched");
    let end = app.bounds(Ids::End);
    assert_eq!((end.y, end.height), (30.0, 10.0), "its own alignment: at the bottom");
}

#[test]
fn grid_items_sit_at_the_grids_alignment() {
    let app = Harness::rx(400.0, 200.0, |_| cells(grid().items_center()));
    let short = app.bounds(Ids::Short);
    assert_eq!((short.y, short.height), (15.0, 10.0), "centered in its cell");
    assert_eq!(app.bounds(Ids::Short).width, 100.0, "still across its column");
    assert_eq!(app.bounds(Ids::End).y, 30.0, "its own alignment wins");
}

/// Row templates: rows sized from the grid's height, as columns are.
#[test]
fn grid_rows_size_the_rows() {
    let app = Harness::rx(400.0, 400.0, |_| {
        grid()
            .grid_cols(2)
            .grid_rows(&[Track::px(craft_flat::declare::Lu::px(20)), Track::fr(craft_flat::declare::Factor::ONE)])
            .gap(Axes::BOTH, px(10.0))
            .w(px(300.0))
            .h(px(130.0))
            .child(column().id(Ids::Tall))
            .child(column())
            .child(column().id(Ids::Short))
            .into()
    });
    assert_eq!((app.bounds(Ids::Tall).y, app.bounds(Ids::Tall).height), (0.0, 20.0));
    assert_eq!((app.bounds(Ids::Short).y, app.bounds(Ids::Short).height), (30.0, 100.0), "the rest of the height");
}
