//! Contour spacing (`LayoutParams::contour_spacing`, `GEOMETRY.md` §5): a
//! sequence measures its gaps between its children's shapes, so a child
//! moves back toward the one before it as far as their shapes keep the gap.

use craft_layout::*;


const WINDOW: Xy<Lu> = Xy::new(Lu::px(640), Lu::px(480));

fn circle(d: Lu) -> LayoutParams {
    LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(d), Size::Pixels(d)), ..LayoutParams::DEFAULT.rules }, item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..LayoutParams::DEFAULT.item }, node: NodeParams { outline: Outline::Capsule, ..LayoutParams::DEFAULT.node }, ..LayoutParams::DEFAULT }
}

fn row(contour: bool, spacing: Lu) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(500)), Size::Pixels(Lu::px(200))), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing, lines: None }, contour_spacing: contour, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }
}

fn rect(tree: &LayoutTree<()>, node: &NodeId) -> [[Lu; 2]; 2] {
    let r = tree.layout(node).unwrap();
    [r.x, r.y]
}

fn build(contour: bool) -> (LayoutTree<()>, [NodeId; 3]) {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, row(contour, Lu::px(10))).unwrap();
    let big = tree.add_node(&root, circle(Lu::px(80))).unwrap();
    let small = tree.add_node(&root, circle(Lu::px(20))).unwrap();
    let last = tree.add_node(&root, circle(Lu::px(20))).unwrap();
    (tree, [big.into(), small.into(), last.into()])
}

#[test]
fn a_small_circle_nestles_into_a_big_ones_curve() {
    let (mut boxed, [big, small, last]) = build(false);
    boxed.solve_layout(WINDOW).unwrap();
    assert_eq!(rect(&boxed, &small)[0], [Lu::px(90), Lu::px(110)], "box spacing: 80 + 10");
    let (mut tree, [big2, small2, last2]) = build(true);
    tree.solve_layout(WINDOW).unwrap();
    assert_eq!(rect(&tree, &big2), rect(&boxed, &big));
    let expected = contour_start(Outline::Capsule, rect(&tree, &big2), Outline::Capsule, [[Lu::px(90), Lu::px(110)], [Lu::ZERO, Lu::px(20)]], true);
    assert!(expected < Lu::px(90), "the small circle fits into the curve: {expected}");
    let [x, y] = rect(&tree, &small2);
    // Positions are exact in layout units: the start rounded, then whole offsets.
    let at = |offset: Lu| expected + offset;
    assert_eq!(x, [at(Lu::ZERO), at(Lu::px(20))]);
    assert_eq!(y, [Lu::ZERO, Lu::px(20)]);
    // Their shapes keep the 10 px gap: centres at least 40 + 10 + 10 apart.
    let (c1, c2) = ((40.0, 40.0), ((expected + Lu::px(10)).to_px(), 10.0));
    let distance = f64::hypot(c2.0 - c1.0, c2.1 - c1.1);
    assert!(distance >= 60.0 - 1e-3, "{distance}");
    // The next follows the moved one: two equal circles side by side keep
    // the box gap.
    assert_eq!(rect(&tree, &last2)[0], [at(Lu::px(30)), at(Lu::px(50))]);
    let _ = last;
}

#[test]
fn contour_spacing_in_a_warm_tree_matches_a_fresh_solve() {
    let (mut warm, nodes) = build(false);
    warm.solve_layout(WINDOW).unwrap();
    let root = warm.root();
    for (contour, d) in [(true, Lu::px(20)), (true, Lu::px(34)), (false, Lu::px(34)), (true, Lu::px(12))] {
        warm.update_node_params(&root, row(contour, Lu::px(10))).unwrap();
        warm.update_node_params(&nodes[1], circle(d)).unwrap();
        warm.solve_layout(WINDOW).unwrap();
        let (mut fresh, fnodes) = build(contour);
        fresh.update_node_params(&fnodes[1], circle(d)).unwrap();
        fresh.solve_layout(WINDOW).unwrap();
        for (w, f) in nodes.iter().zip(&fnodes) {
            assert_eq!(rect(&warm, w), rect(&fresh, f), "{contour}, {d}");
        }
    }
}

