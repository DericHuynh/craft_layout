//! Quarter-turned nodes (`LayoutParams::turned`, `GEOMETRY.md` §2.2): a
//! turned node takes a slot of its size swapped in its parent, reads its
//! parent on its other axis, and is laid out as its own box centred in that
//! slot, its children inside that box.

use craft_layout::*;

const WINDOW: Xy<Lu> = Xy::new(Lu::px(640), Lu::px(480));

fn fixed(w: Lu, h: Lu) -> LayoutParams {
    LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(w), Size::Pixels(h)), ..LayoutParams::DEFAULT.rules }, item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT }
}

fn sequence(axis: Axis, size: Xy<Size>) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size, ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }
}

fn turned(params: LayoutParams) -> LayoutParams {
    LayoutParams { node: NodeParams { turned: true, ..params.node }, ..params }
}

/// `[x0, x1, y0, y1]` of a node.
fn rect(tree: &LayoutTree<()>, node: &NodeId) -> [Lu; 4] {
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
    let root = root_with(&mut tree, sequence(Axis::X, Xy::new(Size::Pixels(Lu::px(400)), Size::Pixels(Lu::px(200)))));
    let a = tree.add_node(&root, fixed(Lu::px(40), Lu::px(20))).unwrap();
    let t = tree.add_node(&root, turned(fixed(Lu::px(100), Lu::px(30)))).unwrap();
    let b = tree.add_node(&root, fixed(Lu::px(40), Lu::px(20))).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    assert_eq!(rect(&tree, &a), [Lu::ZERO, Lu::px(40), Lu::ZERO, Lu::px(20)]);
    // Its slot is 30 wide and 100 tall; its own 100 × 30 box is centred there.
    assert_eq!(rect(&tree, &t), [Lu::px(5), Lu::px(105), Lu::px(35), Lu::px(65)]);
    assert_eq!(rect(&tree, &b), [Lu::px(70), Lu::px(110), Lu::ZERO, Lu::px(20)], "the next sibling follows the 30 px slot");
}

#[test]
fn a_turned_fill_reads_its_parents_other_axis() {
    let mut tree = LayoutTree::<()>::new();
    let root = root_with(&mut tree, sequence(Axis::Y, Xy::new(Size::Pixels(Lu::px(120)), Size::Pixels(Lu::px(200)))));
    // Its own width fills: in a column that is the column's height.
    let t = tree.add_node(&root, turned(LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(20))), ..(fixed(Lu::ZERO, Lu::ZERO)).rules }, ..fixed(Lu::ZERO, Lu::ZERO) })).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let [x0, x1, y0, y1] = rect(&tree, &t);
    assert_eq!((x1 - x0, y1 - y0), (Lu::px(200), Lu::px(20)), "its own box: the column's height by its 20 px");
    // Centred in a 20 × 200 slot at the column's start.
    assert_eq!([x0, x1, y0, y1], [Lu::px(-90), Lu::px(110), Lu::px(90), Lu::px(110)]);
}

#[test]
fn content_sized_parents_measure_a_turned_child_by_its_other_axis() {
    let mut tree = LayoutTree::<()>::new();
    let root = root_with(&mut tree, sequence(Axis::Y, Xy::new(Size::Pixels(Lu::px(400)), Size::Pixels(Lu::px(400)))));
    let row = tree.add_node(&root, sequence(Axis::X, Xy::new(Size::FitContent, Size::FitContent))).unwrap();
    tree.add_node(&row, fixed(Lu::px(40), Lu::px(20))).unwrap();
    tree.add_node(&row, turned(fixed(Lu::px(100), Lu::px(30)))).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let [x0, x1, y0, y1] = rect(&tree, &row);
    assert_eq!((x1 - x0, y1 - y0), (Lu::px(70), Lu::px(100)), "40 + 30 wide, as tall as the turned child's 100");
}

#[test]
fn a_turned_nodes_children_are_arranged_in_its_own_box() {
    let mut tree = LayoutTree::<()>::new();
    let root = root_with(&mut tree, sequence(Axis::X, Xy::new(Size::Pixels(Lu::px(400)), Size::Pixels(Lu::px(300)))));
    let t = tree.add_node(&root, turned(sequence(Axis::X, Xy::new(Size::FitContent, Size::FitContent)))).unwrap();
    let first = tree.add_node(&t, fixed(Lu::px(50), Lu::px(10))).unwrap();
    let second = tree.add_node(&t, fixed(Lu::px(50), Lu::px(10))).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    // Its own box is 100 × 10 (a row of two); its slot is 10 × 100.
    assert_eq!(rect(&tree, &t), [Lu::px(-45), Lu::px(55), Lu::px(45), Lu::px(55)]);
    assert_eq!(rect(&tree, &first), [Lu::px(-45), Lu::px(5), Lu::px(45), Lu::px(55)]);
    assert_eq!(rect(&tree, &second), [Lu::px(5), Lu::px(55), Lu::px(45), Lu::px(55)]);
}

/// Turning and unturning a node in a warm tree, and editing it while turned,
/// lays out as a fresh tree with the same parameters does.
#[test]
fn turning_in_a_warm_tree_matches_a_fresh_solve() {
    let build = |turn: bool, width: Lu| {
        let mut tree = LayoutTree::<()>::new();
        let root = root_with(&mut tree, sequence(Axis::X, Xy::new(Size::Pixels(Lu::px(400)), Size::Pixels(Lu::px(200)))));
        let a = tree.add_node(&root, fixed(Lu::px(40), Lu::px(20))).unwrap();
        let t = tree.add_node(&root, LayoutParams { node: NodeParams { turned: turn, ..(fixed(width, Lu::px(30))).node }, ..fixed(width, Lu::px(30)) }).unwrap();
        let b = tree.add_node(&root, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(20))), ..(fixed(Lu::ZERO, Lu::ZERO)).rules }, ..fixed(Lu::ZERO, Lu::ZERO) }).unwrap();
        (tree, [a, t.into(), b.into()])
    };
    let (mut warm, [a, t, b]) = build(false, Lu::px(100));
    let a: NodeId = a.into();
    warm.solve_layout(WINDOW).unwrap();
    for (turn, width) in [(true, Lu::px(100)), (true, Lu::px(140)), (false, Lu::px(140)), (true, Lu::px(60))] {
        warm.update_node_params(&t, LayoutParams { node: NodeParams { turned: turn, ..(fixed(width, Lu::px(30))).node }, ..fixed(width, Lu::px(30)) }).unwrap();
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
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: Some(Lines::new(Lu::ZERO)) }, ..(fixed(Lu::px(80), Lu::px(300))).layout },
        ..fixed(Lu::px(80), Lu::px(300))
    });
    let a = tree.add_node(&wrap, turned(fixed(Lu::px(100), Lu::px(30)))).unwrap();
    let b = tree.add_node(&wrap, turned(fixed(Lu::px(100), Lu::px(30)))).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    assert_eq!(rect(&tree, &a), [Lu::px(-35), Lu::px(65), Lu::px(35), Lu::px(65)]);
    assert_eq!(rect(&tree, &b), [Lu::px(-5), Lu::px(95), Lu::px(35), Lu::px(65)], "the same line, 30 px on");
}
