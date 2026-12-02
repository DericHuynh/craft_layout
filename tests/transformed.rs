//! Layout transforms (`LayoutParams::transform`, `GEOMETRY.md` §2.3): a
//! transformed node takes a slot of its footprint in its parent, is laid
//! out as its own box centred there, fills the maximal-area box its
//! parent's content box allows, and its parent measures it by its
//! footprint.

use craft_layout::*;

const WINDOW: Xy<f32> = Xy::new(640.0, 480.0);

fn fixed(w: f32, h: f32) -> LayoutParams {
    LayoutParams { size: Xy::new(Size::Pixels(w), Size::Pixels(h)), position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT }
}

fn sequence(axis: Axis, size: Xy<Size>) -> LayoutParams {
    LayoutParams {
        size,
        position: Xy::new_symm(Pos::Start),
        children_layout: ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing: 0.0, lines: None },
        ..LayoutParams::DEFAULT
    }
}

fn rotated(params: LayoutParams, degrees: f32) -> LayoutParams {
    LayoutParams { transform: Some(LayoutTransform { linear: Linear::rotation(degrees), fit: Fit::MaxArea }), ..params }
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
fn a_rotated_box_takes_its_footprint_in_a_row() {
    let mut tree = LayoutTree::<()>::new();
    let root = root_with(&mut tree, sequence(Axis::X, Xy::new(Size::Pixels(600.0), Size::Pixels(300.0))));
    let t = tree.add_node(&root, rotated(fixed(100.0, 40.0), 30.0)).unwrap();
    let b = tree.add_node(&root, fixed(40.0, 20.0)).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let fx = footprint(Outline::Rect, Linear::rotation(30.0), [100.0, 40.0], false);
    let fy = footprint(Outline::Rect, Linear::rotation(30.0), [100.0, 40.0], true);
    let [x0, x1, y0, y1] = rect(&tree, &t);
    assert!(close(x1 - x0, 100.0) && close(y1 - y0, 40.0), "its own box: {:?}", [x0, x1, y0, y1]);
    // Centred in its footprint slot at the row's start.
    assert!(close((x0 + x1) / 2.0, fx / 2.0) && close((y0 + y1) / 2.0, fy / 2.0), "centre {} {}", (x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let [bx0, ..] = rect(&tree, &b);
    assert!(close(bx0, fx), "the next sibling follows the footprint: {bx0} vs {fx}");
}

#[test]
fn a_rotated_fill_takes_the_maximal_area_box() {
    let mut tree = LayoutTree::<()>::new();
    let root = root_with(&mut tree, LayoutParams { padding: Xy::new([10.0, 10.0], [0.0, 0.0]), ..fixed(220.0, 100.0) });
    let t = tree.add_node(&root, rotated(LayoutParams { size: Xy::new(Size::Fill, Size::Fill), ..fixed(0.0, 0.0) }, 45.0)).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let [w, h] = max_area(Linear::rotation(45.0), [200.0, 100.0]);
    let [x0, x1, y0, y1] = rect(&tree, &t);
    assert!(close(x1 - x0, w) && close(y1 - y0, h), "{:?} vs [{w}, {h}]", [x0, x1, y0, y1]);
    // Its footprint fits the content box.
    assert!(footprint(Outline::Rect, Linear::rotation(45.0), [w, h], false) <= 200.0);
    assert!(footprint(Outline::Rect, Linear::rotation(45.0), [w, h], true) <= 100.0);
}

#[test]
fn content_sized_parents_measure_the_footprint() {
    let mut tree = LayoutTree::<()>::new();
    let root = root_with(&mut tree, sequence(Axis::Y, Xy::new(Size::Pixels(600.0), Size::Pixels(400.0))));
    let row = tree.add_node(&root, sequence(Axis::X, Xy::new(Size::FitContent, Size::FitContent))).unwrap();
    tree.add_node(&row, fixed(40.0, 20.0)).unwrap();
    tree.add_node(&row, LayoutParams { outline: Outline::Ellipse, ..rotated(fixed(80.0, 80.0), 33.0) }).unwrap();
    // A rotated Fill reads the row: it counts as no content.
    tree.add_node(&row, rotated(LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(10.0)), ..fixed(0.0, 0.0) }, 20.0)).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let [x0, x1, y0, y1] = rect(&tree, &row);
    // A circle's footprint is its diameter at any angle.
    let circle = footprint(Outline::Ellipse, Linear::rotation(33.0), [80.0, 80.0], false);
    assert!(close(x1 - x0, 40.0 + circle) && close(y1 - y0, circle), "{:?}", [x0, x1, y0, y1]);
}

#[test]
fn transformed_children_wrap_by_their_footprints() {
    let mut tree = LayoutTree::<()>::new();
    let wrap = root_with(&mut tree, LayoutParams {
        children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: 0.0, lines: Some(Lines::new(0.0)) },
        ..fixed(150.0, 300.0)
    });
    let a = tree.add_node(&wrap, rotated(fixed(100.0, 20.0), 20.0)).unwrap();
    let b = tree.add_node(&wrap, rotated(fixed(100.0, 20.0), 20.0)).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let fx = footprint(Outline::Rect, Linear::rotation(20.0), [100.0, 20.0], false);
    let fy = footprint(Outline::Rect, Linear::rotation(20.0), [100.0, 20.0], true);
    assert!(2.0 * fx > 150.0, "two footprints do not fit one line");
    let [_, _, ay0, ay1] = rect(&tree, &a);
    let [_, _, by0, by1] = rect(&tree, &b);
    assert!(close((ay0 + ay1) / 2.0, fy / 2.0), "first line");
    assert!(close((by0 + by1) / 2.0, fy + fy / 2.0), "the second line starts below the first's footprint: {} vs {}", (by0 + by1) / 2.0, fy * 1.5);
}

