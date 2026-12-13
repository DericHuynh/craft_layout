//! Every parameter edited on a solved tree lays out as a tree built with it.
//!
//! One field at a time (`docs/history/LAYOUT.md` §2.5: change detection per part), on a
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
        ("grid template", grid(MainAxisCellSize::Tracks(tracks(&[Track::px(Lu::px(60)), Track::fr(Factor::ONE), Track::auto()])), false)),
        ("lanes", grid(MainAxisCellSize::Count(3), true)),
        // Lanes over a template: each item's width follows its lane, which
        // follows the heights of the items before it.
        ("template lanes", grid(MainAxisCellSize::Tracks(tracks(&[Track::px(Lu::px(60)), Track::fr(Factor::ONE), Track::fr(Factor::whole(2))])), true)),
    ]
}

/// One field changed at a time, with values that move something.
fn edits() -> Vec<Edit> {
    vec![
        // Rules.
        ("size x px", |p| LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(131)), p.rules.size.y), ..p.rules }, ..p }),
        ("size y px", |p| LayoutParams { rules: BoxRules { size: Xy::new(p.rules.size.x, Size::Pixels(Lu::px(77))), ..p.rules }, ..p }),
        ("size x fill", |p| LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, p.rules.size.y), ..p.rules }, ..p }),
        ("size y fit", |p| LayoutParams { rules: BoxRules { size: Xy::new(p.rules.size.x, Size::FitContent), ..p.rules }, ..p }),
        ("size x frac", |p| LayoutParams { rules: BoxRules { size: Xy::new(Size::Frac(Factor::from_f64(0.4)), p.rules.size.y), ..p.rules }, ..p }),
        ("size y ratio", |p| LayoutParams { rules: BoxRules { size: Xy::new(p.rules.size.x, Size::AspectRatio(Factor::whole(2))), ..p.rules }, ..p }),
        ("min x", |p| LayoutParams { rules: BoxRules { min: Xy::new(Some(Size::Pixels(Lu::px(150))), p.rules.min.y), ..p.rules }, ..p }),
        ("min y", |p| LayoutParams { rules: BoxRules { min: Xy::new(p.rules.min.x, Some(Size::Pixels(Lu::px(90)))), ..p.rules }, ..p }),
        ("max x", |p| LayoutParams { rules: BoxRules { max: Xy::new(Some(Size::Pixels(Lu::px(25))), p.rules.max.y), ..p.rules }, ..p }),
        ("max y", |p| LayoutParams { rules: BoxRules { max: Xy::new(p.rules.max.x, Some(Size::Pixels(Lu::px(12)))), ..p.rules }, ..p }),
        ("max x fill, base maximum", |p| LayoutParams {
            rules: BoxRules { max: Xy::new(Some(Size::Fill), p.rules.max.y), rule: Xy::new(SizeRule { base: SizeBase::Maximum, ..SizeRule::DEFAULT }, p.rules.rule.y), ..p.rules },
            ..p
        }),
        ("fill unit content", |p| LayoutParams { rules: BoxRules { rule: Xy::new_symm(SizeRule { fill_unit: FillUnit::Content, ..SizeRule::DEFAULT }), ..p.rules }, ..p }),
        ("padding x", |p| LayoutParams { rules: BoxRules { padding: Xy::new([Lu::px(7), Lu::px(3)], p.rules.padding.y), ..p.rules }, ..p }),
        ("padding y", |p| LayoutParams { rules: BoxRules { padding: Xy::new(p.rules.padding.x, [Lu::px(2), Lu::px(9)]), ..p.rules }, ..p }),
        ("scrolls", |p| LayoutParams { rules: BoxRules { scrolls: Xy::new(true, true), min: Xy::new_symm(Some(Size::Automatic)), ..p.rules }, ..p }),
        ("automatic minimum", |p| LayoutParams { rules: BoxRules { min: Xy::new_symm(Some(Size::Automatic)), ..p.rules }, ..p }),
        // Measure.
        ("image", |p| LayoutParams { measure: Measure { image: Some(Xy::new(Lu::px(44), Lu::px(33))), ..p.measure }, ..p }),
        ("image resized", |p| LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::FitContent), ..p.rules }, measure: Measure { image: Some(Xy::new(Lu::px(18), Lu::px(61))), ..p.measure }, ..p }),
        // Layout.
        ("to row", |p| LayoutParams { layout: ChildrenParams { arrangement: sequence(Axis::X, Lu::ONE, None), ..p.layout }, ..p }),
        ("to column", |p| LayoutParams { layout: ChildrenParams { arrangement: sequence(Axis::Y, Lu::px(6), None), ..p.layout }, ..p }),
        ("to wrap", |p| LayoutParams { layout: ChildrenParams { arrangement: sequence(Axis::X, Lu::px(2), Some(Lines::new(Lu::ONE))), ..p.layout }, ..p }),
        ("to free", |p| LayoutParams { layout: ChildrenParams { arrangement: ChildrenLayout::Free, ..p.layout }, ..p }),
        ("to grid", |p| LayoutParams { layout: ChildrenParams { arrangement: grid(MainAxisCellSize::Count(3), false), ..p.layout }, ..p }),
        ("spacing", |p| LayoutParams {
            layout: ChildrenParams {
                arrangement: match p.layout.arrangement {
                    ChildrenLayout::Sequence { axis, arrange, spacing, lines } => ChildrenLayout::Sequence { axis, arrange, spacing: spacing + Lu::px(9), lines },
                    ChildrenLayout::Grid { columns, spacing_x, spacing_y, main_axis, backfill, lanes } =>
                        ChildrenLayout::Grid { columns, spacing_x: spacing_x + Lu::px(9), spacing_y: spacing_y + Lu::px(4), main_axis, backfill, lanes },
                    ChildrenLayout::Free => ChildrenLayout::Free,
                },
                ..p.layout
            },
            ..p
        }),
        ("arrange", |p| LayoutParams {
            layout: ChildrenParams {
                arrangement: match p.layout.arrangement {
                    ChildrenLayout::Sequence { axis, spacing, lines, .. } => ChildrenLayout::Sequence { axis, arrange: Arrange::End, spacing, lines },
                    other => other,
                },
                ..p.layout
            },
            ..p
        }),
        ("line gap", |p| LayoutParams {
            layout: ChildrenParams {
                arrangement: match p.layout.arrangement {
                    ChildrenLayout::Sequence { axis, arrange, spacing, lines: Some(lines) } =>
                        ChildrenLayout::Sequence { axis, arrange, spacing, lines: Some(Lines { gap: lines.gap + Lu::px(7), ..lines }) },
                    other => other,
                },
                ..p.layout
            },
            ..p
        }),
        ("balance", |p| LayoutParams {
            layout: ChildrenParams {
                arrangement: match p.layout.arrangement {
                    ChildrenLayout::Sequence { axis, arrange, spacing, lines: Some(lines) } =>
                        ChildrenLayout::Sequence { axis, arrange, spacing, lines: Some(Lines { balance: !lines.balance, ..lines }) },
                    other => other,
                },
                ..p.layout
            },
            ..p
        }),
        ("last line", |p| LayoutParams {
            layout: ChildrenParams {
                arrangement: match p.layout.arrangement {
                    ChildrenLayout::Sequence { axis, spacing, lines: Some(lines), .. } =>
                        ChildrenLayout::Sequence { axis, arrange: Arrange::End, spacing, lines: Some(Lines { last_line: LastLine::Center, ..lines }) },
                    other => other,
                },
                ..p.layout
            },
            ..p
        }),
        ("column count", |p| LayoutParams {
            layout: ChildrenParams {
                arrangement: match p.layout.arrangement {
                    ChildrenLayout::Grid { columns: MainAxisCellSize::Count(n), spacing_x, spacing_y, main_axis, backfill, lanes } =>
                        ChildrenLayout::Grid { columns: MainAxisCellSize::Count(n + 1), spacing_x, spacing_y, main_axis, backfill, lanes },
                    other => other,
                },
                ..p.layout
            },
            ..p
        }),
        ("column width", |p| LayoutParams {
            layout: ChildrenParams {
                arrangement: match p.layout.arrangement {
                    ChildrenLayout::Grid { columns: MainAxisCellSize::Width(w), spacing_x, spacing_y, main_axis, backfill, lanes } =>
                        ChildrenLayout::Grid { columns: MainAxisCellSize::Width(w + Lu::px(31)), spacing_x, spacing_y, main_axis, backfill, lanes },
                    other => other,
                },
                ..p.layout
            },
            ..p
        }),
        ("fit width", |p| LayoutParams {
            layout: ChildrenParams {
                arrangement: match p.layout.arrangement {
                    ChildrenLayout::Grid { columns: MainAxisCellSize::Width(w), spacing_x, spacing_y, main_axis, backfill, lanes } =>
                        ChildrenLayout::Grid { columns: MainAxisCellSize::FitWidth(w), spacing_x, spacing_y, main_axis, backfill, lanes },
                    other => other,
                },
                ..p.layout
            },
            ..p
        }),
        ("template", |p| LayoutParams {
            layout: ChildrenParams {
                arrangement: match p.layout.arrangement {
                    ChildrenLayout::Grid { columns: MainAxisCellSize::Tracks(_), spacing_x, spacing_y, main_axis, backfill, lanes } =>
                        ChildrenLayout::Grid { columns: MainAxisCellSize::Tracks(tracks(&[Track::fr(Factor::whole(2)), Track::px(Lu::px(40)), Track::min_content()])), spacing_x, spacing_y, main_axis, backfill, lanes },
                    other => other,
                },
                ..p.layout
            },
            ..p
        }),
        ("main axis, backfill, lanes", |p| LayoutParams {
            layout: ChildrenParams {
                arrangement: match p.layout.arrangement {
                    ChildrenLayout::Grid { columns, spacing_x, spacing_y, backfill, lanes, .. } =>
                        ChildrenLayout::Grid { columns, spacing_x, spacing_y, main_axis: Axis::Y, backfill: !backfill, lanes: !lanes },
                    other => other,
                },
                ..p.layout
            },
            ..p
        }),
        ("grid rows", |p| LayoutParams { layout: ChildrenParams { grid_rows: Some(tracks(&[Track::px(Lu::px(20)), Track::fr(Factor::ONE)])), ..p.layout }, ..p }),
        ("grid rows by content", |p| LayoutParams { layout: ChildrenParams { grid_rows: Some(tracks(&[Track::auto(), Track::min_content()])), ..p.layout }, ..p }),
        ("subgrid rows", |p| LayoutParams { layout: ChildrenParams { subgrid_rows: true, ..p.layout }, ..p }),
        ("subgrid rows spanning", |p| LayoutParams { layout: ChildrenParams { subgrid_rows: true, arrangement: grid(MainAxisCellSize::Count(2), false), ..p.layout }, item: ItemParams { grid_span: Xy::new(1, 2), ..p.item }, ..p }),
        ("implicit rows", |p| LayoutParams { layout: ChildrenParams { implicit_tracks: Xy::new(p.layout.implicit_tracks.x, Some(Track::auto())), ..p.layout }, ..p }),
        ("implicit rows px", |p| LayoutParams { layout: ChildrenParams { implicit_tracks: Xy::new(p.layout.implicit_tracks.x, Some(Track::px(Lu::px(26)))), ..p.layout }, ..p }),
        ("implicit columns", |p| LayoutParams { layout: ChildrenParams { implicit_tracks: Xy::new(Some(Track::px(Lu::px(14))), p.layout.implicit_tracks.y), ..p.layout }, ..p }),
        ("track align", |p| LayoutParams { layout: ChildrenParams { implicit_tracks: Xy::new_symm(Some(Track::auto())), track_align: Xy::new(Some(Arrange::Center), Some(Arrange::End)), ..p.layout }, ..p }),
        ("flipped x", |p| LayoutParams { layout: ChildrenParams { origin_flipped: Xy::new(true, p.layout.origin_flipped.y), ..p.layout }, ..p }),
        ("flipped y", |p| LayoutParams { layout: ChildrenParams { origin_flipped: Xy::new(p.layout.origin_flipped.x, true), ..p.layout }, ..p }),
        ("avoid corners", |p| LayoutParams { layout: ChildrenParams { containment: Containment::AvoidCorners, ..p.layout }, node: NodeParams { outline: Outline::Rounded([Lu::px(18); 4]), ..p.node }, ..p }),
        ("avoid corners per item", |p| LayoutParams { layout: ChildrenParams { containment: Containment::AvoidCornersPerItem, ..p.layout }, node: NodeParams { outline: Outline::Capsule, ..p.node }, ..p }),
        ("contour spacing", |p| LayoutParams { layout: ChildrenParams { contour_spacing: true, ..p.layout }, ..p }),
        // Item.
        ("position", |p| LayoutParams { item: ItemParams { position: Xy::new(Pos::Center, Pos::End), ..p.item }, ..p }),
        ("position px", |p| LayoutParams { item: ItemParams { position: Xy::new(Pos::Pixels(Lu::px(13)), Pos::PixelsFromEnd(Lu::px(4))), ..p.item }, ..p }),
        ("anchor", |p| LayoutParams { item: ItemParams { anchor: Xy::new(Anchor::Center, Anchor::End), position: Xy::new(Pos::Frac(Factor::HALF), Pos::Frac(Factor::HALF)), ..p.item }, ..p }),
        ("margin x", |p| LayoutParams { item: ItemParams { margin: Xy::new([px(Lu::px(6)), px(Lu::px(2))], p.item.margin.y), ..p.item }, ..p }),
        ("margin y", |p| LayoutParams { item: ItemParams { margin: Xy::new(p.item.margin.x, [px(Lu::px(3)), px(Lu::px(8))]), ..p.item }, ..p }),
        ("negative margin", |p| LayoutParams { item: ItemParams { margin: Xy::new([px(Lu::px(-5)), px(Lu::ZERO)], [px(Lu::px(-2)), px(Lu::ZERO)]), ..p.item }, ..p }),
        ("fill weight", |p| LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::Fill), ..p.rules }, item: ItemParams { fill_weight: Factor::from_f64(3.5), ..p.item }, ..p }),
        ("span", |p| LayoutParams { item: ItemParams { grid_span: Xy::new(2, 1), ..p.item }, ..p }),
        ("span rows", |p| LayoutParams { item: ItemParams { grid_span: Xy::new(1, 2), ..p.item }, ..p }),
        ("start", |p| LayoutParams { item: ItemParams { grid_start: Xy::new(2, 2), ..p.item }, ..p }),
        ("start column", |p| LayoutParams { item: ItemParams { grid_start: Xy::new(2, 0), ..p.item }, ..p }),
        ("free", |p| LayoutParams { item: ItemParams { free_placement: true, position: Xy::new(Pos::Pixels(Lu::px(9)), Pos::Pixels(Lu::px(11))), ..p.item }, ..p }),
        ("free margins", |p| LayoutParams { item: ItemParams { free_placement: true, free_margins: true, margin: Xy::new([px(Lu::px(6)), px(Lu::px(2))], [px(Lu::px(3)), px(Lu::px(8))]), ..p.item }, ..p }),
        ("window overflow", |p| LayoutParams {
            item: ItemParams { free_placement: true, position: Xy::new(Pos::Pixels(Lu::px(400)), Pos::Pixels(Lu::px(300))), window_overflow: Xy::new(WindowOverflow::Clamp, WindowOverflow::Flip), ..p.item },
            ..p
        }),
        // Node.
        ("disabled", |p| LayoutParams { node: NodeParams { disabled: true, ..p.node }, ..p }),
        ("turned", |p| LayoutParams { node: NodeParams { turned: true, ..p.node }, ..p }),
        ("transform", |p| LayoutParams {
            node: NodeParams { transform: Some(LayoutTransform { linear: Linear { a: Factor::from_f64(0.8), b: Factor::from_f64(0.6), c: Factor::from_f64(-0.6), d: Factor::from_f64(0.8) }, fit: Fit::MaxArea }), ..p.node },
            ..p
        }),
        ("outline", |p| LayoutParams { node: NodeParams { outline: Outline::Ellipse, ..p.node }, ..p }),
        ("outline under a transform", |p| LayoutParams {
            node: NodeParams { outline: Outline::Capsule, transform: Some(LayoutTransform { linear: Linear { a: Factor::from_f64(0.8), b: Factor::from_f64(0.6), c: Factor::from_f64(-0.6), d: Factor::from_f64(0.8) }, fit: Fit::Scale }), ..p.node },
            ..p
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
            rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(220)), height), padding: Xy::new_symm([Lu::px(4), Lu::px(4)]), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams { arrangement: layout, containment, ..LayoutParams::DEFAULT.layout },
            node: NodeParams { outline, ..LayoutParams::DEFAULT.node },
            ..LayoutParams::DEFAULT
        },
        item: LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(50)), Size::Pixels(Lu::px(24))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT },
        nested: LayoutParams { rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), ..LayoutParams::DEFAULT.rules }, layout: ChildrenParams { arrangement: sequence(Axis::Y, Lu::px(2), None), ..LayoutParams::DEFAULT.layout }, ..LayoutParams::DEFAULT },
    }
}

