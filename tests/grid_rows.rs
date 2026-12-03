//! Row templates (`LayoutParams::grid_rows`): tracks across a grid's main
//! axis, sized as its columns are.

use craft_layout::*;

/// `x` rounded to layout units (1/65536 px), as the engine computes it.
fn lu(x: f32) -> f32 {
    ((x as f64 * 65536.0).round_ties_even() / 65536.0) as f32
}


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

/// Subgrid rows (`LayoutParams::subgrid_rows`): a grid that is an item of a
/// grid takes the parent's rows it spans, with the parent's gap, so the
/// parts of side-by-side cards line up.
fn card(rows: u16) -> LayoutParams {
    LayoutParams {
        size: Xy::new(Size::Fill, Size::Fill),
        grid_span: Xy::new(1, rows),
        // Its own gap (99) is not read: the parent's is.
        children_layout: ChildrenLayout::Grid { columns: MainAxisCellSize::Count(1), spacing_x: 0.0, spacing_y: 99.0, main_axis: Axis::X, backfill: false, lanes: false },
        subgrid_rows: true,
        position: Xy::new_symm(Pos::Start),
        anchor: Xy::new_symm(Anchor::Start),
        ..LayoutParams::DEFAULT
    }
}

fn ys(tree: &LayoutTree<()>, nodes: &[ChildId]) -> Vec<[f32; 2]> {
    nodes.iter().map(|node| tree.layout(node).unwrap().y).collect()
}

/// Solves, and checks the frame against the same tree solved from scratch.
fn solved(tree: &mut LayoutTree<()>) {
    let window = Xy::new(400.0, 400.0);
    tree.solve_layout(window).unwrap();
    assert!(tree.warnings().is_empty(), "{:?}", tree.warnings());
    let view = |tree: &LayoutTree<()>| {
        let mut out = Vec::new();
        let mut next = vec![tree.root()];
        while let Some(node) = next.pop() {
            let r = tree.layout(&node).unwrap();
            out.push([r.x.map(f32::to_bits), r.y.map(f32::to_bits)]);
            next.extend(tree.children(&node).unwrap().map(NodeId::from));
        }
        out
    };
    for ordered in [false, true] {
        let mut fresh = tree.clone();
        fresh.set_ordered_frames(ordered).unwrap();
        fresh.invalidate();
        fresh.solve_layout(window).unwrap();
        assert_eq!(view(&fresh), view(tree), "ordered frames {ordered}");
    }
}

#[test]
fn a_subgrids_rows_are_the_parents_rows_it_spans() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    // Rows of 30, 50 and the rest of 200 less two gaps of 10: 100.
    let g = tree.add_node(&root, grid(&[Track::px(30.0), Track::px(50.0), Track::fr(1.0)], Size::Pixels(200.0))).unwrap();
    let first = tree.add_node(&g, card(3)).unwrap();
    let second = tree.add_node(&g, card(2)).unwrap();
    let parts: Vec<ChildId> = (0..3).map(|_| tree.add_node(&first, cell()).unwrap()).collect();
    let others: Vec<ChildId> = (0..2).map(|_| tree.add_node(&second, cell()).unwrap()).collect();
    solved(&mut tree);
    assert_eq!(tree.layout(&first).unwrap().y, [0.0, 200.0], "all three rows");
    assert_eq!(tree.layout(&second).unwrap().y, [0.0, 90.0], "the first two and their gap");
    assert_eq!(ys(&tree, &parts), [[0.0, 30.0], [40.0, 90.0], [100.0, 200.0]], "the parent's rows and gap");
    assert_eq!(ys(&tree, &others), [[0.0, 30.0], [40.0, 90.0]], "lined up with the first card's");
}

#[test]
fn a_subgrid_placed_lower_takes_the_rows_from_there() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(&[Track::px(30.0), Track::px(50.0), Track::px(20.0)], Size::FitContent)).unwrap();
    // A full-width item first: the cards start in the second row.
    tree.add_node(&g, LayoutParams { grid_span: Xy::new(2, 1), ..cell() }).unwrap();
    let low = tree.add_node(&g, card(2)).unwrap();
    let parts: Vec<ChildId> = (0..2).map(|_| tree.add_node(&low, cell()).unwrap()).collect();
    solved(&mut tree);
    assert_eq!(tree.layout(&low).unwrap().y, [40.0, 120.0]);
    assert_eq!(ys(&tree, &parts), [[40.0, 90.0], [100.0, 120.0]], "rows two and three");
}

