//! Every parameter edited on a solved tree lays out as a tree built with it.
//!
//! One field at a time (`LAYOUT.md` §2.5: change detection per part), on a
//! container, on one of its items and on a nested container, under every
//! arrangement. Each frame is compared with a fresh tree's, rectangle bits
//! and all. This is the check that no field is missing from change
//! detection: a wrap's `balance`, a grid's implicit tracks, and a
//! corner-avoiding container's size across an axis (which its insets along
//! the axis read) once were.
//!
//! ```sh
//! cargo test --release --test edit_fields
//! ```
use craft_layout::*;

const WINDOW: Xy<Lu> = Xy { x: Lu::px(320), y: Lu::px(240) };

type Edit = (&'static str, fn(LayoutParams) -> LayoutParams);

fn px(pixels: Lu) -> Margin {
    Margin::px(pixels).unwrap()
}

fn sequence(axis: Axis, spacing: Lu, lines: Option<Lines>) -> ChildrenLayout {
    ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing, lines }
}

fn grid(columns: MainAxisCellSize, lanes: bool) -> ChildrenLayout {
    ChildrenLayout::Grid { columns, spacing_x: Lu::px(2), spacing_y: Lu::px(3), main_axis: Axis::X, backfill: false, lanes }
}

fn tracks(list: &[Track]) -> GridTracks {
    GridTracks::new(list).unwrap()
}

/// The containers the edits run under.
fn layouts() -> Vec<(&'static str, ChildrenLayout)> {
    vec![
        ("free", ChildrenLayout::Free),
        ("row", sequence(Axis::X, Lu::px(4), None)),
        ("column", sequence(Axis::Y, Lu::px(4), None)),
        ("wrap", sequence(Axis::X, Lu::px(4), Some(Lines::new(Lu::px(5))))),
        ("grid of 2", grid(MainAxisCellSize::Count(2), false)),
        ("grid by width", grid(MainAxisCellSize::Width(Lu::px(70)), false)),
        ("grid template", grid(MainAxisCellSize::Tracks(tracks(&[Track::px(Lu::px(60)), Track::fr(Lu::ONE), Track::auto()])), false)),
        ("lanes", grid(MainAxisCellSize::Count(3), true)),
        // Lanes over a template: each item's width follows its lane, which
        // follows the heights of the items before it.
        ("template lanes", grid(MainAxisCellSize::Tracks(tracks(&[Track::px(Lu::px(60)), Track::fr(Lu::ONE), Track::fr(Lu::px(2))])), true)),
    ]
}

