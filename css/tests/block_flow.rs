//! CSS block flow lowered to columns (`craft_css::BlockFlow`): margins
//! collapse as CSS collapses them.

use craft_css::BlockFlow;
use craft_layout::*;

fn edges(start: Lu, end: Lu) -> [Margin; 2] {
    [Margin::px(start).unwrap(), Margin::px(end).unwrap()]
}

fn column() -> ChildrenLayout {
    ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }
}

fn rect(x: [Lu; 2], y: [Lu; 2]) -> XyRect {
    XyRect { x, y }
}

/// Adjacent margins combine (the largest positive plus the most negative),
/// an empty box lets its margins through, and `auto` inline margins center.
#[test]
fn margins_collapse_between_siblings_and_through_an_empty_box() {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), padding: Xy::new([Lu::px(5), Lu::px(5)], [Lu::ZERO; 2]), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: column(), ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let first = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { margin: Xy::new(edges(Lu::px(2), Lu::px(3)), edges(Lu::px(12), Lu::px(20))), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let empty = tree.add_node(&root, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::ZERO), Size::Pixels(Lu::ZERO)), ..LayoutParams::DEFAULT.rules }, layout: ChildrenParams { arrangement: column(), ..LayoutParams::DEFAULT.layout }, item: ItemParams { margin: Xy::new(edges(Lu::ZERO, Lu::ZERO), edges(Lu::px(-8), Lu::px(-15))), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT }).unwrap();
    let centered = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(30)), Size::Pixels(Lu::px(5))), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { margin: Xy::new(edges(Lu::ZERO, Lu::ZERO), edges(Lu::px(7), Lu::px(9))), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let mut flow = BlockFlow::new();
    flow.container(&root);
    // An empty block box: its margins pass through it.
    flow.container(&empty);
    flow.auto_margins(&centered, [true, true]);
    flow.lower(&mut tree).unwrap();

    tree.solve_layout(Xy::new_symm(Lu::px(100))).unwrap();
    assert_eq!(tree.layout(&first).unwrap(), rect([Lu::px(7), Lu::px(92)], [Lu::px(12), Lu::px(22)]), "the root's padding is no margin edge: 12 stays");
    // 20, -8, -15 and 7 meet: 20 - 15 = 5.
    assert_eq!(tree.layout(&centered).unwrap(), rect([Lu::px(35), Lu::px(65)], [Lu::px(27), Lu::px(32)]));
    assert_eq!(tree.layout(&root).unwrap().y, [Lu::ZERO, Lu::px(41)], "with the last bottom margin, 9");
    assert!(tree.warnings().is_empty(), "{:?}", tree.warnings());
}

/// A box that is a formatting context of its own, empty or not, keeps its
/// margins apart: an empty flex container (not marked a block container), an
/// empty scroll container and an empty `flow-root` (`BlockFlow::own_context`)
/// all separate the margins around them.
#[test]
fn a_formatting_context_of_its_own_does_not_let_margins_through() {
    for (scrolls, flow_root) in [(false, false), (true, false), (false, true)] {
        let mut tree: LayoutTree = LayoutTree::new();
        let root = tree.root();
        tree.update_node_params(&root, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules }, layout: ChildrenParams { arrangement: column(), ..LayoutParams::DEFAULT.layout }, ..LayoutParams::DEFAULT }).unwrap();
        let empty = tree.add_node(&root, LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), scrolls: Xy::new(scrolls, scrolls), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams { arrangement: column(), ..LayoutParams::DEFAULT.layout },
            item: ItemParams { margin: Xy::new(edges(Lu::ZERO, Lu::ZERO), edges(Lu::px(10), Lu::px(10))), ..LayoutParams::DEFAULT.item },
            ..LayoutParams::DEFAULT
        }).unwrap();
        let after = tree.add_node(&root, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(5))), ..LayoutParams::DEFAULT.rules }, item: ItemParams { margin: Xy::new(edges(Lu::ZERO, Lu::ZERO), edges(Lu::px(10), Lu::ZERO)), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT }).unwrap();
        let mut flow = BlockFlow::new();
        flow.container(&root);
        // Marked a block container only as a scroll container or a
        // `flow-root`: without the mark it stands for a flex container.
        if scrolls || flow_root { flow.container(&empty); }
        if flow_root { flow.own_context(&empty); }
        flow.lower(&mut tree).unwrap();
        tree.solve_layout(Xy::new_symm(Lu::px(100))).unwrap();
        // 10 above it, then its bottom 10 and the next top 10 meet: 10.
        assert_eq!(tree.layout(&empty).unwrap().y, [Lu::px(10), Lu::px(10)], "scrolls {scrolls}, flow-root {flow_root}");
        assert_eq!(tree.layout(&after).unwrap().y, [Lu::px(20), Lu::px(25)], "scrolls {scrolls}, flow-root {flow_root}");
    }
}

/// A first child's top margin passes to its container when nothing separates
/// them; padding does.
#[test]
fn nested_margins_collapse_with_their_container_unless_padding_separates_them() {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    let block = LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules }, layout: ChildrenParams { arrangement: column(), ..LayoutParams::DEFAULT.layout }, ..LayoutParams::DEFAULT };
    tree.update_node_params(&root, block).unwrap();
    let parent = tree.add_node(&root, LayoutParams { item: ItemParams { margin: Xy::new(edges(Lu::ZERO, Lu::ZERO), edges(Lu::px(7), Lu::px(8))), ..block.item }, ..block }).unwrap();
    let child = tree.add_node(&parent, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules },
        item: ItemParams { margin: Xy::new(edges(Lu::ZERO, Lu::ZERO), edges(Lu::px(12), Lu::px(18))), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }).unwrap();
    let lowered = |tree: &mut LayoutTree, parent_params: LayoutParams| {
        let mut flow = BlockFlow::new();
        flow.container(&root);
        flow.container(&parent);
        let source = parent_params;
        let child_source = LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules }, item: ItemParams { margin: Xy::new(edges(Lu::ZERO, Lu::ZERO), edges(Lu::px(12), Lu::px(18))), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT };
        flow.lower_from(tree, |node| if *node == *parent { Some(source) } else if *node == *child { Some(child_source) } else { None }).unwrap();
        tree.solve_layout(Xy::new_symm(Lu::px(100))).unwrap();
    };
    let parent_params = LayoutParams { item: ItemParams { margin: Xy::new(edges(Lu::ZERO, Lu::ZERO), edges(Lu::px(7), Lu::px(8))), ..block.item }, ..block };
    lowered(&mut tree, parent_params);
    assert_eq!(tree.layout(&parent).unwrap().y, [Lu::px(12), Lu::px(22)], "the child's 12 passes out, over the parent's 7");
    assert_eq!(tree.layout(&child).unwrap().y, [Lu::px(12), Lu::px(22)]);
    assert_eq!(tree.layout(&root).unwrap().y, [Lu::ZERO, Lu::px(40)], "and its 18 over 8 at the bottom");
    let padded = LayoutParams { rules: BoxRules { padding: Xy::new([Lu::ZERO; 2], [Lu::px(2), Lu::px(3)]), ..parent_params.rules }, ..parent_params };
    lowered(&mut tree, padded);
    assert_eq!(tree.layout(&parent).unwrap().y, [Lu::px(7), Lu::px(52)], "padding keeps the child's margins inside");
    assert_eq!(tree.layout(&child).unwrap().y, [Lu::px(21), Lu::px(31)]);
    assert_eq!(tree.layout(&root).unwrap().y, [Lu::ZERO, Lu::px(60)]);
}
