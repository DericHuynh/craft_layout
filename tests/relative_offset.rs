//! Relative offsets (`LayoutParams::offset`, CSS's `position: relative`):
//! a moved node takes its descendants along and nothing else follows. Every
//! scenario also re-solves from scratch, with and without ordered frames,
//! and compares the exact bits, so the incremental, batch and ordered paths
//! agree.
use craft_layout::Lu;

use craft_layout::{
    measure_monospace_text, Arrange, Axis, ChildId, ChildrenLayout, LayoutParams, LayoutTree, NodeId, Size, Xy,
};

type Tree = LayoutTree<&'static str>;

const WINDOW: Xy<Lu> = Xy { x: Lu::px(800), y: Lu::px(600) };

fn solve(tree: &mut Tree) {
    tree.solve_layout_with_measure(WINDOW, measure_monospace_text).unwrap();
    assert!(tree.warnings().is_empty(), "unexpected warnings: {:?}", tree.warnings());
    for ordered in [false, true] {
        let mut fresh = tree.clone();
        fresh.set_ordered_frames(ordered).unwrap();
        fresh.invalidate();
        fresh.solve_layout_with_measure(WINDOW, measure_monospace_text).unwrap();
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

/// Where `node` starts, from the start of `frame`.
fn at(tree: &Tree, frame: &ChildId, node: &ChildId) -> [Lu; 2] {
    let (r, f) = (tree.layout(node).unwrap(), tree.layout(frame).unwrap());
    [r.x[0] - f.x[0], r.y[0] - f.y[0]]
}

fn sized(width: i32, height: i32) -> LayoutParams {
    LayoutParams { size: Xy::new(Size::Pixels(Lu::px(width)), Size::Pixels(Lu::px(height))), ..LayoutParams::DEFAULT }
}

fn row() -> LayoutParams {
    LayoutParams {
        size: Xy::new(Size::FitContent, Size::FitContent),
        children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None },
        ..LayoutParams::DEFAULT
    }
}

#[test]
fn an_offset_moves_the_node_and_its_descendants_only() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row()).unwrap();
    let a = tree.add_node(&bar, sized(20, 10)).unwrap();
    let b = tree.add_node(&bar, LayoutParams { offset: Xy::new(Lu::px(5), Lu::px(-3)), ..row() }).unwrap();
    let inner = tree.add_node(&b, sized(30, 10)).unwrap();
    let c = tree.add_node(&bar, sized(20, 10)).unwrap();
    solve(&mut tree);
    // `b` and its child move; its siblings and the row keep their places.
    assert_eq!(at(&tree, &bar, &a), [Lu::ZERO, Lu::ZERO]);
    assert_eq!(at(&tree, &bar, &b), [Lu::px(25), Lu::px(-3)]);
    assert_eq!(at(&tree, &bar, &inner), [Lu::px(25), Lu::px(-3)]);
    assert_eq!(at(&tree, &bar, &c), [Lu::px(50), Lu::ZERO]);
    let r = tree.layout(&bar).unwrap();
    assert_eq!(r.x[1] - r.x[0], Lu::px(70));

    // An edit of the offset alone moves it again; nothing is resized.
    tree.update_node_params(&b, LayoutParams { offset: Xy::new(Lu::ZERO, Lu::px(4)), ..row() }).unwrap();
    solve(&mut tree);
    assert_eq!(at(&tree, &bar, &b), [Lu::px(20), Lu::px(4)]);
    assert_eq!(at(&tree, &bar, &inner), [Lu::px(20), Lu::px(4)]);
    assert_eq!(at(&tree, &bar, &c), [Lu::px(50), Lu::ZERO]);
}

#[test]
fn a_moved_leaf_leaves_the_packed_paths() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row()).unwrap();
    let leaves: Vec<ChildId> = (0..40).map(|_| tree.add_node(&bar, sized(10, 10)).unwrap()).collect();
    solve(&mut tree);
    assert_eq!(at(&tree, &bar, &leaves[7]), [Lu::px(70), Lu::ZERO]);
    // One leaf of a long uniform run moves; the rest stay packed.
    tree.update_node_params(&leaves[7], LayoutParams { offset: Xy::new(Lu::px(2), Lu::px(2)), ..sized(10, 10) }).unwrap();
    solve(&mut tree);
    assert_eq!(at(&tree, &bar, &leaves[7]), [Lu::px(72), Lu::px(2)]);
    assert_eq!(at(&tree, &bar, &leaves[8]), [Lu::px(80), Lu::ZERO]);
}
