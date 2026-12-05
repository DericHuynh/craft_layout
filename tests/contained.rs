//! Corner avoidance (`LayoutParams::containment`, `GEOMETRY.md` §4): a node
//! that keeps its children off its corners insets them by its outline, so
//! their corners lie inside it, and a content-sized one is the least whose
//! content region holds its content.

use craft_layout::*;


const WINDOW: Xy<Lu> = Xy::new(Lu::px(640), Lu::px(480));

fn fixed(w: Lu, h: Lu) -> LayoutParams {
    LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(w), Size::Pixels(h)), ..LayoutParams::DEFAULT.rules }, item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT }
}

/// A child with content of its own (a label), which corner avoidance keeps
/// off the curve; an empty band would run to the edges
/// (`LayoutParams::children_clearance`).
fn fill() -> LayoutParams {
    LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Fill), ..LayoutParams::DEFAULT.rules }, measure: Measure { text: TextContent::Fixed, ..LayoutParams::DEFAULT.measure }, item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT }
}

fn contained(params: LayoutParams, outline: Outline, padding: Lu) -> LayoutParams {
    LayoutParams { rules: BoxRules { padding: Xy::new_symm([padding, padding]), ..params.rules }, layout: ChildrenParams { containment: Containment::AvoidCorners, ..params.layout }, node: NodeParams { outline, ..params.node }, ..params }
}

fn rect(tree: &LayoutTree<()>, node: &NodeId) -> [Lu; 4] {
    let r = tree.layout(node).unwrap();
    [r.x[0], r.x[1], r.y[0], r.y[1]]
}

fn root_with(tree: &mut LayoutTree<()>, params: LayoutParams) -> NodeId {
    let root = tree.root();
    tree.update_node_params(&root, params).unwrap();
    root
}

fn close(a: Lu, b: Lu) -> bool { (a - b).abs() <= Lu::from_px(1e-3) }

/// The distance from the origin to `(dx, dy)`, in pixels.
fn distance(dx: Lu, dy: Lu) -> f64 { dx.to_px().hypot(dy.to_px()) }

#[test]
fn a_rounded_card_insets_its_content_off_its_corners() {
    let mut tree = LayoutTree::<()>::new();
    let card = root_with(&mut tree, contained(fixed(Lu::px(200), Lu::px(100)), Outline::Rounded([Lu::px(20); 4]), Lu::px(4)));
    let child = tree.add_node(&card, fill()).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    // Each axis reads the card's declared size across (`GEOMETRY.md` §4).
    let [l, r] = insets(Outline::Rounded([Lu::px(20); 4]), [[Lu::px(4); 2]; 2], Lu::px(200), Lu::px(100), false);
    let [t, b] = insets(Outline::Rounded([Lu::px(20); 4]), [[Lu::px(4); 2]; 2], Lu::px(100), Lu::px(200), true);
    assert!(l > Lu::px(4) && close(l, Lu::px(20) * (Lu::ONE - Lu::ONE / Lu::from_px(2f64.sqrt()))), "the corner, not the padding, sets the inset: {l}");
    let [x0, x1, y0, y1] = rect(&tree, &child);
    assert!(close(x0, l) && close(x1, Lu::px(200) - r) && close(y0, t) && close(y1, Lu::px(100) - b), "{:?} vs insets [{l}, {r}, {t}, {b}]", [x0, x1, y0, y1]);
    // Padding wider than the corner needs wins.
    tree.update_node_params(&card, contained(fixed(Lu::px(200), Lu::px(100)), Outline::Rounded([Lu::px(20); 4]), Lu::px(10))).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    assert_eq!(rect(&tree, &child)[0], Lu::px(10));
}

