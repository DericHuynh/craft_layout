//! Edge cases of the batch scheduler, each frame checked against a fresh full
//! solve of a clone. A clone has no scheduler state, so its solve is the full
//! solver's answer.
//!
//! ```sh
//! cargo test --release --test batch_edges
//! SEQUENCES=3000 STEPS=40 SEED=3 cargo test --release --test batch_edges mixed
//! ```
#[path = "golden/corpus.rs"]
mod corpus;
use corpus::*;
use craft_layout::*;
use rand::{Rng, SeedableRng, rngs::StdRng};

type Words = Option<[[i64; 2]; 2]>;

/// Rectangle bits of every reachable node, in preorder.
fn rects(tree: &Tree) -> Vec<Words> {
    reachable(tree)
        .into_iter()
        .map(|n| tree.layout(&n).ok().map(|r| [r.x.map(Lu::units), r.y.map(Lu::units)]))
        .collect()
}

/// Cycle warnings as (preorder index, axis), sorted.
fn cycles(tree: &Tree) -> Vec<(usize, Option<Axis>)> {
    let order = reachable(tree);
    let index = |node: &NodeId| order.iter().position(|n| n == node).unwrap_or(usize::MAX);
    let mut out: Vec<_> = tree
        .warnings()
        .iter()
        .filter_map(|warning| match warning {
            LayoutWarning::Cycle { node, axis } => Some((index(node), Some(*axis))),
            LayoutWarning::AspectRatioOnBothAxes { node } => Some((index(node), None)),
            _ => None,
        })
        .collect();
    out.sort_by_key(|&(node, axis)| (node, axis.map(|a| a == Axis::Y)));
    out.dedup();
    out
}

/// The full solver's rectangles and cycle warnings for the same tree.
fn reference(tree: &Tree, window: Xy<Lu>) -> (Vec<Words>, Vec<(usize, Option<Axis>)>) {
    let mut fresh = tree.clone();
    fresh.solve_layout_with_measure(window, measure).unwrap();
    (rects(&fresh), cycles(&fresh))
}

/// Solve in place and compare with the full solver. Returns the frame's stats.
#[track_caller]
fn check(tree: &mut Tree, window: Xy<Lu>, label: &str) -> BatchLayoutStats {
    let stats = tree.solve_layout_with_measure(window, measure).unwrap();
    let (want, want_cycles) = reference(tree, window);
    let got = rects(tree);
    let differ = (0..got.len()).filter(|&k| got[k] != want[k]).count();
    assert_eq!(differ, 0, "{label}: {differ} of {} rectangles differ ({stats:?})", got.len());
    assert_eq!(cycles(tree), want_cycles, "{label}: cycle warnings differ");
    stats
}

/// Make the tree's next frames go through the batch scheduler. The full
/// solver declines cyclic trees, which then capture on their first frame.
fn engage(tree: &mut Tree, window: Xy<Lu>) {
    tree.solve_layout_with_measure(window, measure).unwrap();
    tree.invalidate();
    // A cyclic tree's first frame already captures; otherwise this one does.
    let stats = check(tree, window, "capture");
    assert!(stats.slots > 0, "capture {stats:?}");
}

fn px(width: Lu, height: Lu) -> LayoutParams {
    LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(width), Size::Pixels(height)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }
}

fn stack(axis: Axis) -> LayoutParams {
    LayoutParams {
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing: Lu::ONE, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }
}

/// Random edit sequences over every layout mode and every kind of edit, with
/// pixel scale changes, invalidation and idle frames mixed in. Cyclic trees
/// are kept: their warnings must match too.
#[test]
fn mixed_sequences_match_full_0() {
    mixed_sequences(0, 3);
}

#[test]
fn mixed_sequences_match_full_1() {
    mixed_sequences(1, 3);
}

#[test]
fn mixed_sequences_match_full_2() {
    mixed_sequences(2, 3);
}