/// Every pair of shapes keeps the gap, not only neighbours: a tiny circle
/// nestled into a big one's curve ends before the big one does, and the
/// next big circle must still clear the first (`contour_start_after`). Box
/// spacing still holds the sequence: no child ends past where it would.
#[test]
fn non_neighbours_keep_the_gap_too() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, row(true, Lu::px(4))).unwrap();
    let ids: Vec<NodeId> = [80, 6, 80, 6, 30].iter().map(|&d| tree.add_node(&root, circle(Lu::px(d))).unwrap().into()).collect();
    tree.solve_layout(WINDOW).unwrap();
    // Centres and radii in pixels, for the distances between them.
    let circles: Vec<(f64, f64, f64)> = ids.iter().map(|n| {
        let [x, y] = rect(&tree, n);
        ((x[0] + x[1]).to_px() / 2.0, (y[0] + y[1]).to_px() / 2.0, (x[1] - x[0]).to_px() / 2.0)
    }).collect();
    assert!(circles[1].0 + circles[1].2 < 80.0, "the tiny circle nestles into the big one's curve: {circles:?}");
    for i in 0..circles.len() {
        for j in i + 1..circles.len() {
            let (a, b) = (circles[i], circles[j]);
            let gap = (a.0 - b.0).hypot(a.1 - b.1) - a.2 - b.2;
            assert!(gap >= 4.0 - 1e-3, "circles {i} and {j} are {gap} apart: {circles:?}");
        }
    }
    // Never past box spacing: the last ends before 80 + 6 + 80 + 6 + 30 + 4·4.
    let last = rect(&tree, &ids[4])[0][1];
    assert!(last <= Lu::px(218), "{last}");
}

/// Contour-tight sizes (`GEOMETRY.md` §5): a content-sized contour row of
/// fixed-size shapes measures their contour advances, so it ends at its last
/// shape, and is narrower than box spacing makes it.
#[test]
fn a_content_sized_contour_row_ends_at_its_last_shape() {
    let build = |contour: bool, sizes: &[(Lu, Lu)]| {
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        tree.update_node_params(&root, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(600)), Size::Pixels(Lu::px(400))), ..LayoutParams::DEFAULT.rules }, layout: ChildrenParams { arrangement: ChildrenLayout::Free, ..LayoutParams::DEFAULT.layout }, ..LayoutParams::DEFAULT }).unwrap();
        let hug = LayoutParams {
            rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), padding: Xy::new_symm([Lu::px(3), Lu::px(3)]), ..(row(contour, Lu::px(10))).rules },
            item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..(row(contour, Lu::px(10))).item },
            ..row(contour, Lu::px(10))
        };
        let parent: NodeId = tree.add_node(&root, hug).unwrap().into();
        let ids: Vec<NodeId> = sizes.iter().map(|&(w, h)| {
            tree.add_node(&parent, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(w), Size::Pixels(h)), ..(circle(w)).rules }, ..circle(w) }).unwrap().into()
        }).collect();
        tree.solve_layout(WINDOW).unwrap();
        (tree, parent, ids)
    };
    let sizes = [80, 20, 20, 50].map(|d| (Lu::px(d), Lu::px(d)));
    let (boxed, bparent, _) = build(false, &sizes);
    let (tree, parent, ids) = build(true, &sizes);
    let [px, _] = rect(&tree, &parent);
    let last = rect(&tree, ids.last().unwrap())[0];
    assert!((px[1] - Lu::px(3) - last[1]).abs() < Lu::from_px(0.01), "the row ends at its last shape: {px:?} vs {last:?}");
    assert!(px[1] - px[0] < rect(&boxed, &bparent)[0][1] - rect(&boxed, &bparent)[0][0] - Lu::px(5), "narrower than box spacing");
    for id in &ids { assert!(rect(&tree, id)[0][1] <= px[1] - Lu::px(3) + Lu::from_px(1e-3), "every child inside"); }
    // A child's cross size changes in a warm tree: as fresh.
    let (mut warm, wparent, wids) = build(true, &sizes);
    let stretched = [(80, 80), (20, 60), (20, 20), (50, 50)].map(|(w, h)| (Lu::px(w), Lu::px(h)));
    warm.update_node_params(&wids[1], LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(20)), Size::Pixels(Lu::px(60))), ..(circle(Lu::px(20))).rules }, ..circle(Lu::px(20)) }).unwrap();
    warm.solve_layout(WINDOW).unwrap();
    let (fresh, fparent, fids) = build(true, &stretched);
    assert_eq!(rect(&warm, &wparent), rect(&fresh, &fparent));
    for (w, f) in wids.iter().zip(&fids) { assert_eq!(rect(&warm, w), rect(&fresh, f)); }
}

