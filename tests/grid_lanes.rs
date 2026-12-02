//! Grid lanes (masonry): each column is a lane; items in source order go to
//! the window of lanes that ends highest (the earliest on a tie) and keep
//! their own height. The grid is as tall as its tallest lane. Every frame is
//! also solved from scratch, with and without ordered frames.

use craft_layout::{Anchor, Axis, ChildId, ChildrenLayout, GridTracks, LayoutParams, LayoutTree, MainAxisCellSize, NodeId, Pos, Size, Track, Xy};

type Tree = LayoutTree<()>;

const WINDOW: Xy<f32> = Xy { x: 800.0, y: 600.0 };

fn solve(tree: &mut Tree) {
    tree.solve_layout(WINDOW).unwrap();
    assert!(tree.warnings().is_empty(), "unexpected warnings: {:?}", tree.warnings());
    for ordered in [false, true] {
        let mut fresh = tree.clone();
        fresh.set_ordered_frames(ordered).unwrap();
        fresh.invalidate();
        fresh.solve_layout(WINDOW).unwrap();
        assert_eq!(view(&fresh), view(tree), "ordered frames {ordered}");
    }
}

fn view(tree: &Tree) -> Vec<[u32; 4]> {
    let mut out = Vec::new();
    let mut next = vec![tree.root()];
    while let Some(node) = next.pop() {
        let r = tree.layout(&node).unwrap();
        out.push([r.x[0].to_bits(), r.x[1].to_bits(), r.y[0].to_bits(), r.y[1].to_bits()]);
        next.extend(tree.children(&node).unwrap().map(NodeId::from));
    }
    out
}

fn lanes(columns: MainAxisCellSize, width: f32, gap: f32) -> LayoutParams {
    LayoutParams {
        size: Xy::new(Size::Pixels(width), Size::FitContent),
        position: Xy::new(Pos::Start, Pos::Start),
        anchor: Xy::new(Anchor::Start, Anchor::Start),
        children_layout: ChildrenLayout::Grid { columns, spacing_x: gap, spacing_y: gap, main_axis: Axis::X, backfill: false, lanes: true },
        ..LayoutParams::DEFAULT
    }
}

fn item(height: f32, span: u16) -> LayoutParams {
    LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(height)), grid_span: Xy::new(span, 1), ..LayoutParams::DEFAULT }
}

fn build(grid: LayoutParams, items: &[(f32, u16)]) -> (Tree, ChildId, Vec<ChildId>) {
    let mut tree = Tree::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid).unwrap();
    let nodes = items.iter().map(|&(h, span)| tree.add_node(&g, item(h, span)).unwrap()).collect();
    (tree, g, nodes)
}

fn tops(tree: &Tree, nodes: &[ChildId]) -> Vec<(f32, f32)> {
    nodes.iter().map(|n| { let r = tree.layout(n).unwrap(); (r.x[0], r.y[0]) }).collect()
}

#[test]
fn items_stack_into_the_lane_that_ends_highest() {
    // Three 100-wide lanes, 10 gaps: lanes start at 0, 110, 220.
    let (mut tree, g, nodes) = build(lanes(MainAxisCellSize::Count(3), 320.0, 10.0), &[(50.0, 1), (20.0, 1), (30.0, 1), (10.0, 1), (40.0, 1)]);
    solve(&mut tree);
    assert_eq!(tops(&tree, &nodes), [(0.0, 0.0), (110.0, 0.0), (220.0, 0.0), (110.0, 30.0), (220.0, 40.0)]);
    assert_eq!(tree.layout(&nodes[0]).unwrap().x, [0.0, 100.0], "each item takes its lane's width");
    // Lanes end at 50, 40 + 10 = 50... tallest: 220-lane 30 + 10 + 40 = 80.
    assert_eq!(tree.layout(&g).unwrap().y, [0.0, 80.0]);
}