#[test]
fn a_content_sized_card_is_the_least_that_holds_its_content() {
    let mut tree = LayoutTree::<()>::new();
    let root = root_with(&mut tree, LayoutParams { layout: ChildrenParams { arrangement: ChildrenLayout::Free, ..(fixed(Lu::px(600), Lu::px(400))).layout }, ..fixed(Lu::px(600), Lu::px(400)) });
    let outline = Outline::Rounded([Lu::px(24), Lu::px(24), Lu::px(24), Lu::px(24)]);
    let card = tree.add_node(&root, contained(LayoutParams { rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), ..(fixed(Lu::ZERO, Lu::ZERO)).rules }, ..fixed(Lu::ZERO, Lu::ZERO) }, outline, Lu::px(2))).unwrap();
    let child = tree.add_node(&card, fixed(Lu::px(100), Lu::px(40))).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let [x0, x1, y0, y1] = rect(&tree, &card);
    let (w, h) = (x1 - x0, y1 - y0);
    // Content-sized on both axes: no bound across.
    let pads = [[Lu::px(2); 2]; 2];
    assert_eq!(w, contain(outline, pads, Lu::px(100), Lu::INFINITY, false));
    assert_eq!(h, contain(outline, pads, Lu::px(40), Lu::INFINITY, true));
    assert!(region(outline, pads, w, Lu::INFINITY, false) >= Lu::px(100) && region(outline, pads, h, Lu::INFINITY, true) >= Lu::px(40));
    let [cx0, cx1, cy0, cy1] = rect(&tree, &child);
    assert!(cx0 >= x0 + insets(outline, pads, w, Lu::INFINITY, false)[0] - Lu::from_px(1e-3) && cx1 <= x1 && cy0 >= y0 && cy1 <= y1, "the child sits in the region");
}

#[test]
fn an_ellipse_holds_its_inscribed_box() {
    let mut tree = LayoutTree::<()>::new();
    let ellipse = root_with(&mut tree, contained(fixed(Lu::px(200), Lu::px(100)), Outline::Ellipse, Lu::ZERO));
    let child = tree.add_node(&ellipse, fill()).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let [x0, x1, y0, y1] = rect(&tree, &child);
    assert!(close(x1 - x0, Lu::from_px(200.0 / 2f64.sqrt())) && close(y1 - y0, Lu::from_px(100.0 / 2f64.sqrt())), "{:?}", [x0, x1, y0, y1]);
    // Its corners are on (or inside) the ellipse.
    let (u, v) = ((x1 - Lu::px(100)) / Lu::px(100), (y1 - Lu::px(50)) / Lu::px(50));
    assert!(u * u + v * v <= Lu::ONE + Lu::from_px(1e-5));
}

/// Toggling containment and changing the radius in a warm tree lays out as
/// a fresh tree does.
#[test]
fn containment_in_a_warm_tree_matches_a_fresh_solve() {
    let card = |on: bool, radius: Lu| {
        let base = LayoutParams { rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), ..(fixed(Lu::ZERO, Lu::ZERO)).rules }, layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..(fixed(Lu::ZERO, Lu::ZERO)).layout }, ..fixed(Lu::ZERO, Lu::ZERO) };
        if on { contained(base, Outline::Rounded([radius; 4]), Lu::px(3)) } else { LayoutParams { rules: BoxRules { padding: Xy::new_symm([Lu::px(3), Lu::px(3)]), ..base.rules }, ..base } }
    };
    let build = |on: bool, radius: Lu| {
        let mut tree = LayoutTree::<()>::new();
        let root = root_with(&mut tree, LayoutParams { layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..(fixed(Lu::px(400), Lu::px(300))).layout }, ..fixed(Lu::px(400), Lu::px(300)) });
        let c = tree.add_node(&root, card(on, radius)).unwrap();
        let a = tree.add_node(&c, fixed(Lu::px(50), Lu::px(20))).unwrap();
        let b = tree.add_node(&c, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(30)), Size::Fill), ..(fixed(Lu::ZERO, Lu::ZERO)).rules }, ..fixed(Lu::ZERO, Lu::ZERO) }).unwrap();
        let after = tree.add_node(&root, fixed(Lu::px(10), Lu::px(10))).unwrap();
        (tree, [c, a, b, after])
    };
    let (mut warm, nodes) = build(false, Lu::px(12));
    warm.solve_layout(WINDOW).unwrap();
    for (on, radius) in [(true, Lu::px(12)), (true, Lu::px(30)), (false, Lu::px(30)), (true, Lu::px(4))] {
        warm.update_node_params(&nodes[0], card(on, radius)).unwrap();
        warm.solve_layout(WINDOW).unwrap();
        let (mut fresh, fnodes) = build(on, radius);
        fresh.solve_layout(WINDOW).unwrap();
        for (w, f) in nodes.iter().zip(&fnodes) {
            assert_eq!(rect(&warm, w), rect(&fresh, f), "{on}, radius {radius}");
        }
    }
}