/// Inserting, removing and hiding children of a content-sized contour row
/// in a warm tree lays out as a fresh tree does.
#[test]
fn structural_edits_of_a_contour_row_match_a_fresh_solve() {
    let hug = || LayoutParams { rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), ..(row(true, Lu::px(6))).rules }, item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..(row(true, Lu::px(6))).item }, ..row(true, Lu::px(6)) };
    let fresh = |sizes: &[Lu]| {
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        tree.update_node_params(&root, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(600)), Size::Pixels(Lu::px(400))), ..LayoutParams::DEFAULT.rules }, layout: ChildrenParams { arrangement: ChildrenLayout::Free, ..LayoutParams::DEFAULT.layout }, ..LayoutParams::DEFAULT }).unwrap();
        let parent: NodeId = tree.add_node(&root, hug()).unwrap().into();
        for &d in sizes { tree.add_node(&parent, circle(d)).unwrap(); }
        tree.solve_layout(WINDOW).unwrap();
        rect(&tree, &parent)
    };
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(600)), Size::Pixels(Lu::px(400))), ..LayoutParams::DEFAULT.rules }, layout: ChildrenParams { arrangement: ChildrenLayout::Free, ..LayoutParams::DEFAULT.layout }, ..LayoutParams::DEFAULT }).unwrap();
    let parent: NodeId = tree.add_node(&root, hug()).unwrap().into();
    let a = tree.add_node(&parent, circle(Lu::px(80))).unwrap();
    let b = tree.add_node(&parent, circle(Lu::px(20))).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    assert_eq!(rect(&tree, &parent), fresh(&[Lu::px(80), Lu::px(20)]));
    let c = tree.add_node(&parent, circle(Lu::px(40))).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    assert_eq!(rect(&tree, &parent), fresh(&[Lu::px(80), Lu::px(20), Lu::px(40)]));
    tree.remove(&b).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    assert_eq!(rect(&tree, &parent), fresh(&[Lu::px(80), Lu::px(40)]));
    tree.update_node_params(&c, LayoutParams { node: NodeParams { disabled: true, ..(circle(Lu::px(40))).node }, ..circle(Lu::px(40)) }).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    assert_eq!(rect(&tree, &parent), fresh(&[Lu::px(80)]));
    let _ = a;
}

/// A facepile: contour spacing with a negative gap overlaps the avatars'
/// circles by the gap (`GEOMETRY.md` §5), whatever their sizes and however
/// they sit across, and a content-sized row hugs them.
#[test]
fn a_negative_gap_overlaps_circles_by_the_gap() {
    let mut tree = LayoutTree::<()>::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams { rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), ..(row(true, Lu::px(-8))).rules }, ..row(true, Lu::px(-8)) }).unwrap();
    let ids: Vec<NodeId> = [48, 28, 40, 20].iter().map(|&d| tree.add_node(&root, circle(Lu::px(d))).unwrap().into()).collect();
    tree.solve_layout(WINDOW).unwrap();
    // Centres and radii in pixels, for the distances between them.
    let circles: Vec<(f64, f64, f64)> = ids.iter().map(|n| {
        let [x, y] = rect(&tree, n);
        ((x[0] + x[1]).to_px() / 2.0, (y[0] + y[1]).to_px() / 2.0, (x[1] - x[0]).to_px() / 2.0)
    }).collect();
    for w in circles.windows(2) {
        let (a, b) = (w[0], w[1]);
        let gap = (a.0 - b.0).hypot(a.1 - b.1) - a.2 - b.2;
        assert!(gap >= -8.0 - 1e-3 && gap <= -8.0 + 0.01, "neighbours overlap by the gap: {gap} ({circles:?})");
    }
    let [rx, _] = rect(&tree, &root);
    let last = rect(&tree, ids.last().unwrap())[0][1];
    assert!((rx[1] - last).abs() < Lu::from_px(0.01), "the row hugs its last avatar: {rx:?} vs {last}");
}
