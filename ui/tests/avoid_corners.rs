//! Corner avoidance (`Styled::avoid_corners`, `GEOMETRY.md` §4): a rounded
//! element keeps its children off its corners, and a content-sized one
//! grows just enough to hold them. Every frame is checked against a full
//! repaint.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::prelude::*;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Card, Content, Hug, Inner }
impl Names<kind::Id> for Ids {}

#[test]
fn a_rounded_card_keeps_its_content_off_its_corners() {
    let mut app = WebApp::rx(400.0, 300.0, |_| {
        column().gap(px(10.0))
            .child(column().id(Ids::Card).w(px(200.0)).h(px(100.0)).rounded(px(24.0)).p(px(2.0)).bg(rgb(0x1e293b)).avoid_corners()
                .child(column().id(Ids::Content).size_full().bg(rgb(0x38bdf8)).child(craft_ui::rx::Text::fixed("Content"))))
            .child(row().child(row().id(Ids::Hug).rounded(px(24.0)).p(px(2.0)).bg(rgb(0x1e293b)).avoid_corners()
                .child(column().id(Ids::Inner).w(px(100.0)).h(px(40.0)).bg(rgb(0xf472b6)))))
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    let inset = 24.0 * (1.0 - 1.0 / 2f32.sqrt());
    let card = app.harness().bounds(Ids::Card);
    let content = app.harness().bounds(Ids::Content);
    assert!((content.x - card.x - inset).abs() < 0.51 && (content.y - card.y - inset).abs() < 0.51, "inset by the corner, not the 2 px padding: {content:?} in {card:?}");
    assert!((card.right() - content.right() - inset).abs() < 0.51 && (card.bottom() - content.bottom() - inset).abs() < 0.51);
    let hug = app.harness().bounds(Ids::Hug);
    let inner = app.harness().bounds(Ids::Inner);
    use craft_layout::Lu;
    let outline = craft_layout::Outline::Rounded([Lu::px(24); 4]);
    // Content-sized on both axes: no declared bound across.
    let pads = [[Lu::px(2); 2]; 2];
    let contain = |content: i32, vertical: bool| craft_layout::contain(outline, pads, Lu::px(content), Lu::INFINITY, vertical).to_px() as f32;
    assert!((hug.width - contain(100, false)).abs() < 0.51, "grows to hold its content: {hug:?}");
    assert!((hug.height - contain(40, true)).abs() < 0.51);
    assert!(inner.x >= hug.x + inset - 0.51 && inner.right() <= hug.right() + 0.01);
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Rows { First, Middle, Last }
impl Names<kind::Id> for Rows {}

#[test]
fn only_the_end_rows_of_a_rounded_list_clear_its_corners() {
    let mut app = WebApp::rx(400.0, 300.0, |_| {
        column().w(px(220.0)).h(px(140.0)).rounded(px(28.0)).p(px(2.0)).gap(px(6.0)).bg(rgb(0x1e293b)).avoid_corners_by_item()
            .child(column().id(Rows::First).w_full().h(px(24.0)).bg(rgb(0x38bdf8)).child(craft_ui::rx::Text::fixed("First")))
            .child(column().id(Rows::Middle).w_full().h(px(24.0)).bg(rgb(0x38bdf8)).child(craft_ui::rx::Text::fixed("Middle")))
            .child(column().id(Rows::Last).w_full().h(px(24.0)).bg(rgb(0x38bdf8)).child(craft_ui::rx::Text::fixed("Last")))
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    let (first, middle, last) = (app.harness().bounds(Rows::First), app.harness().bounds(Rows::Middle), app.harness().bounds(Rows::Last));
    let inset = 28.0 * (1.0 - 1.0 / 2f32.sqrt());
    assert!((first.x - inset).abs() < 0.51 && (last.x - inset).abs() < 0.51, "end rows clear the corners: {first:?} {last:?}");
    assert!(middle.width > first.width + 1.0, "the middle row keeps more width: {middle:?} vs {first:?}");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Tiles { Top, Centre }
impl Names<kind::Id> for Tiles {}

fn tile<'a>(id: Option<Tiles>) -> Element<'a> {
    let t = column().bg(rgb(0x38bdf8));
    match id { Some(id) => t.id(id), None => t }
}

fn tile_grid<'a>(by_item: bool) -> View<'a> {
    let g = grid().grid_cols(3).gap(px(6.0)).w(px(240.0)).h(px(180.0)).rounded(px(36.0)).p(px(2.0)).bg(rgb(0x1e293b));
    let g = if by_item { g.avoid_corners_by_item() } else { g.avoid_corners() };
    g.child(tile(None)).child(tile(Some(Tiles::Top))).child(tile(None))
        .child(tile(None)).child(tile(Some(Tiles::Centre))).child(tile(None))
        .child(tile(None)).child(tile(None)).child(tile(None))
        .into()
}

/// A rounded grid of tiles, cell by cell: the top middle tile reaches up
/// past its cell toward the rounded edge, the centre keeps its cell.
#[test]
fn a_rounded_tile_grid_widens_its_edge_tiles() {
    // Each app's bounds are read right after its own frame.
    let mut whole = WebApp::rx(400.0, 300.0, |_| tile_grid(false));
    whole.frame(0.0);
    let (wtop, wcentre) = (whole.harness().bounds(Tiles::Top), whole.harness().bounds(Tiles::Centre));
    let mut cells = WebApp::rx(400.0, 300.0, |_| tile_grid(true));
    cells.check_frames();
    cells.frame(0.0);
    let (top, centre) = (cells.harness().bounds(Tiles::Top), cells.harness().bounds(Tiles::Centre));
    assert!(top.y < wtop.y - 1.0 && top.height > wtop.height + 1.0, "reaches up: {top:?} vs {wtop:?}");
    assert_eq!(centre, wcentre);
}
