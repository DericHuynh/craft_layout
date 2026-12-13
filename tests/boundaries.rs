//! Relayout boundaries (`docs/history/FRAMEWORK.md` §12.2): `LayoutTree::relayout_boundary`
//! derives them from the reads the layout grammar declares. An edit inside a
//! boundary's subtree that leaves it a boundary changes no layout outside it
//! (`attribute_grammar::closed_regions_keep_edits`), which the random test
//! checks against the solver.
use craft_layout::*;
use rand::{Rng, SeedableRng, rngs::StdRng};

fn fixed(w: Lu, h: Lu) -> LayoutParams {
    LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(w), Size::Pixels(h)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }
}

#[test]
fn a_fixed_box_in_a_fixed_free_parent_is_a_boundary() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let panel = NodeId::from(tree.add_node(&root, fixed(Lu::px(300), Lu::px(200))).unwrap());
    let card = NodeId::from(tree.add_node(&panel, fixed(Lu::px(100), Lu::px(50))).unwrap());
    tree.add_node(&card, LayoutParams { rules: BoxRules { size: Xy::new(Size::FitContent, Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    tree.solve_layout(Xy::new(Lu::px(400), Lu::px(400))).unwrap();
    assert_eq!(tree.relayout_boundary(&card).unwrap(), Some(true));
    assert_eq!(tree.relayout_boundary(&root).unwrap(), Some(true));
}

#[test]
fn a_child_its_parent_fits_is_not_a_boundary() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let fit = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    };
    let column = NodeId::from(tree.add_node(&root, fit).unwrap());
    let row = NodeId::from(tree.add_node(&column, fixed(Lu::px(100), Lu::px(20))).unwrap());
    tree.solve_layout(Xy::new(Lu::px(400), Lu::px(400))).unwrap();
    assert_eq!(tree.relayout_boundary(&row).unwrap(), Some(false));
}

fn random_params(rng: &mut StdRng, depth: u32) -> LayoutParams {
    let size = |rng: &mut StdRng| match rng.random_range(0..5) {
        0 => Size::FitContent,
        1 => Size::Fill,
        _ => Size::Pixels(Lu::px(rng.random_range(5..120) as i32) + Lu::HALF),
    };
    let children_layout = if depth > 3 { ChildrenLayout::Free } else {
        match rng.random_range(0..3) {
            0 => ChildrenLayout::Free,
            1 => ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::px(2), lines: None },
            _ => ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Center, spacing: Lu::ONE, lines: None },
        }
    };
    LayoutParams { rules: BoxRules { size: Xy::new(size(rng), size(rng)), ..LayoutParams::DEFAULT.rules }, layout: ChildrenParams { arrangement: children_layout, ..LayoutParams::DEFAULT.layout }, ..LayoutParams::DEFAULT }
}

/// Preorder ids and rectangles.
fn snapshot(tree: &LayoutTree<()>) -> Vec<(NodeId, Option<XyRect>)> {
    let mut out = Vec::new();
    let mut stack = vec![tree.root()];
    while let Some(node) = stack.pop() {
        out.push((node.clone(), tree.layout(&node).ok()));
        let children: Vec<NodeId> = tree.children(&node).unwrap().map(NodeId::from).collect();
        stack.extend(children.into_iter().rev());
    }
    out
}

fn subtree(tree: &LayoutTree<()>, top: &NodeId) -> Vec<NodeId> {
    let mut out = Vec::new();
    let mut stack = vec![top.clone()];
    while let Some(node) = stack.pop() {
        stack.extend(tree.children(&node).unwrap().map(NodeId::from));
        out.push(node);
    }
    out
}

#[test]
fn edits_inside_a_boundary_stay_inside() {
    let mut boundaries = 0;
    let mut kept = 0;
    for seed in 0..40u64 {
        let mut rng = StdRng::seed_from_u64(seed);
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        let mut nodes = vec![(root.clone(), 0u32)];
        for _ in 0..40 {
            let (parent, depth) = nodes[rng.random_range(0..nodes.len())].clone();
            let child = NodeId::from(tree.add_node(&parent, random_params(&mut rng, depth + 1)).unwrap());
            nodes.push((child, depth + 1));
        }
        tree.solve_layout(Xy::new(Lu::px(500), Lu::px(400))).unwrap();
        for (candidate, _) in nodes.clone() {
            if candidate == root || tree.relayout_boundary(&candidate).unwrap() != Some(true) {
                continue;
            }
            boundaries += 1;
            let inside = subtree(&tree, &candidate);
            let before = snapshot(&tree);
            let target = inside[rng.random_range(0..inside.len())].clone();
            let depth = nodes.iter().find(|(n, _)| *n == target).map_or(1, |(_, d)| *d);
            let old = *tree.params(&target).unwrap();
            let mut new = random_params(&mut rng, depth);
            if target == candidate {
                // The boundary keeps its own size; what is inside changes.
                new.rules.size = old.rules.size;
            }
            tree.update_node_params(&target, new).unwrap();
            tree.solve_layout(Xy::new(Lu::px(500), Lu::px(400))).unwrap();
            // The edit may change what the boundary reads (a Fill child its
            // fitting parent skips becomes one it measures): the claim is
            // for a boundary that stays one.
            let still = tree.relayout_boundary(&candidate).unwrap() == Some(true);
            kept += usize::from(still);
            let after = snapshot(&tree);
            for ((id, a), (_, b)) in before.iter().zip(&after) {
                if still && !inside.contains(id) {
                    assert_eq!(a, b, "seed {seed}: editing inside {candidate:?} moved {id:?}");
                }
            }
            tree.update_node_params(&target, old).unwrap();
            tree.solve_layout(Xy::new(Lu::px(500), Lu::px(400))).unwrap();
        }
    }
    assert!(kept > 20, "edits that keep a boundary: {kept}");
    assert!(boundaries > 20, "the random trees have boundaries to test: {boundaries}");
}
