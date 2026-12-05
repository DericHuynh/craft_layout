//! Layout transforms (`LayoutParams::transform`, `GEOMETRY.md` §2.3): a
//! transformed node takes a slot of its footprint in its parent, is laid
//! out as its own box centred there, fills the maximal-area box its
//! parent's content box allows, and its parent measures it by its
//! footprint.

use craft_layout::*;

const WINDOW: Xy<Lu> = Xy::new(Lu::px(640), Lu::px(480));

fn fixed(w: Lu, h: Lu) -> LayoutParams {
    LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(w), Size::Pixels(h)), ..LayoutParams::DEFAULT.rules }, item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT }
}

fn sequence(axis: Axis, size: Xy<Size>) -> LayoutParams {
    LayoutParams {
        rules: BoxRules { size, ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
        item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    }
}

fn rotated(params: LayoutParams, degrees: Factor) -> LayoutParams {
    LayoutParams { node: NodeParams { transform: Some(LayoutTransform { linear: Linear::rotation(degrees), fit: Fit::MaxArea }), ..params.node }, ..params }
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

#[test]
fn a_rotated_box_takes_its_footprint_in_a_row() {
    let mut tree = LayoutTree::<()>::new();
    let root = root_with(&mut tree, sequence(Axis::X, Xy::new(Size::Pixels(Lu::px(600)), Size::Pixels(Lu::px(300)))));
    let t = tree.add_node(&root, rotated(fixed(Lu::px(100), Lu::px(40)), Factor::whole(30))).unwrap();
    let b = tree.add_node(&root, fixed(Lu::px(40), Lu::px(20))).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let fx = footprint(Outline::Rect, Linear::rotation(Factor::whole(30)), [Lu::px(100), Lu::px(40)], false);
    let fy = footprint(Outline::Rect, Linear::rotation(Factor::whole(30)), [Lu::px(100), Lu::px(40)], true);
    let [x0, x1, y0, y1] = rect(&tree, &t);
    assert!(close(x1 - x0, Lu::px(100)) && close(y1 - y0, Lu::px(40)), "its own box: {:?}", [x0, x1, y0, y1]);
    // Centred in its footprint slot at the row's start.
    assert!(close((x0 + x1) / Lu::px(2), fx / Lu::px(2)) && close((y0 + y1) / Lu::px(2), fy / Lu::px(2)), "centre {} {}", (x0 + x1) / Lu::px(2), (y0 + y1) / Lu::px(2));
    let [bx0, ..] = rect(&tree, &b);
    assert!(close(bx0, fx), "the next sibling follows the footprint: {bx0} vs {fx}");
}

#[test]
fn a_rotated_fill_takes_the_maximal_area_box() {
    let mut tree = LayoutTree::<()>::new();
    let root = root_with(&mut tree, LayoutParams { rules: BoxRules { padding: Xy::new([Lu::px(10), Lu::px(10)], [Lu::ZERO, Lu::ZERO]), ..(fixed(Lu::px(220), Lu::px(100))).rules }, ..fixed(Lu::px(220), Lu::px(100)) });
    let t = tree.add_node(&root, rotated(LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Fill), ..(fixed(Lu::ZERO, Lu::ZERO)).rules }, ..fixed(Lu::ZERO, Lu::ZERO) }, Factor::whole(45))).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let [w, h] = max_area(Linear::rotation(Factor::whole(45)), [Lu::px(200), Lu::px(100)]);
    let [x0, x1, y0, y1] = rect(&tree, &t);
    assert!(close(x1 - x0, w) && close(y1 - y0, h), "{:?} vs [{w}, {h}]", [x0, x1, y0, y1]);
    // Its footprint fits the content box.
    assert!(footprint(Outline::Rect, Linear::rotation(Factor::whole(45)), [w, h], false) <= Lu::px(200));
    assert!(footprint(Outline::Rect, Linear::rotation(Factor::whole(45)), [w, h], true) <= Lu::px(100));
}

#[test]
fn content_sized_parents_measure_the_footprint() {
    let mut tree = LayoutTree::<()>::new();
    let root = root_with(&mut tree, sequence(Axis::Y, Xy::new(Size::Pixels(Lu::px(600)), Size::Pixels(Lu::px(400)))));
    let row = tree.add_node(&root, sequence(Axis::X, Xy::new(Size::FitContent, Size::FitContent))).unwrap();
    tree.add_node(&row, fixed(Lu::px(40), Lu::px(20))).unwrap();
    tree.add_node(&row, LayoutParams { node: NodeParams { outline: Outline::Ellipse, ..(rotated(fixed(Lu::px(80), Lu::px(80)), Factor::whole(33))).node }, ..rotated(fixed(Lu::px(80), Lu::px(80)), Factor::whole(33)) }).unwrap();
    // A rotated Fill reads the row: it counts as no content.
    tree.add_node(&row, rotated(LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(10))), ..(fixed(Lu::ZERO, Lu::ZERO)).rules }, ..fixed(Lu::ZERO, Lu::ZERO) }, Factor::whole(20))).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let [x0, x1, y0, y1] = rect(&tree, &row);
    // A circle's footprint is its diameter at any angle.
    let circle = footprint(Outline::Ellipse, Linear::rotation(Factor::whole(33)), [Lu::px(80), Lu::px(80)], false);
    assert!(close(x1 - x0, Lu::px(40) + circle) && close(y1 - y0, circle), "{:?}", [x0, x1, y0, y1]);
}