/// One field changed at a time, with values that move something.
fn edits() -> Vec<Edit> {
    vec![
        // Rules.
        ("size x px", |p| LayoutParams { size: Xy::new(Size::Pixels(Lu::px(131)), p.size.y), ..p }),
        ("size y px", |p| LayoutParams { size: Xy::new(p.size.x, Size::Pixels(Lu::px(77))), ..p }),
        ("size x fill", |p| LayoutParams { size: Xy::new(Size::Fill, p.size.y), ..p }),
        ("size y fit", |p| LayoutParams { size: Xy::new(p.size.x, Size::FitContent), ..p }),
        ("size x frac", |p| LayoutParams { size: Xy::new(Size::Frac(Lu::from_px(0.4)), p.size.y), ..p }),
        ("size y ratio", |p| LayoutParams { size: Xy::new(p.size.x, Size::AspectRatio(Lu::px(2))), ..p }),
        ("min x", |p| LayoutParams { min_size: Xy::new(Some(Size::Pixels(Lu::px(150))), p.min_size.y), ..p }),
        ("min y", |p| LayoutParams { min_size: Xy::new(p.min_size.x, Some(Size::Pixels(Lu::px(90)))), ..p }),
        ("max x", |p| LayoutParams { max_size: Xy::new(Some(Size::Pixels(Lu::px(25))), p.max_size.y), ..p }),
        ("max y", |p| LayoutParams { max_size: Xy::new(p.max_size.x, Some(Size::Pixels(Lu::px(12)))), ..p }),
        ("max x fill, base maximum", |p| LayoutParams {
            max_size: Xy::new(Some(Size::Fill), p.max_size.y),
            size_rule: Xy::new(SizeRule { base: SizeBase::Maximum, ..SizeRule::DEFAULT }, p.size_rule.y), ..p
        }),
        ("fill unit content", |p| LayoutParams { size_rule: Xy::new_symm(SizeRule { fill_unit: FillUnit::Content, ..SizeRule::DEFAULT }), ..p }),
        ("padding x", |p| LayoutParams { padding: Xy::new([Lu::px(7), Lu::px(3)], p.padding.y), ..p }),
        ("padding y", |p| LayoutParams { padding: Xy::new(p.padding.x, [Lu::px(2), Lu::px(9)]), ..p }),
        ("scrolls", |p| LayoutParams { scrolls: Xy::new(true, true), min_size: Xy::new_symm(Some(Size::Automatic)), ..p }),
        ("automatic minimum", |p| LayoutParams { min_size: Xy::new_symm(Some(Size::Automatic)), ..p }),
        // Measure.
        ("image", |p| LayoutParams { image: Some(Xy::new(Lu::px(44), Lu::px(33))), ..p }),
        ("image resized", |p| LayoutParams { image: Some(Xy::new(Lu::px(18), Lu::px(61))), size: Xy::new_symm(Size::FitContent), ..p }),
        // Layout.
        ("to row", |p| LayoutParams { children_layout: sequence(Axis::X, Lu::ONE, None), ..p }),
        ("to column", |p| LayoutParams { children_layout: sequence(Axis::Y, Lu::px(6), None), ..p }),
        ("to wrap", |p| LayoutParams { children_layout: sequence(Axis::X, Lu::px(2), Some(Lines::new(Lu::ONE))), ..p }),
        ("to free", |p| LayoutParams { children_layout: ChildrenLayout::Free, ..p }),
        ("to grid", |p| LayoutParams { children_layout: grid(MainAxisCellSize::Count(3), false), ..p }),
        ("spacing", |p| LayoutParams {
            children_layout: match p.children_layout {
                ChildrenLayout::Sequence { axis, arrange, spacing, lines } => ChildrenLayout::Sequence { axis, arrange, spacing: spacing + Lu::px(9), lines },
                ChildrenLayout::Grid { columns, spacing_x, spacing_y, main_axis, backfill, lanes } =>
                    ChildrenLayout::Grid { columns, spacing_x: spacing_x + Lu::px(9), spacing_y: spacing_y + Lu::px(4), main_axis, backfill, lanes },
                ChildrenLayout::Free => ChildrenLayout::Free,
            }, ..p
        }),
        ("arrange", |p| LayoutParams {
            children_layout: match p.children_layout {
                ChildrenLayout::Sequence { axis, spacing, lines, .. } => ChildrenLayout::Sequence { axis, arrange: Arrange::End, spacing, lines },
                other => other,
            }, ..p
        }),
        ("line gap", |p| LayoutParams {
            children_layout: match p.children_layout {
                ChildrenLayout::Sequence { axis, arrange, spacing, lines: Some(lines) } =>
                    ChildrenLayout::Sequence { axis, arrange, spacing, lines: Some(Lines { gap: lines.gap + Lu::px(7), ..lines }) },
                other => other,
            }, ..p
        }),
        ("balance", |p| LayoutParams {
            children_layout: match p.children_layout {
                ChildrenLayout::Sequence { axis, arrange, spacing, lines: Some(lines) } =>
                    ChildrenLayout::Sequence { axis, arrange, spacing, lines: Some(Lines { balance: !lines.balance, ..lines }) },
                other => other,
            }, ..p
        }),
        ("last line", |p| LayoutParams {
            children_layout: match p.children_layout {
                ChildrenLayout::Sequence { axis, spacing, lines: Some(lines), .. } =>
                    ChildrenLayout::Sequence { axis, arrange: Arrange::End, spacing, lines: Some(Lines { last_line: LastLine::Center, ..lines }) },
                other => other,
            }, ..p
        }),
        ("column count", |p| LayoutParams {
            children_layout: match p.children_layout {
                ChildrenLayout::Grid { columns: MainAxisCellSize::Count(n), spacing_x, spacing_y, main_axis, backfill, lanes } =>
                    ChildrenLayout::Grid { columns: MainAxisCellSize::Count(n + 1), spacing_x, spacing_y, main_axis, backfill, lanes },
                other => other,
            }, ..p
        }),
        ("column width", |p| LayoutParams {
            children_layout: match p.children_layout {
                ChildrenLayout::Grid { columns: MainAxisCellSize::Width(w), spacing_x, spacing_y, main_axis, backfill, lanes } =>
                    ChildrenLayout::Grid { columns: MainAxisCellSize::Width(w + Lu::px(31)), spacing_x, spacing_y, main_axis, backfill, lanes },
                other => other,
            }, ..p
        }),
        ("fit width", |p| LayoutParams {
            children_layout: match p.children_layout {
                ChildrenLayout::Grid { columns: MainAxisCellSize::Width(w), spacing_x, spacing_y, main_axis, backfill, lanes } =>
                    ChildrenLayout::Grid { columns: MainAxisCellSize::FitWidth(w), spacing_x, spacing_y, main_axis, backfill, lanes },
                other => other,
            }, ..p
        }),
        ("template", |p| LayoutParams {
            children_layout: match p.children_layout {
                ChildrenLayout::Grid { columns: MainAxisCellSize::Tracks(_), spacing_x, spacing_y, main_axis, backfill, lanes } =>
                    ChildrenLayout::Grid { columns: MainAxisCellSize::Tracks(tracks(&[Track::fr(Lu::px(2)), Track::px(Lu::px(40)), Track::min_content()])), spacing_x, spacing_y, main_axis, backfill, lanes },
                other => other,
            }, ..p
        }),
        ("main axis, backfill, lanes", |p| LayoutParams {
            children_layout: match p.children_layout {
                ChildrenLayout::Grid { columns, spacing_x, spacing_y, backfill, lanes, .. } =>
                    ChildrenLayout::Grid { columns, spacing_x, spacing_y, main_axis: Axis::Y, backfill: !backfill, lanes: !lanes },
                other => other,
            }, ..p
        }),
        ("grid rows", |p| LayoutParams { grid_rows: Some(tracks(&[Track::px(Lu::px(20)), Track::fr(Lu::ONE)])), ..p }),
        ("grid rows by content", |p| LayoutParams { grid_rows: Some(tracks(&[Track::auto(), Track::min_content()])), ..p }),
        ("subgrid rows", |p| LayoutParams { subgrid_rows: true, ..p }),
        ("subgrid rows spanning", |p| LayoutParams { subgrid_rows: true, grid_span: Xy::new(1, 2), children_layout: grid(MainAxisCellSize::Count(2), false), ..p }),
        ("implicit rows", |p| LayoutParams { implicit_tracks: Xy::new(p.implicit_tracks.x, Some(Track::auto())), ..p }),
        ("implicit rows px", |p| LayoutParams { implicit_tracks: Xy::new(p.implicit_tracks.x, Some(Track::px(Lu::px(26)))), ..p }),
        ("implicit columns", |p| LayoutParams { implicit_tracks: Xy::new(Some(Track::px(Lu::px(14))), p.implicit_tracks.y), ..p }),
        ("track align", |p| LayoutParams { implicit_tracks: Xy::new_symm(Some(Track::auto())), track_align: Xy::new(Some(Arrange::Center), Some(Arrange::End)), ..p }),
        ("flipped x", |p| LayoutParams { children_origin_flipped: Xy::new(true, p.children_origin_flipped.y), ..p }),
        ("flipped y", |p| LayoutParams { children_origin_flipped: Xy::new(p.children_origin_flipped.x, true), ..p }),
        ("avoid corners", |p| LayoutParams { containment: Containment::AvoidCorners, outline: Outline::Rounded([Lu::px(18); 4]), ..p }),
        ("avoid corners per item", |p| LayoutParams { containment: Containment::AvoidCornersPerItem, outline: Outline::Capsule, ..p }),
        ("contour spacing", |p| LayoutParams { contour_spacing: true, ..p }),
        // Item.
        ("position", |p| LayoutParams { position: Xy::new(Pos::Center, Pos::End), ..p }),
        ("position px", |p| LayoutParams { position: Xy::new(Pos::Pixels(Lu::px(13)), Pos::PixelsFromEnd(Lu::px(4))), ..p }),
        ("anchor", |p| LayoutParams { anchor: Xy::new(Anchor::Center, Anchor::End), position: Xy::new(Pos::Frac(Lu::HALF), Pos::Frac(Lu::HALF)), ..p }),
        ("margin x", |p| LayoutParams { margin: Xy::new([px(Lu::px(6)), px(Lu::px(2))], p.margin.y), ..p }),
        ("margin y", |p| LayoutParams { margin: Xy::new(p.margin.x, [px(Lu::px(3)), px(Lu::px(8))]), ..p }),
        ("negative margin", |p| LayoutParams { margin: Xy::new([px(Lu::px(-5)), px(Lu::ZERO)], [px(Lu::px(-2)), px(Lu::ZERO)]), ..p }),
        ("fill weight", |p| LayoutParams { fill_weight: Lu::from_px(3.5), size: Xy::new_symm(Size::Fill), ..p }),
        ("span", |p| LayoutParams { grid_span: Xy::new(2, 1), ..p }),
        ("span rows", |p| LayoutParams { grid_span: Xy::new(1, 2), ..p }),
        ("start", |p| LayoutParams { grid_start: Xy::new(2, 2), ..p }),
        ("start column", |p| LayoutParams { grid_start: Xy::new(2, 0), ..p }),
        ("free", |p| LayoutParams { free_placement: true, position: Xy::new(Pos::Pixels(Lu::px(9)), Pos::Pixels(Lu::px(11))), ..p }),
        ("free margins", |p| LayoutParams { free_placement: true, free_margins: true, margin: Xy::new([px(Lu::px(6)), px(Lu::px(2))], [px(Lu::px(3)), px(Lu::px(8))]), ..p }),
        ("window overflow", |p| LayoutParams {
            free_placement: true, position: Xy::new(Pos::Pixels(Lu::px(400)), Pos::Pixels(Lu::px(300))),
            window_overflow: Xy::new(WindowOverflow::Clamp, WindowOverflow::Flip), ..p
        }),
        // Node.
        ("disabled", |p| LayoutParams { disabled: true, ..p }),
        ("turned", |p| LayoutParams { turned: true, ..p }),
        ("transform", |p| LayoutParams {
            transform: Some(LayoutTransform { linear: Linear { a: Lu::from_px(0.8), b: Lu::from_px(0.6), c: Lu::from_px(-0.6), d: Lu::from_px(0.8) }, fit: Fit::MaxArea }), ..p
        }),
        ("outline", |p| LayoutParams { outline: Outline::Ellipse, ..p }),
        ("outline under a transform", |p| LayoutParams {
            outline: Outline::Capsule,
            transform: Some(LayoutTransform { linear: Linear { a: Lu::from_px(0.8), b: Lu::from_px(0.6), c: Lu::from_px(-0.6), d: Lu::from_px(0.8) }, fit: Fit::Scale }), ..p
        }),
    ]
}

