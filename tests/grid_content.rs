//! Content-sized grid tracks (`Track::auto`, `min_content`, `max_content`,
//! `fit_content`, `between`): tracks that read the items placed in them.

use craft_layout::*;

fn px(w: f32, h: f32) -> Xy<Size> { Xy::new(Size::Pixels(w), Size::Pixels(h)) }

/// A grid `width` wide (or sized by its content) with `columns`, holding
/// one item per size in `items`, in order; the items' rectangles and the
/// grid's.
fn grid(width: Option<f32>, columns: &[Track], rows: Option<&[Track]>, items: &[Xy<Size>]) -> (XyRect, Vec<XyRect>) {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        size: Xy::new(width.map_or(Size::FitContent, Size::Pixels), Size::FitContent),
        position: Xy::new_symm(Pos::Start),
        anchor: Xy::new_symm(Anchor::Start),
        children_layout: ChildrenLayout::Grid {
            columns: GridTemplate::list(columns).unwrap().columns(),
            spacing_x: 0.0,
            spacing_y: 0.0,
            main_axis: Axis::X,
            backfill: false,
            lanes: false,
        },
        grid_rows: rows.map(|rows| GridTracks::new(rows).unwrap()),
        ..LayoutParams::DEFAULT
    }).unwrap();
    // Items at their cells' start.
    let item = |size| LayoutParams { size, position: Xy::new_symm(Pos::Start), anchor: Xy::new_symm(Anchor::Start), ..LayoutParams::DEFAULT };
    let nodes: Vec<_> = items.iter().map(|&size| tree.add_node(&root, item(size)).unwrap()).collect();
    tree.solve_layout(Xy::new(1000.0, 1000.0)).unwrap();
    let rects: Vec<XyRect> = nodes.iter().map(|n| tree.layout(n).unwrap()).collect();
    (tree.layout(&root).unwrap(), rects)
}

#[test]
fn auto_columns_fit_their_items_then_share_the_rest() {
    // Items of 50 and 30: the tracks take them, then 220 left stretches both by 110.
    let (_, items) = grid(Some(300.0), &[Track::auto(), Track::auto()], None, &[px(50.0, 10.0), px(30.0, 10.0)]);
    assert_eq!(items[0].x, [0.0, 50.0]);
    assert_eq!(items[1].x, [160.0, 190.0], "the second track starts after the first's 160");
    // Sized by its content: the tracks at their items.
    let (own, items) = grid(None, &[Track::auto(), Track::auto()], None, &[px(50.0, 10.0), px(30.0, 10.0)]);
    assert_eq!(own.x, [0.0, 80.0]);
    assert_eq!(items[1].x, [50.0, 80.0]);
}

#[test]
fn stretched_items_take_their_auto_tracks() {
    let fill = Xy::new(Size::Fill, Size::Pixels(10.0));
    // A Fill item contributes nothing: the 50 item's track is 50 plus half of 250.
    let (_, items) = grid(Some(300.0), &[Track::auto(), Track::auto()], None, &[px(50.0, 10.0), fill]);
    assert_eq!(items[0].x, [0.0, 50.0]);
    assert_eq!(items[1].x, [175.0, 300.0]);
}

#[test]
fn fixed_flexible_and_content_tracks_together() {
    // 300: a 40 track, an auto track holding 70, and an fr track for the rest.
    let (_, items) = grid(Some(300.0), &[Track::px(40.0), Track::auto(), Track::fr(1.0)],
        None, &[px(10.0, 10.0), px(70.0, 10.0), Xy::new(Size::Fill, Size::Pixels(10.0))]);
    assert_eq!(items[1].x, [40.0, 110.0], "the auto track grows to its item before the fr track shares");
    assert_eq!(items[2].x, [110.0, 300.0]);
    // fit-content caps at its limit; min- and max-content take their items.
    let (_, items) = grid(Some(400.0), &[Track::fit_content(40.0), Track::max_content(), Track::fr(1.0)],
        None, &[px(60.0, 10.0), px(25.0, 10.0), Xy::new(Size::Fill, Size::Pixels(10.0))]);
    // The fit-content track's floor is its item's 60 (its minimum
    // contribution), above its 40 limit.
    assert_eq!(items[1].x, [60.0, 85.0]);
    assert_eq!(items[2].x, [85.0, 400.0]);
}

#[test]
fn content_rows_size_by_their_items() {
    // Two rows from a template: auto rows take their items' heights.
    let (own, items) = grid(None, &[Track::px(20.0), Track::px(20.0)], Some(&[Track::auto(), Track::auto()]),
        &[px(10.0, 15.0), px(10.0, 40.0), px(10.0, 25.0), px(10.0, 5.0)]);
    assert_eq!(items[2].y, [40.0, 65.0], "the second row starts after the first row's tallest item");
    assert_eq!(own.y, [0.0, 65.0]);
}

