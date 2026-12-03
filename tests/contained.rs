//! Corner avoidance (`LayoutParams::containment`, `GEOMETRY.md` §4): a node
//! that keeps its children off its corners insets them by its outline, so
//! their corners lie inside it, and a content-sized one is the least whose
//! content region holds its content.

use craft_layout::*;

/// `x` rounded up to layout units (1/65536 px): a containing extent holds
/// its content.
fn lu_up(x: f32) -> f32 {
    ((x as f64 * 65536.0).ceil() / 65536.0) as f32
}


const WINDOW: Xy<f32> = Xy::new(640.0, 480.0);

fn fixed(w: f32, h: f32) -> LayoutParams {
    LayoutParams { size: Xy::new(Size::Pixels(w), Size::Pixels(h)), position: Xy::new_symm(Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..LayoutParams::DEFAULT }
}

/// A child with content of its own (a label), which corner avoidance keeps
/// off the curve; an empty band would run to the edges
/// (`LayoutParams::children_clearance`).
fn fill() -> LayoutParams {
    LayoutParams { size: Xy::new(Size::Fill, Size::Fill), text: TextContent::Fixed, position: Xy::new_symm(Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..LayoutParams::DEFAULT }
}

fn contained(params: LayoutParams, outline: Outline, padding: f32) -> LayoutParams {
    LayoutParams { outline, containment: Containment::AvoidCorners, padding: Xy::new_symm([padding, padding]), ..params }
}

fn rect(tree: &LayoutTree<()>, node: &NodeId) -> [f32; 4] {
    let r = tree.layout(node).unwrap();
    [r.x[0], r.x[1], r.y[0], r.y[1]]
}

fn root_with(tree: &mut LayoutTree<()>, params: LayoutParams) -> NodeId {
    let root = tree.root();
    tree.update_node_params(&root, params).unwrap();
    root
}

fn close(a: f32, b: f32) -> bool { (a - b).abs() <= 1e-3 }

#[test]
fn a_rounded_card_insets_its_content_off_its_corners() {
    let mut tree = LayoutTree::<()>::new();
    let card = root_with(&mut tree, contained(fixed(200.0, 100.0), Outline::Rounded([20.0; 4]), 4.0));
    let child = tree.add_node(&card, fill()).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    // Each axis reads the card's declared size across (`GEOMETRY.md` §4).
    let [l, r] = insets(Outline::Rounded([20.0; 4]), [[4.0; 2]; 2], 200.0, 100.0, false);
    let [t, b] = insets(Outline::Rounded([20.0; 4]), [[4.0; 2]; 2], 100.0, 200.0, true);
    assert!(l > 4.0 && close(l, 20.0 * (1.0 - 1.0 / 2f32.sqrt())), "the corner, not the padding, sets the inset: {l}");
    let [x0, x1, y0, y1] = rect(&tree, &child);
    assert!(close(x0, l) && close(x1, 200.0 - r) && close(y0, t) && close(y1, 100.0 - b), "{:?} vs insets [{l}, {r}, {t}, {b}]", [x0, x1, y0, y1]);
    // Padding wider than the corner needs wins.
    tree.update_node_params(&card, contained(fixed(200.0, 100.0), Outline::Rounded([20.0; 4]), 10.0)).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    assert_eq!(rect(&tree, &child)[0], 10.0);
}

#[test]
fn a_content_sized_card_is_the_least_that_holds_its_content() {
    let mut tree = LayoutTree::<()>::new();
    let root = root_with(&mut tree, LayoutParams { children_layout: ChildrenLayout::Free, ..fixed(600.0, 400.0) });
    let outline = Outline::Rounded([24.0, 24.0, 24.0, 24.0]);
    let card = tree.add_node(&root, contained(LayoutParams { size: Xy::new(Size::FitContent, Size::FitContent), ..fixed(0.0, 0.0) }, outline, 2.0)).unwrap();
    let child = tree.add_node(&card, fixed(100.0, 40.0)).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let [x0, x1, y0, y1] = rect(&tree, &card);
    let (w, h) = (x1 - x0, y1 - y0);
    // Content-sized on both axes: no bound across.
    let pads = [[2.0; 2]; 2];
    assert_eq!(w, lu_up(contain(outline, pads, 100.0, f32::INFINITY, false)));
    assert_eq!(h, lu_up(contain(outline, pads, 40.0, f32::INFINITY, true)));
    assert!(region(outline, pads, w, f32::INFINITY, false) >= 100.0 && region(outline, pads, h, f32::INFINITY, true) >= 40.0);
    let [cx0, cx1, cy0, cy1] = rect(&tree, &child);
    assert!(cx0 >= x0 + insets(outline, pads, w, f32::INFINITY, false)[0] - 1e-3 && cx1 <= x1 && cy0 >= y0 && cy1 <= y1, "the child sits in the region");
}

#[test]
fn an_ellipse_holds_its_inscribed_box() {
    let mut tree = LayoutTree::<()>::new();
    let ellipse = root_with(&mut tree, contained(fixed(200.0, 100.0), Outline::Ellipse, 0.0));
    let child = tree.add_node(&ellipse, fill()).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let [x0, x1, y0, y1] = rect(&tree, &child);
    assert!(close(x1 - x0, 200.0 / 2f32.sqrt()) && close(y1 - y0, 100.0 / 2f32.sqrt()), "{:?}", [x0, x1, y0, y1]);
    // Its corners are on (or inside) the ellipse.
    let (u, v) = ((x1 - 100.0) / 100.0, (y1 - 50.0) / 50.0);
    assert!(u * u + v * v <= 1.0 + 1e-5);
}

/// Toggling containment and changing the radius in a warm tree lays out as
/// a fresh tree does.
#[test]
fn containment_in_a_warm_tree_matches_a_fresh_solve() {
    let card = |on: bool, radius: f32| {
        let base = LayoutParams { size: Xy::new(Size::FitContent, Size::FitContent), children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: 0.0, lines: None }, ..fixed(0.0, 0.0) };
        if on { contained(base, Outline::Rounded([radius; 4]), 3.0) } else { LayoutParams { padding: Xy::new_symm([3.0, 3.0]), ..base } }
    };
    let build = |on: bool, radius: f32| {
        let mut tree = LayoutTree::<()>::new();
        let root = root_with(&mut tree, LayoutParams { children_layout: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: 0.0, lines: None }, ..fixed(400.0, 300.0) });
        let c = tree.add_node(&root, card(on, radius)).unwrap();
        let a = tree.add_node(&c, fixed(50.0, 20.0)).unwrap();
        let b = tree.add_node(&c, LayoutParams { size: Xy::new(Size::Pixels(30.0), Size::Fill), ..fixed(0.0, 0.0) }).unwrap();
        let after = tree.add_node(&root, fixed(10.0, 10.0)).unwrap();
        (tree, [c, a, b, after])
    };
    let (mut warm, nodes) = build(false, 12.0);
    warm.solve_layout(WINDOW).unwrap();
    for (on, radius) in [(true, 12.0), (true, 30.0), (false, 30.0), (true, 4.0)] {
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
    let outline = Outline::Rounded([24.0; 4]);
    let column = |per_item: bool| LayoutParams {
        children_layout: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: 8.0, lines: None },
        containment: if per_item { Containment::AvoidCornersPerItem } else { Containment::AvoidCorners },
        outline,
        padding: Xy::new_symm([2.0, 2.0]),
        ..fixed(200.0, 120.0)
    };
    let row = || LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(20.0)), ..fill() };
    let build = |per_item: bool| {
        let mut tree = LayoutTree::<()>::new();
        let root = root_with(&mut tree, column(per_item));
        let items: Vec<NodeId> = (0..4).map(|_| tree.add_node(&root, row()).unwrap().into()).collect();
        tree.solve_layout(WINDOW).unwrap();
        (tree, items)
    };
    let (tree, items) = build(true);
    let full = insets(outline, [[2.0; 2]; 2], 200.0, 120.0, false);
    let middle = item_insets(outline, [[2.0; 2]; 2], 8.0, 200.0, 120.0, false);
    assert!(middle[0] < full[0], "middle items need less: {middle:?} vs {full:?}");
    for (i, item) in items.iter().enumerate() {
        let [x0, x1, ..] = rect(&tree, item);
        let edges = if i == 0 || i == items.len() - 1 { full } else { middle };
        assert!(close(x0, edges[0]) && close(x1, 200.0 - edges[1]), "item {i}: [{x0}, {x1}] vs {edges:?}");
    }
    // Every item's corners are inside the rounded box.
    for item in &items {
        let [x0, x1, y0, y1] = rect(&tree, item);
        for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
            let (cx, cy) = (x.clamp(24.0, 176.0), y.clamp(24.0, 96.0));
            assert!((x - cx).hypot(y - cy) <= 24.0 + 1e-3, "({x}, {y}) is outside the corner");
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
        tree.update_node_params(&root, LayoutParams { children_layout: ChildrenLayout::Free, ..fixed(400.0, 400.0) }).unwrap();
        let card = tree.add_node(&root, LayoutParams {
            size: Xy::new(Size::Pixels(200.0), Size::FitContent),
            children_layout: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: 8.0, lines: None },
            containment, outline: Outline::Rounded([24.0; 4]), padding: Xy::new_symm([2.0, 2.0]),
            ..fixed(0.0, 0.0)
        }).unwrap();
        let rows: Vec<NodeId> = (0..4).map(|i| {
            let words = format!("Row {i} has enough words in it to wrap across a few lines here");
            let row = LayoutParams { size: Xy::new(Size::Fill, Size::FitContent), text: TextContent::Wrapping, ..fill() };
            tree.add_node_with_context(&card, row, words).unwrap().into()
        }).collect();
        tree.solve_layout_with_measure(WINDOW, measure_monospace_text).unwrap();
        let rects: Vec<[f32; 4]> = rows.iter().map(|n| { let r = tree.layout(n).unwrap(); [r.x[0], r.x[1], r.y[0], r.y[1]] }).collect();
        (tree, card, rects)
    };
    let (_, _, whole) = run(Containment::AvoidCorners);
    let (mut tree, card, rects) = run(Containment::AvoidCornersPerItem);
    let pads = [[2.0; 2]; 2];
    let full = insets(Outline::Rounded([24.0; 4]), pads, 200.0, f32::INFINITY, false);
    let middle = item_insets(Outline::Rounded([24.0; 4]), pads, 8.0, 200.0, f32::INFINITY, false);
    for (i, ([x0, x1, ..], [w0, w1, ..])) in rects.iter().zip(&whole).enumerate() {
        let edges = if i == 0 || i == 3 { full } else { middle };
        assert!(close(*x0, edges[0]) && close(*x1, 200.0 - edges[1]), "row {i}: [{x0}, {x1}] vs {edges:?}");
        assert!(x1 - x0 >= w1 - w0, "never narrower than under the whole-box rule");
    }
    assert!(rects[1][1] - rects[1][0] > whole[1][1] - whole[1][0] + 1.0, "the middle rows gain");
    // The column holds its rows: its height is the last row's end plus its inset.
    let c = tree.layout(&card).unwrap();
    assert!(rects[3][3] <= c.y[1], "{rects:?} in {c:?}");
    // Warm against fresh, toggling the rule.
    tree.update_node_params(&card, LayoutParams { containment: Containment::AvoidCorners, ..*tree.params(&card).unwrap() }).unwrap();
    tree.solve_layout_with_measure(WINDOW, measure_monospace_text).unwrap();
    tree.update_node_params(&card, LayoutParams { containment: Containment::AvoidCornersPerItem, ..*tree.params(&card).unwrap() }).unwrap();
    tree.solve_layout_with_measure(WINDOW, measure_monospace_text).unwrap();
    let again: Vec<[f32; 4]> = tree.children(&card).unwrap().map(|n| { let r = tree.layout(&NodeId::from(n)).unwrap(); [r.x[0], r.x[1], r.y[0], r.y[1]] }).collect();
    assert_eq!(again, rects);
}

