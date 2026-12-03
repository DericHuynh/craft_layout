use craft_layout::*;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

/// The context of each node is the length of a fake text.
type Tree = LayoutTree<u32>;

/// A whole number of pixels from `low..high`, drawn as an `f32` and
/// rounded so a seed keeps its trees.
fn whole(rng: &mut StdRng, low: f32, high: f32) -> Lu {
    Lu::px(rng.random_range(low..high).round() as i32)
}

/// A factor (a fraction, ratio or weight) from `low..high`, drawn as an
/// `f32` so a seed keeps its trees.
fn factor(rng: &mut StdRng, low: f32, high: f32) -> Lu {
    Lu::from_px(f64::from(rng.random_range(low..high)))
}

/// Measures the fake text. Each character is 8 pixels wide and 16 pixels high, and a wrapped line has as many characters as fit.
fn measure(_: NodeId, chars: Option<&mut u32>, wrap_width: Option<Lu>) -> Xy<Lu> {
    let chars = chars.map_or(0, |chars| *chars);
    let chars_per_line = match wrap_width {
        Some(width) => ((width.units().max(0) / Lu::px(8).units()) as u32).max(1),
        None => chars.max(1),
    };
    Xy::new(Lu::px(chars as i32) * Lu::px(8), Lu::px(chars.div_ceil(chars_per_line) as i32) * Lu::px(16))
}

fn random_axis(rng: &mut StdRng) -> Axis {
    if rng.random_bool(0.5) { Axis::X } else { Axis::Y }
}

fn random_size(rng: &mut StdRng) -> Size {
    match rng.random_range(0..20) {
        0..7 => Size::Pixels(whole(rng, 10.0, 100.0)),
        7..12 => Size::FitContent,
        12..16 => Size::Fill,
        16..19 => Size::Frac(factor(rng, 0.1, 0.5)),
        _ => Size::AspectRatio(factor(rng, 0.5, 2.0)),
    }
}

fn random_min_size(rng: &mut StdRng) -> Size {
    match rng.random_range(0..10) {
        0..2 => Size::Frac(factor(rng, 0.05, 0.3)),
        2..4 => Size::FitContent,
        4 => Size::AspectRatio(factor(rng, 0.5, 2.0)),
        _ => Size::Pixels(whole(rng, 5.0, 40.0)),
    }
}

fn random_max_size(rng: &mut StdRng) -> Size {
    match rng.random_range(0..10) {
        0..2 => Size::Frac(factor(rng, 0.5, 1.0)),
        2..4 => Size::FitContent,
        4 => Size::AspectRatio(factor(rng, 0.5, 2.0)),
        _ => Size::Pixels(whole(rng, 40.0, 200.0)),
    }
}

fn random_pos(rng: &mut StdRng) -> Pos {
    match rng.random_range(0..5) {
        0 => Pos::Start,
        1 => Pos::Center,
        2 => Pos::End,
        3 => Pos::Pixels(whole(rng, 0.0, 50.0)),
        _ => Pos::Frac(factor(rng, 0.0, 1.0)),
    }
}

fn random_anchor(rng: &mut StdRng) -> Anchor {
    match rng.random_range(0..4) {
        0 => Anchor::Start,
        1 => Anchor::Center,
        2 => Anchor::End,
        _ => Anchor::Frac(factor(rng, 0.0, 1.0)),
    }
}

fn random_arrange(rng: &mut StdRng) -> Arrange {
    [Arrange::Start, Arrange::End, Arrange::Center, Arrange::SpaceBetween, Arrange::SpaceAround, Arrange::SpaceEvenly][rng.random_range(0..6)]
}

fn random_window_overflow(rng: &mut StdRng) -> WindowOverflow {
    [WindowOverflow::Ignore, WindowOverflow::Clamp, WindowOverflow::Flip][rng.random_range(0..3)]
}

/// A size of the same kind with a new number, or `None` if the kind has no number.
fn renumber(size: Size, rng: &mut StdRng) -> Option<Size> {
    match size {
        Size::Pixels(_) => Some(Size::Pixels(whole(rng, 5.0, 200.0))),
        Size::Frac(_) => Some(Size::Frac(factor(rng, 0.05, 1.0))),
        Size::AspectRatio(_) => Some(Size::AspectRatio(factor(rng, 0.5, 2.0))),
        _ => None,
    }
}

