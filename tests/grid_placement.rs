//! Explicit grid placement (`LayoutParams::grid_start`): items with both
//! start lines set take their cells first, as CSS places them, and the
//! auto-placed siblings fill the free cells around them in source order.
//! Every frame is also solved from scratch, with and without ordered frames.

use craft_layout::{BoxRules, ChildrenParams, ItemParams};
use craft_layout::{Anchor, Axis, ChildId, ChildrenLayout, LayoutParams, LayoutTree, MainAxisCellSize, NodeId, Pos, Size, Xy};
use craft_layout::Lu;

type Tree = LayoutTree<()>;

const WINDOW: Xy<Lu> = Xy { x: Lu::px(800), y: Lu::px(600) };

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

fn view(tree: &Tree) -> Vec<[i64; 4]> {
    let mut out = Vec::new();
    let mut next = vec![tree.root()];
    while let Some(node) = next.pop() {
        let r = tree.layout(&node).unwrap();
        out.push([r.x[0].units(), r.x[1].units(), r.y[0].units(), r.y[1].units()]);
        next.extend(tree.children(&node).unwrap().map(NodeId::from));
    }
    out
}

/// A 300×? grid of three 100-wide columns and 10-high rows, no gaps.
fn grid(backfill: bool) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(300)), Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Grid { columns: MainAxisCellSize::Count(3), spacing_x: Lu::ZERO, spacing_y: Lu::ZERO, main_axis: Axis::X, backfill, lanes: false }, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: Xy::new(Pos::Start, Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }
}

fn item(start: (u16, u16), span: (u16, u16)) -> LayoutParams {
    LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Fill), ..LayoutParams::DEFAULT.rules }, item: ItemParams { grid_span: Xy::new(span.0, span.1), grid_start: Xy::new(start.0, start.1), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT }
}

const AUTO: (u16, u16) = (0, 0);

fn build(backfill: bool, items: &[((u16, u16), (u16, u16))]) -> (Tree, ChildId, Vec<ChildId>) {
    let mut tree = Tree::new();
    let root = tree.root();
    let g = tree.add_node(&root, grid(backfill)).unwrap();
    let nodes = items.iter().map(|&(start, span)| {
        let mut p = item(start, span);
        p.rules.size.y = Size::Pixels(Lu::px(10) * Lu::px(span.1 as i32));
        tree.add_node(&g, p).unwrap()
    }).collect();
    (tree, g, nodes)
}

/// Each node's (column, row): columns are 100 wide, rows 10 high.
fn lattice(tree: &Tree, nodes: &[ChildId]) -> Vec<(u32, u32)> {
    nodes.iter().map(|n| { let r = tree.layout(n).unwrap(); ((r.x[0].units() / Lu::px(100).units()) as u32, (r.y[0].units() / Lu::px(10).units()) as u32) }).collect()
}

#[test]
fn explicit_items_go_first_and_auto_items_fill_around_them() {
    // The explicit item is last in source order but takes column 2, row 1 first.
    let (mut tree, _, nodes) = build(false, &[(AUTO, (1, 1)), (AUTO, (1, 1)), (AUTO, (1, 1)), ((2, 1), (1, 1))]);
    solve(&mut tree);
    assert_eq!(lattice(&tree, &nodes), [(0, 0), (2, 0), (0, 1), (1, 0)]);
}

#[test]
fn auto_items_skip_an_explicit_block_and_rows_grow_to_cover_it() {
    // An explicit 2×2 block at column 1, row 2: the auto items flow past it.
    let (mut tree, g, nodes) = build(false, &[((1, 2), (2, 2)), (AUTO, (1, 1)), (AUTO, (1, 1)), (AUTO, (1, 1)), (AUTO, (1, 1)), (AUTO, (1, 1))]);
    solve(&mut tree);
    assert_eq!(lattice(&tree, &nodes), [(0, 1), (0, 0), (1, 0), (2, 0), (2, 1), (2, 2)]);
    assert_eq!(tree.layout(&g).unwrap().y, [Lu::ZERO, Lu::px(30)], "three rows: the block reaches row 3");
}

#[test]
fn a_far_explicit_row_makes_the_rows_in_between() {
    let (mut tree, g, nodes) = build(false, &[(AUTO, (1, 1)), ((3, 5), (1, 1))]);
    solve(&mut tree);
    assert_eq!(lattice(&tree, &nodes), [(0, 0), (2, 4)]);
    assert_eq!(tree.layout(&g).unwrap().y, [Lu::ZERO, Lu::px(50)]);
}

#[test]
fn columns_and_spans_clamp_into_the_grid() {
    // Column 9 of 3 moves to the last column; a span of 3 from column 2 moves
    // back to column 1 so all three fit; a span of 5 clamps to the 3 columns.
    let (mut tree, _, nodes) = build(false, &[((9, 1), (1, 1)), ((2, 2), (3, 1)), ((3, 3), (5, 1))]);
    solve(&mut tree);
    assert_eq!(lattice(&tree, &nodes), [(2, 0), (0, 1), (0, 2)]);
    assert_eq!(tree.layout(&nodes[1]).unwrap().x, [Lu::ZERO, Lu::px(300)], "the span keeps its size");
    assert_eq!(tree.layout(&nodes[2]).unwrap().x, [Lu::ZERO, Lu::px(300)]);
}

#[test]
fn explicit_items_may_overlap_and_dense_packing_backfills_around_them() {
    let (mut tree, _, nodes) = build(true, &[((1, 1), (2, 1)), ((2, 1), (1, 1)), (AUTO, (2, 1)), (AUTO, (1, 1))]);
    solve(&mut tree);
    // Both explicit items take their cells (overlapping in column 1); the wide
    // auto item goes to row 1, and dense packing puts the last one back in row 0.
    assert_eq!(lattice(&tree, &nodes), [(0, 0), (1, 0), (0, 1), (2, 0)]);
}

/// A start line on one axis alone locks the item to it, and it is
/// auto-placed along the other (`LayoutParams::grid_start`; CSS Grid §8.5
/// step 4, an item with a definite column position): column line 3 is
/// column 2, in the cursor's row.
#[test]
fn one_start_line_alone_locks_its_axis() {
    let (mut tree, _, nodes) = build(false, &[(AUTO, (1, 1)), ((3, 0), (1, 1))]);
    solve(&mut tree);
    assert_eq!(lattice(&tree, &nodes), [(0, 0), (2, 0)]);
}

#[test]
fn editing_a_start_line_moves_the_item() {
    let (mut tree, _, nodes) = build(false, &[(AUTO, (1, 1)), (AUTO, (1, 1))]);
    solve(&mut tree);
    assert_eq!(lattice(&tree, &nodes), [(0, 0), (1, 0)]);
    tree.update_node_params(&nodes[1].into(), LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules }, item: ItemParams { grid_start: Xy::new(3, 2), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT }).unwrap();
    solve(&mut tree);
    assert_eq!(lattice(&tree, &nodes), [(0, 0), (2, 1)]);
    tree.update_node_params(&nodes[1].into(), LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    solve(&mut tree);
    assert_eq!(lattice(&tree, &nodes), [(0, 0), (1, 0)], "and back to auto");
}