/// The scene: a root, a container under test with five items (one of them
/// a nested container of two), and a sibling beside it.
struct Scene {
    tree: LayoutTree,
    nodes: Vec<NodeId>,
}

#[derive(Clone, Copy)]
struct Params {
    container: LayoutParams,
    item: LayoutParams,
    nested: LayoutParams,
}

/// The container's shape: its box, or an outline whose corners its content
/// keeps off (its insets on each axis then read its declared size on the
/// other, `geometry::declared_bound`).
fn shapes() -> [(&'static str, Containment, Outline, Size); 3] {
    [
        ("box", Containment::Box, Outline::Rect, Size::FitContent),
        ("rounded", Containment::AvoidCorners, Outline::Rounded([Lu::px(28); 4]), Size::Pixels(Lu::px(170))),
        ("capsule, per item", Containment::AvoidCornersPerItem, Outline::Capsule, Size::Pixels(Lu::px(150))),
    ]
}

fn base(layout: ChildrenLayout, containment: Containment, outline: Outline, height: Size) -> Params {
    Params {
        container: LayoutParams {
            size: Xy::new(Size::Pixels(Lu::px(220)), height), children_layout: layout, padding: Xy::new_symm([Lu::px(4), Lu::px(4)]),
            containment, outline, ..LayoutParams::DEFAULT
        },
        item: LayoutParams { size: Xy::new(Size::Pixels(Lu::px(50)), Size::Pixels(Lu::px(24))), ..LayoutParams::DEFAULT },
        nested: LayoutParams { size: Xy::new(Size::FitContent, Size::FitContent), children_layout: sequence(Axis::Y, Lu::px(2), None), ..LayoutParams::DEFAULT },
    }
}

fn build(params: Params) -> Scene {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams { size: Xy::new_symm(Size::Fill), children_layout: sequence(Axis::Y, Lu::px(3), None), ..LayoutParams::DEFAULT }).unwrap();
    let container: NodeId = tree.add_node(&root, params.container).unwrap().into();
    let beside: NodeId = tree.add_node(&root, LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(15))), ..LayoutParams::DEFAULT }).unwrap().into();
    let mut nodes = vec![root, container.clone(), beside];
    let item: NodeId = tree.add_node(&container, params.item).unwrap().into();
    nodes.push(item);
    for (width, height) in [(Lu::px(70), Lu::px(18)), (Lu::px(40), Lu::px(30))] {
        nodes.push(tree.add_node(&container, LayoutParams { size: Xy::new(Size::Pixels(width), Size::Pixels(height)), ..LayoutParams::DEFAULT }).unwrap().into());
    }
    let nested: NodeId = tree.add_node(&container, params.nested).unwrap().into();
    nodes.push(nested.clone());
    for (width, height) in [(Lu::px(30), Lu::px(10)), (Lu::px(45), Lu::px(12))] {
        nodes.push(tree.add_node(&nested, LayoutParams { size: Xy::new(Size::Pixels(width), Size::Pixels(height)), ..LayoutParams::DEFAULT }).unwrap().into());
    }
    nodes.push(tree.add_node(&container, LayoutParams { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(20))), ..LayoutParams::DEFAULT }).unwrap().into());
    Scene { tree, nodes }
}