fn random_children_layout(rng: &mut StdRng) -> ChildrenLayout {
    let axis = random_axis(rng);
    match rng.random_range(0..10) {
        0..3 => ChildrenLayout::Free,
        3..8 => ChildrenLayout::Sequence { arrange: random_arrange(rng), axis, spacing: whole(rng, 0.0, 10.0), lines: None },
        8 => ChildrenLayout::Grid { columns: MainAxisCellSize::Count(rng.random_range(1..5)), spacing_x: Lu::px(4), spacing_y: Lu::px(4), main_axis: axis, backfill: rng.random_bool(0.3), lanes: false },
        _ => ChildrenLayout::Grid { columns: MainAxisCellSize::Width(whole(rng, 20.0, 60.0)), spacing_x: Lu::px(4), spacing_y: Lu::px(4), main_axis: axis, backfill: rng.random_bool(0.3), lanes: false },
    }
}

fn random_params(rng: &mut StdRng) -> LayoutParams {
    let mut size = Xy::new(random_size(rng), random_size(rng));
    if let (Size::AspectRatio(_), Size::AspectRatio(_)) = (size.x, size.y) {
        size.y = Size::FitContent;
    }
    let mut params = LayoutParams {
        size,
        fill_weight: factor(rng, 0.5, 2.0),
        padding: Xy::new([whole(rng, 0.0, 8.0), Lu::ZERO], [Lu::ZERO, whole(rng, 0.0, 8.0)]),
        children_layout: random_children_layout(rng),
        free_placement: rng.random_bool(0.08),
        disabled: rng.random_bool(0.03),
        position: Xy::new(random_pos(rng), random_pos(rng)),
        anchor: Xy::new(random_anchor(rng), random_anchor(rng)),
        children_origin_flipped: Xy::new(rng.random_bool(0.2), rng.random_bool(0.2)),
        window_overflow: Xy::new(random_window_overflow(rng), random_window_overflow(rng)),
        text: match rng.random_range(0..20) {
            0..3 => TextContent::Wrapping,
            3 => TextContent::Fixed,
            _ => TextContent::None,
        },
        ..LayoutParams::DEFAULT
    };
    for axis in [Axis::X, Axis::Y] {
        if rng.random_bool(0.15) {
            params.min_size[axis] = Some(random_min_size(rng));
        }
        if rng.random_bool(0.1) {
            params.max_size[axis] = Some(random_max_size(rng));
        }
    }
    if rng.random_bool(0.15) {
        params.grid_span = Xy::new(rng.random_range(1..4), rng.random_range(1..4));
    }
    if rng.random_bool(0.2) {
        params.image = Some(Xy::new(whole(rng, 5.0, 50.0), whole(rng, 5.0, 50.0)));
    }
    params
}

/// Adds a random subtree. The tree disables the children of a disabled node, as `LayoutParams::disabled` requires.
fn add_random_subtree(tree: &mut Tree, rng: &mut StdRng, parent: &NodeId, depth: usize, budget: &mut usize) {
    let i = tree.add_node_with_context(parent, random_params(rng), rng.random_range(0..80)).unwrap();
    *budget = budget.saturating_sub(1);
    if depth > 0 {
        let n_children = rng.random_range(0..7);
        for _ in 0..n_children {
            if *budget == 0 {
                break;
            }
            add_random_subtree(tree, rng, &i, depth - 1, budget);
        }
    }
}

fn random_tree(rng: &mut StdRng) -> Tree {
    let mut tree = Tree::with_capacity(128).unwrap();
    let root = tree.root();
    let mut params = *tree.params(&root).unwrap();
    params.children_layout = random_children_layout(rng);
    params.padding = Xy::new([whole(rng, 0.0, 8.0); 2], [whole(rng, 0.0, 8.0); 2]);
    // The root is sized as a child of the window, so it can have any size.
    if rng.random_bool(0.3) {
        let random = random_params(rng);
        params.size = random.size;
        params.min_size = random.min_size;
        params.max_size = random.max_size;
    }
    tree.update_node_params(&root, params).unwrap();
    let mut budget = rng.random_range(5..200);
    let depth = rng.random_range(2..10);
    while budget > 0 {
        add_random_subtree(&mut tree, rng, &root, depth, &mut budget);
    }
    tree
}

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

/// The nodes that are reachable from the root. It includes disabled nodes, but not their children.
fn reachable(tree: &Tree) -> Vec<NodeId> {
    let mut nodes = Vec::new();
    let mut stack = vec![tree.root()];
    while let Some(i) = stack.pop() {
        if !tree.params(&i).unwrap().disabled {
            stack.extend(tree.children(&i).unwrap().map(NodeId::from));
        }
        nodes.push(i);
    }
    nodes
}

