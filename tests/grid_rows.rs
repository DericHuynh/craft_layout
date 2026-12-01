//! Row templates (`LayoutParams::grid_rows`): tracks across a grid's main
//! axis, sized as its columns are.

use craft_layout::*;

fn grid(rows: &[Track], height: Size) -> LayoutParams {
    LayoutParams {
        size: Xy::new(Size::Pixels(200.0), height),
        children_layout: ChildrenLayout::Grid { columns: MainAxisCellSize::Count(2), spacing_x: 0.0, spacing_y: 10.0, main_axis: Axis::X, backfill: false, lanes: false },
        grid_rows: GridTracks::new(rows),
        position: Xy::new_symm(Pos::Start),
        anchor: Xy::new_symm(Anchor::Start),
        ..LayoutParams::DEFAULT
    }
}

fn cell() -> LayoutParams {
    LayoutParams { size: Xy::new(Size::Fill, Size::Fill), position: Xy::new_symm(Pos::Start), anchor: Xy::new_symm(Anchor::Start), ..LayoutParams::DEFAULT }
}

#[test]
fn fixed_rows_size_a_content_sized_grid_and_its_cells() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(&[Track::px(30.0), Track::px(50.0)], Size::FitContent)).unwrap();
    let cells: Vec<_> = (0..4).map(|_| tree.add_node(&g, cell()).unwrap()).collect();
    tree.solve_layout(Xy::new(400.0, 400.0)).unwrap();
    assert!(tree.warnings().is_empty(), "{:?}", tree.warnings());
    assert_eq!(tree.layout(&g).unwrap().y, [0.0, 90.0], "30 + 10 + 50");
    let ys: Vec<[f32; 2]> = cells.iter().map(|c| tree.layout(c).unwrap().y).collect();
    assert_eq!(ys, [[0.0, 30.0], [0.0, 30.0], [40.0, 90.0], [40.0, 90.0]]);
}

#[test]
fn fr_rows_share_a_fixed_height() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(&[Track::px(20.0), Track::fr(1.0), Track::fr(3.0)], Size::Pixels(220.0))).unwrap();
    let cells: Vec<_> = (0..6).map(|_| tree.add_node(&g, cell()).unwrap()).collect();
    tree.solve_layout(Xy::new(400.0, 400.0)).unwrap();
    let ys: Vec<[f32; 2]> = cells.iter().step_by(2).map(|c| tree.layout(c).unwrap().y).collect();
    // 220 - 20 - two gaps of 10 = 180 for 4 fr: 45 and 135.
    assert_eq!(ys, [[0.0, 20.0], [30.0, 75.0], [85.0, 220.0]]);
}

#[test]
fn an_item_spans_rows_and_their_gaps() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(&[Track::px(30.0), Track::px(50.0)], Size::FitContent)).unwrap();
    let tall = tree.add_node(&g, LayoutParams { grid_span: Xy::new(1, 2), ..cell() }).unwrap();
    let next = tree.add_node(&g, cell()).unwrap();
    tree.solve_layout(Xy::new(400.0, 400.0)).unwrap();
    assert_eq!(tree.layout(&tall).unwrap().y, [0.0, 90.0], "both rows and the gap between");
    assert_eq!(tree.layout(&next).unwrap().y, [0.0, 30.0]);
}

/// Content-sized `fr` rows: each as tall as the tallest item per `fr`, and
/// the grid follows an item whose height changes.
#[test]
fn fr_rows_follow_their_content_incrementally() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(&[Track::fr(1.0), Track::fr(2.0)], Size::FitContent)).unwrap();
    let sized = |h: f32| LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(h)), ..cell() };
    let a = tree.add_node(&g, sized(20.0)).unwrap();
    let _b = tree.add_node(&g, cell()).unwrap();
    let c = tree.add_node(&g, cell()).unwrap();
    tree.solve_layout(Xy::new(400.0, 400.0)).unwrap();
    // The tallest item per fr: 20. Rows 20 and 40, a gap of 10.
    assert_eq!(tree.layout(&g).unwrap().y, [0.0, 70.0]);
    assert_eq!(tree.layout(&c).unwrap().y, [30.0, 70.0]);
    tree.update_node_params(&a, sized(30.0)).unwrap();
    tree.solve_layout(Xy::new(400.0, 400.0)).unwrap();
    assert_eq!(tree.layout(&g).unwrap().y, [0.0, 100.0], "rows 30 and 60");
    assert_eq!(tree.layout(&c).unwrap().y, [40.0, 100.0]);
}

#[test]
fn editing_the_template_lays_the_grid_out_again() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(&[Track::px(30.0), Track::px(50.0)], Size::FitContent)).unwrap();
    let cells: Vec<_> = (0..4).map(|_| tree.add_node(&g, cell()).unwrap()).collect();
    tree.solve_layout(Xy::new(400.0, 400.0)).unwrap();
    tree.update_node_params(&g, grid(&[Track::px(10.0), Track::px(20.0)], Size::FitContent)).unwrap();
    tree.solve_layout(Xy::new(400.0, 400.0)).unwrap();
    assert_eq!(tree.layout(&g).unwrap().y, [0.0, 40.0]);
    assert_eq!(tree.layout(&cells[3]).unwrap().y, [20.0, 40.0]);
    // And back to equal rows: each as tall as the tallest item (none: 0).
    tree.update_node_params(&g, LayoutParams { grid_rows: None, ..grid(&[Track::px(1.0)], Size::Pixels(100.0)) }).unwrap();
    tree.solve_layout(Xy::new(400.0, 400.0)).unwrap();
    assert_eq!(tree.layout(&cells[3]).unwrap().y, [55.0, 100.0], "two equal rows of 45 and a gap");
}

/// The spec API carries the rows.
#[test]
fn a_grid_spec_lowers_its_rows() {
    let rows = GridTracks::new(&[Track::px(40.0)]);
    let spec = Grid { rows, ..Grid::columns(GridTemplate::repeat(2, Track::fr(1.0))) };
    let params = NodeSpec::new(BoxRules::FILL, Layout::Grid(spec), Item::Root).lower();
    assert_eq!(params.grid_rows, rows);
}
