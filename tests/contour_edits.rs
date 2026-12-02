//! A contour-spaced sequence's size reads where its children sit across
//! (`geometry::contour_saving`: only children at the start across save
//! space), so an edit of a child's cross position sizes the sequence again.
//! Found by the edit-seeding read sets (`LAYOUT.md`): `position` is read by
//! sizing only there.
//!
//! ```sh
//! cargo test --release --test contour_edits
//! ```
use craft_layout::*;

const WINDOW: Xy<f32> = Xy { x: 640.0, y: 400.0 };

fn build(contour: bool, second: Pos) -> (LayoutTree, Vec<NodeId>) {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams { size: Xy::new_symm(Size::Fill), ..LayoutParams::DEFAULT }).unwrap();
    // A content-sized row: a big circle, then two small ones that nestle
    // into its curve.
    let row: NodeId = tree.add_node(&root, LayoutParams {
        size: Xy::new(Size::FitContent, Size::Pixels(100.0)),
        children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: 10.0, lines: None },
        contour_spacing: contour,
        ..LayoutParams::DEFAULT
    }).unwrap().into();
    let mut nodes = vec![root, row.clone()];
    for (i, d) in [80.0f32, 20.0, 20.0].into_iter().enumerate() {
        let position = if i == 1 { Xy::new(Pos::Start, second) } else { Xy::new_symm(Pos::Start) };
        nodes.push(tree.add_node(&row, circle(d, position)).unwrap().into());
    }
    (tree, nodes)
}

fn circle(d: f32, position: Xy<Pos>) -> LayoutParams {
    LayoutParams { size: Xy::new(Size::Pixels(d), Size::Pixels(d)), position, anchor: Xy::new(Anchor::Start, Anchor::Start), outline: Outline::Capsule, ..LayoutParams::DEFAULT }
}

fn frame(tree: &mut LayoutTree, nodes: &[NodeId]) -> Vec<[[u32; 2]; 2]> {
    tree.solve_layout(WINDOW).unwrap();
    nodes.iter().map(|node| { let r = tree.layout(node).unwrap(); [r.x.map(f32::to_bits), r.y.map(f32::to_bits)] }).collect()
}

fn width(tree: &mut LayoutTree, nodes: &[NodeId]) -> f32 {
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
    let moved = circle(20.0, Xy::new(Pos::Start, Pos::Center));
    tree.update_node_params(&nodes[3], moved).unwrap();
    let (mut fresh, fresh_nodes) = build(true, Pos::Center);
    assert_eq!(frame(&mut tree, &nodes), frame(&mut fresh, &fresh_nodes), "after the edit, as a fresh tree");
    // And back.
    let back = circle(20.0, Xy::new_symm(Pos::Start));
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
        tree.update_node_params(&root, LayoutParams { size: Xy::new_symm(Size::Fill), ..LayoutParams::DEFAULT }).unwrap();
        let row: NodeId = tree.add_node(&root, LayoutParams {
            size: Xy::new(Size::Pixels(100.0), Size::Pixels(50.0)),
            children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: 0.0, lines: None },
            ..LayoutParams::DEFAULT
        }).unwrap().into();
        let item: NodeId = tree.add_node(&row, LayoutParams {
            size: Xy::new(Size::Fill, Size::Fill),
            min_size: Xy::new_symm(Some(Size::Automatic)),
            scrolls: Xy::new(scrolls, false),
            children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: 0.0, lines: None },
            ..LayoutParams::DEFAULT
        }).unwrap().into();
        let wide: NodeId = tree.add_node(&item, LayoutParams { size: Xy::new(Size::Pixels(300.0), Size::Pixels(20.0)), ..LayoutParams::DEFAULT }).unwrap().into();
        (tree, vec![root, row, item, wide])
    };
    let (mut tree, nodes) = build(false);
    let before = frame(&mut tree, &nodes);
    let (mut scrolled, scrolled_nodes) = build(true);
    let fresh = frame(&mut scrolled, &scrolled_nodes);
    assert_ne!(before, fresh, "scrolling changes the item's size here");
    let mut edited = *tree.params(&nodes[2]).unwrap();
    edited.scrolls = Xy::new(true, false);
    tree.update_node_params(&nodes[2], edited).unwrap();
    assert_eq!(frame(&mut tree, &nodes), fresh, "after turning scrolling on, as a fresh tree");
    edited.scrolls = Xy::new(false, false);
    tree.update_node_params(&nodes[2], edited).unwrap();
    assert_eq!(frame(&mut tree, &nodes), before, "after turning it off again");
}
