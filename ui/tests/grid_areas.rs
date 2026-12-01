//! Explicit grid placement and named areas (phase H): start lines and row
//! spans, typed area templates validated at construction, and items that
//! take their area from the nearest grid.

use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Item(u8),
    Grid,
}
impl IdKey for Ids {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Page {
    Header,
    Side,
    Main,
    Footer,
    Missing,
}
impl AreaKey for Page {}

fn cell<'a>(n: u8) -> Div<'a> {
    column().id(Ids::Item(n)).h(px(10.0))
}

/// Each item's (column, row) on a 100 × 10 lattice.
fn lattice(app: &Harness, n: u8) -> Vec<(u32, u32)> {
    (0..n).map(|i| { let b = app.bounds(Ids::Item(i)); ((b.x / 100.0) as u32, (b.y / 10.0) as u32) }).collect()
}

#[test]
fn start_lines_place_an_item_and_the_rest_flow_around_it() {
    let (_root, ()) = root(|cx| {
        let view = grid().grid_cols(3).w(px(300.0))
            .child(cell(0)).child(cell(1)).item(cell(2), |it| it.grid_cell(2, 1)).child(cell(3)).item(cell(4), |it| it.col_start(3))
            .into_view();
        let app = Harness::mount(cx, 400.0, 200.0, view);
        // Item 2 takes column 2 of row 1 first; item 4 with only a column line stays auto.
        assert_eq!(lattice(&app, 5), [(0, 0), (2, 0), (1, 0), (0, 1), (1, 1)]);
    });
}

#[test]
fn row_spans_take_rows() {
    let (_root, ()) = root(|cx| {
        let view = grid().grid_cols(2).w(px(200.0))
            .item(column().id(Ids::Item(0)), |it| it.row_span(2)).child(cell(1)).child(cell(2)).child(cell(3))
            .into_view();
        let app = Harness::mount(cx, 400.0, 200.0, view);
        assert_eq!(lattice(&app, 4), [(0, 0), (1, 0), (1, 1), (0, 2)]);
        assert_eq!(app.bounds(Ids::Item(0)).height, 20.0, "two 10-high rows");
    });
}

fn template() -> GridAreas {
    use Page::*;
    GridAreas::new([[Header, Header, Header], [Side, Main, Main], [Footer, Footer, Footer]]).unwrap()
}

#[test]
fn items_fill_their_named_areas() {
    let (_root, ()) = root(|cx| {
        // Source order is not the visual order: the areas place them.
        let view = grid().id(Ids::Grid).grid_areas(template()).w(px(300.0))
            .item(cell(0), |it| it.area(Page::Footer)).item(cell(1), |it| it.area(Page::Main)).item(cell(2), |it| it.area(Page::Header)).item(cell(3), |it| it.area(Page::Side))
            .into_view();
        let app = Harness::mount(cx, 400.0, 200.0, view);
        assert_eq!(lattice(&app, 4), [(0, 2), (1, 1), (0, 0), (0, 1)]);
        assert_eq!(app.bounds(Ids::Item(2)).width, 300.0, "the header spans all three columns");
        assert_eq!(app.bounds(Ids::Item(1)).width, 200.0, "main spans two");
    });
}

#[test]
fn templates_are_checked_where_they_are_made() {
    use Page::*;
    let l_shape = GridAreas::new([[Side, Main], [Side, Side]]);
    assert_eq!(l_shape, Err(AreaError::NotRectangle("Side".into())));
    let split = GridAreas::new([[Main, Side, Main]]);
    assert_eq!(split, Err(AreaError::NotRectangle("Main".into())));
    let gaps = GridAreas::with_gaps([[Some(Header), None], [Some(Header), Some(Main)]]).unwrap();
    assert_eq!(gaps.get(Header), Some(AreaRect { col: 0, row: 0, cols: 1, rows: 2 }));
    assert_eq!(gaps.get(Missing), None);
    assert_eq!(gaps.columns(), 2);
}

#[test]
fn an_area_the_template_lacks_is_auto_placed() {
    let (_root, ()) = root(|cx| {
        let view = grid().grid_areas(template()).w(px(300.0))
            .item(cell(0), |it| it.area(Page::Missing)).item(cell(1), |it| it.area(Page::Header))
            .into_view();
        let app = Harness::mount(cx, 400.0, 200.0, view);
        // The header takes row 0; the unknown area flows to the first free cell after it.
        assert_eq!(lattice(&app, 2), [(0, 1), (0, 0)]);
    });
}

#[test]
fn changing_the_template_moves_the_items() {
    let (_root, ()) = root(|cx| {
        let swapped = cx.signal(false);
        let view = grid().w(px(300.0))
            .reactive(move |s| {
                use Page::*;
                let rows = if swapped.get() { [[Main, Main, Side]] } else { [[Side, Main, Main]] };
                s.grid_areas(GridAreas::new(rows).unwrap())
            })
            .item(cell(0), |it| it.area(Page::Side)).item(cell(1), |it| it.area(Page::Main))
            .into_view();
        let mut app = Harness::mount(cx, 400.0, 200.0, view);
        assert_eq!(lattice(&app, 2), [(0, 0), (1, 0)]);
        swapped.set(true);
        app.frame();
        assert_eq!(lattice(&app, 2), [(2, 0), (0, 0)]);
    });
}

#[test]
fn lanes_stack_items_by_their_content_height() {
    let (_root, ()) = root(|cx| {
        let tall = |n: u8, h: f32| column().id(Ids::Item(n)).h(px(h));
        let view = grid().id(Ids::Grid).grid_cols(3).grid_lanes().w(px(300.0))
            .child(tall(0, 50.0)).child(tall(1, 20.0)).child(tall(2, 30.0)).child(tall(3, 10.0))
            .child(column().id(Ids::Item(4)).child(column().h(px(15.0))))
            .into_view();
        let app = Harness::mount(cx, 400.0, 300.0, view);
        let at = |n: u8| { let b = app.bounds(Ids::Item(n)); (b.x, b.y, b.height) };
        assert_eq!(at(3), (100.0, 20.0, 10.0), "under the lane that ended highest");
        assert_eq!(at(4), (100.0, 30.0, 15.0), "an auto-height item keeps its content height");
        assert_eq!(app.bounds(Ids::Grid).height, 50.0, "the tallest lane");
    });
}
