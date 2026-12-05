//! Shrinking in proportion to content (`FillUnit::Content`) and
//! min-content floors (`Size::MinContent`), with hand-computed rectangles.
//! Every scenario also re-solves from scratch, with and without ordered
//! frames, and compares the exact bits, so the incremental, batch and
//! ordered paths agree.
use craft_layout::{BoxRules, ChildrenParams, ItemParams, Measure};
use craft_layout::Factor;
use craft_layout::Lu;

use craft_layout::{
    measure_monospace_text, Anchor, Arrange, Axis, ChildId, ChildrenLayout, FillUnit, LayoutParams, LayoutTree, NodeId, Pos, Size,
    SizeBase, SizeRule, TextContent, Xy,
};

type Tree = LayoutTree<&'static str>;

const WINDOW: Xy<Lu> = Xy { x: Lu::px(800), y: Lu::px(600) };
const CHAR: Lu = Lu::from_px(7.2);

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

fn width(tree: &Tree, node: &NodeId) -> Lu {
    let r = tree.layout(node).unwrap();
    r.x[1] - r.x[0]
}

#[track_caller]
fn assert_widths(tree: &Tree, nodes: &[&ChildId], expected: &[Lu]) {
    let actual: Vec<Lu> = nodes.iter().map(|node| width(tree, node)).collect();
    let close = actual.iter().zip(expected).all(|(a, e)| (*a - *e).abs() < Lu::from_px(1e-3));
    assert!(close, "expected {expected:?}, got {actual:?}");
}

fn row(width: Lu) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(width), Size::Pixels(Lu::px(40))), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: Xy::new(Pos::Start, Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }
}

/// An item that starts at `basis` and shrinks to its share of the row.
fn shrinking(basis: Size, by_content: bool) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(basis, Size::Fill), max: Xy::new(Some(Size::Fill), None), rule: Xy::new(SizeRule { fill_unit: if by_content { FillUnit::Content } else { FillUnit::Pixels }, ..SizeRule::DEFAULT }, SizeRule::DEFAULT), ..LayoutParams::DEFAULT.rules },
        ..LayoutParams::DEFAULT
    }
}

#[test]
fn equal_shares_by_default_and_shares_by_content_when_asked() {
    for (by_content, expected) in [(false, [Lu::px(100), Lu::px(100)]), (true, [Lu::px(150), Lu::px(50)])] {
        let mut tree = Tree::new();
        let root = tree.root();
        let bar = tree.add_node(&root, row(Lu::px(200))).unwrap();
        let wide = tree.add_node(&bar, shrinking(Size::Pixels(Lu::px(300)), by_content)).unwrap();
        let narrow = tree.add_node(&bar, shrinking(Size::Pixels(Lu::px(100)), by_content)).unwrap();
        solve(&mut tree);
        assert_widths(&tree, &[&wide, &narrow], &expected);
    }
}

#[test]
fn items_that_fit_keep_their_size_and_a_frozen_item_gives_the_rest() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(Lu::px(500))).unwrap();
    let wide = tree.add_node(&bar, shrinking(Size::Pixels(Lu::px(300)), true)).unwrap();
    let narrow = tree.add_node(&bar, shrinking(Size::Pixels(Lu::px(100)), true)).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&wide, &narrow], &[Lu::px(300), Lu::px(100)]);
    // Shrink the row: in proportion again.
    tree.update_node_params(&bar, row(Lu::px(100))).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&wide, &narrow], &[Lu::px(75), Lu::px(25)]);
    // A fixed floor on the narrow one: it stops at 40 and the wide one takes the rest.
    tree.update_node_params(&narrow, LayoutParams { rules: BoxRules { min: Xy::new(Some(Size::Pixels(Lu::px(40))), None), ..(shrinking(Size::Pixels(Lu::px(100)), true)).rules }, ..shrinking(Size::Pixels(Lu::px(100)), true) }).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&wide, &narrow], &[Lu::px(60), Lu::px(40)]);
    // Turning it off goes back to equal shares.
    tree.update_node_params(&wide, shrinking(Size::Pixels(Lu::px(300)), false)).unwrap();
    tree.update_node_params(&narrow, shrinking(Size::Pixels(Lu::px(100)), false)).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&wide, &narrow], &[Lu::px(50), Lu::px(50)]);
}