/// Shard `shard` of `shards`: its share of the sequences, from its own seed
/// (`SEED` plus the shard).
fn mixed_sequences(shard: u64, shards: usize) {
    let sequences: usize = std::env::var("SEQUENCES").map_or(400usize, |v| v.parse().unwrap()).div_ceil(shards);
    let steps: usize = std::env::var("STEPS").map_or(16, |v| v.parse().unwrap());
    let seed: u64 = std::env::var("SEED").map_or(0xba7c_4ed9u64, |v| v.parse().unwrap()).wrapping_add(shard);
    // `ACYCLIC=1` skips trees that start cyclic, so warm edits of acyclic
    // trees get more of the budget.
    let acyclic_only = std::env::var_os("ACYCLIC").is_some();
    let mut rng = StdRng::seed_from_u64(seed);
    let mut kinds = std::collections::BTreeMap::<String, (usize, usize)>::new();
    let (mut frames, mut cyclic_frames) = (0usize, 0usize);
    for sequence in 0..sequences {
        let mut window = Xy::new(Lu::px(800), Lu::px(600));
        let mut tree = random_tree(&mut rng);
        if rng.random_bool(0.5) {
            let root = tree.root();
            let mut budget = rng.random_range(20..300);
            while budget > 0 {
                add_random_subtree(&mut tree, &mut rng, &root, 6, &mut budget);
            }
        }
        if rng.random_bool(0.3) {
            tree.set_pixel_scale(Some(PixelScale::try_from(Factor::from_f64(1.5)).unwrap()));
        }
        tree.solve_layout_with_measure(window, measure).unwrap();
        if acyclic_only && !cycles(&tree).is_empty() {
            continue;
        }
        let hot: Vec<NodeId> = reachable(&tree).into_iter().take(6).collect();
        for step in 0..steps {
            let label = format!("sequence {sequence} step {step}");
            match rng.random_range(0..40) {
                0 => {
                    let scale = [None, Some(Factor::ONE), Some(Factor::from_f64(1.25)), Some(Factor::whole(2))][rng.random_range(0..4)];
                    tree.set_pixel_scale(scale.map(|s| PixelScale::try_from(s).unwrap()));
                    check(&mut tree, window, &format!("{label} scale {scale:?}"));
                    continue;
                }
                1 => {
                    tree.invalidate();
                    check(&mut tree, window, &format!("{label} invalidate"));
                    continue;
                }
                2 => {
                    // An idle frame: nothing changed since the last solve.
                    let before = rects(&tree);
                    let stats = tree.solve_layout_with_measure(window, measure).unwrap();
                    assert!(!stats.rebuilt_graph, "{label}: idle frame rebuilt the graph");
                    assert_eq!(rects(&tree), before, "{label}: idle frame changed the layout");
                    continue;
                }
                _ => {}
            }
            let mutation = match rng.random_range(0..20) {
                0..=1 => Mutation::Window,
                2 => Mutation::Placement,
                3..=6 => Mutation::Number,
                7..=8 => Mutation::Content,
                9..=10 => Mutation::Add,
                11..=12 => Mutation::Remove,
                13 => Mutation::Move,
                14..=15 => Mutation::SizeKind,
                16..=17 => Mutation::Layout,
                _ => Mutation::Toggle,
            };
            mutate(&mut tree, &mut window, &mut rng, mutation, &hot);
            let stats = check(&mut tree, window, &format!("{label} {mutation:?}"));
            frames += 1;
            if !cycles(&tree).is_empty() {
                cyclic_frames += 1;
            }
            let entry = kinds.entry(format!("{mutation:?}")).or_default();
            if stats.rebuilt_graph { entry.1 += 1 } else { entry.0 += 1 }
        }
    }
    println!("{frames} frames ({cyclic_frames} cyclic); (retained, rebuilt) per edit: {kinds:?}");
}

#[test]
fn a_root_only_tree_edits_and_resizes() {
    let mut tree = Tree::new();
    let root = tree.root();
    let window = Xy::new(Lu::px(320), Lu::px(200));
    engage(&mut tree, window);
    for (index, window) in [Xy::new(Lu::from_px(321.5), Lu::from_px(199.25)), Xy::new(Lu::ONE, Lu::ONE), Xy::new(Lu::px(4096), Lu::px(3))].into_iter().enumerate() {
        check(&mut tree, window, &format!("resize {index}"));
    }
    let mut params = *tree.params(&root).unwrap();
    params.rules.padding = Xy::new([Lu::px(3), Lu::px(4)], [Lu::px(5), Lu::px(6)]);
    tree.update_node_params(&root, params).unwrap();
    check(&mut tree, window, "padding");
}

