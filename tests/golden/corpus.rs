//! The random tree and edit generator from the original incremental fuzzer.
//! Golden files replay it, so changing it invalidates them.

use craft_layout::*;
use rand::rngs::StdRng;
use rand::Rng;

pub type Tree = LayoutTree<u32>;

/// A whole number of pixels from `low..high`. Drawn as the original
/// generator drew it (an `f32`, rounded), so a seed still makes the same
/// tree and the goldens stay comparable.
pub fn whole(rng: &mut StdRng, low: f32, high: f32) -> Lu {
    Lu::px(rng.random_range(low..high).round() as i32)
}

/// A factor (a fraction, ratio or weight) from `low..high`, drawn as the
/// original generator drew it.
pub fn factor(rng: &mut StdRng, low: f32, high: f32) -> Factor {
    Factor::from_f64(f64::from(rng.random_range(low..high)))
}

/// Measures the fake text. Each character is 8 pixels wide and 16 pixels high, and a wrapped line has as many characters as fit.
pub fn measure(_: NodeId, chars: Option<&mut u32>, wrap_width: Option<Lu>) -> Xy<Lu> {
    let chars = chars.map_or(0, |chars| *chars);
    let chars_per_line = match wrap_width {
        Some(width) => ((width.units().max(0) / Lu::px(8).units()) as u32).max(1),
        None => chars.max(1),
    };
    Xy::new(Lu::px(8 * chars as i32), Lu::px(16 * chars.div_ceil(chars_per_line) as i32))
}

pub fn random_axis(rng: &mut StdRng) -> Axis {
    if rng.random_bool(0.5) { Axis::X } else { Axis::Y }
}

pub fn random_size(rng: &mut StdRng) -> Size {
    match rng.random_range(0..20) {
        0..7 => Size::Pixels(whole(rng, 10.0, 100.0)),
        7..12 => Size::FitContent,
        12..16 => Size::Fill,
        16..19 => Size::Frac(factor(rng, 0.1, 0.5)),
        _ => Size::AspectRatio(factor(rng, 0.5, 2.0)),
    }
}

pub fn random_min_size(rng: &mut StdRng) -> Size {
    match rng.random_range(0..10) {
        0..2 => Size::Frac(factor(rng, 0.05, 0.3)),
        2..4 => Size::FitContent,
        4 => Size::AspectRatio(factor(rng, 0.5, 2.0)),
        _ => Size::Pixels(whole(rng, 5.0, 40.0)),
    }
}

pub fn random_max_size(rng: &mut StdRng) -> Size {
    match rng.random_range(0..10) {
        0..2 => Size::Frac(factor(rng, 0.5, 1.0)),
        2..4 => Size::FitContent,
        4 => Size::AspectRatio(factor(rng, 0.5, 2.0)),
        _ => Size::Pixels(whole(rng, 40.0, 200.0)),
    }
}

pub fn random_pos(rng: &mut StdRng) -> Pos {
    match rng.random_range(0..5) {
        0 => Pos::Start,
        1 => Pos::Center,
        2 => Pos::End,
        3 => Pos::Pixels(whole(rng, 0.0, 50.0)),
        _ => Pos::Frac(factor(rng, 0.0, 1.0)),
    }
}

pub fn random_anchor(rng: &mut StdRng) -> Anchor {
    match rng.random_range(0..4) {
        0 => Anchor::Start,
        1 => Anchor::Center,
        2 => Anchor::End,
        _ => Anchor::Frac(factor(rng, 0.0, 1.0)),
    }
}

pub fn random_arrange(rng: &mut StdRng) -> Arrange {
    [Arrange::Start, Arrange::End, Arrange::Center, Arrange::SpaceBetween, Arrange::SpaceAround, Arrange::SpaceEvenly][rng.random_range(0..6)]
}

pub fn random_window_overflow(rng: &mut StdRng) -> WindowOverflow {
    [WindowOverflow::Ignore, WindowOverflow::Clamp, WindowOverflow::Flip][rng.random_range(0..3)]
}

/// A size of the same kind with a new number, or `None` if the kind has no number.
pub fn renumber(size: Size, rng: &mut StdRng) -> Option<Size> {
    match size {
        Size::Pixels(_) => Some(Size::Pixels(whole(rng, 5.0, 200.0))),
        Size::Frac(_) => Some(Size::Frac(factor(rng, 0.05, 1.0))),
        Size::AspectRatio(_) => Some(Size::AspectRatio(factor(rng, 0.5, 2.0))),
        _ => None,
    }
}

