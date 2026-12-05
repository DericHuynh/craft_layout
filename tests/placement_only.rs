//! Placement-only declarations: relative offsets (`LayoutParams::offset`,
//! CSS's `position: relative`), where a moved node takes its descendants
//! along and nothing else follows, and automatic margins
//! (`LayoutParams::auto_margins`), which share the space a line leaves. Every
//! scenario also re-solves from scratch, with and without ordered frames,
//! and compares the exact bits, so the incremental, batch and ordered paths
//! agree.
use craft_layout::{BoxRules, ChildrenParams, ItemParams};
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
    LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(width)), Size::Pixels(Lu::px(height))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }
}

fn row() -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }
}

#[test]
fn an_offset_moves_the_node_and_its_descendants_only() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row()).unwrap();
    let a = tree.add_node(&bar, sized(20, 10)).unwrap();
    let b = tree.add_node(&bar, LayoutParams { item: ItemParams { offset: Xy::new(Lu::px(5), Lu::px(-3)), ..(row()).item }, ..row() }).unwrap();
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
    tree.update_node_params(&b, LayoutParams { item: ItemParams { offset: Xy::new(Lu::ZERO, Lu::px(4)), ..(row()).item }, ..row() }).unwrap();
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
    tree.update_node_params(&leaves[7], LayoutParams { item: ItemParams { offset: Xy::new(Lu::px(2), Lu::px(2)), ..(sized(10, 10)).item }, ..sized(10, 10) }).unwrap();
    solve(&mut tree);
    assert_eq!(at(&tree, &bar, &leaves[7]), [Lu::px(72), Lu::px(2)]);
    assert_eq!(at(&tree, &bar, &leaves[8]), [Lu::px(80), Lu::ZERO]);
}

fn auto(width: i32, sides: [bool; 2]) -> LayoutParams {
    LayoutParams { item: ItemParams { auto_margins: Xy::new(sides, [false, false]), ..(sized(width, 10)).item }, ..sized(width, 10) }
}

fn fixed_row(width: i32, arrange: Arrange) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(width)), Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange, spacing: Lu::px(2), lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }
}

#[test]
fn automatic_margins_share_the_space_a_line_leaves() {
    let mut tree = Tree::new();
    let root = tree.root();
    // 100 wide, children 10 + 20 + 10 and two gaps of 2: 56 left, over three
    // automatic margins, 56/3 each; the arrangement places nothing.
    let bar = tree.add_node(&root, fixed_row(100, Arrange::Center)).unwrap();
    let a = tree.add_node(&bar, sized(10, 10)).unwrap();
    let b = tree.add_node(&bar, auto(20, [true, true])).unwrap();
    let c = tree.add_node(&bar, auto(10, [true, false])).unwrap();
    solve(&mut tree);
    let share = Lu::px(56) / Lu::px(3);
    assert_eq!(at(&tree, &bar, &a)[0], Lu::ZERO);
    assert_eq!(at(&tree, &bar, &b)[0], Lu::px(12) + share);
    assert_eq!(at(&tree, &bar, &c)[0], Lu::px(34) + share * Lu::px(3));
    // Without room they are zero and the arrangement places the line.
    tree.update_node_params(&bar, fixed_row(30, Arrange::End)).unwrap();
    solve(&mut tree);
    assert_eq!(at(&tree, &bar, &a)[0], Lu::px(-14));
}