#[test]
fn degenerate_windows_match_full() {
    let mut tree = Tree::new();
    let root = tree.root();
    tree.update_node_params(&root, stack(Axis::X)).unwrap();
    let fill = LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Frac(Factor::HALF)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT };
    for _ in 0..3 {
        tree.add_node(&root, fill).unwrap();
    }
    tree.add_node(&root, px(Lu::px(40), Lu::px(30))).unwrap();
    engage(&mut tree, Xy::new(Lu::px(200), Lu::px(100)));
    for (index, window) in [
        Xy::new(Lu::ZERO, Lu::ZERO),
        Xy::new(Lu::ZERO, Lu::px(100)),
        Xy::new(Lu::px(10), Lu::HALF),
        Xy::new(Lu::px(10000000), Lu::px(10000000)),
        Xy::new(Lu::from_px(0.1), Lu::from_px(0.3)),
        Xy::new(Lu::px(200), Lu::px(100)),
    ]
    .into_iter()
    .enumerate()
    {
        check(&mut tree, window, &format!("window {index} {window:?}"));
    }
}

#[test]
fn emptying_and_refilling_a_parent() {
    let mut tree = Tree::new();
    let root = tree.root();
    tree.update_node_params(&root, stack(Axis::Y)).unwrap();
    let parent: NodeId = tree.add_node(&root, stack(Axis::X)).unwrap().into();
    let mut children: Vec<ChildId> = (0..6).map(|i| tree.add_node(&parent, px(Lu::px(10) + Lu::px(i as i32), Lu::px(8))).unwrap()).collect();
    let window = Xy::new(Lu::px(300), Lu::px(200));
    engage(&mut tree, window);
    // Remove from the front, the back and the middle until the parent is empty.
    for (step, at) in [0usize, 4, 1, 1, 0, 0].into_iter().enumerate() {
        let child = children.remove(at);
        tree.remove(&child).unwrap();
        check(&mut tree, window, &format!("remove {step}"));
    }
    assert_eq!(tree.children(&parent).unwrap().count(), 0);
    for step in 0..4 {
        tree.add_node(&parent, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(5))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
        check(&mut tree, window, &format!("refill {step}"));
    }
}

#[test]
fn moves_to_the_front_the_back_and_across_parents() {
    let mut tree = Tree::new();
    let root = tree.root();
    tree.update_node_params(&root, stack(Axis::Y)).unwrap();
    let left: NodeId = tree.add_node(&root, stack(Axis::X)).unwrap().into();
    let right: NodeId = tree.add_node(&root, stack(Axis::X)).unwrap().into();
    let nodes: Vec<ChildId> = (0..5).map(|i| tree.add_node(&left, px(Lu::px(7) * Lu::px((i + 1) as i32), Lu::px(6))).unwrap()).collect();
    let window = Xy::new(Lu::px(300), Lu::px(200));
    engage(&mut tree, window);
    tree.move_node(&nodes[4], Destination::Before(&nodes[0])).unwrap();
    check(&mut tree, window, "last to front");
    tree.move_node(&nodes[4], Destination::LastChildOf(&left)).unwrap();
    check(&mut tree, window, "front to last");
    tree.move_node(&nodes[2], Destination::LastChildOf(&right)).unwrap();
    check(&mut tree, window, "across parents");
    tree.move_node(&nodes[0], Destination::LastChildOf(&right)).unwrap();
    tree.move_node(&nodes[1], Destination::Before(&nodes[2])).unwrap();
    check(&mut tree, window, "two moves in one frame");
    let left_child: ChildId = left.as_child().unwrap();
    tree.move_node(&left_child, Destination::LastChildOf(&right)).unwrap();
    check(&mut tree, window, "a subtree into its sibling");
}

#[test]
fn no_op_edits_keep_the_layout() {
    let mut tree = Tree::new();
    let root = tree.root();
    tree.update_node_params(&root, stack(Axis::X)).unwrap();
    let text = tree
        .add_node_with_context(&root, LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::FitContent), ..LayoutParams::DEFAULT.rules }, measure: Measure { text: TextContent::Fixed, ..LayoutParams::DEFAULT.measure }, ..LayoutParams::DEFAULT }, 7)
        .unwrap();
    let plain = tree.add_node(&root, px(Lu::px(20), Lu::px(10))).unwrap();
    let window = Xy::new(Lu::px(300), Lu::px(200));
    engage(&mut tree, window);
    let before = rects(&tree);
    let same = *tree.params(&plain).unwrap();
    tree.update_node_params(&plain, same).unwrap();
    check(&mut tree, window, "identical params");
    tree.mark_content_changed(&plain).unwrap();
    check(&mut tree, window, "content change without text");
    tree.mark_content_changed(&text).unwrap();
    check(&mut tree, window, "content change with the same text");
    tree.update_node_context(&text, Some(7)).unwrap();
    check(&mut tree, window, "same context");
    assert_eq!(rects(&tree), before);
}

