//! Row templates (`LayoutParams::grid_rows`): tracks across a grid's main
//! axis, sized as its columns are.

use craft_layout::*;


fn grid(rows: &[Track], height: Size) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(200)), height), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Grid { columns: MainAxisCellSize::Count(2), spacing_x: Lu::ZERO, spacing_y: Lu::px(10), main_axis: Axis::X, backfill: false, lanes: false }, grid_rows: GridTracks::new(rows), ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new_symm(Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }
}

fn cell() -> LayoutParams {
    LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Fill), ..LayoutParams::DEFAULT.rules }, item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new_symm(Anchor::Start), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT }
}

#[test]
fn fixed_rows_size_a_content_sized_grid_and_its_cells() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(&[Track::px(Lu::px(30)), Track::px(Lu::px(50))], Size::FitContent)).unwrap();
    let cells: Vec<_> = (0..4).map(|_| tree.add_node(&g, cell()).unwrap()).collect();
    tree.solve_layout(Xy::new(Lu::px(400), Lu::px(400))).unwrap();
    assert!(tree.warnings().is_empty(), "{:?}", tree.warnings());
    assert_eq!(tree.layout(&g).unwrap().y, [Lu::ZERO, Lu::px(90)], "30 + 10 + 50");
    let ys: Vec<[Lu; 2]> = cells.iter().map(|c| tree.layout(c).unwrap().y).collect();
    assert_eq!(ys, [[Lu::ZERO, Lu::px(30)], [Lu::ZERO, Lu::px(30)], [Lu::px(40), Lu::px(90)], [Lu::px(40), Lu::px(90)]]);
}

#[test]
fn fr_rows_share_a_fixed_height() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(&[Track::px(Lu::px(20)), Track::fr(Factor::ONE), Track::fr(Factor::whole(3))], Size::Pixels(Lu::px(220)))).unwrap();
    let cells: Vec<_> = (0..6).map(|_| tree.add_node(&g, cell()).unwrap()).collect();
    tree.solve_layout(Xy::new(Lu::px(400), Lu::px(400))).unwrap();
    let ys: Vec<[Lu; 2]> = cells.iter().step_by(2).map(|c| tree.layout(c).unwrap().y).collect();
    // 220 - 20 - two gaps of 10 = 180 for 4 fr: 45 and 135.
    assert_eq!(ys, [[Lu::ZERO, Lu::px(20)], [Lu::px(30), Lu::px(75)], [Lu::px(85), Lu::px(220)]]);
}

#[test]
fn an_item_spans_rows_and_their_gaps() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(&[Track::px(Lu::px(30)), Track::px(Lu::px(50))], Size::FitContent)).unwrap();
    let tall = tree.add_node(&g, LayoutParams { item: ItemParams { grid_span: Xy::new(1, 2), ..(cell()).item }, ..cell() }).unwrap();
    let next = tree.add_node(&g, cell()).unwrap();
    tree.solve_layout(Xy::new(Lu::px(400), Lu::px(400))).unwrap();
    assert_eq!(tree.layout(&tall).unwrap().y, [Lu::ZERO, Lu::px(90)], "both rows and the gap between");
    assert_eq!(tree.layout(&next).unwrap().y, [Lu::ZERO, Lu::px(30)]);
}

