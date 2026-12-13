//! The semantics of each kind of sizing cycle (`docs/history/FRAMEWORK.md` §13): a named
//! cut where a reader of a slot still open sees its provisional value, or a
//! fixpoint where the cycle is an iteration.
use craft_layout::*;

fn stack(axis: Axis) -> ChildrenLayout {
    ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }
}

fn height(tree: &LayoutTree<()>, n: &NodeId) -> Lu {
    let r = tree.layout(n).unwrap();
    r.y[1] - r.y[0]
}

/// A fraction of a content-sized stack: a fixpoint, not a cut. The stack is
/// its fixed children over the space the fractions leave,
/// `fixed / (1 - Σ fractions)`, iterated until it settles (`fit_stack`).
#[test]
fn fractions_of_a_fitting_stack_are_a_fixpoint() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let col = NodeId::from(tree.add_node(&root, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(100)), Size::FitContent), ..LayoutParams::DEFAULT.rules }, layout: ChildrenParams { arrangement: stack(Axis::Y), ..LayoutParams::DEFAULT.layout }, ..LayoutParams::DEFAULT }).unwrap());
    let fixed = NodeId::from(tree.add_node(&col, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(60))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap());
    let frac = NodeId::from(tree.add_node(&col, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Frac(Factor::from_f64(0.25))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap());
    let stats = tree.solve_layout(Xy::new(Lu::px(800), Lu::px(600))).unwrap();
    assert!(tree.warnings().is_empty(), "{:?}", tree.warnings());
    assert!(stats.ordered, "an ordered frame: the fixpoint is local to the stack");
    assert_eq!(height(&tree, &fixed), Lu::px(60));
    assert_eq!(height(&tree, &col), Lu::px(80), "60 / (1 - 0.25)");
    assert_eq!(height(&tree, &frac), Lu::px(20), "a quarter of it");
}

/// A cut: a ratio on both axes reads itself. The read of the slot still open
/// sees its provisional value (zero), so the box is empty, and the cycle is
/// reported twice: as a ratio on both axes and as a cycle on X.
#[test]
fn a_ratio_on_both_axes_is_cut_and_reported() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let n = NodeId::from(tree.add_node(&root, LayoutParams { rules: BoxRules { size: Xy::new(Size::AspectRatio(Factor::whole(2)), Size::AspectRatio(Factor::HALF)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap());
    tree.solve_layout(Xy::new(Lu::px(800), Lu::px(600))).unwrap();
    let r = tree.layout(&n).unwrap();
    assert_eq!((r.x[1] - r.x[0], r.y[1] - r.y[0]), (Lu::ZERO, Lu::ZERO));
    assert!(tree.warnings().iter().any(|w| matches!(w, LayoutWarning::AspectRatioOnBothAxes { .. })));
    assert!(tree.warnings().iter().any(|w| matches!(w, LayoutWarning::Cycle { axis: Axis::X, .. })));
}

/// Not a cycle: a Fill does not contribute to its parent's content size
/// (`Form::contributes_to_intrinsic`), so a parent that fits only a Fill
/// collapses to nothing, the Fill fills nothing, and the collapse is
/// reported.
#[test]
fn a_fill_does_not_size_the_parent_that_fits_it() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let p = NodeId::from(tree.add_node(&root, LayoutParams { rules: BoxRules { size: Xy::new(Size::FitContent, Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap());
    let c = NodeId::from(tree.add_node(&p, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap());
    tree.solve_layout(Xy::new(Lu::px(800), Lu::px(600))).unwrap();
    let w = |n: &NodeId| { let r = tree.layout(n).unwrap(); r.x[1] - r.x[0] };
    assert_eq!((w(&p), w(&c)), (Lu::ZERO, Lu::ZERO));
    assert!(tree.warnings().iter().any(|w| matches!(w, LayoutWarning::FitContentCollapsed { axis: Axis::X, .. })));
    assert!(!tree.warnings().iter().any(|w| matches!(w, LayoutWarning::Cycle { .. })));
}
