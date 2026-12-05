//! Claims about problems web layout engines are known for, checked against
//! craft_layout.

use craft_layout::{BoxRules, ChildrenParams, Measure};
use craft_layout::{Arrange, Axis, ChildrenLayout, LayoutParams, LayoutTree, Lu, NodeId, Size, TextContent, Xy};

fn fit_stack(axis: Axis) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }
}

/// Content-sized stacks nested `depth` deep around one wrapping text, with
/// a fill sibling at every level. Returns the measurements of the cold
/// frame.
fn nested_measures(depth: usize) -> usize {
    let mut tree = LayoutTree::<()>::new();
    let mut parent: NodeId = tree.root();
    for level in 0..depth {
        let axis = if level % 2 == 0 { Axis::X } else { Axis::Y };
        let next = tree.add_node(&parent, fit_stack(axis)).unwrap();
        tree.add_node(&parent, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(2))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
        parent = *next;
    }
    let text = LayoutParams { rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), ..LayoutParams::DEFAULT.rules }, measure: Measure { text: TextContent::Wrapping, ..LayoutParams::DEFAULT.measure }, ..LayoutParams::DEFAULT };
    tree.add_node_with_context(&parent, text, ()).unwrap();
    let mut measured = 0;
    tree.solve_layout_with_measure(Xy::new(Lu::px(800), Lu::px(600)), |_, _, width| {
        measured += 1;
        Xy::new(width.map_or(Lu::px(120), |w| w.min(Lu::px(120))), Lu::px(16))
    })
    .unwrap();
    measured
}

/// Nested content-sized flex containers cost the web exponential time in
/// old engines (each level measures its children's intrinsic sizes again).
/// Here each slot is computed once per frame from the dependency graph, so
/// the text is measured a constant number of times at any depth.
#[test]
fn nested_content_sized_stacks_measure_text_a_constant_number_of_times() {
    let shallow = nested_measures(2);
    let deep = nested_measures(40);
    assert!(shallow >= 1 && shallow <= 3, "measured {shallow} times at depth 2");
    assert_eq!(deep, shallow, "measurements grew with depth: {shallow} at depth 2, {deep} at depth 40");
}

/// Laying out the same inputs twice gives the same output, and an idle
/// frame does nothing (Chromium rewrote its layout, LayoutNG, to get this
/// idempotency).
#[test]
fn an_idle_frame_changes_nothing_and_measures_nothing() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let stack = tree.add_node(&root, fit_stack(Axis::X)).unwrap();
    let text = LayoutParams { rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), ..LayoutParams::DEFAULT.rules }, measure: Measure { text: TextContent::Wrapping, ..LayoutParams::DEFAULT.measure }, ..LayoutParams::DEFAULT };
    let leaf = tree.add_node_with_context(&stack, text, ()).unwrap();
    let window = Xy::new(Lu::px(300), Lu::px(200));
    tree.solve_layout_with_measure(window, |_, _, w| Xy::new(w.map_or(Lu::px(90), |w| w.min(Lu::px(90))), Lu::px(12))).unwrap();
    let before = tree.layout(&leaf).unwrap();
    let idle = tree.solve_layout_with_measure(window, |_, _, _| panic!("an idle frame measured text")).unwrap();
    assert_eq!(idle.computed, 0);
    assert_eq!(tree.layout(&leaf).unwrap(), before);
}
