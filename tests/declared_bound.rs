//! The declared bound (`geometry::declared_bound`, `GEOMETRY.md` §4): a
//! node's box along an axis is never larger than its `Pixels` size (or its
//! `Pixels` minimum, if larger) when it declares no other minimum and no
//! stretched base. A contained node's insets on one axis read its declared
//! bound on the other in place of its box there, which is safe because the
//! insets only grow with the corners' radii. The finisher caps a
//! corner-avoiding node's Final at the bound (`sizing_finish::capped_extent`),
//! so it holds there by construction; this checks it holds for every node
//! over the golden corpus's random trees, so the cap never binds.

#[path = "golden/corpus.rs"]
#[allow(dead_code)]
mod corpus;

use corpus::*;
use craft_layout::*;
use rand::SeedableRng;
use rand::rngs::StdRng;

#[test]
fn a_declared_size_bounds_the_box() {
    let mut bounded = 0;
    for seed in 0..600 {
        let mut rng = StdRng::seed_from_u64(seed);
        let mut tree = random_tree(&mut rng);
        tree.solve_layout_with_measure(Xy::new(Lu::px(800), Lu::px(600)), measure).unwrap();
        for node in reachable(&tree) {
            let params = *tree.params(&node).unwrap();
            if params.node.disabled { continue; }
            let r = tree.layout(&node).unwrap();
            for (axis, extent) in [(Axis::X, r.x[1] - r.x[0]), (Axis::Y, r.y[1] - r.y[0])] {
                let bound = declared_bound(&params, axis);
                if bound.is_finite() {
                    bounded += 1;
                    assert!(extent <= bound + Lu::from_px(1e-3) * bound.abs().max(Lu::ONE), "seed {seed}: {axis:?} extent {extent} past its bound {bound}: {params:?}");
                }
            }
        }
    }
    assert!(bounded > 5_000, "{bounded}");
}

/// The cases the corpus does not generate: a cramped stack of `Pixels`
/// children capped by `Fill`, a `Pixels` minimum above the size, turned and
/// transformed nodes; and the declarations that give no bound.
#[test]
fn the_bound_holds_where_it_is_declared_and_is_absent_elsewhere() {
    let base = LayoutParams { item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT };
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(120)), Size::Pixels(Lu::px(300))), ..base.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::px(4), lines: None }, ..base.layout },
        ..base
    }).unwrap();
    let declared = [
        LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(80)), Size::Pixels(Lu::px(40))), max: Xy::new(Some(Size::Fill), None), ..base.rules }, ..base },
        LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(80)), Size::Pixels(Lu::px(40))), max: Xy::new(Some(Size::Fill), None), ..base.rules }, ..base },
        LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(10)), Size::Pixels(Lu::px(20))), min: Xy::new(Some(Size::Pixels(Lu::px(30))), Some(Size::Pixels(Lu::px(25)))), ..base.rules }, ..base },
        LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(30)), Size::Pixels(Lu::px(50))), ..base.rules }, node: NodeParams { turned: true, ..base.node }, ..base },
        LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(30)), Size::Pixels(Lu::px(50))), ..base.rules }, node: NodeParams { transform: Some(LayoutTransform { linear: Linear::rotation(Factor::whole(30)), fit: Fit::MaxArea }), ..base.node }, ..base },
    ];
    let nodes: Vec<NodeId> = declared.iter().map(|p| tree.add_node(&root, *p).unwrap().into()).collect();
    tree.solve_layout(Xy::new(Lu::px(800), Lu::px(600))).unwrap();
    for (node, params) in nodes.iter().zip(&declared) {
        let r = tree.layout(node).unwrap();
        for (axis, extent) in [(Axis::X, r.x[1] - r.x[0]), (Axis::Y, r.y[1] - r.y[0])] {
            let bound = declared_bound(params, axis);
            assert!(bound.is_finite() && extent <= bound + Lu::from_px(1e-3), "{axis:?}: {extent} past {bound}: {params:?}");
        }
    }
    // No bound: content and parent-relative sizes, other minimums, a stretched base.
    let unbounded = [
        LayoutParams { rules: BoxRules { size: Xy::new(Size::FitContent, Size::Fill), ..base.rules }, ..base },
        LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(10)), Size::Pixels(Lu::px(10))), min: Xy::new(Some(Size::Fill), Some(Size::MinContent)), ..base.rules }, ..base },
    ];
    for params in unbounded {
        assert!(declared_bound(&params, Axis::X).is_infinite() && declared_bound(&params, Axis::Y).is_infinite(), "{params:?}");
    }
    let mut stretched = base;
    stretched.rules.size = Xy::new(Size::Pixels(Lu::px(10)), Size::Pixels(Lu::px(10)));
    stretched.rules.rule.x.base = SizeBase::Maximum;
    assert!(declared_bound(&stretched, Axis::X).is_infinite() && declared_bound(&stretched, Axis::Y) == Lu::px(10));
}