#[test]
fn stretched_lines_share_the_room_across_a_wrap() {
    let mut tree = Tree::new();
    let root = tree.root();
    let lines = craft_layout::Lines { stretch: true, ..craft_layout::Lines::new(Lu::ZERO) };
    let bar = tree.add_node(&root, row()).unwrap();
    let wrap_of = |tree: &mut Tree, lines| {
        tree.add_node(&bar, LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(100)), Size::Pixels(Lu::px(100))), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: Some(lines) }, ..LayoutParams::DEFAULT.layout },
            ..LayoutParams::DEFAULT
        }).unwrap()
    };
    let centered = |w, h| LayoutParams { item: ItemParams { position: Xy::new(craft_layout::Pos::Center, craft_layout::Pos::Center), anchor: Xy::new(craft_layout::Anchor::Center, craft_layout::Anchor::Center), ..(sized(w, h)).item }, ..sized(w, h) };
    let packed = wrap_of(&mut tree, craft_layout::Lines::new(Lu::ZERO));
    tree.add_node(&packed, centered(10, 10)).unwrap();
    tree.add_node(&packed, centered(10, 20)).unwrap();
    let wrap = wrap_of(&mut tree, lines);
    let a = tree.add_node(&wrap, centered(10, 10)).unwrap();
    let b = tree.add_node(&wrap, centered(10, 20)).unwrap();
    tree.set_pixel_scale(Some(craft_layout::PixelScale::ONE));
    solve(&mut tree);
    // One line, stretched to the wrap's 100: the items centre in it.
    assert_eq!(at(&tree, &wrap, &a)[1], Lu::px(45));
    assert_eq!(at(&tree, &wrap, &b)[1], Lu::px(40));
}

#[test]
fn safe_alignment_starts_what_overflows() {
    let mut tree = Tree::new();
    let root = tree.root();
    // A 50-wide row whose children overflow it, arranged at its end.
    let bar = tree.add_node(&root, LayoutParams { layout: ChildrenParams { safe_arrange: true, ..(fixed_row(50, Arrange::End)).layout }, ..fixed_row(50, Arrange::End) }).unwrap();
    let a = tree.add_node(&bar, sized(40, 10)).unwrap();
    tree.add_node(&bar, sized(40, 10)).unwrap();
    // Across a 10-high column, a 30-high child at the end stays at the start.
    let column = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(50)), Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let end = |safe| LayoutParams {
        item: ItemParams { position: Xy::new(craft_layout::Pos::Start, craft_layout::Pos::End), anchor: Xy::new(craft_layout::Anchor::Start, craft_layout::Anchor::End), safe: Xy::new(false, safe), ..(sized(10, 30)).item },
        ..sized(10, 30)
    };
    let unsafe_child = tree.add_node(&column, end(false)).unwrap();
    let safe_child = tree.add_node(&column, end(true)).unwrap();
    solve(&mut tree);
    assert_eq!(at(&tree, &bar, &a)[0], Lu::ZERO, "a safe arrangement starts what overflows");
    assert_eq!(at(&tree, &column, &unsafe_child)[1], Lu::px(-20));
    assert_eq!(at(&tree, &column, &safe_child)[1], Lu::ZERO);
    // With room, `safe` changes nothing.
    tree.update_node_params(&bar, LayoutParams { layout: ChildrenParams { safe_arrange: true, ..(fixed_row(100, Arrange::End)).layout }, ..fixed_row(100, Arrange::End) }).unwrap();
    solve(&mut tree);
    assert_eq!(at(&tree, &bar, &a)[0], Lu::px(18));
}

#[test]
fn a_free_child_at_its_static_position_follows_the_stack() {
    let mut tree = Tree::new();
    let root = tree.root();
    let column = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(50)), Size::Pixels(Lu::px(100))), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    tree.add_node(&column, sized(50, 30)).unwrap();
    let free = |static_position| LayoutParams {
        item: ItemParams { free_placement: true, static_position, position: Xy::new(craft_layout::Pos::Start, craft_layout::Pos::Start), anchor: Xy::new(craft_layout::Anchor::Start, craft_layout::Anchor::Start), ..(sized(10, 10)).item },
        ..sized(10, 10)
    };
    let placed = tree.add_node(&column, free(true)).unwrap();
    let plain = tree.add_node(&column, free(false)).unwrap();
    let after = tree.add_node(&column, sized(50, 20)).unwrap();
    solve(&mut tree);
    // Below the 30 before it; it takes no room, so the next follows the 30.
    assert_eq!(at(&tree, &column, &placed)[1], Lu::px(30));
    assert_eq!(at(&tree, &column, &plain)[1], Lu::ZERO);
    assert_eq!(at(&tree, &column, &after)[1], Lu::px(30));
}