/// Content-sized `fr` rows: each as tall as the tallest item per `fr`, and
/// the grid follows an item whose height changes.
#[test]
fn fr_rows_follow_their_content_incrementally() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(&[Track::fr(Factor::ONE), Track::fr(Factor::whole(2))], Size::FitContent)).unwrap();
    let sized = |h: Lu| LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(h)), ..(cell()).rules }, ..cell() };
    let a = tree.add_node(&g, sized(Lu::px(20))).unwrap();
    let _b = tree.add_node(&g, cell()).unwrap();
    let c = tree.add_node(&g, cell()).unwrap();
    tree.solve_layout(Xy::new(Lu::px(400), Lu::px(400))).unwrap();
    // The tallest item per fr: 20. Rows 20 and 40, a gap of 10.
    assert_eq!(tree.layout(&g).unwrap().y, [Lu::ZERO, Lu::px(70)]);
    assert_eq!(tree.layout(&c).unwrap().y, [Lu::px(30), Lu::px(70)]);
    tree.update_node_params(&a, sized(Lu::px(30))).unwrap();
    tree.solve_layout(Xy::new(Lu::px(400), Lu::px(400))).unwrap();
    assert_eq!(tree.layout(&g).unwrap().y, [Lu::ZERO, Lu::px(100)], "rows 30 and 60");
    assert_eq!(tree.layout(&c).unwrap().y, [Lu::px(40), Lu::px(100)]);
}

#[test]
fn editing_the_template_lays_the_grid_out_again() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(&[Track::px(Lu::px(30)), Track::px(Lu::px(50))], Size::FitContent)).unwrap();
    let cells: Vec<_> = (0..4).map(|_| tree.add_node(&g, cell()).unwrap()).collect();
    tree.solve_layout(Xy::new(Lu::px(400), Lu::px(400))).unwrap();
    tree.update_node_params(&g, grid(&[Track::px(Lu::px(10)), Track::px(Lu::px(20))], Size::FitContent)).unwrap();
    tree.solve_layout(Xy::new(Lu::px(400), Lu::px(400))).unwrap();
    assert_eq!(tree.layout(&g).unwrap().y, [Lu::ZERO, Lu::px(40)]);
    assert_eq!(tree.layout(&cells[3]).unwrap().y, [Lu::px(20), Lu::px(40)]);
    // And back to equal rows: each as tall as the tallest item (none: 0).
    tree.update_node_params(&g, LayoutParams { layout: ChildrenParams { grid_rows: None, ..(grid(&[Track::px(Lu::ONE)], Size::Pixels(Lu::px(100)))).layout }, ..grid(&[Track::px(Lu::ONE)], Size::Pixels(Lu::px(100))) }).unwrap();
    tree.solve_layout(Xy::new(Lu::px(400), Lu::px(400))).unwrap();
    assert_eq!(tree.layout(&cells[3]).unwrap().y, [Lu::px(55), Lu::px(100)], "two equal rows of 45 and a gap");
}

/// The spec API carries the rows.
#[test]
fn a_grid_spec_lowers_its_rows() {
    let rows = GridTracks::new(&[Track::px(Lu::px(40))]);
    let spec = Grid { rows, ..Grid::columns(GridTemplate::repeat(2, Track::fr(Factor::ONE))) };
    let params = NodeSpec::new(BoxRules::FILL, Layout::Grid(spec), Item::Root).lower();
    assert_eq!(params.layout.grid_rows, rows);
}

/// Subgrid rows (`LayoutParams::subgrid_rows`): a grid that is an item of a
/// grid takes the parent's rows it spans, with the parent's gap, so the
/// parts of side-by-side cards line up.
fn card(rows: u16) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::Fill), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams {
            // Its own gap (99) is not read: the parent's is.
    arrangement: ChildrenLayout::Grid { columns: MainAxisCellSize::Count(1), spacing_x: Lu::ZERO, spacing_y: Lu::px(99), main_axis: Axis::X, backfill: false, lanes: false },
            subgrid_rows: true,
            ..LayoutParams::DEFAULT.layout
        },
        item: ItemParams { grid_span: Xy::new(1, rows), position: Xy::new_symm(Pos::Start), anchor: Xy::new_symm(Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }
}

fn ys(tree: &LayoutTree<()>, nodes: &[ChildId]) -> Vec<[Lu; 2]> {
    nodes.iter().map(|node| tree.layout(node).unwrap().y).collect()
}