/// Every node's rectangle bits, `None` where it has none (disabled).
fn frame(scene: &mut Scene) -> Vec<Option<[[i64; 2]; 2]>> {
    scene.tree.solve_layout(WINDOW).unwrap();
    scene.nodes.iter().map(|node| scene.tree.layout(node).ok().map(|r| [r.x.map(Lu::units), r.y.map(Lu::units)])).collect()
}

#[test]
fn every_field_edit_matches_a_fresh_tree() {
    let edits = edits();
    let mut checked = 0;
    for (shape_name, containment, outline, height) in shapes() {
    for (layout_name, layout) in layouts() {
        let start = base(layout, containment, outline, height);
        for (edit_name, edit) in &edits {
            // On the container, on its first item, and on the nested container.
            let targets: [(&str, usize, Params); 3] = [
                ("container", 1, Params { container: edit(start.container), ..start }),
                ("item", 3, Params { item: edit(start.item), ..start }),
                ("nested", 6, Params { nested: edit(start.nested), ..start }),
            ];
            for (target, index, edited) in targets {
                let new = [edited.container, edited.item, edited.nested][[1usize, 3, 6].iter().position(|&i| i == index).unwrap()];
                // There and back: the edit, then the edit undone.
                let mut scene = build(start);
                let before = frame(&mut scene);
                scene.tree.update_node_params(&scene.nodes[index], new).unwrap();
                let after = frame(&mut scene);
                let mut fresh = build(edited);
                assert_eq!(after, frame(&mut fresh), "{shape_name}, {layout_name}: {edit_name} on the {target}");
                let old = [start.container, start.item, start.nested][[1usize, 3, 6].iter().position(|&i| i == index).unwrap()];
                scene.tree.update_node_params(&scene.nodes[index], old).unwrap();
                assert_eq!(frame(&mut scene), before, "{shape_name}, {layout_name}: {edit_name} on the {target}, undone");
                checked += 1;
            }
        }
    }
    }
    assert_eq!(checked, shapes().len() * layouts().len() * edits.len() * 3);
}
