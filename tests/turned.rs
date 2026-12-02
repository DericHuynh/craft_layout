//! Quarter-turned nodes (`LayoutParams::turned`, `GEOMETRY.md` §2.2): a
//! turned node takes a slot of its size swapped in its parent, reads its
//! parent on its other axis, and is laid out as its own box centred in that
//! slot, its children inside that box.

use craft_layout::*;

const WINDOW: Xy<f32> = Xy::new(640.0, 480.0);

fn fixed(w: f32, h: f32) -> LayoutParams {
    LayoutParams { size: Xy::new(Size::Pixels(w), Size::Pixels(h)), position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT }
}

fn sequence(axis: Axis, size: Xy<Size>) -> LayoutParams {
    LayoutParams {
        size,
        position: Xy::new_symm(Pos::Start),
        children_layout: ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing: 0.0, lines: None },
        ..LayoutParams::DEFAULT
    }
}

fn turned(params: LayoutParams) -> LayoutParams {
    LayoutParams { turned: true, ..params }
}

/// `[x0, x1, y0, y1]` of a node.
fn rect(tree: &LayoutTree<()>, node: &NodeId) -> [f32; 4] {
    let r = tree.layout(node).unwrap();
    [r.x[0], r.x[1], r.y[0], r.y[1]]
}

fn root_with(tree: &mut LayoutTree<()>, params: LayoutParams) -> NodeId {
    let root = tree.root();
    tree.update_node_params(&root, params).unwrap();
    root
}

#[test]
fn a_turned_box_takes_its_swapped_size_in_a_row() {
    let mut tree = LayoutTree::<()>::new();
    let root = root_with(&mut tree, sequence(Axis::X, Xy::new(Size::Pixels(400.0), Size::Pixels(200.0))));
    let a = tree.add_node(&root, fixed(40.0, 20.0)).unwrap();
    let t = tree.add_node(&root, turned(fixed(100.0, 30.0))).unwrap();
    let b = tree.add_node(&root, fixed(40.0, 20.0)).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    assert_eq!(rect(&tree, &a), [0.0, 40.0, 0.0, 20.0]);
    // Its slot is 30 wide and 100 tall; its own 100 × 30 box is centred there.
    assert_eq!(rect(&tree, &t), [5.0, 105.0, 35.0, 65.0]);
    assert_eq!(rect(&tree, &b), [70.0, 110.0, 0.0, 20.0], "the next sibling follows the 30 px slot");
}

#[test]
fn a_turned_fill_reads_its_parents_other_axis() {
    let mut tree = LayoutTree::<()>::new();
    let root = root_with(&mut tree, sequence(Axis::Y, Xy::new(Size::Pixels(120.0), Size::Pixels(200.0))));
    // Its own width fills: in a column that is the column's height.
    let t = tree.add_node(&root, turned(LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(20.0)), ..fixed(0.0, 0.0) })).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let [x0, x1, y0, y1] = rect(&tree, &t);
    assert_eq!((x1 - x0, y1 - y0), (200.0, 20.0), "its own box: the column's height by its 20 px");
    // Centred in a 20 × 200 slot at the column's start.
    assert_eq!([x0, x1, y0, y1], [-90.0, 110.0, 90.0, 110.0]);
}

#[test]
fn content_sized_parents_measure_a_turned_child_by_its_other_axis() {
    let mut tree = LayoutTree::<()>::new();
    let root = root_with(&mut tree, sequence(Axis::Y, Xy::new(Size::Pixels(400.0), Size::Pixels(400.0))));
    let row = tree.add_node(&root, sequence(Axis::X, Xy::new(Size::FitContent, Size::FitContent))).unwrap();
    tree.add_node(&row, fixed(40.0, 20.0)).unwrap();
    tree.add_node(&row, turned(fixed(100.0, 30.0))).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let [x0, x1, y0, y1] = rect(&tree, &row);
    assert_eq!((x1 - x0, y1 - y0), (70.0, 100.0), "40 + 30 wide, as tall as the turned child's 100");
}

#[test]
fn a_turned_nodes_children_are_arranged_in_its_own_box() {
    let mut tree = LayoutTree::<()>::new();
    let root = root_with(&mut tree, sequence(Axis::X, Xy::new(Size::Pixels(400.0), Size::Pixels(300.0))));
    let t = tree.add_node(&root, turned(sequence(Axis::X, Xy::new(Size::FitContent, Size::FitContent)))).unwrap();
    let first = tree.add_node(&t, fixed(50.0, 10.0)).unwrap();
    let second = tree.add_node(&t, fixed(50.0, 10.0)).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    // Its own box is 100 × 10 (a row of two); its slot is 10 × 100.
    assert_eq!(rect(&tree, &t), [-45.0, 55.0, 45.0, 55.0]);
    assert_eq!(rect(&tree, &first), [-45.0, 5.0, 45.0, 55.0]);
    assert_eq!(rect(&tree, &second), [5.0, 55.0, 45.0, 55.0]);
}

/// Turning and unturning a node in a warm tree, and editing it while turned,
/// lays out as a fresh tree with the same parameters does.
#[test]
fn turning_in_a_warm_tree_matches_a_fresh_solve() {
    let build = |turn: bool, width: f32| {
        let mut tree = LayoutTree::<()>::new();
        let root = root_with(&mut tree, sequence(Axis::X, Xy::new(Size::Pixels(400.0), Size::Pixels(200.0))));
        let a = tree.add_node(&root, fixed(40.0, 20.0)).unwrap();
        let t = tree.add_node(&root, LayoutParams { turned: turn, ..fixed(width, 30.0) }).unwrap();
        let b = tree.add_node(&root, LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(20.0)), ..fixed(0.0, 0.0) }).unwrap();
        (tree, [a, t.into(), b.into()])
    };
    let (mut warm, [a, t, b]) = build(false, 100.0);
    let a: NodeId = a.into();
    warm.solve_layout(WINDOW).unwrap();
    for (turn, width) in [(true, 100.0), (true, 140.0), (false, 140.0), (true, 60.0)] {
        warm.update_node_params(&t, LayoutParams { turned: turn, ..fixed(width, 30.0) }).unwrap();
        warm.solve_layout(WINDOW).unwrap();
        let (mut fresh, [fa, ft, fb]) = build(turn, width);
        fresh.solve_layout(WINDOW).unwrap();
        let fa: NodeId = fa.into();
        for (w, f) in [(&a, &fa), (&t, &ft), (&b, &fb)] {
            assert_eq!(rect(&warm, w), rect(&fresh, f), "turned {turn}, width {width}");
        }
    }
}

/// A wrap line reads a turned child on its other axis, once: two 100 × 30
/// boxes turned a quarter take 30 px each, and fit one 80 px line.
#[test]
fn turned_children_fill_a_wrap_line_by_their_other_axis() {
    let mut tree = LayoutTree::<()>::new();
    let wrap = root_with(&mut tree, LayoutParams {
        children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: 0.0, lines: Some(Lines::new(0.0)) },
        ..fixed(80.0, 300.0)
    });
    let a = tree.add_node(&wrap, turned(fixed(100.0, 30.0))).unwrap();
    let b = tree.add_node(&wrap, turned(fixed(100.0, 30.0))).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    assert_eq!(rect(&tree, &a), [-35.0, 65.0, 35.0, 65.0]);
    assert_eq!(rect(&tree, &b), [-5.0, 95.0, 35.0, 65.0], "the same line, 30 px on");
}