#[test]
fn transformed_children_wrap_by_their_footprints() {
    let mut tree = LayoutTree::<()>::new();
    let wrap = root_with(&mut tree, LayoutParams {
        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: Some(Lines::new(Lu::ZERO)) }, ..(fixed(Lu::px(150), Lu::px(300))).layout },
        ..fixed(Lu::px(150), Lu::px(300))
    });
    let a = tree.add_node(&wrap, rotated(fixed(Lu::px(100), Lu::px(20)), Factor::whole(20))).unwrap();
    let b = tree.add_node(&wrap, rotated(fixed(Lu::px(100), Lu::px(20)), Factor::whole(20))).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let fx = footprint(Outline::Rect, Linear::rotation(Factor::whole(20)), [Lu::px(100), Lu::px(20)], false);
    let fy = footprint(Outline::Rect, Linear::rotation(Factor::whole(20)), [Lu::px(100), Lu::px(20)], true);
    assert!(Lu::px(2) * fx > Lu::px(150), "two footprints do not fit one line");
    let [_, _, ay0, ay1] = rect(&tree, &a);
    let [_, _, by0, by1] = rect(&tree, &b);
    assert!(close((ay0 + ay1) / Lu::px(2), fy / Lu::px(2)), "first line");
    assert!(close((by0 + by1) / Lu::px(2), fy + fy / Lu::px(2)), "the second line starts below the first's footprint: {} vs {}", (by0 + by1) / Lu::px(2), fy * Lu::from_px(1.5));
}

/// Editing a transformed node in a warm tree lays out as a fresh tree does.
#[test]
fn transforming_in_a_warm_tree_matches_a_fresh_solve() {
    let build = |degrees: Option<Factor>, width: Lu| {
        let mut tree = LayoutTree::<()>::new();
        let root = root_with(&mut tree, sequence(Axis::X, Xy::new(Size::Pixels(Lu::px(400)), Size::Pixels(Lu::px(200)))));
        let a = tree.add_node(&root, fixed(Lu::px(40), Lu::px(20))).unwrap();
        let params = |degrees: Option<Factor>, width: Lu| match degrees { Some(d) => rotated(fixed(width, Lu::px(30)), d), None => fixed(width, Lu::px(30)) };
        let t = tree.add_node(&root, params(degrees, width)).unwrap();
        let b = tree.add_node(&root, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(20))), ..(fixed(Lu::ZERO, Lu::ZERO)).rules }, ..fixed(Lu::ZERO, Lu::ZERO) }).unwrap();
        (tree, [a, t.into(), b.into()], params)
    };
    let (mut warm, [a, t, b], params) = build(None, Lu::px(100));
    let a: NodeId = a.into();
    warm.solve_layout(WINDOW).unwrap();
    for (degrees, width) in [(Some(Factor::whole(30)), Lu::px(100)), (Some(Factor::whole(30)), Lu::px(140)), (None, Lu::px(140)), (Some(Factor::whole(-70)), Lu::px(60)), (Some(Factor::whole(90)), Lu::px(60))] {
        warm.update_node_params(&t, params(degrees, width)).unwrap();
        warm.solve_layout(WINDOW).unwrap();
        let (mut fresh, [fa, ft, fb], _) = build(degrees, width);
        fresh.solve_layout(WINDOW).unwrap();
        let fa: NodeId = fa.into();
        for (w, f) in [(&a, &fa), (&t, &ft), (&b, &fb)] {
            assert_eq!(rect(&warm, w), rect(&fresh, f), "{degrees:?}, width {width}");
        }
    }
}