#[test]
fn content_sized_text_shrinks_in_proportion() {
    // "aaaa" is 4 chars and "bbbbbbbbbbbb" 12 at 7.2 px: 28.8 and 86.4.
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(Lu::from_px(57.6))).unwrap();
    let text = |tree: &mut Tree, words| {
        tree.add_node_with_context(&bar, LayoutParams { measure: Measure { text: TextContent::Wrapping, ..(shrinking(Size::FitContent, true)).measure }, ..shrinking(Size::FitContent, true) }, words).unwrap()
    };
    let short = text(&mut tree, "aaaa");
    let long = text(&mut tree, "bbbbbbbbbbbb");
    solve(&mut tree);
    // Half the room: each at half its content.
    assert_widths(&tree, &[&short, &long], &[Lu::px(2) * CHAR, Lu::px(6) * CHAR]);
}

#[test]
fn min_content_keeps_the_longest_word_whole() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(Lu::px(50))).unwrap();
    let label = |floor: Option<Size>| LayoutParams {
        rules: BoxRules { min: Xy::new(floor, None), ..(shrinking(Size::FitContent, false)).rules },
        measure: Measure { text: TextContent::Wrapping, ..(shrinking(Size::FitContent, false)).measure },
        ..shrinking(Size::FitContent, false)
    };
    // "ab abcdef" is 9 chars: its longest word is 6.
    let free = tree.add_node_with_context(&bar, label(None), "ab abcdef").unwrap();
    let floored = tree.add_node_with_context(&bar, label(Some(Size::MinContent)), "ab abcdef").unwrap();
    solve(&mut tree);
    // The floored one stops at its longest word (43.2) and the share
    // solve gives the free one the rest.
    assert_widths(&tree, &[&free, &floored], &[Lu::px(50) - Lu::px(6) * CHAR, Lu::px(6) * CHAR]);
    // Room for both: each at its content.
    tree.update_node_params(&bar, row(Lu::px(200))).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&free, &floored], &[Lu::px(9) * CHAR, Lu::px(9) * CHAR]);
}

#[test]
fn min_content_of_a_container_is_its_childrens() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(Lu::px(10))).unwrap();
    // A row of two labels inside the item: their min-contents add up.
    let item = tree.add_node(&bar, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), min: Xy::new(Some(Size::MinContent), None), max: Xy::new(Some(Size::Fill), None), padding: Xy::new([Lu::px(2), Lu::px(3)], [Lu::ZERO, Lu::ZERO]), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::px(4), lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let label = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), min: Xy::new(Some(Size::MinContent), None), max: Xy::new(Some(Size::Fill), None), ..LayoutParams::DEFAULT.rules },
        measure: Measure { text: TextContent::Wrapping, ..LayoutParams::DEFAULT.measure },
        ..LayoutParams::DEFAULT
    };
    let a = tree.add_node_with_context(&item, label, "xx yyy").unwrap();
    let b = tree.add_node_with_context(&item, label, "zzzz w").unwrap();
    solve(&mut tree);
    // 3 + 4 chars, the gap and the padding.
    // Summed in layout units: within one unit (1/64 px) of the exact sum.
    assert!((width(&tree, &item) - (Lu::px(7) * CHAR + Lu::px(4) + Lu::px(5))).abs() <= Lu::ONE / Lu::px(64), "{}", width(&tree, &item));
    assert_widths(&tree, &[&a, &b], &[Lu::px(3) * CHAR, Lu::px(4) * CHAR]);
    // A child that changes its text moves the container's floor.
    tree.update_node_context(&b, Some("zzzzzz w")).unwrap();
    solve(&mut tree);
    assert!((width(&tree, &item) - (Lu::px(9) * CHAR + Lu::px(4) + Lu::px(5))).abs() <= Lu::ONE / Lu::px(64), "{}", width(&tree, &item));
}