/// Editing a transformed node in a warm tree lays out as a fresh tree does.
#[test]
fn transforming_in_a_warm_tree_matches_a_fresh_solve() {
    let build = |degrees: Option<f32>, width: f32| {
        let mut tree = LayoutTree::<()>::new();
        let root = root_with(&mut tree, sequence(Axis::X, Xy::new(Size::Pixels(400.0), Size::Pixels(200.0))));
        let a = tree.add_node(&root, fixed(40.0, 20.0)).unwrap();
        let params = |degrees: Option<f32>, width: f32| match degrees { Some(d) => rotated(fixed(width, 30.0), d), None => fixed(width, 30.0) };
        let t = tree.add_node(&root, params(degrees, width)).unwrap();
        let b = tree.add_node(&root, LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(20.0)), ..fixed(0.0, 0.0) }).unwrap();
        (tree, [a, t.into(), b.into()], params)
    };
    let (mut warm, [a, t, b], params) = build(None, 100.0);
    let a: NodeId = a.into();
    warm.solve_layout(WINDOW).unwrap();
    for (degrees, width) in [(Some(30.0), 100.0), (Some(30.0), 140.0), (None, 140.0), (Some(-70.0), 60.0), (Some(90.0), 60.0)] {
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
        size: Xy::new(Size::Pixels(400.0), Size::FitContent),
        position: Xy::new_symm(Pos::Start),
        anchor: Xy::new(Anchor::Start, Anchor::Start),
        children_layout: ChildrenLayout::Grid {
            columns: MainAxisCellSize::Tracks(GridTracks::new(&[Track::auto(), Track::fr(1.0)]).unwrap()),
            spacing_x: 0.0, spacing_y: 0.0, main_axis: Axis::X, backfill: false, lanes: false,
        },
        ..LayoutParams::DEFAULT
    });
    let t = tree.add_node(&grid, rotated(fixed(100.0, 20.0), 40.0)).unwrap();
    let next = tree.add_node(&grid, LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(10.0)), ..LayoutParams::DEFAULT }).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let fx = footprint(Outline::Rect, Linear::rotation(40.0), [100.0, 20.0], false);
    let fy = footprint(Outline::Rect, Linear::rotation(40.0), [100.0, 20.0], true);
    let [nx0, ..] = rect(&tree, &next);
    assert!(close(nx0, fx), "the second column starts after the footprint: {nx0} vs {fx}");
    let [_, _, gy0, gy1] = rect(&tree, &grid);
    assert!(close(gy1 - gy0, fy), "the row holds the footprint: {} vs {fy}", gy1 - gy0);
    let [x0, x1, y0, y1] = rect(&tree, &t);
    assert!(close((x0 + x1) / 2.0, fx / 2.0) && close((y0 + y1) / 2.0, fy / 2.0));
}

