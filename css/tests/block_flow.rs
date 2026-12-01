//! CSS block flow lowered to columns (`craft_css::BlockFlow`): margins
//! collapse as CSS collapses them.

use craft_css::BlockFlow;
use craft_layout::*;

fn edges(start: f32, end: f32) -> [Margin; 2] {
    [Margin::px(start).unwrap(), Margin::px(end).unwrap()]
}

fn column() -> ChildrenLayout {
    ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: 0.0, lines: None }
}

fn rect(x: [f32; 2], y: [f32; 2]) -> XyRect {
    XyRect { x, y }
}

/// Adjacent margins combine (the largest positive plus the most negative),
/// an empty box lets its margins through, and `auto` inline margins center.
#[test]
fn margins_collapse_between_siblings_and_through_an_empty_box() {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        size: Xy::new(Size::Fill, Size::FitContent),
        children_layout: column(),
        padding: Xy::new([5.0, 5.0], [0.0; 2]),
        ..LayoutParams::DEFAULT
    }).unwrap();
    let first = tree.add_node(&root, LayoutParams {
        size: Xy::new(Size::Fill, Size::Pixels(10.0)),
        margin: Xy::new(edges(2.0, 3.0), edges(12.0, 20.0)),
        ..LayoutParams::DEFAULT
    }).unwrap();
    tree.add_node(&root, LayoutParams { size: Xy::new(Size::Pixels(0.0), Size::Pixels(0.0)), margin: Xy::new(edges(0.0, 0.0), edges(-8.0, -15.0)), ..LayoutParams::DEFAULT }).unwrap();
    let centered = tree.add_node(&root, LayoutParams {
        size: Xy::new(Size::Pixels(30.0), Size::Pixels(5.0)),
        margin: Xy::new(edges(0.0, 0.0), edges(7.0, 9.0)),
        ..LayoutParams::DEFAULT
    }).unwrap();
    let mut flow = BlockFlow::new();
    flow.container(&root);
    flow.auto_margins(&centered, [true, true]);
    flow.lower(&mut tree).unwrap();

    tree.solve_layout(Xy::new_symm(100.0)).unwrap();
    assert_eq!(tree.layout(&first).unwrap(), rect([7.0, 92.0], [12.0, 22.0]), "the root's padding is no margin edge: 12 stays");
    // 20, -8, -15 and 7 meet: 20 - 15 = 5.
    assert_eq!(tree.layout(&centered).unwrap(), rect([35.0, 65.0], [27.0, 32.0]));
    assert_eq!(tree.layout(&root).unwrap().y, [0.0, 41.0], "with the last bottom margin, 9");
    assert!(tree.warnings().is_empty(), "{:?}", tree.warnings());
}

/// A first child's top margin passes to its container when nothing separates
/// them; padding does.
#[test]
fn nested_margins_collapse_with_their_container_unless_padding_separates_them() {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    let block = LayoutParams { size: Xy::new(Size::Fill, Size::FitContent), children_layout: column(), ..LayoutParams::DEFAULT };
    tree.update_node_params(&root, block).unwrap();
    let parent = tree.add_node(&root, LayoutParams { margin: Xy::new(edges(0.0, 0.0), edges(7.0, 8.0)), ..block }).unwrap();
    let child = tree.add_node(&parent, LayoutParams {
        size: Xy::new(Size::Fill, Size::Pixels(10.0)),
        margin: Xy::new(edges(0.0, 0.0), edges(12.0, 18.0)),
        ..LayoutParams::DEFAULT
    }).unwrap();
    let lowered = |tree: &mut LayoutTree, parent_params: LayoutParams| {
        let mut flow = BlockFlow::new();
        flow.container(&root);
        flow.container(&parent);
        let source = parent_params;
        let child_source = LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(10.0)), margin: Xy::new(edges(0.0, 0.0), edges(12.0, 18.0)), ..LayoutParams::DEFAULT };
        flow.lower_from(tree, |node| if *node == *parent { Some(source) } else if *node == *child { Some(child_source) } else { None }).unwrap();
        tree.solve_layout(Xy::new_symm(100.0)).unwrap();
    };
    let parent_params = LayoutParams { margin: Xy::new(edges(0.0, 0.0), edges(7.0, 8.0)), ..block };
    lowered(&mut tree, parent_params);
    assert_eq!(tree.layout(&parent).unwrap().y, [12.0, 22.0], "the child's 12 passes out, over the parent's 7");
    assert_eq!(tree.layout(&child).unwrap().y, [12.0, 22.0]);
    assert_eq!(tree.layout(&root).unwrap().y, [0.0, 40.0], "and its 18 over 8 at the bottom");
    let padded = LayoutParams { padding: Xy::new([0.0; 2], [2.0, 3.0]), ..parent_params };
    lowered(&mut tree, padded);
    assert_eq!(tree.layout(&parent).unwrap().y, [7.0, 52.0], "padding keeps the child's margins inside");
    assert_eq!(tree.layout(&child).unwrap().y, [21.0, 31.0]);
    assert_eq!(tree.layout(&root).unwrap().y, [0.0, 60.0]);
}
