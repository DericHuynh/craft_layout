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
fn a_template_grid_lays_out_rows() {
    let tracks = MainAxisCellSize::Tracks(GridTracks::new(&[Track::px(50.0), Track::fr(1.0)]).unwrap());
    let (mut tree, _, nodes) = build(lanes(tracks, 250.0, 0.0), &[(30.0, 1), (10.0, 1), (10.0, 1)]);
    solve(&mut tree);
    assert_eq!(tree.layout(&nodes[2]).unwrap().x, [0.0, 50.0], "the third item starts the second row, in the first track");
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