#[test]
fn min_content_of_a_wrap_is_its_widest_item() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(Lu::px(10))).unwrap();
    let tags = tree.add_node(&bar, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), min: Xy::new(Some(Size::MinContent), None), max: Xy::new(Some(Size::Fill), None), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::px(4), lines: Some(craft_layout::Lines::new(Lu::px(2))) }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    for width in [Lu::px(30), Lu::px(50), Lu::px(20)] {
        tree.add_node(&tags, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(width), Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    }
    solve(&mut tree);
    // Each tag on a line of its own: as wide as the widest.
    assert!((width(&tree, &tags) - Lu::px(50)).abs() < Lu::from_px(1e-3), "{}", width(&tree, &tags));
    let r = tree.layout(&tags).unwrap();
    assert!((r.y[1] - r.y[0] - Lu::px(34)).abs() < Lu::from_px(1e-3), "three lines: {r:?}");
}

#[test]
fn floors_that_overflow_leave_the_others_nothing_not_less() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(Lu::px(20))).unwrap();
    let floored = tree.add_node(&bar, LayoutParams { rules: BoxRules { min: Xy::new(Some(Size::Pixels(Lu::px(50))), None), ..(shrinking(Size::Pixels(Lu::px(80)), true)).rules }, ..shrinking(Size::Pixels(Lu::px(80)), true) }).unwrap();
    let other = tree.add_node(&bar, shrinking(Size::Pixels(Lu::px(40)), true)).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&floored, &other], &[Lu::px(50), Lu::ZERO]);
}

#[test]
fn an_empty_item_does_not_take_the_share_from_the_others() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(Lu::px(300))).unwrap();
    let label = tree.add_node(&bar, shrinking(Size::Pixels(Lu::px(50)), true)).unwrap();
    let empty = tree.add_node(&bar, shrinking(Size::Pixels(Lu::ZERO), true)).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&label, &empty], &[Lu::px(50), Lu::ZERO]);
    tree.update_node_params(&bar, row(Lu::px(20))).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&label, &empty], &[Lu::px(20), Lu::ZERO]);
}

/// Without the content rule as well: a `Fill` item frozen at a floor that
/// overflows the row leaves its `Fill` sibling at zero. The share used to go
/// negative here, and so did the sibling's width.
#[test]
fn a_fill_sibling_of_an_overflowing_floor_is_zero_wide() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(Lu::px(30))).unwrap();
    let fill = |min: Option<Size>| LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Fill), min: Xy::new(min, None), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT };
    let floored = tree.add_node(&bar, fill(Some(Size::Pixels(Lu::px(50))))).unwrap();
    let free = tree.add_node(&bar, fill(None)).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&floored, &free], &[Lu::px(50), Lu::ZERO]);
}

fn column() -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: Xy::new(Pos::Start, Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }
}