/// A content-sized grid column is as wide as a transformed item's footprint,
/// and its auto row as tall.
#[test]
fn a_content_track_holds_the_footprint() {
    let mut tree = LayoutTree::<()>::new();
    let grid = root_with(&mut tree, LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(400)), Size::FitContent), ..LayoutParams::DEFAULT.rules },
        layout: ChildrenParams {
            arrangement: ChildrenLayout::Grid {
                columns: MainAxisCellSize::Tracks(GridTracks::new(&[Track::auto(), Track::fr(Factor::ONE)]).unwrap()),
                spacing_x: Lu::ZERO, spacing_y: Lu::ZERO, main_axis: Axis::X, backfill: false, lanes: false,
            },
            ..LayoutParams::DEFAULT.layout
        },
        item: ItemParams { position: Xy::new_symm(Pos::Start), anchor: Xy::new(Anchor::Start, Anchor::Start), ..LayoutParams::DEFAULT.item },
        ..LayoutParams::DEFAULT
    });
    let t = tree.add_node(&grid, rotated(fixed(Lu::px(100), Lu::px(20)), Factor::whole(40))).unwrap();
    let next = tree.add_node(&grid, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let fx = footprint(Outline::Rect, Linear::rotation(Factor::whole(40)), [Lu::px(100), Lu::px(20)], false);
    let fy = footprint(Outline::Rect, Linear::rotation(Factor::whole(40)), [Lu::px(100), Lu::px(20)], true);
    let [nx0, ..] = rect(&tree, &next);
    assert!(close(nx0, fx), "the second column starts after the footprint: {nx0} vs {fx}");
    let [_, _, gy0, gy1] = rect(&tree, &grid);
    assert!(close(gy1 - gy0, fy), "the row holds the footprint: {} vs {fy}", gy1 - gy0);
    let [x0, x1, y0, y1] = rect(&tree, &t);
    assert!(close((x0 + x1) / Lu::px(2), fx / Lu::px(2)) && close((y0 + y1) / Lu::px(2), fy / Lu::px(2)));
}

/// `Fit::Scale`: a rotated fixed-aspect box fills its budget at its aspect,
/// touching it on one axis, and scales with the budget.
#[test]
fn a_scale_fit_fills_its_budget_at_its_aspect() {
    let mut tree = LayoutTree::<()>::new();
    let root = root_with(&mut tree, fixed(Lu::px(200), Lu::px(100)));
    let image = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::AspectRatio(Factor::whole(2))), ..(fixed(Lu::ZERO, Lu::ZERO)).rules },
        node: NodeParams { transform: Some(LayoutTransform { linear: Linear::rotation(Factor::whole(30)), fit: Fit::Scale }), ..(fixed(Lu::ZERO, Lu::ZERO)).node },
        ..fixed(Lu::ZERO, Lu::ZERO)
    };
    let t = tree.add_node(&root, image).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let [w, h] = aspect_area(Linear::rotation(Factor::whole(30)), Factor::whole(2), [Lu::px(200), Lu::px(100)]);
    let [x0, x1, y0, y1] = rect(&tree, &t);
    assert!(close(x1 - x0, w) && close(y1 - y0, h), "{:?} vs [{w}, {h}]", [x0, x1, y0, y1]);
    assert!(close((x1 - x0) / (y1 - y0), Lu::px(2)));
    tree.update_node_params(&root, fixed(Lu::px(400), Lu::px(200))).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let [x0, x1, ..] = rect(&tree, &t);
    assert!(close(x1 - x0, Lu::px(2) * w), "twice the budget, twice the box: {} vs {}", x1 - x0, Lu::px(2) * w);
}

/// `Fit::Reflow`: a rotated paragraph takes the widest width whose
/// footprint, with its height there, fits its parent.
#[test]
fn reflowed_text_takes_the_widest_width_that_fits() {
    let words = String::from("Text turned under a layout transform reflows to the widest width whose rotated box fits its parent.");
    let mut tree = LayoutTree::<String>::new();
    let root = tree.root();
    tree.update_node_params(&root, fixed(Lu::px(300), Lu::px(150))).unwrap();
    let linear = Linear::rotation(Factor::whole(30));
    let label = LayoutParams {
        rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..(fixed(Lu::ZERO, Lu::ZERO)).rules },
        measure: Measure { text: TextContent::Wrapping, ..(fixed(Lu::ZERO, Lu::ZERO)).measure },
        node: NodeParams { transform: Some(LayoutTransform { linear, fit: Fit::Reflow }), ..(fixed(Lu::ZERO, Lu::ZERO)).node },
        ..fixed(Lu::ZERO, Lu::ZERO)
    };
    let t: NodeId = tree.add_node_with_context(&root, label, words.clone()).unwrap().into();
    tree.solve_layout_with_measure(WINDOW, measure_monospace_text).unwrap();
    let r = tree.layout(&t).unwrap();
    let (w, h) = (r.x[1] - r.x[0], r.y[1] - r.y[0]);
    let mut text = words.clone();
    let mut measure = |wrap: Option<Lu>| measure_monospace_text(t, Some(&mut text), wrap);
    let (min, max) = (measure(Some(Lu::ZERO)).x, measure(None).x);
    let expected = reflow_width(linear, [Lu::px(300), Lu::px(150)], min, max, |w| measure(Some(w)).y);
    assert_eq!(w, expected);
    assert!(h > Lu::ZERO && w < max, "it wraps: {w} x {h}");
    assert!(footprint(Outline::Rect, linear, [w, h], false) <= Lu::px(300) && footprint(Outline::Rect, linear, [w, h], true) <= Lu::px(150),
        "its footprint fits: {w} x {h}");
}