/// `Fit::Scale`: a rotated fixed-aspect box fills its budget at its aspect,
/// touching it on one axis, and scales with the budget.
#[test]
fn a_scale_fit_fills_its_budget_at_its_aspect() {
    let mut tree = LayoutTree::<()>::new();
    let root = root_with(&mut tree, fixed(200.0, 100.0));
    let image = LayoutParams {
        size: Xy::new(Size::Fill, Size::AspectRatio(2.0)),
        transform: Some(LayoutTransform { linear: Linear::rotation(30.0), fit: Fit::Scale }),
        ..fixed(0.0, 0.0)
    };
    let t = tree.add_node(&root, image).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let [w, h] = aspect_area(Linear::rotation(30.0), 2.0, [200.0, 100.0]);
    let [x0, x1, y0, y1] = rect(&tree, &t);
    assert!(close(x1 - x0, w) && close(y1 - y0, h), "{:?} vs [{w}, {h}]", [x0, x1, y0, y1]);
    assert!(close((x1 - x0) / (y1 - y0), 2.0));
    tree.update_node_params(&root, fixed(400.0, 200.0)).unwrap();
    tree.solve_layout(WINDOW).unwrap();
    let [x0, x1, ..] = rect(&tree, &t);
    assert!(close(x1 - x0, 2.0 * w), "twice the budget, twice the box: {} vs {}", x1 - x0, 2.0 * w);
}

/// `Fit::Reflow`: a rotated paragraph takes the widest width whose
/// footprint, with its height there, fits its parent.
#[test]
fn reflowed_text_takes_the_widest_width_that_fits() {
    let words = String::from("Text turned under a layout transform reflows to the widest width whose rotated box fits its parent.");
    let mut tree = LayoutTree::<String>::new();
    let root = tree.root();
    tree.update_node_params(&root, fixed(300.0, 150.0)).unwrap();
    let linear = Linear::rotation(30.0);
    let label = LayoutParams {
        size: Xy::new(Size::Fill, Size::FitContent),
        text: TextContent::Wrapping,
        transform: Some(LayoutTransform { linear, fit: Fit::Reflow }),
        ..fixed(0.0, 0.0)
    };
    let t: NodeId = tree.add_node_with_context(&root, label, words.clone()).unwrap().into();
    tree.solve_layout_with_measure(WINDOW, measure_monospace_text).unwrap();
    let r = tree.layout(&t).unwrap();
    let (w, h) = (r.x[1] - r.x[0], r.y[1] - r.y[0]);
    let mut text = words.clone();
    let mut measure = |wrap: Option<f32>| measure_monospace_text(t, Some(&mut text), wrap);
    let (min, max) = (measure(Some(0.0)).x, measure(None).x);
    let expected = reflow_width(linear, [300.0, 150.0], min, max, |w| measure(Some(w)).y);
    assert_eq!(w, expected);
    assert!(h > 0.0 && w < max, "it wraps: {w} x {h}");
    assert!(footprint(Outline::Rect, linear, [w, h], false) <= 300.0 && footprint(Outline::Rect, linear, [w, h], true) <= 150.0,
        "its footprint fits: {w} x {h}");
}