#[test]
fn subgrid_rows_follow_edits() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let rows = [Track::px(30.0), Track::px(50.0), Track::fr(1.0)];
    let g = tree.add_node(&root, grid(&rows, Size::Pixels(200.0))).unwrap();
    let first = tree.add_node(&g, card(3)).unwrap();
    let parts: Vec<ChildId> = (0..3).map(|_| tree.add_node(&first, cell()).unwrap()).collect();
    solved(&mut tree);
    // Its own rows instead: three equal rows of its 200 less its own gaps.
    tree.update_node_params(&first, LayoutParams { subgrid_rows: false, ..card(3) }).unwrap();
    solved(&mut tree);
    assert_eq!(ys(&tree, &parts)[0], [0.0, lu((200.0 - 2.0 * 99.0) / 3.0)]);
    tree.update_node_params(&first, card(3)).unwrap();
    solved(&mut tree);
    assert_eq!(ys(&tree, &parts), [[0.0, 30.0], [40.0, 90.0], [100.0, 200.0]]);
    // The parent's template and height.
    tree.update_node_params(&g, grid(&[Track::px(10.0), Track::fr(1.0), Track::fr(1.0)], Size::Pixels(230.0))).unwrap();
    solved(&mut tree);
    assert_eq!(ys(&tree, &parts), [[0.0, 10.0], [20.0, 120.0], [130.0, 230.0]]);
    // Fewer rows spanned: its window shrinks, and its third part has no row.
    tree.update_node_params(&first, card(2)).unwrap();
    solved(&mut tree);
    assert_eq!(ys(&tree, &parts)[..2], [[0.0, 10.0], [20.0, 120.0]]);
    // Without a row template on the parent: as many equal rows as it spans.
    tree.update_node_params(&g, LayoutParams { grid_rows: None, ..grid(&rows, Size::Pixels(200.0)) }).unwrap();
    solved(&mut tree);
}

#[test]
fn a_subgrid_takes_rows_its_parent_sized_from_its_items() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    // Rows of `auto`, 40 and `auto`, 10 apart, sized by the second column:
    // 25, 40 and 60. The card in the first column spans all three.
    let g = tree.add_node(&root, grid(&[Track::auto(), Track::px(40.0), Track::auto()], Size::FitContent)).unwrap();
    let first = tree.add_node(&g, card(3)).unwrap();
    let tall = |height: f32| LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(height)), ..cell() };
    let beside = [tree.add_node(&g, tall(25.0)).unwrap(), tree.add_node(&g, cell()).unwrap(), tree.add_node(&g, tall(60.0)).unwrap()];
    let parts: Vec<ChildId> = (0..3).map(|_| tree.add_node(&first, cell()).unwrap()).collect();
    solved(&mut tree);
    assert_eq!(ys(&tree, &beside), [[0.0, 25.0], [35.0, 75.0], [85.0, 145.0]], "the rows, from the second column");
    assert_eq!(tree.layout(&first).unwrap().y, [0.0, 145.0]);
    assert_eq!(ys(&tree, &parts), [[0.0, 25.0], [35.0, 75.0], [85.0, 145.0]], "the card's parts on the same rows");
    // The rows follow their items, and the card's parts follow the rows,
    // though the card itself only grows.
    tree.update_node_params(&beside[0], tall(45.0)).unwrap();
    solved(&mut tree);
    assert_eq!(ys(&tree, &parts), [[0.0, 45.0], [55.0, 95.0], [105.0, 165.0]]);
    // A card of a fixed height reads the same rows: its parts move with
    // them while its own size stays.
    tree.update_node_params(&first, LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(165.0)), ..card(3) }).unwrap();
    solved(&mut tree);
    tree.update_node_params(&beside[0], tall(30.0)).unwrap();
    tree.update_node_params(&beside[2], tall(75.0)).unwrap();
    solved(&mut tree);
    assert_eq!(tree.layout(&first).unwrap().y[1] - tree.layout(&first).unwrap().y[0], 165.0);
    assert_eq!(ys(&tree, &parts).iter().map(|y| y[1] - y[0]).collect::<Vec<_>>(), [30.0, 40.0, 75.0], "30 + 40 + 75 and two gaps is 165 again");
}
