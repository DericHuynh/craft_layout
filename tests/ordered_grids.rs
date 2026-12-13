//! Grids by column count in ordered frames (`docs/history/FRAMEWORK.md` §4.4, F6's first
//! step): a frame holding one certifies and keeps its static visit order,
//! and under random edits its layout equals the scheduler's.
use craft_layout::*;
use rand::{Rng, SeedableRng, rngs::StdRng};

fn grid(columns: u32, rows: bool) -> LayoutParams {
    // Five and over: a grid by column width, of that many pixels times ten.
    let columns = if columns >= 5 { MainAxisCellSize::Width(Lu::px(columns as i32) * Lu::px(10)) } else { MainAxisCellSize::Count(columns) };
    LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Grid { columns, spacing_x: Lu::px(4), spacing_y: Lu::from_px(2.5), main_axis: if rows { Axis::X } else { Axis::Y }, backfill: false, lanes: false }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }
}

fn item(rng: &mut StdRng) -> LayoutParams {
    let size = |rng: &mut StdRng| match rng.random_range(0..4) {
        0 => Size::Fill,
        1 => Size::FitContent,
        _ => Size::Pixels(Lu::px(rng.random_range(8..60) as i32) + Lu::from_px(0.25)),
    };
    LayoutParams { rules: BoxRules { size: Xy::new(size(rng), size(rng)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }
}

fn rects(tree: &LayoutTree<()>) -> Vec<Option<XyRect>> {
    let mut out = Vec::new();
    let mut stack = vec![tree.root()];
    while let Some(node) = stack.pop() {
        out.push(tree.layout(&node).ok());
        let children: Vec<NodeId> = tree.children(&node).unwrap().map(NodeId::from).collect();
        stack.extend(children.into_iter().rev());
    }
    out
}

#[test]
fn a_frame_with_a_count_grid_is_ordered() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let column = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    };
    let col = NodeId::from(tree.add_node(&root, column).unwrap());
    let g = NodeId::from(tree.add_node(&col, grid(3, true)).unwrap());
    let mut rng = StdRng::seed_from_u64(1);
    for _ in 0..7 { tree.add_node(&g, item(&mut rng)).unwrap(); }
    let stats = tree.solve_layout(Xy::new(Lu::px(300), Lu::px(400))).unwrap();
    assert!(stats.ordered, "{stats:?}");
}

/// A grid by column width is not yet: its column count reads its own width,
/// which certification does not order (`docs/history/FRAMEWORK.md` §4.4.1, F6).
#[test]
fn a_frame_with_a_width_grid_is_still_scheduled() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    let g = NodeId::from(tree.add_node(&root, grid(8, true)).unwrap());
    let mut rng = StdRng::seed_from_u64(2);
    for _ in 0..9 { tree.add_node(&g, item(&mut rng)).unwrap(); }
    let stats = tree.solve_layout(Xy::new(Lu::px(300), Lu::px(400))).unwrap();
    assert!(!stats.ordered, "{stats:?}");
}

#[test]
fn count_grids_under_random_edits_match_the_scheduler() {
    let window = Xy::new(Lu::px(320), Lu::px(500));
    let mut ordered_frames = 0;
    for seed in 0..30u64 {
        let mut rng = StdRng::seed_from_u64(seed);
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        // The grid sits in a column, below a fixed row: an island inside an
        // ordered region.
        let column = LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::px(3), lines: None }, ..LayoutParams::DEFAULT.layout },
            ..LayoutParams::DEFAULT
        };
        let col = NodeId::from(tree.add_node(&root, column).unwrap());
        tree.add_node(&col, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(20))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
        let g = NodeId::from(tree.add_node(&col, grid(rng.random_range(1..5), rng.random_bool(0.5))).unwrap());
        let mut items: Vec<ChildId> = (0..rng.random_range(3..20)).map(|_| tree.add_node(&g, item(&mut rng)).unwrap()).collect();
        tree.solve_layout(window).unwrap();
        for step in 0..40 {
            match rng.random_range(0..5) {
                0 => { let at = rng.random_range(0..items.len()); let p = item(&mut rng); tree.update_node_params(&items[at], p).unwrap(); }
                1 => { let r = tree.add_node(&g, item(&mut rng)).unwrap(); items.push(r); }
                2 if items.len() > 2 => { let at = rng.random_range(0..items.len()); let r = items.remove(at); tree.remove(&r).unwrap(); }
                3 => { let at = rng.random_range(0..items.len()); let mut p = *tree.params(&items[at]).unwrap(); p.node.disabled = !p.node.disabled; tree.update_node_params(&items[at], p).unwrap(); }
                _ => { let p = grid(rng.random_range(1..5), rng.random_bool(0.5)); tree.update_node_params(&g, p).unwrap(); }
            }
            let stats = tree.solve_layout(window).unwrap();
            ordered_frames += usize::from(stats.ordered);
            let mut fresh = tree.clone();
            fresh.set_ordered_frames(false).unwrap();
            fresh.invalidate();
            fresh.solve_layout(window).unwrap();
            let (a, b) = (rects(&tree), rects(&fresh));
            if let Some(i) = (0..a.len()).find(|&i| a[i] != b[i]) {
                panic!("seed {seed} step {step} node {i}: {:?} vs scheduled {:?}", a[i], b[i]);
            }
        }
    }
    assert!(ordered_frames > 600, "most frames ordered: {ordered_frames}");
}

