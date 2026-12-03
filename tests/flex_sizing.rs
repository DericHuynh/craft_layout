//! Shrinking in proportion to content (`FillUnit::Content`) and
//! min-content floors (`Size::MinContent`), with hand-computed rectangles.
//! Every scenario also re-solves from scratch, with and without ordered
//! frames, and compares the exact bits, so the incremental, batch and
//! ordered paths agree.

use craft_layout::{
    measure_monospace_text, Anchor, Arrange, Axis, ChildId, ChildrenLayout, FillUnit, LayoutParams, LayoutTree, NodeId, Pos, Size,
    SizeBase, SizeRule, TextContent, Xy,
};

type Tree = LayoutTree<&'static str>;

const WINDOW: Xy<f32> = Xy { x: 800.0, y: 600.0 };
const CHAR: f32 = 7.2;

fn solve(tree: &mut Tree) {
    tree.solve_layout_with_measure(WINDOW, measure_monospace_text).unwrap();
    assert!(tree.warnings().is_empty(), "unexpected warnings: {:?}", tree.warnings());
    // The same frame from scratch, on each solver path, has the same bits.
    for ordered in [false, true] {
        let mut fresh = tree.clone();
        fresh.set_ordered_frames(ordered).unwrap();
        fresh.invalidate();
        fresh.solve_layout_with_measure(WINDOW, measure_monospace_text).unwrap();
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

fn width(tree: &Tree, node: &NodeId) -> f32 {
    let r = tree.layout(node).unwrap();
    r.x[1] - r.x[0]
}

#[track_caller]
fn assert_widths(tree: &Tree, nodes: &[&ChildId], expected: &[f32]) {
    let actual: Vec<f32> = nodes.iter().map(|node| width(tree, node)).collect();
    let close = actual.iter().zip(expected).all(|(a, e)| (a - e).abs() < 1e-3);
    assert!(close, "expected {expected:?}, got {actual:?}");
}

fn row(width: f32) -> LayoutParams {
    LayoutParams {
        size: Xy::new(Size::Pixels(width), Size::Pixels(40.0)),
        position: Xy::new(Pos::Start, Pos::Start),
        anchor: Xy::new(Anchor::Start, Anchor::Start),
        children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: 0.0, lines: None },
        ..LayoutParams::DEFAULT
    }
}

/// An item that starts at `basis` and shrinks to its share of the row.
fn shrinking(basis: Size, by_content: bool) -> LayoutParams {
    LayoutParams {
        size: Xy::new(basis, Size::Fill),
        max_size: Xy::new(Some(Size::Fill), None),
        size_rule: Xy::new(SizeRule { fill_unit: if by_content { FillUnit::Content } else { FillUnit::Pixels }, ..SizeRule::DEFAULT }, SizeRule::DEFAULT),
        ..LayoutParams::DEFAULT
    }
}

#[test]
fn equal_shares_by_default_and_shares_by_content_when_asked() {
    for (by_content, expected) in [(false, [100.0, 100.0]), (true, [150.0, 50.0])] {
        let mut tree = Tree::new();
        let root = tree.root();
        let bar = tree.add_node(&root, row(200.0)).unwrap();
        let wide = tree.add_node(&bar, shrinking(Size::Pixels(300.0), by_content)).unwrap();
        let narrow = tree.add_node(&bar, shrinking(Size::Pixels(100.0), by_content)).unwrap();
        solve(&mut tree);
        assert_widths(&tree, &[&wide, &narrow], &expected);
    }
}

#[test]
fn items_that_fit_keep_their_size_and_a_frozen_item_gives_the_rest() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(500.0)).unwrap();
    let wide = tree.add_node(&bar, shrinking(Size::Pixels(300.0), true)).unwrap();
    let narrow = tree.add_node(&bar, shrinking(Size::Pixels(100.0), true)).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&wide, &narrow], &[300.0, 100.0]);
    // Shrink the row: in proportion again.
    tree.update_node_params(&bar, row(100.0)).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&wide, &narrow], &[75.0, 25.0]);
    // A fixed floor on the narrow one: it stops at 40 and the wide one takes the rest.
    tree.update_node_params(&narrow, LayoutParams { min_size: Xy::new(Some(Size::Pixels(40.0)), None), ..shrinking(Size::Pixels(100.0), true) }).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&wide, &narrow], &[60.0, 40.0]);
    // Turning it off goes back to equal shares.
    tree.update_node_params(&wide, shrinking(Size::Pixels(300.0), false)).unwrap();
    tree.update_node_params(&narrow, shrinking(Size::Pixels(100.0), false)).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&wide, &narrow], &[50.0, 50.0]);
}

