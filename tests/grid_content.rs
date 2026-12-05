//! Content-sized grid tracks (`Track::auto`, `min_content`, `max_content`,
//! `fit_content`, `between`): tracks that read the items placed in them.

use craft_layout::*;

fn px(w: Lu, h: Lu) -> Xy<Size> { Xy::new(Size::Pixels(w), Size::Pixels(h)) }

/// A grid `width` wide (or sized by its content) with `columns`, holding
/// one item per size in `items`, in order; the items' rectangles and the
/// grid's.
fn grid(width: Option<Lu>, columns: &[Track], rows: Option<&[Track]>, items: &[Xy<Size>]) -> (XyRect, Vec<XyRect>) {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(width.map_or(Size::FitContent, Size::Pixels), Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Grid {
                columns: GridTemplate::list(columns).unwrap().columns(),
                spacing_x: Lu::ZERO,
                spacing_y: Lu::ZERO,
                main_axis: Axis::X,
                backfill: false,
                lanes: false,
            },
            grid_rows: rows.map(|rows| GridTracks::new(rows).unwrap()),
            ..LayoutParams::DEFAULT.layout
        },
        item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new_symm(Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    // Items at their cells' start.
    let item = |size| LayoutParams { rules: BoxRules { size, ..LayoutParams::DEFAULT.rules }, item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new_symm(Anchor::Start), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT };
    let nodes: Vec<_> = items.iter().map(|&size| tree.add_node(&root, item(size)).unwrap()).collect();
    tree.solve_layout(Xy::new(Lu::px(1000), Lu::px(1000))).unwrap();
    let rects: Vec<XyRect> = nodes.iter().map(|n| tree.layout(n).unwrap()).collect();
    (tree.layout(&root).unwrap(), rects)
}

#[test]
fn auto_columns_fit_their_items_then_share_the_rest() {
    // Items of 50 and 30: the tracks take them, then 220 left stretches both by 110.
    let (_, items) = grid(Some(Lu::px(300)), &[Track::auto(), Track::auto()], None, &[px(Lu::px(50), Lu::px(10)), px(Lu::px(30), Lu::px(10))]);
    assert_eq!(items[0].x, [Lu::ZERO, Lu::px(50)]);
    assert_eq!(items[1].x, [Lu::px(160), Lu::px(190)], "the second track starts after the first's 160");
    // Sized by its content: the tracks at their items.
    let (own, items) = grid(None, &[Track::auto(), Track::auto()], None, &[px(Lu::px(50), Lu::px(10)), px(Lu::px(30), Lu::px(10))]);
    assert_eq!(own.x, [Lu::ZERO, Lu::px(80)]);
    assert_eq!(items[1].x, [Lu::px(50), Lu::px(80)]);
}

#[test]
fn stretched_items_take_their_auto_tracks() {
    let fill = Xy::new(Size::Fill, Size::Pixels(Lu::px(10)));
    // A Fill item contributes nothing: the 50 item's track is 50 plus half of 250.
    let (_, items) = grid(Some(Lu::px(300)), &[Track::auto(), Track::auto()], None, &[px(Lu::px(50), Lu::px(10)), fill]);
    assert_eq!(items[0].x, [Lu::ZERO, Lu::px(50)]);
    assert_eq!(items[1].x, [Lu::px(175), Lu::px(300)]);
}

#[test]
fn fixed_flexible_and_content_tracks_together() {
    // 300: a 40 track, an auto track holding 70, and an fr track for the rest.
    let (_, items) = grid(Some(Lu::px(300)), &[Track::px(Lu::px(40)), Track::auto(), Track::fr(Factor::ONE)],
        None, &[px(Lu::px(10), Lu::px(10)), px(Lu::px(70), Lu::px(10)), Xy::new(Size::Fill, Size::Pixels(Lu::px(10)))]);
    assert_eq!(items[1].x, [Lu::px(40), Lu::px(110)], "the auto track grows to its item before the fr track shares");
    assert_eq!(items[2].x, [Lu::px(110), Lu::px(300)]);
    // fit-content caps at its limit; min- and max-content take their items.
    let (_, items) = grid(Some(Lu::px(400)), &[Track::fit_content(Lu::px(40)), Track::max_content(), Track::fr(Factor::ONE)],
        None, &[px(Lu::px(60), Lu::px(10)), px(Lu::px(25), Lu::px(10)), Xy::new(Size::Fill, Size::Pixels(Lu::px(10)))]);
    // The fit-content track's floor is its item's 60 (its minimum
    // contribution), above its 40 limit.
    assert_eq!(items[1].x, [Lu::px(60), Lu::px(85)]);
    assert_eq!(items[2].x, [Lu::px(85), Lu::px(400)]);
}

#[test]
fn content_rows_size_by_their_items() {
    // Two rows from a template: auto rows take their items' heights.
    let (own, items) = grid(None, &[Track::px(Lu::px(20)), Track::px(Lu::px(20))], Some(&[Track::auto(), Track::auto()]),
        &[px(Lu::px(10), Lu::px(15)), px(Lu::px(10), Lu::px(40)), px(Lu::px(10), Lu::px(25)), px(Lu::px(10), Lu::px(5))]);
    assert_eq!(items[2].y, [Lu::px(40), Lu::px(65)], "the second row starts after the first row's tallest item");
    assert_eq!(own.y, [Lu::ZERO, Lu::px(65)]);
}

#[test]
fn content_tracks_follow_edits() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(200)), Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Grid {
                columns: GridTemplate::list(&[Track::max_content(), Track::fr(Factor::ONE)]).unwrap().columns(),
                spacing_x: Lu::ZERO, spacing_y: Lu::ZERO, main_axis: Axis::X, backfill: false, lanes: false,
            },
            ..LayoutParams::DEFAULT.layout
        },
        item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new_symm(Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let first = tree.add_node(&root, LayoutParams { rules: BoxRules { size: px(Lu::px(30), Lu::px(10)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    let second = tree.add_node(&root, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    tree.solve_layout(Xy::new(Lu::px(1000), Lu::px(1000))).unwrap();
    assert_eq!(tree.layout(&second).unwrap().x, [Lu::px(30), Lu::px(200)]);
    // Widen the first item: its track follows, and the fr track shrinks.
    tree.update_node_params(&first, LayoutParams { rules: BoxRules { size: px(Lu::px(90), Lu::px(10)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    tree.solve_layout(Xy::new(Lu::px(1000), Lu::px(1000))).unwrap();
    assert_eq!(tree.layout(&second).unwrap().x, [Lu::px(90), Lu::px(200)]);
    // A fresh solve agrees.
    let mut fresh = tree.clone();
    fresh.invalidate();
    fresh.solve_layout(Xy::new(Lu::px(1000), Lu::px(1000))).unwrap();
    let root = fresh.root();
    let last = fresh.children(&root).unwrap().map(NodeId::from).last().unwrap();
    assert_eq!(fresh.layout(&last).unwrap().x, [Lu::px(90), Lu::px(200)]);
}

#[test]
fn an_items_margins_count_toward_its_track() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(200)), Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Grid {
                columns: GridTemplate::list(&[Track::max_content(), Track::fr(Factor::ONE)]).unwrap().columns(),
                spacing_x: Lu::ZERO, spacing_y: Lu::ZERO, main_axis: Axis::X, backfill: false, lanes: false,
            },
            ..LayoutParams::DEFAULT.layout
        },
        item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new_symm(Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let item = |margin: Lu| LayoutParams {
        rules: BoxRules { size: px(Lu::px(30), Lu::px(10)), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { margin: Xy::new([Margin::px(margin).unwrap(); 2], [Margin::ZERO; 2]), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    let first = tree.add_node(&root, item(Lu::ZERO)).unwrap();
    let second = tree.add_node(&root, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    tree.solve_layout(Xy::new(Lu::px(1000), Lu::px(1000))).unwrap();
    assert_eq!(tree.layout(&second).unwrap().x, [Lu::px(30), Lu::px(200)]);
    tree.update_node_params(&first, item(Lu::px(5))).unwrap();
    tree.solve_layout(Xy::new(Lu::px(1000), Lu::px(1000))).unwrap();
    let mut fresh = tree.clone();
    fresh.invalidate();
    fresh.solve_layout(Xy::new(Lu::px(1000), Lu::px(1000))).unwrap();
    let froot = fresh.root();
    let fresh_rects: Vec<XyRect> = fresh.children(&froot).unwrap().map(NodeId::from).map(|n| fresh.layout(&n).unwrap()).collect();
    assert_eq!(fresh_rects, [tree.layout(&first).unwrap(), tree.layout(&second).unwrap()], "incremental agrees with a fresh solve");
    assert_eq!(tree.layout(&first).unwrap().x, [Lu::px(5), Lu::px(35)]);
    assert_eq!(tree.layout(&second).unwrap().x, [Lu::px(40), Lu::px(200)], "the track holds the item and its margins");
}

#[test]
fn a_margin_edit_moves_its_item_in_a_fixed_template() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(200)), Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Grid {
                columns: GridTemplate::list(&[Track::px(Lu::px(50)), Track::fr(Factor::ONE)]).unwrap().columns(),
                spacing_x: Lu::ZERO, spacing_y: Lu::ZERO, main_axis: Axis::X, backfill: false, lanes: false,
            },
            ..LayoutParams::DEFAULT.layout
        },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let item = |margin: Lu| LayoutParams {
        rules: BoxRules { size: px(Lu::px(30), Lu::px(10)), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new_symm(Anchor::Start), margin: Xy::new([Margin::px(margin).unwrap(); 2], [Margin::ZERO; 2]), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    let first = tree.add_node(&root, item(Lu::ZERO)).unwrap();
    tree.solve_layout(Xy::new(Lu::px(1000), Lu::px(1000))).unwrap();
    tree.update_node_params(&first, item(Lu::px(5))).unwrap();
    tree.solve_layout(Xy::new(Lu::px(1000), Lu::px(1000))).unwrap();
    assert_eq!(tree.layout(&first).unwrap().x, [Lu::px(5), Lu::px(35)]);
}