/// Per-item corner avoidance (`Containment::AvoidCornersPerItem`): in a
/// rounded column, the first and last items clear the corners, and the
/// middle ones only what the arcs reach past the first gap.
#[test]
fn only_the_items_that_reach_a_corner_are_inset() {
    let outline = Outline::Rounded([Lu::px(24); 4]);
    let column = |per_item: bool| LayoutParams {
        rules: BoxRules { padding: Xy::new_symm([Lu::px(2), Lu::px(2)]), ..(fixed(Lu::px(200), Lu::px(120))).rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::px(8), lines: None }, containment: if per_item { Containment::AvoidCornersPerItem } else { Containment::AvoidCorners }, ..(fixed(Lu::px(200), Lu::px(120))).layout },
        node: NodeParams { outline, ..(fixed(Lu::px(200), Lu::px(120))).node },
        ..fixed(Lu::px(200), Lu::px(120))
    };
    let row = || LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(20))), ..(fill()).rules }, ..fill() };
    let build = |per_item: bool| {
        let mut tree = LayoutTree::<()>::new();
        let root = root_with(&mut tree, column(per_item));
        let items: Vec<NodeId> = (0..4).map(|_| tree.add_node(&root, row()).unwrap().into()).collect();
        tree.solve_layout(WINDOW).unwrap();
        (tree, items)
    };
    let (tree, items) = build(true);
    let full = insets(outline, [[Lu::px(2); 2]; 2], Lu::px(200), Lu::px(120), false);
    let middle = item_insets(outline, [[Lu::px(2); 2]; 2], Lu::px(8), Lu::px(200), Lu::px(120), false);
    assert!(middle[0] < full[0], "middle items need less: {middle:?} vs {full:?}");
    for (i, item) in items.iter().enumerate() {
        let [x0, x1, ..] = rect(&tree, item);
        let edges = if i == 0 || i == items.len() - 1 { full } else { middle };
        assert!(close(x0, edges[0]) && close(x1, Lu::px(200) - edges[1]), "item {i}: [{x0}, {x1}] vs {edges:?}");
    }
    // Every item's corners are inside the rounded box.
    for item in &items {
        let [x0, x1, y0, y1] = rect(&tree, item);
        for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
            let (cx, cy) = (x.clamp(Lu::px(24), Lu::px(176)), y.clamp(Lu::px(24), Lu::px(96)));
            assert!(distance(x - cx, y - cy) <= Lu::px(24).to_px() + 1e-3, "({x}, {y}) is outside the corner");
        }
    }
    // Switching it on and off warm lays out as fresh.
    let (mut warm, witems) = build(false);
    let root = warm.root();
    warm.update_node_params(&root, column(true)).unwrap();
    warm.solve_layout(WINDOW).unwrap();
    for (w, f) in witems.iter().zip(&items) {
        assert_eq!(rect(&warm, w), rect(&tree, f));
    }
}