/// A fixed-height pill whose width hugs its label: its ends read its
/// declared height, so they clear the arcs at the padding's depth
/// (`r − √(r² − (r − p)²)`), not the 45° rule at half its width.
#[test]
fn a_pill_hugs_its_label_by_its_arcs() {
    let mut tree = LayoutTree::<()>::new();
    let root = root_with(&mut tree, LayoutParams { children_layout: ChildrenLayout::Free, ..fixed(600.0, 400.0) });
    let pill = tree.add_node(&root, LayoutParams {
        size: Xy::new(Size::FitContent, Size::Pixels(32.0)),
        outline: Outline::Capsule, containment: Containment::AvoidCorners,
        padding: Xy::new([0.0, 0.0], [6.0, 6.0]),
        ..fixed(0.0, 0.0)
    }).unwrap();
    let label = tree.add_node(&pill, fixed(80.0, 20.0)).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let [x0, x1, ..] = rect(&tree, &pill);
    let end = 16.0 - (16.0f32 * 16.0 - 10.0 * 10.0).sqrt();
    assert!((x1 - x0 - (80.0 + 2.0 * end)).abs() < 1e-3, "width {} vs {}", x1 - x0, 80.0 + 2.0 * end);
    let [lx0, lx1, ly0, ly1] = rect(&tree, &label);
    assert!(close(lx0 - x0, end) && close(lx1, lx0 + 80.0) && ly0 >= 6.0 && ly1 <= 26.0, "{:?}", [lx0, lx1, ly0, ly1]);
    // Its corners are inside the pill.
    for (x, y) in [(lx0, ly0), (lx1, ly0), (lx0, ly1), (lx1, ly1)] {
        let (cx, cy) = ((x - x0).clamp(16.0, x1 - x0 - 16.0), 16.0);
        assert!(((x - x0) - cx).hypot(y - cy) <= 16.0 + 1e-3, "({x}, {y})");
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
            children_layout: ChildrenLayout::Grid { columns: MainAxisCellSize::Count(3), spacing_x: 6.0, spacing_y: 6.0, main_axis: Axis::X, backfill: false, lanes: false },
            grid_rows: rows,
            containment: if per_cell { Containment::AvoidCornersPerItem } else { Containment::AvoidCorners },
            outline: Outline::Rounded([40.0; 4]),
            padding: Xy::new_symm([2.0, 2.0]),
            ..fixed(300.0, 240.0)
        });
        let items: Vec<NodeId> = (0..9).map(|_| tree.add_node(&root, fill()).unwrap().into()).collect();
        tree.solve_layout(WINDOW).unwrap();
        let rects: Vec<[f32; 4]> = items.iter().map(|n| rect(&tree, n)).collect();
        (tree, root, rects)
    };
    let inside = |[x0, x1, y0, y1]: [f32; 4]| {
        (0..=16).flat_map(|i| {
            let t = i as f32 / 16.0;
            let (x, y) = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
            [(x, y0), (x, y1), (x0, y), (x1, y)]
        }).all(|(x, y)| {
            let (cx, cy) = (x.clamp(40.0, 260.0), y.clamp(40.0, 200.0));
            (x - cx).hypot(y - cy) <= 40.0 + 1e-3
        })
    };
    let (_, _, whole) = build(None, false);
    let (mut tree, root, cells) = build(None, true);
    for (i, r) in cells.iter().enumerate() { assert!(inside(*r), "item {i} {r:?} leaves the rounded box"); }
    // Top and bottom middles reach toward the box; the centre keeps its cell.
    assert!(cells[1][2] < whole[1][2] - 1.0 && cells[7][3] > whole[7][3] + 1.0, "{:?} vs {:?}", cells[1], whole[1]);
    assert_eq!(cells[4], whole[4]);
    // Corners need what the whole-box rule gives them: no closer.
    assert!(cells[0][0] >= whole[0][0] - 1e-3 && cells[0][2] >= whole[0][2] - 1e-3);
    // With a row template the rows are counted: the left middle reaches left.
    let rows = GridTracks::new(&[Track::fr(1.0), Track::fr(1.0), Track::fr(1.0)]).unwrap();
    let (_, _, wrows) = build(Some(rows), false);
    let (_, _, crows) = build(Some(rows), true);
    for (i, r) in crows.iter().enumerate() { assert!(inside(*r), "item {i} {r:?} leaves the rounded box (row template)"); }
    assert!(crows[3][0] < wrows[3][0] - 1.0, "{:?} vs {:?}", crows[3], wrows[3]);
    // Warm against fresh, switching the rule.
    let params = *tree.params(&root).unwrap();
    tree.update_node_params(&root, LayoutParams { containment: Containment::AvoidCorners, ..params }).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    tree.update_node_params(&root, params).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let again: Vec<[f32; 4]> = tree.children(&root).unwrap().map(|n| rect(&tree, &NodeId::from(n))).collect();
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
        let (w, h) = (rng.random_range(120.0..400.0f32).round(), rng.random_range(120.0..400.0f32).round());
        let radius = rng.random_range(0.0..(w.min(h) / 2.0)).round();
        let pad = rng.random_range(0.0..12.0f32).round();
        let columns = rng.random_range(1..5u32);
        let gap = rng.random_range(0.0..12.0f32).round();
        let count = rng.random_range(1..13usize);
        let rows = rng.random_bool(0.3).then(|| {
            let n = count.div_ceil(columns as usize).max(1).min(8);
            GridTracks::new(&vec![Track::fr(1.0); n]).unwrap()
        });
        let main_axis = if rng.random_bool(0.5) { Axis::X } else { Axis::Y };
        let grid = |containment| LayoutParams {
            children_layout: ChildrenLayout::Grid { columns: MainAxisCellSize::Count(columns), spacing_x: gap, spacing_y: gap, main_axis, backfill: false, lanes: false },
            grid_rows: rows, containment, outline: Outline::Rounded([radius; 4]), padding: Xy::new_symm([pad, pad]),
            ..fixed(w, h)
        };
        let spans: Vec<Xy<u16>> = (0..count).map(|_| Xy::new(rng.random_range(1..3), rng.random_range(1..3))).collect();
        let solve = |containment| {
            let mut tree = LayoutTree::<()>::new();
            let root = root_with(&mut tree, grid(containment));
            let items: Vec<NodeId> = spans.iter().map(|&grid_span| tree.add_node(&root, LayoutParams { grid_span, ..fill() }).unwrap().into()).collect();
            tree.solve_layout(WINDOW).unwrap();
            items.iter().map(|n| rect(&tree, n)).collect::<Vec<_>>()
        };
        let (whole, cells) = (solve(Containment::AvoidCorners), solve(Containment::AvoidCornersPerItem));
        let inside = |[x0, x1, y0, y1]: [f32; 4]| (0..=16).flat_map(|i| {
            let t = i as f32 / 16.0;
            let (x, y) = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
            [(x, y0), (x, y1), (x0, y), (x1, y)]
        }).all(|(x, y)| {
            let r = radius.min(w.min(h) / 2.0);
            let (cx, cy) = (x.clamp(r, w - r), y.clamp(r, h - r));
            (x - cx).hypot(y - cy) <= r + 1e-3 && (-1e-3..=w + 1e-3).contains(&x) && (-1e-3..=h + 1e-3).contains(&y)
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
    let outline = Outline::Rounded([24.0; 4]);
    let column = || LayoutParams {
        children_layout: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: 8.0, lines: None },
        containment: Containment::AvoidCornersPerItem, outline, padding: Xy::new_symm([2.0, 2.0]),
        ..fixed(200.0, 120.0)
    };
    let row = |pull: bool| LayoutParams {
        size: Xy::new(Size::Fill, Size::Pixels(20.0)),
        margin: Xy::new([Margin::ZERO; 2], [Margin::ZERO, if pull { Margin::px(-20.0).unwrap() } else { Margin::ZERO }]),
        ..fill()
    };
    let build = |pull: bool| {
        let mut tree = LayoutTree::<()>::new();
        let root = root_with(&mut tree, column());
        let items: Vec<NodeId> = (0..4).map(|i| tree.add_node(&root, row(pull && i == 1)).unwrap().into()).collect();
        tree.solve_layout(WINDOW).unwrap();
        (tree, items)
    };
    let full = insets(outline, [[2.0; 2]; 2], 200.0, 120.0, false);
    let (pulled, pitems) = build(true);
    for item in &pitems {
        let [x0, x1, ..] = rect(&pulled, item);
        assert!(close(x0, full[0]) && close(x1, 200.0 - full[1]), "whole-box insets when a sibling pulls: [{x0}, {x1}]");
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