fn assert_same_layout(incremental: &Tree, full: &Tree, context: &str) {
    let bits = |rect: XyRect| [rect.x, rect.y].map(|axis| axis.map(Lu::units));
    let incremental_nodes = reachable(incremental);
    let full_nodes = reachable(full);
    assert_eq!(incremental_nodes.len(), full_nodes.len(), "{context}: reachable nodes");
    for (i, j) in incremental_nodes.iter().zip(&full_nodes) {
        let disabled = full.params(j).unwrap().disabled;
        assert_eq!(incremental.params(i).unwrap().disabled, disabled);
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
    for scale in [None, Some(PixelScale::ONE), Some(PixelScale::new(Lu::from_px(1.25)).unwrap())] {
        let mut tree = Tree::new();
        tree.set_pixel_scale(scale);
        let root = tree.root();
        let mut root_params = *tree.params(&root).unwrap();
        root_params.children_layout = ChildrenLayout::Free;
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
                children_layout,
                size: Xy::new(Size::Pixels(Lu::px(120)), Size::Pixels(Lu::px(90))),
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
                params.margin.x = [Margin::px(-Lu::HALF).unwrap(), Margin::px(Lu::HALF).unwrap()];
                params.margin.y = [Margin::px(Lu::from_px(1.5)).unwrap(), Margin::px(Lu::from_px(-0.25)).unwrap()];
                if frame % 3 == 0 {
                    params.size.x = Size::Pixels(Lu::ZERO);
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mutation {
    /// A number changes: a size, a min or max size, a padding, a fill weight, a spacing, a grid cell size or an image size. The dependency graph stays the same.
    Number,
    /// The text of a node changes length.
    Content,
    /// The `Size` of a node changes kind on one axis, for example from `Fill` to `FitContent`.
    SizeKind,
    /// The `ChildrenLayout` of a node changes.
    Layout,
    /// The position, the anchor, the children origin, the window overflow or the stack arrangement of a node changes. It affects only the placement.
    Placement,
    /// A subtree is disabled or enabled.
    Toggle,
    /// The window is resized.
    Window,
    /// A node is added.
    Add,
    /// A node and its descendants are removed.
    Remove,
    /// A node moves to a new parent.
    Move,
}

/// The mutations that are never structural.
const VALUE_MUTATIONS: [Mutation; 4] = [Mutation::Number, Mutation::Content, Mutation::Placement, Mutation::Window];

/// The mutations that change the structure.
const STRUCTURAL_MUTATIONS: [Mutation; 6] = [Mutation::SizeKind, Mutation::Layout, Mutation::Toggle, Mutation::Add, Mutation::Remove, Mutation::Move];

/// Changes the tree, which records the change by itself. It usually changes one of the `hot` nodes, if they are enabled, as an animation does.
fn mutate(tree: &mut Tree, window: &mut Xy<Lu>, rng: &mut StdRng, mutation: Mutation, hot: &[NodeId]) {
    let nodes = reachable(tree);
    let enabled: Vec<&NodeId> = nodes.iter().filter(|i| !tree.params(i).unwrap().disabled).collect();
    let non_root: Vec<ChildId> = nodes.iter().filter_map(NodeId::as_child).collect();
    let hot: Vec<&NodeId> = hot.iter().filter(|i| enabled.contains(i)).collect();
    let i = match hot.is_empty() || rng.random_bool(0.3) {
        true => enabled[rng.random_range(0..enabled.len())],
        false => hot[rng.random_range(0..hot.len())],
    };
    let axis = random_axis(rng);
    let old = *tree.params(i).unwrap();
    let mut params = old;
    match mutation {
        Mutation::Number => {
            let changed = match rng.random_range(0..8) {
                0 => renumber(old.size[axis], rng).map(|size| params.size[axis] = size).is_some(),
                1 => old.min_size[axis].and_then(|size| renumber(size, rng)).map(|size| params.min_size[axis] = Some(size)).is_some(),
                2 => old.max_size[axis].and_then(|size| renumber(size, rng)).map(|size| params.max_size[axis] = Some(size)).is_some(),
                3 if params.image.is_some() => {
                    params.image = Some(Xy::new(whole(rng, 5.0, 50.0), whole(rng, 5.0, 50.0)));
                    true
                }
                4 => match &mut params.children_layout {
                    ChildrenLayout::Sequence { spacing, lines: None, .. } => {
                        *spacing = whole(rng, 0.0, 10.0);
                        true
                    }
                    ChildrenLayout::Grid { spacing_x, spacing_y, .. } => {
                        *spacing_x = whole(rng, 0.0, 10.0);
                        *spacing_y = whole(rng, 0.0, 10.0);
                        true
                    }
                    ChildrenLayout::Free | ChildrenLayout::Sequence { lines: Some(_), .. } => false,
                },
                5 => match &mut params.children_layout {
                    ChildrenLayout::Grid { columns: MainAxisCellSize::Width(width), .. } => {
                        *width = whole(rng, 20.0, 60.0);
                        true
                    }
                    _ => false,
                },
                6 => {
                    params.fill_weight = factor(rng, 0.5, 2.0);
                    true
                }
                _ => false,
            };
            if ! changed {
                params.padding[axis][rng.random_range(0..2)] = whole(rng, 0.0, 8.0);
            }
        }
        Mutation::Content => {
            let text_nodes: Vec<&NodeId> = enabled.iter().copied().filter(|i| tree.params(i).unwrap().text != TextContent::None).collect();
            let i = if text_nodes.is_empty() { i } else { text_nodes[rng.random_range(0..text_nodes.len())] };
            tree.update_node_context(i, Some(rng.random_range(0..40))).unwrap();
            return;
        }
        Mutation::SizeKind => {
            let mut new = random_size(rng);
            while std::mem::discriminant(&new) == std::mem::discriminant(&old.size[axis]) || (matches!(new, Size::AspectRatio(_)) && matches!(old.size[axis.other()], Size::AspectRatio(_))) {
                new = random_size(rng);
            }
            params.size[axis] = new;
        }
        Mutation::Layout => {
            let mut new = random_children_layout(rng);
            while new == old.children_layout {
                new = random_children_layout(rng);
            }
            params.children_layout = new;
        }
        Mutation::Placement => match rng.random_range(0..5) {
            0 => params.position[axis] = random_pos(rng),
            1 => params.anchor[axis] = random_anchor(rng),
            2 => params.children_origin_flipped[axis] = ! params.children_origin_flipped[axis],
            3 => params.window_overflow[axis] = random_window_overflow(rng),
            _ => match &mut params.children_layout {
                ChildrenLayout::Sequence { arrange, lines: None, .. } => *arrange = random_arrange(rng),
                _ => params.position[axis] = random_pos(rng),
            },
        },
        Mutation::Add => {
            tree.add_node_with_context(i, random_params(rng), rng.random_range(0..80)).unwrap();
            return;
        }
        Mutation::Toggle | Mutation::Remove | Mutation::Move if non_root.is_empty() => {}
        Mutation::Remove => {
            tree.remove(&non_root[rng.random_range(0..non_root.len())]).unwrap();
            return;
        }
        Mutation::Move => {
            let moved = &non_root[rng.random_range(0..non_root.len())];
            // The new parent can't be in the subtree of the moved node.
            let parents: Vec<&NodeId> = enabled.iter().copied().filter(|&p| {
                std::iter::successors(Some(p.clone()), |p| tree.parent(p).unwrap()).all(|p| p != **moved)
            }).collect();
            let siblings: Vec<&ChildId> = non_root.iter().filter(|&s| {
                s != moved && parents.contains(&&tree.parent(s).unwrap().unwrap())
            }).collect();
            let destination = if siblings.is_empty() || rng.random_bool(0.5) {
                Destination::LastChildOf(parents[rng.random_range(0..parents.len())])
            } else {
                Destination::Before(siblings[rng.random_range(0..siblings.len())])
            };
            tree.move_node(moved, destination).unwrap();
            return;
        }
        Mutation::Toggle => {
            // The parent of a reachable node is enabled, so the whole subtree can be enabled or disabled. The tree applies the change to the descendants.
            let i = &non_root[rng.random_range(0..non_root.len())];
            let mut params = *tree.params(i).unwrap();
            params.disabled = ! params.disabled;
            tree.update_node_params(i, params).unwrap();
            return;
        }
        Mutation::Window => {
            // A small change, as in a resize by dragging, or a jump.
            *window = match rng.random_bool(0.5) {
                // The window is whole pixels, so rounding the step rounds the sum.
                true => Xy::new((window.x + whole(rng, -20.0, 20.0)).max(Lu::px(100)), (window.y + whole(rng, -20.0, 20.0)).max(Lu::px(100))),
                false => Xy::new(whole(rng, 300.0, 1200.0), whole(rng, 300.0, 1200.0)),
            };
            return;
        }
    }
    tree.update_node_params(i, params).unwrap();
}

/// Runs random changes on random trees, and compares the incremental relayout with a full solve.
#[test]
fn incremental_relayout_matches_full_solve() {
    let mut rng = StdRng::seed_from_u64(0x2545_f491_4f6c_dd1d);
    for &mutation in VALUE_MUTATIONS.iter().chain(&STRUCTURAL_MUTATIONS) {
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
