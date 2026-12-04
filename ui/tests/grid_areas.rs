//! Explicit grid placement and named areas (phase H): start lines and row
//! spans, typed area templates validated at construction, and items that
//! take their area from the nearest grid.

use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Item(u8),
    Grid,
}
impl Names<kind::Id> for Ids {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Page {
    Header,
    Side,
    Main,
    Footer,
    Missing,
}
impl Names<kind::Area> for Page {}

fn cell<'a>(n: u8) -> Element<'a> {
    column().id(Ids::Item(n)).h(px(10.0))
}

/// Each item's (column, row) on a 100 × 10 lattice.
fn lattice(app: &Harness, n: u8) -> Vec<(u32, u32)> {
    (0..n).map(|i| { let b = app.bounds(Ids::Item(i)); ((b.x / 100.0) as u32, (b.y / 10.0) as u32) }).collect()
}

#[test]
fn start_lines_place_an_item_and_the_rest_flow_around_it() {
    {
        let app = Harness::rx(400.0, 200.0, |cx| {
                let view: View<'_> = grid().grid_cols(3).w(px(300.0))
            .child(cell(0)).child(cell(1)).item(cell(2), |it| it.grid_cell(2, 1)).child(cell(3)).item(cell(4), |it| it.col_start(3))
            .into();
                view
        });
        // Item 2 takes column 2 of row 1 first; item 4, with only a column
        // line, is auto-placed down column 3, as CSS places it.
        assert_eq!(lattice(&app, 5), [(0, 0), (2, 0), (1, 0), (0, 1), (2, 1)]);
    }
}

#[test]
fn row_spans_take_rows() {
    {
        let app = Harness::rx(400.0, 200.0, |cx| {
                let view: View<'_> = grid().grid_cols(2).w(px(200.0))
            .item(column().id(Ids::Item(0)), |it| it.row_span(2)).child(cell(1)).child(cell(2)).child(cell(3))
            .into();
                view
        });
        assert_eq!(lattice(&app, 4), [(0, 0), (1, 0), (1, 1), (0, 2)]);
        assert_eq!(app.bounds(Ids::Item(0)).height, 20.0, "two 10-high rows");
    }
}

fn template() -> GridAreas {
    use Page::*;
    GridAreas::new([[Header, Header, Header], [Side, Main, Main], [Footer, Footer, Footer]]).unwrap()
}

#[test]
fn items_fill_their_named_areas() {
    {
        let app = Harness::rx(400.0, 200.0, |cx| {
        // Source order is not the visual order: the areas place them.
                let view: View<'_> = grid().id(Ids::Grid).grid_areas(template()).w(px(300.0))
            .item(cell(0), |it| it.area(Page::Footer)).item(cell(1), |it| it.area(Page::Main)).item(cell(2), |it| it.area(Page::Header)).item(cell(3), |it| it.area(Page::Side))
            .into();
                view
        });
        assert_eq!(lattice(&app, 4), [(0, 2), (1, 1), (0, 0), (0, 1)]);
        assert_eq!(app.bounds(Ids::Item(2)).width, 300.0, "the header spans all three columns");
        assert_eq!(app.bounds(Ids::Item(1)).width, 200.0, "main spans two");
    }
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
    {
        let app = Harness::rx(400.0, 200.0, |cx| {
                let view: View<'_> = grid().grid_areas(template()).w(px(300.0))
            .item(cell(0), |it| it.area(Page::Missing)).item(cell(1), |it| it.area(Page::Header))
            .into();
                view
        });
        // The header takes row 0; the unknown area flows to the first free cell after it.
        assert_eq!(lattice(&app, 2), [(0, 1), (0, 0)]);
    }
}

#[test]
fn changing_the_template_moves_the_items() {
    {
        let swapped = HostCell::new(false);
        let host = swapped.clone();
        let mut app = Harness::rx(400.0, 200.0, move |_| {
                let view: View<'_> = grid().w(px(300.0))
            .style_with(move |cx, s| {
                use Page::*;
                let rows = if host.get(cx) { [[Main, Main, Side]] } else { [[Side, Main, Main]] };
                s.grid_areas(GridAreas::new(rows).unwrap())
            })
            .item(cell(0), |it| it.area(Page::Side)).item(cell(1), |it| it.area(Page::Main))
            .into();
                view
        });
        assert_eq!(lattice(&app, 2), [(0, 0), (1, 0)]);
        swapped.set(true);
        settle();
        app.frame();
        assert_eq!(lattice(&app, 2), [(2, 0), (0, 0)]);
    }
}

#[test]
fn lanes_stack_items_by_their_content_height() {
    {
        let app = Harness::rx(400.0, 300.0, |cx| {
        let tall = |n: u8, h: f32| column().id(Ids::Item(n)).h(px(h));
                let view: View<'_> = grid().id(Ids::Grid).grid_cols(3).grid_lanes().w(px(300.0))
            .child(tall(0, 50.0)).child(tall(1, 20.0)).child(tall(2, 30.0)).child(tall(3, 10.0))
            .child(column().id(Ids::Item(4)).child(column().h(px(15.0))))
            .into();
                view
        });
        let at = |n: u8| { let b = app.bounds(Ids::Item(n)); (b.x, b.y, b.height) };
        assert_eq!(at(3), (100.0, 20.0, 10.0), "under the lane that ended highest");
        assert_eq!(at(4), (100.0, 30.0, 15.0), "an auto-height item keeps its content height");
        assert_eq!(app.bounds(Ids::Grid).height, 50.0, "the tallest lane");
    }
}

#[test]
fn lanes_over_a_template_size_each_item_by_its_lane() {
    {
        let app = Harness::rx(400.0, 600.0, |cx| {
        // Lanes of 100 and 200: a square is as tall as the lane it lands in
        // is wide, and the next one's lane follows from that.
        let template = craft_layout::GridTemplate::list(&[craft_layout::Track::px(craft_layout::Lu::px(100)), craft_layout::Track::px(craft_layout::Lu::px(200))]).unwrap();
        let square = |n: u8| column().id(Ids::Item(n)).w_full().aspect_square();
                let view: View<'_> = grid().id(Ids::Grid).grid_cols(template).grid_lanes().w(px(300.0))
            .child(square(0)).child(square(1)).child(square(2)).child(square(3)).child(square(4))
            .into();
                view
        });
        let at = |n: u8| { let b = app.bounds(Ids::Item(n)); (b.x, b.y, b.width, b.height) };
        assert_eq!(at(0), (0.0, 0.0, 100.0, 100.0));
        assert_eq!(at(1), (100.0, 0.0, 200.0, 200.0));
        assert_eq!(at(2), (0.0, 100.0, 100.0, 100.0), "the narrow lane ended first");
        assert_eq!(at(3), (0.0, 200.0, 100.0, 100.0), "a tie: the earliest lane");
        assert_eq!(at(4), (100.0, 200.0, 200.0, 200.0), "the wide lane ended first");
        assert_eq!(app.bounds(Ids::Grid).height, 400.0, "the tallest lane");
    }
}

#[test]
fn a_cards_parts_line_up_on_the_parents_rows() {
    {
        let app = Harness::rx(400.0, 300.0, |cx| {
        use craft_layout::Track;
        // Two cards side by side, each a grid of three parts spanning the
        // parent's three rows: title 30, body 50, footer 20, 10 apart.
        let card = |n: u8| grid().id(Ids::Item(n)).grid_cols(1).grid_rows_subgrid().w_full().h_full()
            .child(column().id(Ids::Item(10 + n)).w_full().h_full())
            .child(column().id(Ids::Item(20 + n)).w_full().h_full())
            .child(column().id(Ids::Item(30 + n)).w_full().h_full());
                let view: View<'_> = grid().id(Ids::Grid).grid_cols(2).grid_rows(&[Track::px(craft_layout::Lu::px(30)), Track::px(craft_layout::Lu::px(50)), Track::px(craft_layout::Lu::px(20))])
            .gap(Axes::BOTH, px(10.0)).w(px(210.0))
            .item(card(0), |it| it.row_span(3)).item(card(1), |it| it.row_span(3))
            .into();
                view
        });
        let band = |n: u8| { let b = app.bounds(Ids::Item(n)); (b.y, b.height) };
        assert_eq!(app.bounds(Ids::Grid).height, 120.0, "30 + 50 + 20 and two gaps");
        for card in 0..2 {
            assert_eq!(band(card), (0.0, 120.0));
            assert_eq!([band(10 + card), band(20 + card), band(30 + card)], [(0.0, 30.0), (40.0, 50.0), (100.0, 20.0)],
                "the parent's rows and its gap, in each card");
        }
    }
}
