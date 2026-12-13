//! The layout grammar is noncircular on every document a frame accepts, but
//! not ordered in Kastens's sense: one production needs its two axes in
//! opposite orders in two contexts (`docs/history/FRAMEWORK.md` §4.4). So ordered frames
//! certify instances (`ordered_plan::settle`), not productions.
use craft_layout::*;

fn stack(axis: Axis) -> ChildrenLayout {
    ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }
}

/// P: a row that fits its content across and fills its parent down.
fn p() -> LayoutParams {
    LayoutParams { rules: BoxRules { size: Xy::new(Size::FitContent, Size::Fill), ..LayoutParams::DEFAULT.rules }, layout: ChildrenParams { arrangement: stack(Axis::X), ..LayoutParams::DEFAULT.layout }, ..LayoutParams::DEFAULT }
}

fn measure(_: NodeId, area: Option<&mut Lu>, input: ContentMeasureInput) -> Xy<Lu> {
    match (area, input.known_dimensions.x) {
        (Some(area), Some(width)) if width > Lu::ZERO => Xy::new(Lu::ZERO, *area / width),
        _ => Xy::new(Lu::ZERO, Lu::ZERO),
    }
}

/// The ordered frame's layout equals the scheduler's on the same tree.
fn matches_full(tree: &mut LayoutTree<Lu>, window: Xy<Lu>, nodes: &[NodeId]) {
    let ordered: Vec<_> = nodes.iter().map(|n| tree.layout(n).unwrap()).collect();
    let _ = tree.set_ordered_frames(false);
    let stats = tree.solve_layout_with_content_measure(window, measure).unwrap();
    assert!(!stats.ordered);
    let scheduled: Vec<_> = nodes.iter().map(|n| tree.layout(n).unwrap()).collect();
    assert_eq!(ordered, scheduled);
}

/// Document 1: P's child takes its width from its height (a ratio) and
/// fills P's height. P's Y Final comes before P's X content size.
#[test]
fn a_ratio_child_orders_y_before_x() {
    let window = Xy::new(Lu::px(800), Lu::px(300));
    let mut tree = LayoutTree::<Lu>::new();
    let root = tree.root();
    let p = NodeId::from(tree.add_node(&root, p()).unwrap());
    let a = NodeId::from(tree.add_node(&p, LayoutParams { rules: BoxRules { size: Xy::new(Size::AspectRatio(Factor::HALF), Size::Fill), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap());
    let stats = tree.solve_layout_with_content_measure(window, measure).unwrap();
    assert!(stats.ordered, "{stats:?}");
    let pl = tree.layout(&p).unwrap();
    assert_eq!(pl.x[1] - pl.x[0], Lu::px(150), "P fits its child, whose width is half P's height");
    matches_full(&mut tree, window, &[p, a]);
}

/// Document 2: P's parent measures its height from its width. P's X content
/// size comes before P's Y Final.
#[test]
fn a_height_for_width_parent_orders_x_before_y() {
    let window = Xy::new(Lu::px(800), Lu::px(300));
    let mut tree = LayoutTree::<Lu>::new();
    let root = tree.root();
    let q = NodeId::from(tree.add_node_with_context(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        measure: Measure { custom: ContentMeasure::HeightForWidth, ..LayoutParams::DEFAULT.measure },
        ..LayoutParams::DEFAULT
    }, Lu::px(12000)).unwrap());
    let p = NodeId::from(tree.add_node(&q, p()).unwrap());
    let label = NodeId::from(tree.add_node(&p, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(100)), Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap());
    let stats = tree.solve_layout_with_content_measure(window, measure).unwrap();
    assert!(stats.ordered, "{stats:?}");
    let pl = tree.layout(&p).unwrap();
    assert_eq!((pl.x[1] - pl.x[0], pl.y[1] - pl.y[0]), (Lu::px(100), Lu::px(120)), "Q is 100 wide, so 120 tall, and P fills it");
    matches_full(&mut tree, window, &[q, p, label]);
}

/// Both contexts at once: P's X waits for its Y through the ratio child,
/// and its Y waits for its X through the parent. A real cycle, reported.
#[test]
fn both_contexts_at_once_are_a_cycle() {
    let window = Xy::new(Lu::px(800), Lu::px(300));
    let mut tree = LayoutTree::<Lu>::new();
    let root = tree.root();
    let q = NodeId::from(tree.add_node_with_context(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        measure: Measure { custom: ContentMeasure::HeightForWidth, ..LayoutParams::DEFAULT.measure },
        ..LayoutParams::DEFAULT
    }, Lu::px(12000)).unwrap());
    let p = NodeId::from(tree.add_node(&q, p()).unwrap());
    tree.add_node(&p, LayoutParams { rules: BoxRules { size: Xy::new(Size::AspectRatio(Factor::HALF), Size::Fill), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    let stats = tree.solve_layout_with_content_measure(window, measure).unwrap();
    assert!(!stats.ordered, "a cyclic document is not an ordered frame: {stats:?}");
    assert!(tree.warnings().iter().any(|w| matches!(w, LayoutWarning::Cycle { .. })), "{:?}", tree.warnings());
}
