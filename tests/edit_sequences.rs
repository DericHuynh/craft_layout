//! Edit sequences solved in place against fresh full solves.
//!
//! Every frame is compared with a full solve of a clone.
//!
//! ```sh
//! cargo test --release --test edit_sequences
//! SEQUENCES=2000 STEPS=30 SEED=7 cargo test --release --test edit_sequences sequences_match_full_0
//! ```
#[path = "golden/corpus.rs"]
mod corpus;
use corpus::*;
use craft_layout::*;
use rand::{SeedableRng, rngs::StdRng};

#[allow(dead_code)]
fn full(tree: &Tree, window: Xy<Lu>) -> Vec<(NodeId, Option<XyRect>)> {
    let mut fresh = tree.clone();
    fresh.solve_layout_with_measure(window, measure).ok();
    rects(&fresh)
}

fn rects(tree: &Tree) -> Vec<(NodeId, Option<XyRect>)> {
    reachable(tree).into_iter().map(|n| { let r = tree.layout(&n).ok(); (n, r) }).collect()
}

// One test per group of mutation kinds, so they run in parallel.
#[test]
fn single_edits_match_full_numbers_and_content() {
    single_edits(0..2);
}

#[test]
fn single_edits_match_full_placement_and_window() {
    single_edits(2..4);
}

#[test]
fn single_edits_match_full_size_layout_and_toggle() {
    single_edits(4..7);
}

#[test]
fn single_edits_match_full_add_remove_and_move() {
    single_edits(7..10);
}

/// A thousand single edits of each mutation kind in `kinds` (indices into
/// the value then the structural mutations), each kind from its own seed.
fn single_edits(kinds: std::ops::Range<usize>) {
    let only: Option<usize> = std::env::var("CASE").ok().map(|c| c.parse().unwrap());
    let mut bad = 0;
    let mut regional = std::collections::HashMap::<String, (usize, usize)>::new();
    let all: Vec<Mutation> = VALUE_MUTATIONS.iter().chain(&STRUCTURAL_MUTATIONS).copied().collect();
    for kind in kinds {
        let mutation = all[kind];
        let mut rng = StdRng::seed_from_u64(0x2545_f491_4f6c_dd1d ^ kind as u64);
        for case in 0..1000 {
            let mut window = Xy::new(Lu::px(800), Lu::px(600));
            let mut tree = random_tree(&mut rng);
            tree.solve_layout_with_measure(window, measure).ok();
            let before: Vec<_> = reachable(&tree).iter().map(|n| *tree.params(n).unwrap()).collect();
            mutate(&mut tree, &mut window, &mut rng, mutation, &[]);
            let stats = tree.solve_layout_with_measure(window, measure);
            let entry = regional.entry(format!("{mutation:?}")).or_default();
            entry.1 += 1;
            if stats.as_ref().is_ok_and(|s| s.rebuilt_graph && s.slots > 0) && !tree.warnings().iter().any(|w| matches!(w, LayoutWarning::Cycle { .. })) { entry.0 += 1; }
            let mut fresh = tree.clone();
            fresh.solve_layout_with_measure(window, measure).ok();
            let a = rects(&tree);
            let b = rects(&fresh);
            let diff: Vec<usize> = (0..a.len()).filter(|&k| a[k].1.map(|r| [r.x, r.y]) != b[k].1.map(|r| [r.x, r.y])).collect();
            if !diff.is_empty() && only.is_none_or(|c| c == case) {
                bad += 1;
                if bad <= 3 || only.is_some() {
                    println!("{mutation:?}.{case}: {} of {} nodes differ, stats {stats:?}", diff.len(), a.len());
                    let after = reachable(&tree);
                    for (k, n) in after.iter().enumerate() {
                        let p = tree.params(n).unwrap();
                        if before.get(k) != Some(p) { println!("  edited #{k}: {:?}\n    -> {:?}", before.get(k).map(|p| (p.rules.size, p.rules.min, p.rules.max, p.rules.padding, p.layout.arrangement, p.item.fill_weight)), (p.rules.size, p.rules.min, p.rules.max, p.rules.padding, p.layout.arrangement, p.item.fill_weight)); }
                    }
                    for &k in diff.iter().take(6) {
                        let p = tree.params(&a[k].0).unwrap();
                        println!("  node #{k} got {:?} want {:?}\n    size {:?} min {:?} max {:?} layout {:?} text {:?} parent {:?}", a[k].1, b[k].1, p.rules.size, p.rules.min, p.rules.max, p.layout.arrangement, p.measure.text, tree.parent(&a[k].0).unwrap().map(|q| after.iter().position(|x| x == &q)));
                    }
                }
            }
        }
    }
    println!("{bad} bad cases; batch solves per mutation: {regional:?}");
    assert_eq!(bad, 0);
}