/// A content-sized column of wrapping rows under per-item avoidance: the
/// middle rows' width reads only the column's width and its parameters, so
/// there is no cycle through its height (which reads the rows' heights,
/// which read their widths), and they are placed where they were sized.
#[test]
fn a_content_sized_list_widens_its_middle_rows() {
    let run = |containment: Containment| {
        let mut tree = LayoutTree::<String>::new();
        let root = tree.root();
        tree.update_node_params(&root, LayoutParams { layout: ChildrenParams { arrangement: ChildrenLayout::Free, ..(fixed(Lu::px(400), Lu::px(400))).layout }, ..fixed(Lu::px(400), Lu::px(400)) }).unwrap();
        let card = tree.add_node(&root, LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(200)), Size::FitContent), padding: Xy::new_symm([Lu::px(2), Lu::px(2)]), ..(fixed(Lu::ZERO, Lu::ZERO)).rules },
            layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::px(8), lines: None }, containment, ..(fixed(Lu::ZERO, Lu::ZERO)).layout },
            node: NodeParams { outline: Outline::Rounded([Lu::px(24); 4]), ..(fixed(Lu::ZERO, Lu::ZERO)).node },
            ..fixed(Lu::ZERO, Lu::ZERO)
        }).unwrap();
        let rows: Vec<NodeId> = (0..4).map(|i| {
            let words = format!("Row {i} has enough words in it to wrap across a few lines here");
            let row = LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..(fill()).rules }, measure: Measure { text: TextContent::Wrapping, ..(fill()).measure }, ..fill() };
            tree.add_node_with_context(&card, row, words).unwrap().into()
        }).collect();
        tree.solve_layout_with_measure(WINDOW, measure_monospace_text).unwrap();
        let rects: Vec<[Lu; 4]> = rows.iter().map(|n| { let r = tree.layout(n).unwrap(); [r.x[0], r.x[1], r.y[0], r.y[1]] }).collect();
        (tree, card, rects)
    };
    let (_, _, whole) = run(Containment::AvoidCorners);
    let (mut tree, card, rects) = run(Containment::AvoidCornersPerItem);
    let pads = [[Lu::px(2); 2]; 2];
    let full = insets(Outline::Rounded([Lu::px(24); 4]), pads, Lu::px(200), Lu::INFINITY, false);
    let middle = item_insets(Outline::Rounded([Lu::px(24); 4]), pads, Lu::px(8), Lu::px(200), Lu::INFINITY, false);
    for (i, ([x0, x1, ..], [w0, w1, ..])) in rects.iter().zip(&whole).enumerate() {
        let edges = if i == 0 || i == 3 { full } else { middle };
        assert!(close(*x0, edges[0]) && close(*x1, Lu::px(200) - edges[1]), "row {i}: [{x0}, {x1}] vs {edges:?}");
        assert!(*x1 - *x0 >= *w1 - *w0, "never narrower than under the whole-box rule");
    }
    assert!(rects[1][1] - rects[1][0] > whole[1][1] - whole[1][0] + Lu::ONE, "the middle rows gain");
    // The column holds its rows: its height is the last row's end plus its inset.
    let c = tree.layout(&card).unwrap();
    assert!(rects[3][3] <= c.y[1], "{rects:?} in {c:?}");
    // Warm against fresh, toggling the rule.
    tree.update_node_params(&card, LayoutParams { layout: ChildrenParams { containment: Containment::AvoidCorners, ..(*tree.params(&card).unwrap()).layout }, ..*tree.params(&card).unwrap() }).unwrap();
    tree.solve_layout_with_measure(WINDOW, measure_monospace_text).unwrap();
    tree.update_node_params(&card, LayoutParams { layout: ChildrenParams { containment: Containment::AvoidCornersPerItem, ..(*tree.params(&card).unwrap()).layout }, ..*tree.params(&card).unwrap() }).unwrap();
    tree.solve_layout_with_measure(WINDOW, measure_monospace_text).unwrap();
    let again: Vec<[Lu; 4]> = tree.children(&card).unwrap().map(|n| { let r = tree.layout(&NodeId::from(n)).unwrap(); [r.x[0], r.x[1], r.y[0], r.y[1]] }).collect();
    assert_eq!(again, rects);
}

