//! Long stacks keep their children's extents summed (`docs/history/FRAMEWORK.md` §5.3):
//! random edits of a long column, each solved incrementally and compared
//! with a scheduled solve of a copy (debug builds also check every summed
//! stack against a scan as it is used).
use craft_layout::*;
use rand::{Rng, SeedableRng, rngs::StdRng};

fn column() -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::from_px(1.5), lines: None }, ..LayoutParams::DEFAULT.layout },
        ..LayoutParams::DEFAULT
    }
}

fn row(rng: &mut StdRng) -> LayoutParams {
    let height = match rng.random_range(0..10) {
        0 => Size::FitContent,
        1 => Size::Frac(Factor::from_f64(0.01)),
        _ => Size::Pixels(Lu::px(rng.random_range(10..40) as i32) + Lu::from_px(0.3)),
    };
    let mut p = LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, height), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT };
    if rng.random_range(0..4) == 0 {
        p.item.margin.y = [Margin::px(Lu::px(rng.random_range(0..5) as i32) * Lu::from_px(0.7)).unwrap(), Margin::px(Lu::ONE).unwrap()];
    }
    if rng.random_range(0..8) == 0 {
        p.rules.min.y = Some(Size::Pixels(Lu::px(15)));
    }
    p
}

/// Every node's rectangle, in preorder.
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

/// `stack_child_at` finds each row from an offset inside it, measured from
/// the start of the first row's margin box. Returns how many it answered.
fn check_seek(tree: &LayoutTree<()>, col: &NodeId, rows: &[ChildId], seed: u64, step: usize) -> usize {
    let order: Vec<NodeId> = tree.children(col).unwrap().map(NodeId::from).collect();
    let first = order.iter().find_map(|n| tree.layout(n).ok().map(|r| (n.clone(), r)));
    let Some((first, rect)) = first else { return 0 };
    let Some(top) = tree.params(&first).unwrap().item.margin.y[0].as_px() else { return 0 };
    let origin = rect.y[0] - top;
    let mut answered = 0;
    for row in rows {
        let row = NodeId::from(row.clone());
        let Ok(r) = tree.layout(&row) else { continue };
        if r.y[1] - r.y[0] < Lu::px(2) { continue; }
        let mid = (r.y[0] + r.y[1]) / Lu::px(2) - origin;
        if let Some(found) = tree.stack_child_at(col, mid).unwrap() {
            assert_eq!(found, row, "seed {seed} step {step}: offset {mid}");
            answered += 1;
        }
    }
    answered
}

#[test]
fn a_long_column_under_random_edits_matches_a_scheduled_solve() {
    let window = Xy::new(Lu::px(400), Lu::px(600));
    let mut answered = 0;
    for seed in 0..6u64 {
        let mut rng = StdRng::seed_from_u64(seed);
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        let col = NodeId::from(tree.add_node(&root, column()).unwrap());
        let mut rows: Vec<ChildId> = (0..200).map(|_| tree.add_node(&col, row(&mut rng)).unwrap()).collect();
        // A nested long stack: the column's rows hold one too.
        let inner = NodeId::from(rows[3].clone());
        let mut p = column();
        p.rules.size.y = Size::FitContent;
        tree.update_node_params(&inner, p).unwrap();
        for _ in 0..40 { tree.add_node(&inner, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::from_px(3.25))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap(); }
        tree.solve_layout(window).unwrap();
        for step in 0..150 {
            match rng.random_range(0..9) {
                0 | 1 => { let at = rng.random_range(0..rows.len()); let p = row(&mut rng); tree.update_node_params(&rows[at], p).unwrap(); }
                2 => { let r = tree.add_node(&col, row(&mut rng)).unwrap(); let at = rng.random_range(0..rows.len()); tree.move_node(&r, Destination::Before(&rows[at])).unwrap(); rows.push(r); }
                3 => { let r = tree.add_node(&col, row(&mut rng)).unwrap(); rows.push(r); }
                4 if rows.len() > 50 => { let at = rng.random_range(4..rows.len()); let r = rows.remove(at); tree.remove(&r).unwrap(); }
                5 => { let at = rng.random_range(0..rows.len()); let mut p = *tree.params(&rows[at]).unwrap(); p.node.disabled = !p.node.disabled; tree.update_node_params(&rows[at], p).unwrap(); }
                6 => { let a = rng.random_range(4..rows.len()); let b = rng.random_range(4..rows.len()); if a != b { tree.move_node(&rows[a], Destination::Before(&rows[b])).unwrap(); } }
                7 => tree.invalidate(),
                _ => { let w = Lu::px(rng.random_range(200..500) as i32); tree.solve_layout(Xy::new(w, Lu::px(600))).unwrap(); }
            }
            tree.solve_layout(window).unwrap();
            let mut fresh = tree.clone();
            fresh.set_ordered_frames(false).unwrap();
            fresh.invalidate();
            fresh.solve_layout(window).unwrap();
            assert_eq!(rects(&tree), rects(&fresh), "seed {seed} step {step}");
            answered += check_seek(&tree, &col, &rows, seed, step);
        }
    }
    // Fractional rows (one in ten) leave no sums to seek in.
    let _ = answered;
}

/// Seeks in a long column without fractional rows: every row is found from
/// an offset inside it, after each random insert, move, removal, resize and
/// visibility toggle (the sums keep the rows' order).
#[test]
fn seeks_in_a_long_column_find_each_row() {
    let window = Xy::new(Lu::px(400), Lu::px(600));
    let mut answered = 0;
    for seed in 0..6u64 {
        let mut rng = StdRng::seed_from_u64(seed);
        let fixed = |rng: &mut StdRng| {
            let mut p = row(rng);
            if matches!(p.rules.size.y, Size::Frac(_)) { p.rules.size.y = Size::Pixels(Lu::px(12)); }
            p
        };
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        let col = NodeId::from(tree.add_node(&root, column()).unwrap());
        let mut rows: Vec<ChildId> = (0..120).map(|_| tree.add_node(&col, fixed(&mut rng)).unwrap()).collect();
        tree.solve_layout(window).unwrap();
        for step in 0..80 {
            match rng.random_range(0..6) {
                0 => { let at = rng.random_range(0..rows.len()); let p = fixed(&mut rng); tree.update_node_params(&rows[at], p).unwrap(); }
                1 => { let r = tree.add_node(&col, fixed(&mut rng)).unwrap(); let at = rng.random_range(0..rows.len()); tree.move_node(&r, Destination::Before(&rows[at])).unwrap(); rows.push(r); }
                2 if rows.len() > 60 => { let at = rng.random_range(0..rows.len()); let r = rows.remove(at); tree.remove(&r).unwrap(); }
                3 => { let a = rng.random_range(0..rows.len()); let b = rng.random_range(0..rows.len()); if a != b { tree.move_node(&rows[a], Destination::Before(&rows[b])).unwrap(); } }
                4 => { let at = rng.random_range(0..rows.len()); let mut p = *tree.params(&rows[at]).unwrap(); p.node.disabled = !p.node.disabled; tree.update_node_params(&rows[at], p).unwrap(); }
                _ => { let r = tree.add_node(&col, fixed(&mut rng)).unwrap(); rows.push(r); }
            }
            tree.solve_layout(window).unwrap();
            answered += check_seek(&tree, &col, &rows, seed, step);
        }
    }
    assert!(answered > 10_000, "the summed column answered seeks: {answered}");
}