fn stack_only(tree: &mut Tree) {
    for node in reachable(tree) {
        let mut params = *tree.params(&node).unwrap();
        if !matches!(params.layout.arrangement, ChildrenLayout::Free | ChildrenLayout::Sequence { lines: None, .. }) {
            params.layout.arrangement = ChildrenLayout::Sequence { arrange: Arrange::Start, axis: Axis::Y, spacing: Lu::px(2), lines: None };
            tree.update_node_params(&node, params).unwrap();
        }
    }
}

/// Free and Stack containers without aspect ratios: the trees whose frames
/// are ordered (`BatchLayoutStats::ordered`) unless an edit adds a cycle.
fn ordered_only(tree: &mut Tree) {
    let unratio = |size: Size| match size { Size::AspectRatio(_) => Size::Pixels(Lu::from_px(37.5)), other => other };
    // Hidden branches too: an ordered frame is certified with every row visible.
    let mut all = vec![tree.root()];
    let mut at = 0;
    while at < all.len() {
        let node = all[at];
        all.extend(tree.children(&node).unwrap().map(NodeId::from));
        at += 1;
    }
    for node in all {
        let mut params = *tree.params(&node).unwrap();
        let before = params;
        for axis in [Axis::X, Axis::Y] {
            params.rules.size[axis] = unratio(params.rules.size[axis]);
            params.rules.min[axis] = params.rules.min[axis].map(unratio);
            params.rules.max[axis] = params.rules.max[axis].map(unratio);
        }
        if !matches!(params.layout.arrangement, ChildrenLayout::Free | ChildrenLayout::Sequence { lines: None, .. }) {
            params.layout.arrangement = ChildrenLayout::Sequence { arrange: Arrange::Start, axis: Axis::Y, spacing: Lu::px(2), lines: None };
        }
        if params != before {
            tree.update_node_params(&node, params).unwrap();
        }
    }
}

#[test]
fn sequences_match_full_0() {
    sequences(stack_only, false, 0, 2);
}

#[test]
fn sequences_match_full_1() {
    sequences(stack_only, false, 1, 2);
}

#[test]
fn ordered_sequences_match_full_0() {
    sequences(ordered_only, true, 0, 4);
}

#[test]
fn ordered_sequences_match_full_1() {
    sequences(ordered_only, true, 1, 4);
}

#[test]
fn ordered_sequences_match_full_2() {
    sequences(ordered_only, true, 2, 4);
}

#[test]
fn ordered_sequences_match_full_3() {
    sequences(ordered_only, true, 3, 4);
}