/// A fixed-height pill whose width hugs its label: its ends read its
/// declared height, so they clear the arcs at the padding's depth
/// (`r − √(r² − (r − p)²)`), not the 45° rule at half its width.
#[test]
fn a_pill_hugs_its_label_by_its_arcs() {
    let mut tree = LayoutTree::<()>::new();
    let root = root_with(&mut tree, LayoutParams { layout: ChildrenParams { arrangement: ChildrenLayout::Free, ..(fixed(Lu::px(600), Lu::px(400))).layout }, ..fixed(Lu::px(600), Lu::px(400)) });
    let pill = tree.add_node(&root, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::FitContent, Size::Pixels(Lu::px(32))), padding: Xy::new([Lu::ZERO, Lu::ZERO], [Lu::px(6), Lu::px(6)]), ..(fixed(Lu::ZERO, Lu::ZERO)).rules },
        layout: ChildrenParams { containment: Containment::AvoidCorners, ..(fixed(Lu::ZERO, Lu::ZERO)).layout },
        node: NodeParams { outline: Outline::Capsule, ..(fixed(Lu::ZERO, Lu::ZERO)).node },
        ..fixed(Lu::ZERO, Lu::ZERO)
    }).unwrap();
    let label = tree.add_node(&pill, fixed(Lu::px(80), Lu::px(20))).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let [x0, x1, ..] = rect(&tree, &pill);
    let end = Lu::px(16) - Lu::from_px(f64::sqrt(16.0 * 16.0 - 10.0 * 10.0));
    assert!((x1 - x0 - (Lu::px(80) + Lu::px(2) * end)).abs() < Lu::from_px(1e-3), "width {} vs {}", x1 - x0, Lu::px(80) + Lu::px(2) * end);
    let [lx0, lx1, ly0, ly1] = rect(&tree, &label);
    assert!(close(lx0 - x0, end) && close(lx1, lx0 + Lu::px(80)) && ly0 >= Lu::px(6) && ly1 <= Lu::px(26), "{:?}", [lx0, lx1, ly0, ly1]);
    // Its corners are inside the pill.
    for (x, y) in [(lx0, ly0), (lx1, ly0), (lx0, ly1), (lx1, ly1)] {
        let (cx, cy) = ((x - x0).clamp(Lu::px(16), x1 - x0 - Lu::px(16)), Lu::px(16));
        assert!(distance((x - x0) - cx, y - cy) <= Lu::px(16).to_px() + 1e-3, "({x}, {y})");
    }
}

/// Per-cell corner avoidance on a grid (`GEOMETRY.md` §4): its tracks lie in
/// its whole-box insets, and an item on a side's first or last track reaches
/// toward that side as far as the corners allow at its least depth across.
/// Every item stays inside the rounded box; the top and bottom middle cells
/// reach past their cells (the column count is fixed); the centre does not;
/// with a row template the left column's middle cell reaches left too.
#[test]
fn a_rounded_grid_widens_its_edge_cells() {
    let build = |rows: Option<GridTracks>, per_cell: bool| {
        let mut tree = LayoutTree::<()>::new();
        let root = root_with(&mut tree, LayoutParams {
            rules: BoxRules { padding: Xy::new_symm([Lu::px(2), Lu::px(2)]), ..(fixed(Lu::px(300), Lu::px(240))).rules },
            layout: ChildrenParams { arrangement: ChildrenLayout::Grid { columns: MainAxisCellSize::Count(3), spacing_x: Lu::px(6), spacing_y: Lu::px(6), main_axis: Axis::X, backfill: false, lanes: false }, grid_rows: rows, containment: if per_cell { Containment::AvoidCornersPerItem } else { Containment::AvoidCorners }, ..(fixed(Lu::px(300), Lu::px(240))).layout },
            node: NodeParams { outline: Outline::Rounded([Lu::px(40); 4]), ..(fixed(Lu::px(300), Lu::px(240))).node },
            ..fixed(Lu::px(300), Lu::px(240))
        });
        let items: Vec<NodeId> = (0..9).map(|_| tree.add_node(&root, fill()).unwrap().into()).collect();
        tree.solve_layout(WINDOW).unwrap();
        let rects: Vec<[Lu; 4]> = items.iter().map(|n| rect(&tree, n)).collect();
        (tree, root, rects)
    };
    let inside = |[x0, x1, y0, y1]: [Lu; 4]| {
        (0..=16).flat_map(|i| {
            let t = Lu::px(i as i32) / Lu::px(16);
            let (x, y) = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
            [(x, y0), (x, y1), (x0, y), (x1, y)]
        }).all(|(x, y)| {
            let (cx, cy) = (x.clamp(Lu::px(40), Lu::px(260)), y.clamp(Lu::px(40), Lu::px(200)));
            distance(x - cx, y - cy) <= Lu::px(40).to_px() + 1e-3
        })
    };
    let (_, _, whole) = build(None, false);
    let (mut tree, root, cells) = build(None, true);
    for (i, r) in cells.iter().enumerate() { assert!(inside(*r), "item {i} {r:?} leaves the rounded box"); }
    // Top and bottom middles reach toward the box; the centre keeps its cell.
    assert!(cells[1][2] < whole[1][2] - Lu::ONE && cells[7][3] > whole[7][3] + Lu::ONE, "{:?} vs {:?}", cells[1], whole[1]);
    assert_eq!(cells[4], whole[4]);
    // Corners need what the whole-box rule gives them: no closer.
    assert!(cells[0][0] >= whole[0][0] - Lu::from_px(1e-3) && cells[0][2] >= whole[0][2] - Lu::from_px(1e-3));
    // With a row template the rows are counted: the left middle reaches left.
    let rows = GridTracks::new(&[Track::fr(Factor::ONE), Track::fr(Factor::ONE), Track::fr(Factor::ONE)]).unwrap();
    let (_, _, wrows) = build(Some(rows), false);
    let (_, _, crows) = build(Some(rows), true);
    for (i, r) in crows.iter().enumerate() { assert!(inside(*r), "item {i} {r:?} leaves the rounded box (row template)"); }
    assert!(crows[3][0] < wrows[3][0] - Lu::ONE, "{:?} vs {:?}", crows[3], wrows[3]);
    // Warm against fresh, switching the rule.
    let params = *tree.params(&root).unwrap();
    tree.update_node_params(&root, LayoutParams { layout: ChildrenParams { containment: Containment::AvoidCorners, ..params.layout }, ..params }).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    tree.update_node_params(&root, params).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let again: Vec<[Lu; 4]> = tree.children(&root).unwrap().map(|n| rect(&tree, &NodeId::from(n))).collect();
    assert_eq!(again, cells);
}