#[test]
fn a_deep_chain_edits_at_both_ends() {
    let mut tree = Tree::new();
    let root = tree.root();
    let fit = LayoutParams {
        rules: BoxRules { size: Xy::new_symm(Size::FitContent), padding: Xy::new([Lu::ONE, Lu::ZERO], [Lu::ZERO, Lu::ONE]), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    };
    let mut chain = vec![NodeId::from(tree.add_node(&root, fit).unwrap())];
    for _ in 0..3000 {
        let next = tree.add_node(chain.last().unwrap(), fit).unwrap();
        chain.push(next.into());
    }
    let leaf = tree.add_node(chain.last().unwrap(), px(Lu::px(5), Lu::px(5))).unwrap();
    let window = Xy::new(Lu::px(9000), Lu::px(9000));
    engage(&mut tree, window);
    tree.update_node_params(&leaf, px(Lu::px(6), Lu::px(7))).unwrap();
    check(&mut tree, window, "leaf resize");
    let mut top = *tree.params(&chain[0]).unwrap();
    top.rules.padding = Xy::new([Lu::px(4), Lu::px(4)], [Lu::px(4), Lu::px(4)]);
    tree.update_node_params(&chain[0], top).unwrap();
    check(&mut tree, window, "top padding");
    tree.add_node(&chain[1500], px(Lu::px(3), Lu::px(3))).unwrap();
    check(&mut tree, window, "add in the middle");
}

#[test]
fn a_wide_row_edits_at_the_front_middle_and_end() {
    let mut tree = Tree::new();
    let root = tree.root();
    tree.update_node_params(&root, stack(Axis::X)).unwrap();
    let fill = LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(4))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT };
    let mut children: Vec<ChildId> = (0..20_000).map(|i| tree.add_node(&root, if i % 3 == 0 { fill } else { px(Lu::ONE, Lu::px(4)) }).unwrap()).collect();
    let window = Xy::new(Lu::px(30000), Lu::px(100));
    engage(&mut tree, window);
    tree.add_node(&root, px(Lu::px(2), Lu::px(4))).unwrap();
    check(&mut tree, window, "append");
    let last = children.pop().unwrap();
    tree.remove(&last).unwrap();
    check(&mut tree, window, "remove an old last child");
    let first = children.remove(0);
    tree.remove(&first).unwrap();
    check(&mut tree, window, "remove the first");
    tree.move_node(&children[10_000], Destination::Before(&children[0])).unwrap();
    check(&mut tree, window, "move the middle to the front");
    tree.update_node_params(&children[5_000], fill).unwrap();
    check(&mut tree, window, "a middle child becomes Fill");
}