#[test]
fn a_spanning_item_takes_the_window_that_ends_highest() {
    let (mut tree, g, nodes) = build(lanes(MainAxisCellSize::Count(3), 300.0, 0.0), &[(100.0, 1), (10.0, 1), (30.0, 1), (5.0, 2)]);
    solve(&mut tree);
    assert_eq!(tops(&tree, &nodes)[3], (100.0, 30.0), "lanes 1 and 2 end at 30, lanes 0 and 1 at 100");
    assert_eq!(tree.layout(&nodes[3]).unwrap().x, [100.0, 300.0]);
    assert_eq!(tree.layout(&g).unwrap().y, [0.0, 100.0]);
}

#[test]
fn auto_fill_lanes_follow_the_width() {
    let (mut tree, g, nodes) = build(lanes(MainAxisCellSize::Width(100.0), 300.0, 0.0), &[(10.0, 1), (20.0, 1), (30.0, 1), (40.0, 1)]);
    solve(&mut tree);
    assert_eq!(tops(&tree, &nodes)[3], (0.0, 10.0), "three lanes; the fourth item goes under the shortest");
    tree.update_node_params(&g.into(), lanes(MainAxisCellSize::Width(100.0), 200.0, 0.0)).unwrap();
    solve(&mut tree);
    assert_eq!(tops(&tree, &nodes), [(0.0, 0.0), (100.0, 0.0), (0.0, 10.0), (100.0, 20.0)], "two lanes at 200 wide");
    assert_eq!(tree.layout(&g).unwrap().y, [0.0, 60.0]);
}

#[test]
fn edits_restack_the_later_items() {
    let (mut tree, g, nodes) = build(lanes(MainAxisCellSize::Count(2), 200.0, 0.0), &[(30.0, 1), (10.0, 1), (10.0, 1)]);
    solve(&mut tree);
    assert_eq!(tops(&tree, &nodes), [(0.0, 0.0), (100.0, 0.0), (100.0, 10.0)]);
    // The second item grows past the first: the third moves to the other lane.
    tree.update_node_params(&nodes[1].into(), item(40.0, 1)).unwrap();
    solve(&mut tree);
    assert_eq!(tops(&tree, &nodes), [(0.0, 0.0), (100.0, 0.0), (0.0, 30.0)]);
    assert_eq!(tree.layout(&g).unwrap().y, [0.0, 40.0]);
}

#[test]
fn a_template_grid_has_lanes_of_its_tracks() {
    // Lanes of 50 and 200: the second ends first, so the third item takes it
    // (a grid of rows would start a second row in the first track).
    let tracks = MainAxisCellSize::Tracks(GridTracks::new(&[Track::px(50.0), Track::fr(1.0)]).unwrap());
    let (mut tree, _, nodes) = build(lanes(tracks, 250.0, 0.0), &[(30.0, 1), (10.0, 1), (10.0, 1)]);
    solve(&mut tree);
    assert_eq!(tree.layout(&nodes[2]).unwrap(), Xy::new([50.0, 250.0], [10.0, 20.0]));
}

#[test]
fn turning_lanes_on_and_off_switches_between_lanes_and_rows() {
    let (mut tree, g, nodes) = build(lanes(MainAxisCellSize::Count(2), 200.0, 0.0), &[(30.0, 1), (10.0, 1), (10.0, 1)]);
    solve(&mut tree);
    assert_eq!(tops(&tree, &nodes)[2], (100.0, 10.0));
    let mut rows = lanes(MainAxisCellSize::Count(2), 200.0, 0.0);
    if let ChildrenLayout::Grid { lanes, .. } = &mut rows.children_layout { *lanes = false; }
    tree.update_node_params(&g.into(), rows).unwrap();
    solve(&mut tree);
    // Uniform 30-high rows: the third item is centered in the second, 30 to 60.
    assert_eq!(tree.layout(&nodes[2]).unwrap().y, [40.0, 50.0], "uniform rows: the third item is in the second row");
}