fn build(params: Params) -> Scene {
    let mut tree: LayoutTree = LayoutTree::new();
    let root = tree.root();
    tree.update_node_params(&root, LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::Fill), ..LayoutParams::DEFAULT.rules }, layout: ChildrenParams { arrangement: sequence(Axis::Y, Lu::px(3), None), ..LayoutParams::DEFAULT.layout }, ..LayoutParams::DEFAULT }).unwrap();
    let container: NodeId = tree.add_node(&root, params.container).unwrap().into();
    let beside: NodeId = tree.add_node(&root, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(15))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap().into();
    let mut nodes = vec![root, container.clone(), beside];
    let item: NodeId = tree.add_node(&container, params.item).unwrap().into();
    nodes.push(item);
    for (width, height) in [(Lu::px(70), Lu::px(18)), (Lu::px(40), Lu::px(30))] {
        nodes.push(tree.add_node(&container, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(width), Size::Pixels(height)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap().into());
    }
    let nested: NodeId = tree.add_node(&container, params.nested).unwrap().into();
    nodes.push(nested.clone());
    for (width, height) in [(Lu::px(30), Lu::px(10)), (Lu::px(45), Lu::px(12))] {
        nodes.push(tree.add_node(&nested, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(width), Size::Pixels(height)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap().into());
    }
    nodes.push(tree.add_node(&container, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(20))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap().into());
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