#[test]
fn content_sized_text_shrinks_in_proportion() {
    // "aaaa" is 4 chars and "bbbbbbbbbbbb" 12 at 7.2 px: 28.8 and 86.4.
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(57.6)).unwrap();
    let text = |tree: &mut Tree, words| {
        tree.add_node_with_context(&bar, LayoutParams { text: TextContent::Wrapping, ..shrinking(Size::FitContent, true) }, words).unwrap()
    };
    let short = text(&mut tree, "aaaa");
    let long = text(&mut tree, "bbbbbbbbbbbb");
    solve(&mut tree);
    // Half the room: each at half its content.
    assert_widths(&tree, &[&short, &long], &[2.0 * CHAR, 6.0 * CHAR]);
}

#[test]
fn min_content_keeps_the_longest_word_whole() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(50.0)).unwrap();
    let label = |floor: Option<Size>| LayoutParams {
        text: TextContent::Wrapping,
        min_size: Xy::new(floor, None),
        ..shrinking(Size::FitContent, false)
    };
    // "ab abcdef" is 9 chars: its longest word is 6.
    let free = tree.add_node_with_context(&bar, label(None), "ab abcdef").unwrap();
    let floored = tree.add_node_with_context(&bar, label(Some(Size::MinContent)), "ab abcdef").unwrap();
    solve(&mut tree);
    // The floored one stops at its longest word (43.2) and the share
    // solve gives the free one the rest.
    assert_widths(&tree, &[&free, &floored], &[50.0 - 6.0 * CHAR, 6.0 * CHAR]);
    // Room for both: each at its content.
    tree.update_node_params(&bar, row(200.0)).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&free, &floored], &[9.0 * CHAR, 9.0 * CHAR]);
}

#[test]
fn min_content_of_a_container_is_its_childrens() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(10.0)).unwrap();
    // A row of two labels inside the item: their min-contents add up.
    let item = tree.add_node(&bar, LayoutParams {
        size: Xy::new(Size::FitContent, Size::FitContent),
        min_size: Xy::new(Some(Size::MinContent), None),
        max_size: Xy::new(Some(Size::Fill), None),
        padding: Xy::new([2.0, 3.0], [0.0, 0.0]),
        children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: 4.0, lines: None },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let label = LayoutParams {
        size: Xy::new(Size::FitContent, Size::FitContent),
        min_size: Xy::new(Some(Size::MinContent), None),
        max_size: Xy::new(Some(Size::Fill), None),
        text: TextContent::Wrapping,
        ..LayoutParams::DEFAULT
    };
    let a = tree.add_node_with_context(&item, label, "xx yyy").unwrap();
    let b = tree.add_node_with_context(&item, label, "zzzz w").unwrap();
    solve(&mut tree);
    // 3 + 4 chars, the gap and the padding.
    // Summed in layout units: within one unit (1/64 px) of the exact sum.
    assert!((width(&tree, &item) - (7.0 * CHAR + 4.0 + 5.0)).abs() <= 1.0 / 64.0, "{}", width(&tree, &item));
    assert_widths(&tree, &[&a, &b], &[3.0 * CHAR, 4.0 * CHAR]);
    // A child that changes its text moves the container's floor.
    tree.update_node_context(&b, Some("zzzzzz w")).unwrap();
    solve(&mut tree);
    assert!((width(&tree, &item) - (9.0 * CHAR + 4.0 + 5.0)).abs() <= 1.0 / 64.0, "{}", width(&tree, &item));
}

#[test]
fn min_content_of_a_wrap_is_its_widest_item() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(10.0)).unwrap();
    let tags = tree.add_node(&bar, LayoutParams {
        size: Xy::new(Size::FitContent, Size::FitContent),
        min_size: Xy::new(Some(Size::MinContent), None),
        max_size: Xy::new(Some(Size::Fill), None),
        children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: 4.0, lines: Some(craft_layout::Lines::new(2.0)) },
        ..LayoutParams::DEFAULT
    }).unwrap();
    for width in [30.0, 50.0, 20.0] {
        tree.add_node(&tags, LayoutParams { size: Xy::new(Size::Pixels(width), Size::Pixels(10.0)), ..LayoutParams::DEFAULT }).unwrap();
    }
    solve(&mut tree);
    // Each tag on a line of its own: as wide as the widest.
    assert!((width(&tree, &tags) - 50.0).abs() < 1e-3, "{}", width(&tree, &tags));
    let r = tree.layout(&tags).unwrap();
    assert!((r.y[1] - r.y[0] - 34.0).abs() < 1e-3, "three lines: {r:?}");
}

#[test]
fn floors_that_overflow_leave_the_others_nothing_not_less() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(20.0)).unwrap();
    let floored = tree.add_node(&bar, LayoutParams { min_size: Xy::new(Some(Size::Pixels(50.0)), None), ..shrinking(Size::Pixels(80.0), true) }).unwrap();
    let other = tree.add_node(&bar, shrinking(Size::Pixels(40.0), true)).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&floored, &other], &[50.0, 0.0]);
}

#[test]
fn an_empty_item_does_not_take_the_share_from_the_others() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(300.0)).unwrap();
    let label = tree.add_node(&bar, shrinking(Size::Pixels(50.0), true)).unwrap();
    let empty = tree.add_node(&bar, shrinking(Size::Pixels(0.0), true)).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&label, &empty], &[50.0, 0.0]);
    tree.update_node_params(&bar, row(20.0)).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&label, &empty], &[20.0, 0.0]);
}