/// Content counted toward the parent, then the parent's space as the size.
fn stretched(min: Option<Size>) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::Pixels(Lu::px(10))), min: Xy::new(min, None), max: Xy::new(Some(Size::Fill), None), rule: Xy::new(SizeRule { base: SizeBase::Maximum, ..SizeRule::DEFAULT }, SizeRule::DEFAULT), ..LayoutParams::DEFAULT.rules },
        measure: Measure { text: TextContent::Wrapping, ..LayoutParams::DEFAULT.measure },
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
    assert_widths(&tree, &[&short, &long], &[Lu::px(10) * CHAR, Lu::px(10) * CHAR]);
    assert!((width(&tree, &col) - Lu::px(10) * CHAR).abs() < Lu::from_px(1e-3));
    // The same as content held between Fill and Fill, the older form.
    let mut old = Tree::new();
    let root = old.root();
    let col = old.add_node(&root, column()).unwrap();
    let pinned = |old: &mut Tree, text| old.add_node_with_context(&col, LayoutParams {
        rules: BoxRules { min: Xy::new(Some(Size::Fill), None), rule: Xy::new(SizeRule::DEFAULT, SizeRule::DEFAULT), ..(stretched(None)).rules },
        ..stretched(None)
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
    let bar = tree.add_node(&root, row(Lu::px(20))).unwrap();
    // A floored item holding a column of two stretched labels.
    let item = tree.add_node(&bar, LayoutParams {
        rules: BoxRules { min: Xy::new(Some(Size::MinContent), None), max: Xy::new(Some(Size::Fill), None), size: Xy::new(Size::FitContent, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let short = tree.add_node_with_context(&item, stretched(Some(Size::MinContent)), "ab cd").unwrap();
    let long = tree.add_node_with_context(&item, stretched(Some(Size::MinContent)), "xx abcdefg yy").unwrap();
    solve(&mut tree);
    // The item stops at the longest word (7 chars); both labels stretch to it.
    assert!((width(&tree, &item) - Lu::px(7) * CHAR).abs() < Lu::from_px(1e-3), "{}", width(&tree, &item));
    assert_widths(&tree, &[&short, &long], &[Lu::px(7) * CHAR, Lu::px(7) * CHAR]);
    // With room, the item fits the longer label's content and both stretch to it.
    tree.update_node_params(&bar, row(Lu::px(400))).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&short, &long], &[Lu::px(13) * CHAR, Lu::px(13) * CHAR]);
}

#[test]
fn changing_only_the_fill_unit_resizes() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(Lu::px(200))).unwrap();
    let wide = tree.add_node(&bar, shrinking(Size::Pixels(Lu::px(300)), true)).unwrap();
    let narrow = tree.add_node(&bar, shrinking(Size::Pixels(Lu::px(100)), true)).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&wide, &narrow], &[Lu::px(150), Lu::px(50)]);
    tree.update_node_params(&narrow, shrinking(Size::Pixels(Lu::px(100)), false)).unwrap();
    tree.update_node_params(&wide, shrinking(Size::Pixels(Lu::px(300)), false)).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&wide, &narrow], &[Lu::px(100), Lu::px(100)]);
}

/// A flex item (`SizeBase::Flex`): `basis` along the row (its size, no
/// basis of its own), growing by `grow` and shrinking by `shrink`
/// (css-flexbox §9.7).
fn flex(basis: Size, grow: Factor, shrink: Factor) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(basis, Size::Fill), rule: Xy::new(SizeRule { base: SizeBase::Flex { shrink, basis: None }, ..SizeRule::DEFAULT }, SizeRule::DEFAULT), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { fill_weight: grow, ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }
}

/// Growing from a basis: the free space beyond the bases goes by the grow
/// factors (100 + 2·50 and 50 + 1·50 in a 300 row).
#[test]
fn flex_items_grow_from_their_basis() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(Lu::px(300))).unwrap();
    let a = tree.add_node(&bar, flex(Size::Pixels(Lu::px(100)), Factor::whole(2), Factor::ONE)).unwrap();
    let b = tree.add_node(&bar, flex(Size::Pixels(Lu::px(50)), Factor::ONE, Factor::ONE)).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&a, &b], &[Lu::px(200), Lu::px(100)]);
}

/// Shrinking: the overflow is taken in proportion to shrink factor times
/// basis (a 100 row over bases 200 and 100 with factors 1 and 2: 100 over,
/// taken 200:200, 50 each).
#[test]
fn flex_items_shrink_by_factor_times_basis() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(Lu::px(200))).unwrap();
    let a = tree.add_node(&bar, flex(Size::Pixels(Lu::px(200)), Factor::ONE, Factor::ONE)).unwrap();
    let b = tree.add_node(&bar, flex(Size::Pixels(Lu::px(100)), Factor::ONE, Factor::whole(2))).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&a, &b], &[Lu::px(150), Lu::px(50)]);
}