/// Solves, and checks the frame against the same tree solved from scratch.
fn solved(tree: &mut LayoutTree<()>) {
    let window = Xy::new(Lu::px(400), Lu::px(400));
    tree.solve_layout(window).unwrap();
    assert!(tree.warnings().is_empty(), "{:?}", tree.warnings());
    let view = |tree: &LayoutTree<()>| {
        let mut out = Vec::new();
        let mut next = vec![tree.root()];
        while let Some(node) = next.pop() {
            let r = tree.layout(&node).unwrap();
            out.push([r.x.map(Lu::units), r.y.map(Lu::units)]);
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
    let g = tree.add_node(&root, grid(&[Track::px(Lu::px(30)), Track::px(Lu::px(50)), Track::fr(Factor::ONE)], Size::Pixels(Lu::px(200)))).unwrap();
    let first = tree.add_node(&g, card(3)).unwrap();
    let second = tree.add_node(&g, card(2)).unwrap();
    let parts: Vec<ChildId> = (0..3).map(|_| tree.add_node(&first, cell()).unwrap()).collect();
    let others: Vec<ChildId> = (0..2).map(|_| tree.add_node(&second, cell()).unwrap()).collect();
    solved(&mut tree);
    assert_eq!(tree.layout(&first).unwrap().y, [Lu::ZERO, Lu::px(200)], "all three rows");
    assert_eq!(tree.layout(&second).unwrap().y, [Lu::ZERO, Lu::px(90)], "the first two and their gap");
    assert_eq!(ys(&tree, &parts), [[Lu::ZERO, Lu::px(30)], [Lu::px(40), Lu::px(90)], [Lu::px(100), Lu::px(200)]], "the parent's rows and gap");
    assert_eq!(ys(&tree, &others), [[Lu::ZERO, Lu::px(30)], [Lu::px(40), Lu::px(90)]], "lined up with the first card's");
}

#[test]
fn a_subgrid_placed_lower_takes_the_rows_from_there() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(&[Track::px(Lu::px(30)), Track::px(Lu::px(50)), Track::px(Lu::px(20))], Size::FitContent)).unwrap();
    // A full-width item first: the cards start in the second row.
    tree.add_node(&g, LayoutParams { item: ItemParams { grid_span: Xy::new(2, 1), ..(cell()).item }, ..cell() }).unwrap();
    let low = tree.add_node(&g, card(2)).unwrap();
    let parts: Vec<ChildId> = (0..2).map(|_| tree.add_node(&low, cell()).unwrap()).collect();
    solved(&mut tree);
    assert_eq!(tree.layout(&low).unwrap().y, [Lu::px(40), Lu::px(120)]);
    assert_eq!(ys(&tree, &parts), [[Lu::px(40), Lu::px(90)], [Lu::px(100), Lu::px(120)]], "rows two and three");
}

