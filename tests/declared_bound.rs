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
        tree.solve_layout_with_measure(Xy::new(800.0, 600.0), measure).unwrap();
        for node in reachable(&tree) {
            let params = *tree.params(&node).unwrap();
            if params.disabled { continue; }
            let r = tree.layout(&node).unwrap();
            for (axis, extent) in [(Axis::X, r.x[1] - r.x[0]), (Axis::Y, r.y[1] - r.y[0])] {
                let bound = declared_bound(&params, axis);
                if bound.is_finite() {
                    bounded += 1;
                    assert!(extent <= bound + 1e-3 * bound.abs().max(1.0), "seed {seed}: {axis:?} extent {extent} past its bound {bound}: {params:?}");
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
    let base = LayoutParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..LayoutParams::DEFAULT };
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams {
        size: Xy::new(Size::Pixels(120.0), Size::Pixels(300.0)),
        children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: 4.0, lines: None },
        ..base
    }).unwrap();
    let declared = [
        LayoutParams { size: Xy::new(Size::Pixels(80.0), Size::Pixels(40.0)), max_size: Xy::new(Some(Size::Fill), None), ..base },
        LayoutParams { size: Xy::new(Size::Pixels(80.0), Size::Pixels(40.0)), max_size: Xy::new(Some(Size::Fill), None), ..base },
        LayoutParams { size: Xy::new(Size::Pixels(10.0), Size::Pixels(20.0)), min_size: Xy::new(Some(Size::Pixels(30.0)), Some(Size::Pixels(25.0))), ..base },
        LayoutParams { size: Xy::new(Size::Pixels(30.0), Size::Pixels(50.0)), turned: true, ..base },
        LayoutParams { size: Xy::new(Size::Pixels(30.0), Size::Pixels(50.0)), transform: Some(LayoutTransform { linear: Linear::rotation(30.0), fit: Fit::MaxArea }), ..base },
    ];
    let nodes: Vec<NodeId> = declared.iter().map(|p| tree.add_node(&root, *p).unwrap().into()).collect();
    tree.solve_layout(Xy::new(800.0, 600.0)).unwrap();
    for (node, params) in nodes.iter().zip(&declared) {
        let r = tree.layout(node).unwrap();
        for (axis, extent) in [(Axis::X, r.x[1] - r.x[0]), (Axis::Y, r.y[1] - r.y[0])] {
            let bound = declared_bound(params, axis);
            assert!(bound.is_finite() && extent <= bound + 1e-3, "{axis:?}: {extent} past {bound}: {params:?}");
        }
    }
    // No bound: content and parent-relative sizes, other minimums, a stretched base.
    let unbounded = [
        LayoutParams { size: Xy::new(Size::FitContent, Size::Fill), ..base },
        LayoutParams { size: Xy::new(Size::Pixels(10.0), Size::Pixels(10.0)), min_size: Xy::new(Some(Size::Fill), Some(Size::MinContent)), ..base },
    ];
    for params in unbounded {
        assert!(declared_bound(&params, Axis::X).is_infinite() && declared_bound(&params, Axis::Y).is_infinite(), "{params:?}");
    }
    let mut stretched = base;
    stretched.size = Xy::new(Size::Pixels(10.0), Size::Pixels(10.0));
    stretched.size_rule.x.base = SizeBase::Maximum;
    assert!(declared_bound(&stretched, Axis::X).is_infinite() && declared_bound(&stretched, Axis::Y) == 10.0);
}