/// Random per-cell grids (`GEOMETRY.md` §4): whatever the column count,
/// gaps, radius, padding, spans and row template, every item placed lies
/// inside the rounded box, and the grid widens some edge cell when its
/// radius is past its padding.
#[test]
fn random_rounded_grids_keep_their_items_inside() {
    use rand::{Rng, SeedableRng, rngs::StdRng};
    let mut rng = StdRng::seed_from_u64(41);
    let (mut checked, mut widened) = (0, 0);
    for _ in 0..400 {
        let whole = |rng: &mut StdRng, low: f32, high: f32| Lu::px(rng.random_range(low..high).round() as i32);
        let (w, h) = (whole(&mut rng, 120.0, 400.0), whole(&mut rng, 120.0, 400.0));
        let radius = whole(&mut rng, 0.0, w.min(h).to_px() as f32 / 2.0);
        let pad = whole(&mut rng, 0.0, 12.0);
        let columns = rng.random_range(1..5u32);
        let gap = whole(&mut rng, 0.0, 12.0);
        let count = rng.random_range(1..13usize);
        let rows = rng.random_bool(0.3).then(|| {
            let n = count.div_ceil(columns as usize).max(1).min(8);
            GridTracks::new(&vec![Track::fr(Factor::ONE); n]).unwrap()
        });
        let main_axis = if rng.random_bool(0.5) { Axis::X } else { Axis::Y };
        let grid = |containment| LayoutParams {
            rules: BoxRules { padding: Xy::new_symm([pad, pad]), ..(fixed(w, h)).rules },
            layout: ChildrenParams { arrangement: ChildrenLayout::Grid { columns: MainAxisCellSize::Count(columns), spacing_x: gap, spacing_y: gap, main_axis, backfill: false, lanes: false }, grid_rows: rows, containment, ..(fixed(w, h)).layout },
            node: NodeParams { outline: Outline::Rounded([radius; 4]), ..(fixed(w, h)).node },
            ..fixed(w, h)
        };
        let spans: Vec<Xy<u16>> = (0..count).map(|_| Xy::new(rng.random_range(1..3), rng.random_range(1..3))).collect();
        let solve = |containment| {
            let mut tree = LayoutTree::<()>::new();
            let root = root_with(&mut tree, grid(containment));
            let items: Vec<NodeId> = spans.iter().map(|&grid_span| tree.add_node(&root, LayoutParams { item: ItemParams { grid_span, ..(fill()).item }, ..fill() }).unwrap().into()).collect();
            tree.solve_layout(WINDOW).unwrap();
            items.iter().map(|n| rect(&tree, n)).collect::<Vec<_>>()
        };
        let (whole, cells) = (solve(Containment::AvoidCorners), solve(Containment::AvoidCornersPerItem));
        let inside = |[x0, x1, y0, y1]: [Lu; 4]| (0..=16).flat_map(|i| {
            let t = Lu::px(i as i32) / Lu::px(16);
            let (x, y) = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
            [(x, y0), (x, y1), (x0, y), (x1, y)]
        }).all(|(x, y)| {
            let r = radius.min(w.min(h) / Lu::px(2));
            let (cx, cy) = (x.clamp(r, w - r), y.clamp(r, h - r));
            distance(x - cx, y - cy) <= r.to_px() + 1e-3 && (Lu::from_px(-1e-3)..=w + Lu::from_px(1e-3)).contains(&x) && (Lu::from_px(-1e-3)..=h + Lu::from_px(1e-3)).contains(&y)
        });
        for (i, (c, b)) in cells.iter().zip(&whole).enumerate() {
            // Only items the whole-box rule keeps inside (no overflow).
            if !inside(*b) || c[1] <= c[0] || c[3] <= c[2] { continue; }
            checked += 1;
            assert!(inside(*c), "{w}x{h} r{radius} p{pad} cols {columns} gap {gap} main {main_axis:?} rows {}: item {i} {c:?} (whole-box {b:?})", rows.is_some());
            if c != b { widened += 1; }
        }
    }
    assert!(checked > 1_000 && widened > 100, "{checked} checked, {widened} widened");
}