#[test]
fn content_tracks_follow_edits() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        size: Xy::new(Size::Pixels(200.0), Size::FitContent),
        position: Xy::new_symm(Pos::Start),
        anchor: Xy::new_symm(Anchor::Start),
        children_layout: ChildrenLayout::Grid {
            columns: GridTemplate::list(&[Track::max_content(), Track::fr(1.0)]).unwrap().columns(),
            spacing_x: 0.0, spacing_y: 0.0, main_axis: Axis::X, backfill: false, lanes: false,
        },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let first = tree.add_node(&root, LayoutParams { size: px(30.0, 10.0), ..LayoutParams::DEFAULT }).unwrap();
    let second = tree.add_node(&root, LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(10.0)), ..LayoutParams::DEFAULT }).unwrap();
    tree.solve_layout(Xy::new(1000.0, 1000.0)).unwrap();
    assert_eq!(tree.layout(&second).unwrap().x, [30.0, 200.0]);
    // Widen the first item: its track follows, and the fr track shrinks.
    tree.update_node_params(&first, LayoutParams { size: px(90.0, 10.0), ..LayoutParams::DEFAULT }).unwrap();
    tree.solve_layout(Xy::new(1000.0, 1000.0)).unwrap();
    assert_eq!(tree.layout(&second).unwrap().x, [90.0, 200.0]);
    // A fresh solve agrees.
    let mut fresh = tree.clone();
    fresh.invalidate();
    fresh.solve_layout(Xy::new(1000.0, 1000.0)).unwrap();
    let root = fresh.root();
    let last = fresh.children(&root).unwrap().map(NodeId::from).last().unwrap();
    assert_eq!(fresh.layout(&last).unwrap().x, [90.0, 200.0]);
}

#[test]
fn an_items_margins_count_toward_its_track() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        size: Xy::new(Size::Pixels(200.0), Size::FitContent),
        position: Xy::new_symm(Pos::Start),
        anchor: Xy::new_symm(Anchor::Start),
        children_layout: ChildrenLayout::Grid {
            columns: GridTemplate::list(&[Track::max_content(), Track::fr(1.0)]).unwrap().columns(),
            spacing_x: 0.0, spacing_y: 0.0, main_axis: Axis::X, backfill: false, lanes: false,
        },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let item = |margin: f32| LayoutParams {
        size: px(30.0, 10.0),
        margin: Xy::new([Margin::px(margin).unwrap(); 2], [Margin::ZERO; 2]),
        ..LayoutParams::DEFAULT
    };
    let first = tree.add_node(&root, item(0.0)).unwrap();
    let second = tree.add_node(&root, LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(10.0)), ..LayoutParams::DEFAULT }).unwrap();
    tree.solve_layout(Xy::new(1000.0, 1000.0)).unwrap();
    assert_eq!(tree.layout(&second).unwrap().x, [30.0, 200.0]);
    tree.update_node_params(&first, item(5.0)).unwrap();
    tree.solve_layout(Xy::new(1000.0, 1000.0)).unwrap();
    let mut fresh = tree.clone();
    fresh.invalidate();
    fresh.solve_layout(Xy::new(1000.0, 1000.0)).unwrap();
    let froot = fresh.root();
    let fresh_rects: Vec<XyRect> = fresh.children(&froot).unwrap().map(NodeId::from).map(|n| fresh.layout(&n).unwrap()).collect();
    assert_eq!(fresh_rects, [tree.layout(&first).unwrap(), tree.layout(&second).unwrap()], "incremental agrees with a fresh solve");
    assert_eq!(tree.layout(&first).unwrap().x, [5.0, 35.0]);
    assert_eq!(tree.layout(&second).unwrap().x, [40.0, 200.0], "the track holds the item and its margins");
}

#[test]
fn a_margin_edit_moves_its_item_in_a_fixed_template() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        size: Xy::new(Size::Pixels(200.0), Size::FitContent),
        children_layout: ChildrenLayout::Grid {
            columns: GridTemplate::list(&[Track::px(50.0), Track::fr(1.0)]).unwrap().columns(),
            spacing_x: 0.0, spacing_y: 0.0, main_axis: Axis::X, backfill: false, lanes: false,
        },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let item = |margin: f32| LayoutParams {
        size: px(30.0, 10.0),
        position: Xy::new_symm(Pos::Start),
        anchor: Xy::new_symm(Anchor::Start),
        margin: Xy::new([Margin::px(margin).unwrap(); 2], [Margin::ZERO; 2]),
        ..LayoutParams::DEFAULT
    };
    let first = tree.add_node(&root, item(0.0)).unwrap();
    tree.solve_layout(Xy::new(1000.0, 1000.0)).unwrap();
    tree.update_node_params(&first, item(5.0)).unwrap();
    tree.solve_layout(Xy::new(1000.0, 1000.0)).unwrap();
    assert_eq!(tree.layout(&first).unwrap().x, [5.0, 35.0]);
}