#[test]
fn a_growing_item_moves_clean_siblings_in_a_fixed_grid() {
    let mut grid = lanes(MainAxisCellSize::Count(2), 200.0, 0.0);
    grid.size.y = Size::Pixels(300.0);
    let (mut tree, _, nodes) = build(grid, &[(30.0, 1), (10.0, 1), (10.0, 1), (5.0, 1)]);
    solve(&mut tree);
    assert_eq!(tops(&tree, &nodes), [(0.0, 0.0), (100.0, 0.0), (100.0, 10.0), (100.0, 20.0)]);
    tree.update_node_params(&nodes[1].into(), item(40.0, 1)).unwrap();
    solve(&mut tree);
    assert_eq!(tops(&tree, &nodes), [(0.0, 0.0), (100.0, 0.0), (0.0, 30.0), (0.0, 40.0)]);
}

#[test]
fn items_with_children_stack_into_lanes_too() {
    // Placing an item that has children leaves the grid's siblings to place
    // them, then comes back: the lanes must carry over.
    let (mut tree, g, nodes) = build(lanes(MainAxisCellSize::Count(3), 320.0, 10.0), &[(50.0, 1), (20.0, 1), (30.0, 1), (10.0, 1), (40.0, 1)]);
    for (i, n) in nodes.iter().enumerate() {
        if i % 2 == 0 {
            let leaf = tree.add_node(n, LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(5.0)), ..LayoutParams::DEFAULT }).unwrap();
            let _ = leaf;
        }
    }
    solve(&mut tree);
    assert_eq!(tops(&tree, &nodes), [(0.0, 0.0), (110.0, 0.0), (220.0, 0.0), (110.0, 30.0), (220.0, 40.0)]);
    assert_eq!(tree.layout(&g).unwrap().y, [0.0, 80.0]);
}

/// Lanes over a template (`LAYOUT.md` §2.2, `Reads::chain`): each lane has
/// its track's width, so an item's width follows the lane it lands in, and
/// the lane follows the heights of the items before it.
fn template(tracks: &[Track], width: f32, gap: f32) -> LayoutParams {
    lanes(MainAxisCellSize::Tracks(GridTracks::new(tracks).unwrap()), width, gap)
}

/// As tall as it is wide: its height reads its lane.
fn square(span: u16) -> LayoutParams {
    LayoutParams { size: Xy::new(Size::Fill, Size::AspectRatio(1.0)), grid_span: Xy::new(span, 1), ..LayoutParams::DEFAULT }
}

fn rects(tree: &Tree, nodes: &[ChildId]) -> Vec<[f32; 4]> {
    nodes.iter().map(|n| { let r = tree.layout(n).unwrap(); [r.x[0], r.x[1], r.y[0], r.y[1]] }).collect()
}

#[test]
fn template_lanes_give_each_item_its_lanes_width() {
    // Lanes of 100 and 200 with a gap of 10: at 0 and 110.
    let (mut tree, g, nodes) = build(template(&[Track::px(100.0), Track::px(200.0)], 310.0, 10.0),
        &[(50.0, 1), (20.0, 1), (30.0, 1), (10.0, 1), (40.0, 1)]);
    solve(&mut tree);
    assert_eq!(rects(&tree, &nodes), [
        [0.0, 100.0, 0.0, 50.0],       // the first lane
        [110.0, 310.0, 0.0, 20.0],     // the second, still empty
        [110.0, 310.0, 30.0, 60.0],    // the second ends at 20, the first at 50
        [0.0, 100.0, 60.0, 70.0],      // the first ends at 50, the second at 60
        [110.0, 310.0, 70.0, 110.0],   // the second ends at 60, the first at 70
    ]);
    assert_eq!(tree.layout(&g).unwrap().y, [0.0, 110.0], "its tallest lane");
}