/// A sibling with a negative margin along the sequence can pull a middle
/// item out of the band per-item avoidance assumes: the middle items then
/// take the whole-box insets (`sizing_finish::pulled`), warm as fresh.
#[test]
fn a_pulling_sibling_turns_per_item_relief_off() {
    let outline = Outline::Rounded([Lu::px(24); 4]);
    let column = || LayoutParams {
        rules: BoxRules { padding: Xy::new_symm([Lu::px(2), Lu::px(2)]), ..(fixed(Lu::px(200), Lu::px(120))).rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::px(8), lines: None }, containment: Containment::AvoidCornersPerItem, ..(fixed(Lu::px(200), Lu::px(120))).layout },
        node: NodeParams { outline, ..(fixed(Lu::px(200), Lu::px(120))).node },
        ..fixed(Lu::px(200), Lu::px(120))
    };
    let row = |pull: bool| LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(20))), ..(fill()).rules },
        item: ItemParams { margin: Xy::new([Margin::ZERO; 2], [Margin::ZERO, if pull { Margin::px(Lu::px(-20)).unwrap() } else { Margin::ZERO }]), ..(fill()).item },
        ..fill()
    };
    let build = |pull: bool| {
        let mut tree = LayoutTree::<()>::new();
        let root = root_with(&mut tree, column());
        let items: Vec<NodeId> = (0..4).map(|i| tree.add_node(&root, row(pull && i == 1)).unwrap().into()).collect();
        tree.solve_layout(WINDOW).unwrap();
        (tree, items)
    };
    let full = insets(outline, [[Lu::px(2); 2]; 2], Lu::px(200), Lu::px(120), false);
    let (pulled, pitems) = build(true);
    for item in &pitems {
        let [x0, x1, ..] = rect(&pulled, item);
        assert!(close(x0, full[0]) && close(x1, Lu::px(200) - full[1]), "whole-box insets when a sibling pulls: [{x0}, {x1}]");
    }
    // Warm: the margin comes and goes.
    let (mut warm, witems) = build(false);
    warm.update_node_params(&witems[1], row(true)).unwrap();
    warm.solve_layout(WINDOW).unwrap();
    for (w, f) in witems.iter().zip(&pitems) { assert_eq!(rect(&warm, w), rect(&pulled, f)); }
    warm.update_node_params(&witems[1], row(false)).unwrap();
    warm.solve_layout(WINDOW).unwrap();
    let (fresh, fitems) = build(false);
    for (w, f) in witems.iter().zip(&fitems) { assert_eq!(rect(&warm, w), rect(&fresh, f)); }
    assert!(rect(&fresh, &fitems[1])[0] < full[0], "relief comes back");
}