/// Shard `shard` of `shards`: its share of the sequences, from its own seed
/// (`SEED` plus the shard).
fn sequences(shape: fn(&mut Tree), mostly_ordered: bool, shard: u64, shards: usize) {
    use rand::Rng;
    let seed: u64 = std::env::var("SEED").map_or(0x5eed_1234, |v| v.parse().unwrap());
    let mut rng = StdRng::seed_from_u64(seed.wrapping_add(shard));
    let mut bad = 0;
    let (mut frames, mut warm, mut ordered) = (0, 0, 0);
    let sequences: usize = std::env::var("SEQUENCES").map_or(300usize, |v| v.parse().unwrap()).div_ceil(shards);
    let steps: usize = std::env::var("STEPS").map_or(12, |v| v.parse().unwrap());
    for sequence in 0..sequences {
        let mut window = Xy::new(Lu::px(800), Lu::px(600));
        let mut tree = random_tree(&mut rng);
        let root = tree.root();
        let mut budget = 400;
        while budget > 0 { add_random_subtree(&mut tree, &mut rng, &root, 6, &mut budget); }
        shape(&mut tree);
        if sequence % 2 == 1 { tree.set_pixel_scale(Some(PixelScale::try_from(Factor::from_f64(1.5)).unwrap())); }
        if tree.solve_layout_with_measure(window, measure).is_err() { continue; }
        if tree.warnings().iter().any(|w| matches!(w, LayoutWarning::Cycle { .. })) { continue; }
        let hot: Vec<NodeId> = reachable(&tree).into_iter().take(8).collect();
        for step in 0..steps {
            let mutation = match rng.random_range(0..20) {
                0 => Mutation::Window,
                1 => Mutation::Placement,
                2 => Mutation::Add,
                // The ordered variant also hides, removes and moves nodes, and
                // sometimes invalidates.
                3..=5 if mostly_ordered => Mutation::Toggle,
                6 if mostly_ordered => Mutation::Remove,
                7 if mostly_ordered => Mutation::Move,
                3..=10 => Mutation::Number,
                _ => Mutation::Content,
            };
            if mostly_ordered && rng.random_range(0..4) == 0 {
                tree.invalidate();
            }
            let before: Vec<_> = reachable(&tree).iter().map(|n| *tree.params(n).unwrap()).collect();
            mutate(&mut tree, &mut window, &mut rng, mutation, &hot);
            shape(&mut tree);
            let stats = tree.solve_layout_with_measure(window, measure);
            frames += 1;
            if let Ok(stats) = &stats {
                if step > 0 && !stats.rebuilt_graph && stats.slots > 0 { warm += 1; }
                if step > 0 && !stats.rebuilt_graph && stats.ordered { ordered += 1; }
            }
            let mut fresh = tree.clone();
            fresh.solve_layout_with_measure(window, measure).ok();
            let a = rects(&tree);
            let b = rects(&fresh);
            let diff = (0..a.len()).filter(|&k| a[k].1.map(|r| [r.x, r.y]) != b[k].1.map(|r| [r.x, r.y])).count();
            if diff > 0 {
                bad += 1;
                if bad <= 5 {
                    println!("sequence {sequence} step {step} {mutation:?}: {diff} of {} nodes differ, {stats:?}", a.len());
                    let all = reachable(&tree);
                    for (k, n) in all.iter().enumerate() { let p = tree.params(n).unwrap(); if before.get(k) != Some(p) { println!("  edited #{k}: {:?} -> size {:?} min {:?} max {:?} pad {:?} layout {:?} w {}", before.get(k).map(|q| (q.rules.size, q.rules.min, q.rules.max, q.rules.padding, q.layout.arrangement, q.item.fill_weight)), p.rules.size, p.rules.min, p.rules.max, p.rules.padding, p.layout.arrangement, p.item.fill_weight); } }
                    for k in (0..a.len()).filter(|&k| a[k].1.map(|r| [r.x, r.y]) != b[k].1.map(|r| [r.x, r.y])) {
                        let p = tree.params(&a[k].0).unwrap();
                        println!("  #{k} got {:?} want {:?} size {:?} pos {:?} layout {:?} parent {:?} pad {:?}", a[k].1, b[k].1, p.rules.size, p.item.position, p.layout.arrangement, tree.parent(&a[k].0).unwrap().map(|q| all.iter().position(|x| x == &q)), p.rules.padding);
                    }
                }
                break;
            }
        }
    }
    println!("{bad} bad sequences; {frames} frames, {warm} warm batch edits, {ordered} of them ordered");
    assert_eq!(bad, 0);
    if mostly_ordered {
        assert!(ordered * 2 > warm, "only {ordered} of {warm} warm edits were ordered");
    }
}