#[test]
fn an_items_height_follows_the_lane_its_predecessors_leave_it() {
    // Squares: 100 tall in the narrow lane, 200 in the wide one.
    let (mut tree, g, nodes) = build(template(&[Track::px(100.0), Track::px(200.0)], 300.0, 0.0), &[]);
    let squares: Vec<ChildId> = (0..5).map(|_| tree.add_node(&g, square(1)).unwrap()).collect();
    let _ = nodes;
    solve(&mut tree);
    assert_eq!(rects(&tree, &squares), [
        [0.0, 100.0, 0.0, 100.0],      // narrow
        [100.0, 300.0, 0.0, 200.0],    // wide
        [0.0, 100.0, 100.0, 200.0],    // narrow ends at 100, wide at 200
        [0.0, 100.0, 200.0, 300.0],    // a tie at 200: the earliest lane
        [100.0, 300.0, 200.0, 400.0],  // wide ends at 200, narrow at 300
    ]);
    assert_eq!(tree.layout(&g).unwrap().y, [0.0, 400.0]);
}

#[test]
fn template_lanes_share_fractions_and_span() {
    // 1fr and 2fr of 320 less a gap of 20: 100 and 200.
    let (mut tree, g, nodes) = build(template(&[Track::fr(1.0), Track::fr(2.0)], 320.0, 20.0), &[(30.0, 1), (10.0, 2), (25.0, 1), (5.0, 1)]);
    solve(&mut tree);
    assert_eq!(rects(&tree, &nodes), [
        [0.0, 100.0, 0.0, 30.0],
        [0.0, 320.0, 50.0, 60.0],      // both lanes, under the taller one and its gap
        [0.0, 100.0, 80.0, 105.0],     // a tie at 80: the earliest lane
        [120.0, 320.0, 80.0, 85.0],
    ]);
    assert_eq!(tree.layout(&g).unwrap().y, [0.0, 105.0]);
}

#[test]
fn edits_move_later_items_between_template_lanes() {
    let grid = template(&[Track::px(100.0), Track::px(200.0)], 300.0, 0.0);
    let (mut tree, g, nodes) = build(grid, &[(50.0, 1), (20.0, 1), (30.0, 1), (10.0, 1)]);
    let tail: Vec<ChildId> = (0..3).map(|_| tree.add_node(&g, square(1)).unwrap()).collect();
    solve(&mut tree);
    let before = rects(&tree, &tail);
    // The first item grows: everything after it is laned again.
    tree.update_node_params(&nodes[0], item(95.0, 1)).unwrap();
    solve(&mut tree);
    assert_ne!(rects(&tree, &tail), before);
    assert_eq!(tree.layout(&nodes[2]).unwrap().x, [100.0, 300.0], "the wide lane still ends first");
    // A margin counts down its lane like its height.
    let margin = craft_layout::Margin::px(40.0).unwrap();
    tree.update_node_params(&nodes[1], LayoutParams { margin: Xy::new([craft_layout::Margin::ZERO; 2], [margin, craft_layout::Margin::ZERO]), ..item(20.0, 1) }).unwrap();
    solve(&mut tree);
    assert_eq!(tree.layout(&nodes[2]).unwrap().y[0], 60.0, "under the second item and its margin");
    // A span, a removal, an insertion and the template itself.
    tree.update_node_params(&nodes[3], item(10.0, 2)).unwrap();
    solve(&mut tree);
    assert_eq!(tree.layout(&nodes[3]).unwrap().x, [0.0, 300.0]);
    tree.remove(&nodes[1]).unwrap();
    solve(&mut tree);
    let added = tree.add_node(&g, square(1)).unwrap();
    solve(&mut tree);
    let width = tree.layout(&added).unwrap();
    assert!(width.x[1] - width.x[0] == 100.0 || width.x[1] - width.x[0] == 200.0);
    tree.update_node_params(&g, template(&[Track::px(150.0), Track::px(50.0), Track::px(100.0)], 300.0, 0.0)).unwrap();
    solve(&mut tree);
    tree.update_node_params(&g, LayoutParams { size: Xy::new(Size::Pixels(450.0), Size::FitContent), ..template(&[Track::fr(1.0), Track::fr(2.0)], 450.0, 0.0) }).unwrap();
    solve(&mut tree);
    assert_eq!(tree.layout(&nodes[0]).unwrap().x, [0.0, 150.0]);
}