#[test]
fn a_cycle_appears_and_disappears_in_a_warm_sequence() {
    let mut tree = Tree::new();
    let root = tree.root();
    tree.update_node_params(&root, stack(Axis::Y)).unwrap();
    let parent: NodeId = tree
        .add_node(&root, LayoutParams { rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), ..(stack(Axis::X)).rules }, ..stack(Axis::X) })
        .unwrap()
        .into();
    let child = tree.add_node(&parent, px(Lu::px(30), Lu::px(20))).unwrap();
    let sibling = tree.add_node(&parent, px(Lu::px(10), Lu::px(20))).unwrap();
    let window = Xy::new(Lu::px(300), Lu::px(200));
    engage(&mut tree, window);
    // The child's width now reads its FitContent parent, which reads the child.
    tree.update_node_params(&child, LayoutParams { rules: BoxRules { size: Xy::new(Size::Frac(Factor::HALF), Size::Pixels(Lu::px(20))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    check(&mut tree, window, "cycle appears");
    tree.update_node_params(&sibling, px(Lu::px(12), Lu::px(21))).unwrap();
    check(&mut tree, window, "edit beside the cycle");
    tree.update_node_params(&child, px(Lu::px(31), Lu::px(20))).unwrap();
    check(&mut tree, window, "cycle removed");
    assert!(cycles(&tree).is_empty());
    let mut params = *tree.params(&child).unwrap();
    params.rules.size.x = Size::AspectRatio(Factor::ONE);
    params.rules.size.y = Size::AspectRatio(Factor::ONE);
    tree.update_node_params(&child, params).unwrap();
    check(&mut tree, window, "aspect ratio on both axes");
    tree.remove(&child).unwrap();
    check(&mut tree, window, "cyclic node removed");
    assert!(cycles(&tree).is_empty());
}

#[test]
fn hiding_and_showing_every_child() {
    let mut tree = Tree::new();
    let root = tree.root();
    tree.update_node_params(&root, stack(Axis::Y)).unwrap();
    let children: Vec<ChildId> = (0..8)
        .map(|i| tree.add_node(&root, if i % 2 == 0 { LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Fill), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT } } else { px(Lu::px(10), Lu::px(12)) }).unwrap())
        .collect();
    let window = Xy::new(Lu::px(300), Lu::px(200));
    engage(&mut tree, window);
    for (step, child) in children.iter().enumerate() {
        let mut params = *tree.params(child).unwrap();
        params.node.disabled = true;
        tree.update_node_params(child, params).unwrap();
        check(&mut tree, window, &format!("hide {step}"));
    }
    for (step, child) in children.iter().rev().enumerate() {
        let mut params = *tree.params(child).unwrap();
        params.node.disabled = false;
        tree.update_node_params(child, params).unwrap();
        check(&mut tree, window, &format!("show {step}"));
    }
}

#[test]
fn many_edits_in_one_frame() {
    let mut rng = StdRng::seed_from_u64(0x0e11);
    for case in 0..150 {
        let mut window = Xy::new(Lu::px(800), Lu::px(600));
        let mut tree = random_tree(&mut rng);
        engage(&mut tree, window);
        let hot: Vec<NodeId> = reachable(&tree).into_iter().take(6).collect();
        for _ in 0..rng.random_range(2..12) {
            let mutation = STRUCTURAL_MUTATIONS
                .iter()
                .chain(&VALUE_MUTATIONS)
                .nth(rng.random_range(0..10))
                .copied()
                .unwrap();
            mutate(&mut tree, &mut window, &mut rng, mutation, &hot);
        }
        check(&mut tree, window, &format!("case {case}"));
    }
}

/// Large graphs with only a few edges keep sparse rows, and growing past the
/// sparse budget promotes them to compressed rows. Every frame matches a full
/// solve across both layouts and the switches between them.
#[test]
fn sparse_and_promoted_rows_match_full() {
    let mut rng = StdRng::seed_from_u64(11);
    let mut tree = Tree::new();
    let root = tree.root();
    let fill = LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(3))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT };
    let leaves: Vec<ChildId> = (0..300).map(|i| tree.add_node(&root, px(Lu::ONE + Lu::px((i % 7) as i32), Lu::px(2))).unwrap()).collect();
    let window = Xy::new(Lu::px(500), Lu::px(400));
    engage(&mut tree, window);
    for step in 0..200 {
        match step % 50 {
            // A burst of Fill leaves crosses the sparse budget.
            25 => {
                for _ in 0..rng.random_range(20..60) {
                    let leaf = &leaves[rng.random_range(0..leaves.len())];
                    tree.update_node_params(leaf, fill).unwrap();
                }
            }
            // Clearing them returns to sparse rows.
            0 | 40 => {
                for leaf in &leaves {
                    tree.update_node_params(leaf, px(Lu::px(2), Lu::px(2))).unwrap();
                }
            }
            _ => {
                let leaf = &leaves[rng.random_range(0..leaves.len())];
                let params = if rng.random_bool(0.3) { fill } else { px(Lu::px(rng.random_range(1..9u32) as i32), Lu::px(2)) };
                tree.update_node_params(leaf, params).unwrap();
            }
        }
        if step % 7 == 0 {
            tree.add_node(&root, if rng.random_bool(0.3) { fill } else { px(Lu::px(3), Lu::px(3)) }).unwrap();
        }
        check(&mut tree, window, &format!("step {step}"));
    }
}
