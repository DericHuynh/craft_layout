use craft_layout::*;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

/// The random trees, edits and fake text measurer the golden corpora replay.
#[path = "golden/corpus.rs"]
mod corpus;
use corpus::*;

/// Start a sequence without a sizing cycle so value edits also exercise the slot queue.
fn solved_random_tree_without_cycle(rng: &mut StdRng, window: Xy<Lu>) -> Tree {
    loop {
        let mut tree = random_tree(rng);
        tree.solve_layout_with_measure(window, measure).unwrap();
        if ! tree.warnings().iter().any(|warning| matches!(warning, LayoutWarning::Cycle { .. })) {
            return tree;
        }
    }
}

fn assert_same_layout(incremental: &Tree, full: &Tree, context: &str) {
    let bits = |rect: XyRect| [rect.x, rect.y].map(|axis| axis.map(Lu::units));
    let incremental_nodes = reachable(incremental);
    let full_nodes = reachable(full);
    assert_eq!(incremental_nodes.len(), full_nodes.len(), "{context}: reachable nodes");
    for (i, j) in incremental_nodes.iter().zip(&full_nodes) {
        let disabled = full.params(j).unwrap().node.disabled;
        assert_eq!(incremental.params(i).unwrap().node.disabled, disabled);
        if disabled {
            continue;
        }
        assert_eq!(bits(incremental.layout(i).unwrap()), bits(full.layout(j).unwrap()), "{context}: rect of {i:?}");
    }
}

#[test]
fn mixed_regions_match_full_solve_with_rounding() {
    let mut rng = StdRng::seed_from_u64(0x8e47_35ca_ec51_2f90);
    let window = Xy::new(Lu::px(640), Lu::px(480));
    for scale in [None, Some(PixelScale::ONE), Some(PixelScale::new(Factor::from_f64(1.25)).unwrap())] {
        let mut tree = Tree::new();
        tree.set_pixel_scale(scale);
        let root = tree.root();
        let mut root_params = *tree.params(&root).unwrap();
        root_params.layout.arrangement = ChildrenLayout::Free;
        tree.update_node_params(&root, root_params).unwrap();

        let mut groups = [
            ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::from_px(0.25), lines: None },
            ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::from_px(0.25), lines: Some(craft_layout::Lines::new(Lu::HALF)) },
            // A column with fractional margins, as block flow lowers to.
            ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None },
            ChildrenLayout::Grid {
                columns: MainAxisCellSize::Width(Lu::px(20)), spacing_x: Lu::from_px(0.25), spacing_y: Lu::HALF,
                main_axis: Axis::X, backfill: true, lanes: false
            },
        ].map(|children_layout| {
            let group = tree.add_node(&root, LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(120)), Size::Pixels(Lu::px(90))), ..LayoutParams::DEFAULT.rules },
                layout: ChildrenParams { arrangement: children_layout, ..LayoutParams::DEFAULT.layout },
                ..LayoutParams::DEFAULT
            }).unwrap();
            let children = std::array::from_fn::<_, 4, _>(|_| {
                tree.add_node_with_context(&group, random_params(&mut rng), rng.random_range(0..80)).unwrap()
            });
            (group, children)
        });
        tree.solve_layout_with_measure(window, measure).unwrap();
        for frame in 0..100 {
            for (group, children) in &mut groups {
                let slot = frame % children.len();
                let old = &children[slot];
                let mut params = *tree.params(old).unwrap();
                params.item.margin.x = [Margin::px(-Lu::HALF).unwrap(), Margin::px(Lu::HALF).unwrap()];
                params.item.margin.y = [Margin::px(Lu::from_px(1.5)).unwrap(), Margin::px(Lu::from_px(-0.25)).unwrap()];
                if frame % 3 == 0 {
                    params.rules.size.x = Size::Pixels(Lu::ZERO);
                    tree.update_node_params(old, params).unwrap();
                    tree.move_node(old, Destination::Before(&children[(slot + 1) % children.len()])).unwrap();
                } else {
                    tree.remove(old).unwrap();
                    children[slot] = tree.add_node_with_context(group, params, rng.random_range(0..80)).unwrap();
                }
            }
            let mut full = tree.clone();
            full.invalidate();
            full.solve_layout_with_measure(window, measure).unwrap();
            let outcome = tree.solve_layout_with_measure(window, measure);
            let context = format!("mixed regions frame {frame} at scale {scale:?}");
            assert!(matches!(outcome, Ok(BatchLayoutStats { computed, .. }) if computed > 0),
                "{context}: {outcome:?}");
            assert_same_layout(&tree, &full, &context);
        }
    }
}