/// A subgrid in lanes: its lanes are the tracks of its parent's template it
/// spans, so its items take those widths and stack by their heights.
fn subgrid_in(parent_tracks: &[Track], width: f32, gap: f32, span: u16, items: &[(f32, u16)]) -> (Tree, ChildId, Vec<ChildId>) {
    let mut tree = Tree::new();
    let root = tree.root();
    let mut outer = template(parent_tracks, width, gap);
    outer.children_layout = match outer.children_layout {
        ChildrenLayout::Grid { columns, spacing_x, spacing_y, main_axis, backfill, .. } => ChildrenLayout::Grid { columns, spacing_x, spacing_y, main_axis, backfill, lanes: false },
        other => other,
    };
    let outer = tree.add_node(&root, outer).unwrap();
    // Something in the first column, so the subgrid starts in the second.
    let lead = tree.add_node(&outer, LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(10.0)), ..LayoutParams::DEFAULT }).unwrap();
    let _ = lead;
    let sub = tree.add_node(&outer, LayoutParams {
        size: Xy::new(Size::Fill, Size::FitContent),
        grid_span: Xy::new(span, 1),
        children_layout: ChildrenLayout::Grid { columns: MainAxisCellSize::Subgrid, spacing_x: 0.0, spacing_y: 5.0, main_axis: Axis::X, backfill: false, lanes: true },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let nodes = items.iter().map(|&(h, span)| tree.add_node(&sub, item(h, span)).unwrap()).collect();
    (tree, sub, nodes)
}

#[test]
fn a_subgrids_lanes_are_the_parents_tracks_it_spans() {
    // The parent: 100, 60, then two equal shares of the rest, 10 apart:
    // 500 - 30 - 160 = 310, 155 each. The subgrid spans the last three.
    let tracks = [Track::px(100.0), Track::px(60.0), Track::fr(1.0), Track::fr(1.0)];
    let (mut tree, sub, nodes) = subgrid_in(&tracks, 500.0, 10.0, 3, &[(40.0, 1), (20.0, 1), (30.0, 1), (25.0, 1), (10.0, 2)]);
    solve(&mut tree);
    let r = tree.layout(&sub).unwrap();
    assert_eq!((r.x[0], r.x[1]), (110.0, 500.0), "the subgrid over the parent's last three tracks");
    // Lanes at 110 (60 wide), 180 and 345 (155 wide), items 5 apart down a lane.
    // 40 → lane 0; 20 → lane 1; 30 → lane 2; 25 → lane 1 (ends at 20), at 25;
    // the one spanning two takes the window that ends highest: lanes 1 and 2
    // end at 50 and 30, lanes 0 and 1 at 40 and 50: equal, so the earlier.
    assert_eq!(rects(&tree, &nodes), [
        [110.0, 170.0, 0.0, 40.0],
        [180.0, 335.0, 0.0, 20.0],
        [345.0, 500.0, 0.0, 30.0],
        [180.0, 335.0, 25.0, 50.0],
        [110.0, 335.0, 55.0, 65.0],
    ]);
    assert_eq!(r.y[1] - r.y[0], 65.0, "as tall as its tallest lane");
    // An earlier item growing moves the later ones to other lanes, and
    // their widths with them.
    tree.update_node_params(&nodes[1], item(70.0, 1)).unwrap();
    solve(&mut tree);
    assert_eq!(rects(&tree, &nodes)[3], [345.0, 500.0, 35.0, 60.0], "the fourth goes to the third lane now");
}

#[test]
fn a_subgrid_follows_its_lane_when_only_its_window_changes() {
    // Lanes 50, 100 and 50 wide. A subgrid spanning two is 150 wide in
    // either window, but its first column is 100 wide over the last two
    // lanes and 50 over the first two.
    let mut tree = Tree::new();
    let root = tree.root();
    let outer = tree.add_node(&root, template(&[Track::px(50.0), Track::px(100.0), Track::px(50.0)], 200.0, 0.0)).unwrap();
    let heights = [40.0, 10.0, 30.0];
    let items: Vec<ChildId> = heights.iter().map(|&h| tree.add_node(&outer, item(h, 1)).unwrap()).collect();
    let sub = tree.add_node(&outer, LayoutParams {
        size: Xy::new(Size::Fill, Size::Pixels(20.0)),
        grid_span: Xy::new(2, 1),
        children_layout: ChildrenLayout::Grid { columns: MainAxisCellSize::Subgrid, spacing_x: 0.0, spacing_y: 0.0, main_axis: Axis::X, backfill: false, lanes: false },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let first = tree.add_node(&sub, LayoutParams { size: Xy::new(Size::Fill, Size::Fill), ..LayoutParams::DEFAULT }).unwrap();
    solve(&mut tree);
    // The windows end at 40 (lanes 0 and 1) and at 30 (lanes 1 and 2).
    assert_eq!(rects(&tree, &[sub, first]), [[50.0, 200.0, 30.0, 50.0], [50.0, 150.0, 30.0, 50.0]]);
    // The first item shrinks: the first window ends at 10 now. The subgrid
    // moves there, as wide as before, and its first column is the 50 lane.
    tree.update_node_params(&items[0], item(5.0, 1)).unwrap();
    solve(&mut tree);
    assert_eq!(rects(&tree, &[sub, first]), [[0.0, 150.0, 10.0, 30.0], [0.0, 50.0, 10.0, 30.0]]);
}

#[test]
fn content_sized_lanes_fit_every_item() {
    // Lanes of `auto`, 50 and `auto` in a grid as wide as its content. An
    // item's lane depends on the items before it, so each lane that reads
    // its items is as wide as the widest item that could land in it: 80.
    let mut grid = template(&[Track::auto(), Track::px(50.0), Track::auto()], 0.0, 0.0);
    grid.size = Xy::new(Size::FitContent, Size::FitContent);
    let mut tree = Tree::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid).unwrap();
    let sized = |width: Size| LayoutParams { size: Xy::new(width, Size::Pixels(10.0)), ..LayoutParams::DEFAULT };
    let nodes: Vec<ChildId> = [Size::Pixels(80.0), Size::Pixels(40.0), Size::Fill, Size::Pixels(30.0)]
        .into_iter().map(|width| tree.add_node(&g, sized(width)).unwrap()).collect();
    solve(&mut tree);
    let r = tree.layout(&g).unwrap();
    assert_eq!(r.x[1] - r.x[0], 210.0, "80 + 50 + 80");
    let x0 = r.x[0];
    let spans: Vec<[f32; 3]> = nodes.iter().map(|n| { let r = tree.layout(n).unwrap(); [r.x[0] - x0, r.x[1] - x0, r.y[0]] }).collect();
    // One per lane, then the fourth under the first; each centered in its
    // lane, and the one that fills as wide as the last lane.
    assert_eq!(spans, [[0.0, 80.0, 0.0], [85.0, 125.0, 0.0], [130.0, 210.0, 0.0], [25.0, 55.0, 10.0]]);
    // The widest item narrows: every content lane follows, wherever it is.
    tree.update_node_params(&nodes[0], sized(Size::Pixels(60.0))).unwrap();
    solve(&mut tree);
    let r = tree.layout(&g).unwrap();
    assert_eq!(r.x[1] - r.x[0], 170.0, "60 + 50 + 60");
    let last = tree.layout(&nodes[2]).unwrap();
    assert_eq!([last.x[0] - r.x[0], last.x[1] - r.x[0]], [110.0, 170.0]);
}