#[test]
fn subgrid_rows_follow_edits() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let rows = [Track::px(Lu::px(30)), Track::px(Lu::px(50)), Track::fr(Factor::ONE)];
    let g = tree.add_node(&root, grid(&rows, Size::Pixels(Lu::px(200)))).unwrap();
    let first = tree.add_node(&g, card(3)).unwrap();
    let parts: Vec<ChildId> = (0..3).map(|_| tree.add_node(&first, cell()).unwrap()).collect();
    solved(&mut tree);
    // Its own rows instead: three equal rows of its 200 less its own gaps.
    tree.update_node_params(&first, LayoutParams { layout: ChildrenParams { subgrid_rows: false, ..(card(3)).layout }, ..card(3) }).unwrap();
    solved(&mut tree);
    assert_eq!(ys(&tree, &parts)[0], [Lu::ZERO, (Lu::px(200) - Lu::px(2) * Lu::px(99)) / Lu::px(3)]);
    tree.update_node_params(&first, card(3)).unwrap();
    solved(&mut tree);
    assert_eq!(ys(&tree, &parts), [[Lu::ZERO, Lu::px(30)], [Lu::px(40), Lu::px(90)], [Lu::px(100), Lu::px(200)]]);
    // The parent's template and height.
    tree.update_node_params(&g, grid(&[Track::px(Lu::px(10)), Track::fr(Factor::ONE), Track::fr(Factor::ONE)], Size::Pixels(Lu::px(230)))).unwrap();
    solved(&mut tree);
    assert_eq!(ys(&tree, &parts), [[Lu::ZERO, Lu::px(10)], [Lu::px(20), Lu::px(120)], [Lu::px(130), Lu::px(230)]]);
    // Fewer rows spanned: its window shrinks, and its third part has no row.
    tree.update_node_params(&first, card(2)).unwrap();
    solved(&mut tree);
    assert_eq!(ys(&tree, &parts)[..2], [[Lu::ZERO, Lu::px(10)], [Lu::px(20), Lu::px(120)]]);
    // Without a row template on the parent: as many equal rows as it spans.
    tree.update_node_params(&g, LayoutParams { layout: ChildrenParams { grid_rows: None, ..(grid(&rows, Size::Pixels(Lu::px(200)))).layout }, ..grid(&rows, Size::Pixels(Lu::px(200))) }).unwrap();
    solved(&mut tree);
}

#[test]
fn a_subgrid_takes_rows_its_parent_sized_from_its_items() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    // Rows of `auto`, 40 and `auto`, 10 apart, sized by the second column:
    // 25, 40 and 60. The card in the first column spans all three.
    let g = tree.add_node(&root, grid(&[Track::auto(), Track::px(Lu::px(40)), Track::auto()], Size::FitContent)).unwrap();
    let first = tree.add_node(&g, card(3)).unwrap();
    let tall = |height: Lu| LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(height)), ..(cell()).rules }, ..cell() };
    let beside = [tree.add_node(&g, tall(Lu::px(25))).unwrap(), tree.add_node(&g, cell()).unwrap(), tree.add_node(&g, tall(Lu::px(60))).unwrap()];
    let parts: Vec<ChildId> = (0..3).map(|_| tree.add_node(&first, cell()).unwrap()).collect();
    solved(&mut tree);
    assert_eq!(ys(&tree, &beside), [[Lu::ZERO, Lu::px(25)], [Lu::px(35), Lu::px(75)], [Lu::px(85), Lu::px(145)]], "the rows, from the second column");
    assert_eq!(tree.layout(&first).unwrap().y, [Lu::ZERO, Lu::px(145)]);
    assert_eq!(ys(&tree, &parts), [[Lu::ZERO, Lu::px(25)], [Lu::px(35), Lu::px(75)], [Lu::px(85), Lu::px(145)]], "the card's parts on the same rows");
    // The rows follow their items, and the card's parts follow the rows,
    // though the card itself only grows.
    tree.update_node_params(&beside[0], tall(Lu::px(45))).unwrap();
    solved(&mut tree);
    assert_eq!(ys(&tree, &parts), [[Lu::ZERO, Lu::px(45)], [Lu::px(55), Lu::px(95)], [Lu::px(105), Lu::px(165)]]);
    // A card of a fixed height reads the same rows: its parts move with
    // them while its own size stays.
    tree.update_node_params(&first, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(165))), ..(card(3)).rules }, ..card(3) }).unwrap();
    solved(&mut tree);
    tree.update_node_params(&beside[0], tall(Lu::px(30))).unwrap();
    tree.update_node_params(&beside[2], tall(Lu::px(75))).unwrap();
    solved(&mut tree);
    assert_eq!(tree.layout(&first).unwrap().y[1] - tree.layout(&first).unwrap().y[0], Lu::px(165));
    assert_eq!(ys(&tree, &parts).iter().map(|y| y[1] - y[0]).collect::<Vec<_>>(), [Lu::px(30), Lu::px(40), Lu::px(75)], "30 + 40 + 75 and two gaps is 165 again");
}