/// Runs random changes on random trees, and compares the incremental relayout with a full solve.
#[test]
fn incremental_relayout_matches_full_solve_numbers_and_content() {
    incremental_relayouts(0..2);
}

#[test]
fn incremental_relayout_matches_full_solve_placement_and_window() {
    incremental_relayouts(2..4);
}

#[test]
fn incremental_relayout_matches_full_solve_size_layout_and_toggle() {
    incremental_relayouts(4..7);
}

#[test]
fn incremental_relayout_matches_full_solve_add_remove_and_move() {
    incremental_relayouts(7..10);
}

/// A thousand changes of each mutation kind in `kinds` (indices into the
/// value then the structural mutations), each kind from its own seed.
fn incremental_relayouts(kinds: std::ops::Range<usize>) {
    let all: Vec<Mutation> = VALUE_MUTATIONS.iter().chain(&STRUCTURAL_MUTATIONS).copied().collect();
    for kind in kinds {
        let mutation = all[kind];
        let mut rng = StdRng::seed_from_u64(0x2545_f491_4f6c_dd1d ^ kind as u64);
        for _ in 0..1000 {
            // Include trees with pre-existing cycles when checking structural edits.
            let mut window = Xy::new(Lu::px(800), Lu::px(600));
            let mut tree = random_tree(&mut rng);
            tree.solve_layout_with_measure(window, measure).unwrap();
            mutate(&mut tree, &mut window, &mut rng, mutation, &[]);
            let mut full = tree.clone();
            full.invalidate();
            full.solve_layout_with_measure(window, measure).unwrap();
            let outcome = tree.solve_layout_with_measure(window, measure);
            assert_same_layout(&tree, &full, &format!("{mutation:?}"));
            if matches!(mutation, Mutation::Add | Mutation::Remove | Mutation::Toggle | Mutation::SizeKind) {
                assert!(matches!(outcome, Ok(_)), "{mutation:?}: {outcome:?}");
            }
        }
    }
}

/// Runs many frames of incremental relayouts on the same tree, with several changes in each frame, and compares each frame with a full solve. Most changes are on a few hot nodes, as in an animation, and some frames have a structural change.
#[test]
fn incremental_relayout_sequences_match_full_solve() {
    let mut rng = StdRng::seed_from_u64(0x9e37_79b9_7f4a_7c15);
    let mut frames = 0;
    let mut incremental_frames = 0;
    for _ in 0..200 {
        let mut window = Xy::new(Lu::px(800), Lu::px(600));
        let mut tree = solved_random_tree_without_cycle(&mut rng, window);
        let nodes = reachable(&tree);
        let hot: Vec<NodeId> = (0..3).map(|_| nodes[rng.random_range(0..nodes.len())].clone()).collect();
        for frame in 0..50 {
            let n_mutations = rng.random_range(1..=4);
            let mut mutations: Vec<Mutation> = (0..n_mutations).map(|_| VALUE_MUTATIONS[rng.random_range(0..VALUE_MUTATIONS.len())]).collect();
            if rng.random_bool(0.05) {
                mutations.push(STRUCTURAL_MUTATIONS[rng.random_range(0..STRUCTURAL_MUTATIONS.len())]);
            }
            for &mutation in &mutations {
                mutate(&mut tree, &mut window, &mut rng, mutation, &hot);
            }
            let mut full = tree.clone();
            full.invalidate();
            full.solve_layout_with_measure(window, measure).unwrap();
            let outcome = tree.solve_layout_with_measure(window, measure);
            assert_same_layout(&tree, &full, &format!("frame {frame}, {mutations:?}"));
            if mutations.iter().any(|mutation| matches!(mutation, Mutation::Add | Mutation::SizeKind)) {
                assert!(matches!(outcome, Ok(_)), "{mutations:?}: {outcome:?}");
            }
            frames += 1;
            if matches!(outcome, Ok(BatchLayoutStats { computed, .. }) if computed > 0) {
                incremental_frames += 1;
            }
        }
    }
    // Make sure that the test still runs the incremental solver, and doesn't only compare full solves.
    assert!(incremental_frames * 3 > frames, "Only {incremental_frames} of {frames} frames computed slots incrementally");
}
