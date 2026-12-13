//! A contour-spaced sequence's size reads where its children sit across
//! (`geometry::contour_saving`: only children at the start across save
//! space), so an edit of a child's cross position sizes the sequence again.
//! Found by the edit-seeding read sets (`docs/history/LAYOUT.md`): `position` is read by
//! sizing only there.
//!
//! ```sh
//! cargo test --release --test contour_edits
//! ```
use craft_layout::*;

const WINDOW: Xy<Lu> = Xy { x: Lu::px(640), y: Lu::px(400) };

fn build(contour: bool, second: Pos) -> (LayoutTree, Vec<NodeId>) {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::Fill), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    // A content-sized row: a big circle, then two small ones that nestle
    // into its curve.
    let row: NodeId = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::Pixels(Lu::px(100))), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::px(10), lines: None }, contour_spacing: contour, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap().into();
    let mut nodes = vec![root, row.clone()];
    for (i, d) in [Lu::px(80), Lu::px(20), Lu::px(20)].into_iter().enumerate() {
        let position = if i == 1 { Xy::new(Pos::Start, second) } else { Xy::new_symm(Pos::Start) };
        nodes.push(tree.add_node(&row, circle(d, position)).unwrap().into());
    }
    (tree, nodes)
}

fn circle(d: Lu, position: Xy<Pos>) -> LayoutParams {
    LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(d), Size::Pixels(d)), ..LayoutParams::DEFAULT.rules }, item: ItemParams { position, anchor: Xy::new(Anchor::Start, Anchor::Start), ..LayoutParams::DEFAULT.item }, node: NodeParams { outline: Outline::Capsule, ..LayoutParams::DEFAULT.node }, ..LayoutParams::DEFAULT }
}

fn frame(tree: &mut LayoutTree, nodes: &[NodeId]) -> Vec<[[i64; 2]; 2]> {
    tree.solve_layout(WINDOW).unwrap();
    nodes.iter().map(|node| { let r = tree.layout(node).unwrap(); [r.x.map(Lu::units), r.y.map(Lu::units)] }).collect()
}

fn width(tree: &mut LayoutTree, nodes: &[NodeId]) -> Lu {
    tree.solve_layout(WINDOW).unwrap();
    let r = tree.layout(&nodes[1]).unwrap();
    r.x[1] - r.x[0]
}

#[test]
fn moving_a_child_across_sizes_a_contour_spaced_sequence_again() {
    // The scene saves space: ellipses nest closer than their boxes.
    let (mut boxed, boxed_nodes) = build(false, Pos::Start);
    let (mut spaced, spaced_nodes) = build(true, Pos::Start);
    let (s, b) = (width(&mut spaced, &spaced_nodes), width(&mut boxed, &boxed_nodes));
    assert!(s < b, "contour spacing saves space here: {s} against {b}");
    // Off the start across, the middle child saves nothing.
    let (mut tree, nodes) = build(true, Pos::Start);
    frame(&mut tree, &nodes);
    let moved = circle(Lu::px(20), Xy::new(Pos::Start, Pos::Center));
    tree.update_node_params(&nodes[3], moved).unwrap();
    let (mut fresh, fresh_nodes) = build(true, Pos::Center);
    assert_eq!(frame(&mut tree, &nodes), frame(&mut fresh, &fresh_nodes), "after the edit, as a fresh tree");
    // And back.
    let back = circle(Lu::px(20), Xy::new_symm(Pos::Start));
    tree.update_node_params(&nodes[3], back).unwrap();
    let (mut fresh, fresh_nodes) = build(true, Pos::Start);
    assert_eq!(frame(&mut tree, &nodes), frame(&mut fresh, &fresh_nodes), "undone, as a fresh tree");
}

/// A scroll container has no automatic minimum floor (CSS: its automatic
/// minimum is 0), so toggling only `scrolls` on a node whose minimum is
/// already automatic changes its Final: an item wider than a shrinking
/// row's space keeps its content width until it scrolls.
#[test]
fn toggling_scroll_alone_sizes_a_node_again() {
    let build = |scrolls: bool| {
        let mut tree: LayoutTree = LayoutTree::new();
        let root = tree.root();
        tree.update_node_params(&root, LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::Fill), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
        let row: NodeId = tree.add_node(&root, LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(100)), Size::Pixels(Lu::px(50))), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
            ..LayoutParams::DEFAULT
        }).unwrap().into();
        let item: NodeId = tree.add_node(&row, LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Fill, Size::Fill), min: Xy::new_symm(Some(Size::Automatic)), scrolls: Xy::new(scrolls, false), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
            ..LayoutParams::DEFAULT
        }).unwrap().into();
        let wide: NodeId = tree.add_node(&item, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(300)), Size::Pixels(Lu::px(20))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap().into();
        (tree, vec![root, row, item, wide])
    };
    let (mut tree, nodes) = build(false);
    let before = frame(&mut tree, &nodes);
    let (mut scrolled, scrolled_nodes) = build(true);
    let fresh = frame(&mut scrolled, &scrolled_nodes);
    assert_ne!(before, fresh, "scrolling changes the item's size here");
    let mut edited = *tree.params(&nodes[2]).unwrap();
    edited.rules.scrolls = Xy::new(true, false);
    tree.update_node_params(&nodes[2], edited).unwrap();
    assert_eq!(frame(&mut tree, &nodes), fresh, "after turning scrolling on, as a fresh tree");
    edited.rules.scrolls = Xy::new(false, false);
    tree.update_node_params(&nodes[2], edited).unwrap();
    assert_eq!(frame(&mut tree, &nodes), before, "after turning it off again");
}