/// A maximum freezes an item and the others take what it leaves; a zero
/// factor keeps the basis; edits re-solve to the same bits as from scratch.
#[test]
fn flex_items_freeze_at_their_bounds_and_follow_edits() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(Lu::px(400))).unwrap();
    let capped = tree.add_node(&bar, LayoutParams { rules: BoxRules { max: Xy::new(Some(Size::Pixels(Lu::px(120))), None), ..(flex(Size::Pixels(Lu::px(100)), Factor::ONE, Factor::ONE)).rules }, ..flex(Size::Pixels(Lu::px(100)), Factor::ONE, Factor::ONE) }).unwrap();
    let free = tree.add_node(&bar, flex(Size::Pixels(Lu::px(100)), Factor::ONE, Factor::ONE)).unwrap();
    let rigid = tree.add_node(&bar, flex(Size::Pixels(Lu::px(50)), Factor::ZERO, Factor::ONE)).unwrap();
    solve(&mut tree);
    // 150 free: the capped one stops at 120, the free one takes 130 more.
    assert_widths(&tree, &[&capped, &free, &rigid], &[Lu::px(120), Lu::px(230), Lu::px(50)]);
    // The row narrows to 200: 50 over, by factor times basis 100:100:50.
    tree.update_node_params(&bar, row(Lu::px(200))).unwrap();
    solve(&mut tree);
    assert_widths(&tree, &[&capped, &free, &rigid], &[Lu::px(80), Lu::px(80), Lu::px(40)]);
}

/// A content basis: the item's text is its basis, and it grows from there.
#[test]
fn a_flex_item_grows_from_its_content() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, row(Lu::px(200))).unwrap();
    let text = tree.add_node_with_context(&bar, LayoutParams { measure: Measure { text: TextContent::Fixed, ..(flex(Size::FitContent, Factor::ONE, Factor::ONE)).measure }, ..flex(Size::FitContent, Factor::ONE, Factor::ONE) }, "aaaa").unwrap();
    let other = tree.add_node(&bar, flex(Size::Pixels(Lu::px(40)), Factor::ONE, Factor::ONE)).unwrap();
    solve(&mut tree);
    // Bases 28.8 and 40, 131.2 free, half each.
    let half = (Lu::px(200) - Lu::px(4) * CHAR - Lu::px(40)) / Lu::px(2);
    assert_widths(&tree, &[&text, &other], &[Lu::px(4) * CHAR + half, Lu::px(40) + half]);
}


/// A basis of its own (`flex-basis: 50px`): a content-sized row sums what
/// its items contribute, their sizes clamped by their bases (css-flexbox
/// §9.9.1: a basis caps an item that cannot grow), then each flexes from
/// its basis.
#[test]
fn a_content_sized_row_counts_sizes_clamped_by_bases() {
    let mut tree = Tree::new();
    let root = tree.root();
    let bar = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let based = |size: Size, basis: i32, grow: Factor| LayoutParams {
        rules: BoxRules { size: Xy::new(size, Size::Pixels(Lu::px(10))), rule: Xy::new(SizeRule { base: SizeBase::Flex { shrink: Factor::ONE, basis: Some(Lu::px(basis)) }, ..SizeRule::DEFAULT }, SizeRule::DEFAULT), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { fill_weight: grow, ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    };
    // Empty, basis 50, no growing: contributes min(0, 50) = 0.
    let empty = tree.add_node(&bar, based(Size::FitContent, 50, Factor::ZERO)).unwrap();
    // 30 wide, basis 0, growing: contributes its 30, then grows from 0.
    let sized = tree.add_node(&bar, based(Size::Pixels(Lu::px(30)), 0, Factor::ONE)).unwrap();
    tree.solve_layout_with_measure(WINDOW, measure_monospace_text).unwrap();
    assert_eq!(width(&tree, &bar), Lu::px(30));
    // The row is 30; bases 50 and 0 overflow it by 20, taken from the
    // empty one (factor times basis 50 : 0), down to its size floor.
    assert_widths(&tree, &[&empty, &sized], &[Lu::px(30), Lu::ZERO]);
}