pub fn random_children_layout(rng: &mut StdRng) -> ChildrenLayout {
    let axis = random_axis(rng);
    match rng.random_range(0..10) {
        0..3 => ChildrenLayout::Free,
        3..8 => ChildrenLayout::Sequence { arrange: random_arrange(rng), axis, spacing: whole(rng, 0.0, 10.0), lines: None },
        8 => ChildrenLayout::Grid { columns: MainAxisCellSize::Count(rng.random_range(1..5)), spacing_x: Lu::px(4), spacing_y: Lu::px(4), main_axis: axis, backfill: rng.random_bool(0.3), lanes: false },
        _ => ChildrenLayout::Grid { columns: MainAxisCellSize::Width(whole(rng, 20.0, 60.0)), spacing_x: Lu::px(4), spacing_y: Lu::px(4), main_axis: axis, backfill: rng.random_bool(0.3), lanes: false },
    }
}

pub fn random_params(rng: &mut StdRng) -> LayoutParams {
    let mut size = Xy::new(random_size(rng), random_size(rng));
    if let (Size::AspectRatio(_), Size::AspectRatio(_)) = (size.x, size.y) {
        size.y = Size::FitContent;
    }
    // Drawn in the corpus's order, which the golden files depend on.
    let fill_weight = factor(rng, 0.5, 2.0);
    let padding = Xy::new([whole(rng, 0.0, 8.0), Lu::ZERO], [Lu::ZERO, whole(rng, 0.0, 8.0)]);
    let arrangement = random_children_layout(rng);
    let free_placement = rng.random_bool(0.08);
    let disabled = rng.random_bool(0.03);
    let position = Xy::new(random_pos(rng), random_pos(rng));
    let anchor = Xy::new(random_anchor(rng), random_anchor(rng));
    let origin_flipped = Xy::new(rng.random_bool(0.2), rng.random_bool(0.2));
    let window_overflow = Xy::new(random_window_overflow(rng), random_window_overflow(rng));
    let text = match rng.random_range(0..20) {
        0..3 => TextContent::Wrapping,
        3 => TextContent::Fixed,
        _ => TextContent::None,
    };
    let mut params = LayoutParams {
        rules: BoxRules { size, padding, ..LayoutParams::DEFAULT.rules },
        measure: Measure { text, ..LayoutParams::DEFAULT.measure },
        layout: ChildrenParams { arrangement, origin_flipped, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { fill_weight, free_placement, position, anchor, window_overflow, ..LayoutParams::DEFAULT.item },
        node: NodeParams { disabled, ..LayoutParams::DEFAULT.node },
        ..LayoutParams::DEFAULT
    };
    for axis in [Axis::X, Axis::Y] {
        if rng.random_bool(0.15) {
            params.rules.min[axis] = Some(random_min_size(rng));
        }
        if rng.random_bool(0.1) {
            params.rules.max[axis] = Some(random_max_size(rng));
        }
    }
    if rng.random_bool(0.15) {
        params.item.grid_span = Xy::new(rng.random_range(1..4), rng.random_range(1..4));
    }
    if rng.random_bool(0.2) {
        params.measure.image = Some(Xy::new(whole(rng, 5.0, 50.0), whole(rng, 5.0, 50.0)));
    }
    params
}

/// Adds a random subtree. The tree disables the children of a disabled node, as `LayoutParams::disabled` requires.
pub fn add_random_subtree(tree: &mut Tree, rng: &mut StdRng, parent: &NodeId, depth: usize, budget: &mut usize) {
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

pub fn random_tree(rng: &mut StdRng) -> Tree {
    let mut tree = Tree::with_capacity(128).unwrap();
    let root = tree.root();
    let mut params = *tree.params(&root).unwrap();
    params.layout.arrangement = random_children_layout(rng);
    params.rules.padding = Xy::new([whole(rng, 0.0, 8.0); 2], [whole(rng, 0.0, 8.0); 2]);
    // The root is sized as a child of the window, so it can have any size.
    if rng.random_bool(0.3) {
        let random = random_params(rng);
        params.rules.size = random.rules.size;
        params.rules.min = random.rules.min;
        params.rules.max = random.rules.max;
    }
    tree.update_node_params(&root, params).unwrap();
    let mut budget = rng.random_range(5..200);
    let depth = rng.random_range(2..10);
    while budget > 0 {
        add_random_subtree(&mut tree, rng, &root, depth, &mut budget);
    }
    tree
}

/// The nodes that are reachable from the root. It includes disabled nodes, but not their children.
pub fn reachable(tree: &Tree) -> Vec<NodeId> {
    let mut nodes = Vec::new();
    let mut stack = vec![tree.root()];
    while let Some(i) = stack.pop() {
        if !tree.params(&i).unwrap().node.disabled {
            stack.extend(tree.children(&i).unwrap().map(NodeId::from));
        }
        nodes.push(i);
    }
    nodes
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // Each test binary uses a subset.
pub enum Mutation {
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
#[allow(dead_code)]
pub const VALUE_MUTATIONS: [Mutation; 4] = [Mutation::Number, Mutation::Content, Mutation::Placement, Mutation::Window];

/// The mutations that change the structure.
#[allow(dead_code)]
pub const STRUCTURAL_MUTATIONS: [Mutation; 6] = [Mutation::SizeKind, Mutation::Layout, Mutation::Toggle, Mutation::Add, Mutation::Remove, Mutation::Move];

/// Changes the tree, which records the change by itself. It usually changes one of the `hot` nodes, if they are enabled, as an animation does.
pub fn mutate(tree: &mut Tree, window: &mut Xy<Lu>, rng: &mut StdRng, mutation: Mutation, hot: &[NodeId]) {
    let nodes = reachable(tree);
    let enabled: Vec<&NodeId> = nodes.iter().filter(|i| !tree.params(i).unwrap().node.disabled).collect();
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
                0 => renumber(old.rules.size[axis], rng).map(|size| params.rules.size[axis] = size).is_some(),
                1 => old.rules.min[axis].and_then(|size| renumber(size, rng)).map(|size| params.rules.min[axis] = Some(size)).is_some(),
                2 => old.rules.max[axis].and_then(|size| renumber(size, rng)).map(|size| params.rules.max[axis] = Some(size)).is_some(),
                3 if params.measure.image.is_some() => {
                    params.measure.image = Some(Xy::new(whole(rng, 5.0, 50.0), whole(rng, 5.0, 50.0)));
                    true
                }
                4 => match &mut params.layout.arrangement {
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
                5 => match &mut params.layout.arrangement {
                    ChildrenLayout::Grid { columns: MainAxisCellSize::Width(width), .. } => {
                        *width = whole(rng, 20.0, 60.0);
                        true
                    }
                    _ => false,
                },
                6 => {
                    params.item.fill_weight = factor(rng, 0.5, 2.0);
                    true
                }
                _ => false,
            };
            if ! changed {
                params.rules.padding[axis][rng.random_range(0..2)] = whole(rng, 0.0, 8.0);
            }
        }
        Mutation::Content => {
            let text_nodes: Vec<&NodeId> = enabled.iter().copied().filter(|i| tree.params(i).unwrap().measure.text != TextContent::None).collect();
            let i = if text_nodes.is_empty() { i } else { text_nodes[rng.random_range(0..text_nodes.len())] };
            tree.update_node_context(i, Some(rng.random_range(0..40))).unwrap();
            return;
        }
        Mutation::SizeKind => {
            let mut new = random_size(rng);
            while std::mem::discriminant(&new) == std::mem::discriminant(&old.rules.size[axis]) || (matches!(new, Size::AspectRatio(_)) && matches!(old.rules.size[axis.other()], Size::AspectRatio(_))) {
                new = random_size(rng);
            }
            params.rules.size[axis] = new;
        }
        Mutation::Layout => {
            let mut new = random_children_layout(rng);
            while new == old.layout.arrangement {
                new = random_children_layout(rng);
            }
            params.layout.arrangement = new;
        }
        Mutation::Placement => match rng.random_range(0..5) {
            0 => params.item.position[axis] = random_pos(rng),
            1 => params.item.anchor[axis] = random_anchor(rng),
            2 => params.layout.origin_flipped[axis] = ! params.layout.origin_flipped[axis],
            3 => params.item.window_overflow[axis] = random_window_overflow(rng),
            _ => match &mut params.layout.arrangement {
                ChildrenLayout::Sequence { arrange, lines: None, .. } => *arrange = random_arrange(rng),
                _ => params.item.position[axis] = random_pos(rng),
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
            // The parent of a reachable node is enabled, so the whole subtree can be enabled or disabled. The tree applies the change to the descendants, leaving those disabled by their own params disabled.
            let i = &non_root[rng.random_range(0..non_root.len())];
            let mut params = *tree.params(i).unwrap();
            params.node.disabled = ! params.node.disabled;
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