/// Without the content rule as well: a `Fill` item frozen at a floor that
/// overflows the row leaves its `Fill` sibling at zero. The share used to go
/// negative here, and so did the sibling's width.
#[test]
fn a_fill_sibling_of_an_overflowing_floor_is_zero_wide() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(30.0)).unwrap();
    let fill = |min: Option<Size>| LayoutParams { size: Xy::new(Size::Fill, Size::Fill), min_size: Xy::new(min, None), ..LayoutParams::DEFAULT };
    let floored = tree.add_node(&bar, fill(Some(Size::Pixels(50.0)))).unwrap();
    let free = tree.add_node(&bar, fill(None)).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&floored, &free], &[50.0, 0.0]);
}

fn column() -> LayoutParams {
    LayoutParams {
        size: Xy::new(Size::FitContent, Size::FitContent),
        position: Xy::new(Pos::Start, Pos::Start),
        anchor: Xy::new(Anchor::Start, Anchor::Start),
        children_layout: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: 0.0, lines: None },
        ..LayoutParams::DEFAULT
    }
}

/// Content counted toward the parent, then the parent's space as the size.
fn stretched(min: Option<Size>) -> LayoutParams {
    LayoutParams {
        size: Xy::new(Size::FitContent, Size::Pixels(10.0)),
        min_size: Xy::new(min, None),
        max_size: Xy::new(Some(Size::Fill), None),
        size_rule: Xy::new(SizeRule { base: SizeBase::Maximum, ..SizeRule::DEFAULT }, SizeRule::DEFAULT),
        text: TextContent::Wrapping,
        ..LayoutParams::DEFAULT
    }
}

#[test]
fn a_stretched_child_takes_its_parents_space_and_still_sizes_it() {
    let mut tree = Tree::new();
    let root = tree.root();
    let col = tree.add_node(&root, column()).unwrap();
    let short = tree.add_node_with_context(&col, stretched(None), "ab").unwrap();
    let long = tree.add_node_with_context(&col, stretched(None), "abcdefghij").unwrap();
    solve(&mut tree);
    // The column fits the longer text, and both take its width.
    assert_widths(&tree, &[&short, &long], &[10.0 * CHAR, 10.0 * CHAR]);
    assert!((width(&tree, &col) - 10.0 * CHAR).abs() < 1e-3);
    // The same as content held between Fill and Fill, the older form.
    let mut old = Tree::new();
    let root = old.root();
    let col = old.add_node(&root, column()).unwrap();
    let pinned = |old: &mut Tree, text| old.add_node_with_context(&col, LayoutParams {
        min_size: Xy::new(Some(Size::Fill), None), size_rule: Xy::new(SizeRule::DEFAULT, SizeRule::DEFAULT), ..stretched(None)
    }, text).unwrap();
    let a = pinned(&mut old, "ab");
    let b = pinned(&mut old, "abcdefghij");
    solve(&mut old);
    assert_eq!([width(&old, &a), width(&old, &b)], [width(&tree, &short), width(&tree, &long)]);
}

#[test]
fn a_stretched_child_keeps_its_minimum_for_min_content() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(20.0)).unwrap();
    // A floored item holding a column of two stretched labels.
    let item = tree.add_node(&bar, LayoutParams {
        min_size: Xy::new(Some(Size::MinContent), None),
        max_size: Xy::new(Some(Size::Fill), None),
        size: Xy::new(Size::FitContent, Size::FitContent),
        children_layout: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: 0.0, lines: None },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let short = tree.add_node_with_context(&item, stretched(Some(Size::MinContent)), "ab cd").unwrap();
    let long = tree.add_node_with_context(&item, stretched(Some(Size::MinContent)), "xx abcdefg yy").unwrap();
    solve(&mut tree);
    // The item stops at the longest word (7 chars); both labels stretch to it.
    assert!((width(&tree, &item) - 7.0 * CHAR).abs() < 1e-3, "{}", width(&tree, &item));
    assert_widths(&tree, &[&short, &long], &[7.0 * CHAR, 7.0 * CHAR]);
    // With room, the item fits the longer label's content and both stretch to it.
    tree.update_node_params(&bar, row(400.0)).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&short, &long], &[13.0 * CHAR, 13.0 * CHAR]);
}

#[test]
fn changing_only_the_fill_unit_resizes() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(200.0)).unwrap();
    let wide = tree.add_node(&bar, shrinking(Size::Pixels(300.0), true)).unwrap();
    let narrow = tree.add_node(&bar, shrinking(Size::Pixels(100.0), true)).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&wide, &narrow], &[150.0, 50.0]);
    tree.update_node_params(&narrow, shrinking(Size::Pixels(100.0), false)).unwrap();
    tree.update_node_params(&wide, shrinking(Size::Pixels(300.0), false)).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&wide, &narrow], &[100.0, 100.0]);
}
