//! The semantics of each kind of sizing cycle (`FRAMEWORK.md` §13): a named
//! cut where a reader of a slot still open sees its provisional value, or a
//! fixpoint where the cycle is an iteration.
use craft_layout::*;

fn stack(axis: Axis) -> ChildrenLayout {
    ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing: 0.0, lines: None }
}

fn height(tree: &LayoutTree<()>, n: &NodeId) -> f32 {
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
    let col = NodeId::from(tree.add_node(&root, LayoutParams { size: Xy::new(Size::Pixels(100.0), Size::FitContent), children_layout: stack(Axis::Y), ..LayoutParams::DEFAULT }).unwrap());
    let fixed = NodeId::from(tree.add_node(&col, LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(60.0)), ..LayoutParams::DEFAULT }).unwrap());
    let frac = NodeId::from(tree.add_node(&col, LayoutParams { size: Xy::new(Size::Fill, Size::Frac(0.25)), ..LayoutParams::DEFAULT }).unwrap());
    let stats = tree.solve_layout(Xy::new(800.0, 600.0)).unwrap();
    assert!(tree.warnings().is_empty(), "{:?}", tree.warnings());
    assert!(stats.ordered, "an ordered frame: the fixpoint is local to the stack");
    assert_eq!(height(&tree, &fixed), 60.0);
    assert_eq!(height(&tree, &col), 80.0, "60 / (1 - 0.25)");
    assert_eq!(height(&tree, &frac), 20.0, "a quarter of it");
}

/// A cut: a ratio on both axes reads itself. The read of the slot still open
/// sees its provisional value (zero), so the box is empty, and the cycle is
/// reported twice: as a ratio on both axes and as a cycle on X.
#[test]
fn a_ratio_on_both_axes_is_cut_and_reported() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let n = NodeId::from(tree.add_node(&root, LayoutParams { size: Xy::new(Size::AspectRatio(2.0), Size::AspectRatio(0.5)), ..LayoutParams::DEFAULT }).unwrap());
    tree.solve_layout(Xy::new(800.0, 600.0)).unwrap();
    let r = tree.layout(&n).unwrap();
    assert_eq!((r.x[1] - r.x[0], r.y[1] - r.y[0]), (0.0, 0.0));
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
    let p = NodeId::from(tree.add_node(&root, LayoutParams { size: Xy::new(Size::FitContent, Size::Pixels(10.0)), ..LayoutParams::DEFAULT }).unwrap());
    let c = NodeId::from(tree.add_node(&p, LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(10.0)), ..LayoutParams::DEFAULT }).unwrap());
    tree.solve_layout(Xy::new(800.0, 600.0)).unwrap();
    let w = |n: &NodeId| { let r = tree.layout(n).unwrap(); r.x[1] - r.x[0] };
    assert_eq!((w(&p), w(&c)), (0.0, 0.0));
    assert!(tree.warnings().iter().any(|w| matches!(w, LayoutWarning::FitContentCollapsed { axis: Axis::X, .. })));
    assert!(!tree.warnings().iter().any(|w| matches!(w, LayoutWarning::Cycle { .. })));
}
