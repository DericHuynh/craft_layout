//! Random edits on shaped containers lay out as trees built with them.
//!
//! A container that keeps its content off its outline's corners
//! (`GEOMETRY.md` §4) reads more of its own declarations than a box does:
//! its insets along an axis read its padding and its declared size across
//! it, a per-item sequence's middle items read its gap, a per-cell grid's
//! cells read its gaps and track counts, and contour spacing reads its
//! items' outlines. None of those reads goes through a sizing slot, so each
//! has to be named by change detection. `tests/edit_fields.rs` edits every
//! field once, with one value; this edits the fields those reads depend on,
//! with many values, in sequences, on many scenes, and compares every frame
//! with a fresh tree's, bit for bit.
//!
//! ```sh
//! cargo test --release --test shaped_edits
//! SHAPED_EDITS=50 cargo test --release --test shaped_edits
//! ```
use craft_layout::*;

const WINDOW: Xy<Lu> = Xy { x: Lu::px(640), y: Lu::px(480) };

/// xorshift64*: the cases are a function of their seed.
struct Rng(u64, bool);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u32) -> u32 { ((self.next() >> 33) % n as u64) as u32 }
    fn chance(&mut self, of: u32) -> bool { self.below(of) == 0 }
    /// A value in `[low, high]` on a half-pixel grid.
    fn between(&mut self, low: Lu, high: Lu) -> Lu { low + Lu::HALF * Lu::px(self.below(((high - low).units() / Lu::HALF.units()) as u32 + 1) as i32) }
    fn pick<T: Copy>(&mut self, of: &[T]) -> T { of[self.below(of.len() as u32) as usize] }
}

fn px(pixels: Lu) -> Margin { Margin::px(pixels).unwrap() }

fn outline(rng: &mut Rng) -> Outline {
    if rng.1 { return Outline::Rect; }
    match rng.below(5) {
        0 => Outline::Rect,
        1 => { let r = rng.between(Lu::px(4), Lu::px(70)); Outline::Rounded([r; 4]) }
        2 => Outline::Rounded([rng.between(Lu::ZERO, Lu::px(60)), rng.between(Lu::ZERO, Lu::px(60)), rng.between(Lu::ZERO, Lu::px(60)), rng.between(Lu::ZERO, Lu::px(60))]),
        3 => Outline::Capsule,
        _ => Outline::Ellipse,
    }
}

fn layout(rng: &mut Rng) -> ChildrenLayout {
    let spacing = rng.between(Lu::ZERO, Lu::px(24));
    match rng.below(7) {
        0 => ChildrenLayout::Free,
        1 | 2 => ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing, lines: None },
        3 | 4 => ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing, lines: None },
        5 => ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing, lines: Some(Lines::new(rng.between(Lu::ZERO, Lu::px(12)))) },
        _ => ChildrenLayout::Grid {
            columns: match rng.below(5) {
                0 => MainAxisCellSize::Width(rng.between(Lu::px(30), Lu::px(120))),
                1 => MainAxisCellSize::Tracks(GridTracks::new(&[Track::px(rng.between(Lu::px(20), Lu::px(90))), Track::fr(Lu::ONE), Track::auto()]).unwrap()),
                2 => MainAxisCellSize::Tracks(GridTracks::new(&[Track::fr(Lu::ONE), Track::fr(Lu::px(2))]).unwrap()),
                // Its parent's tracks, where its parent is a grid with a template.
                3 if rng.chance(2) => MainAxisCellSize::Subgrid,
                _ => MainAxisCellSize::Count(2 + rng.below(2)),
            },
            spacing_x: spacing, spacing_y: rng.between(Lu::ZERO, Lu::px(16)),
            main_axis: rng.pick(&[Axis::X, Axis::X, Axis::Y]), backfill: rng.chance(4), lanes: rng.chance(4),
        },
    }
}

fn rows(rng: &mut Rng) -> Option<GridTracks> {
    match rng.below(4) {
        0 => Some(GridTracks::new(&[Track::px(rng.between(Lu::px(12), Lu::px(60))), Track::fr(Lu::ONE)]).unwrap()),
        1 => Some(GridTracks::new(&[Track::auto(), Track::px(rng.between(Lu::px(12), Lu::px(60))), Track::min_content()]).unwrap()),
        _ => None,
    }
}

fn size(rng: &mut Rng, low: Lu, high: Lu) -> Size {
    match rng.below(6) {
        0 => Size::Fill,
        1 => Size::FitContent,
        _ => Size::Pixels(rng.between(low, high)),
    }
}

fn container(rng: &mut Rng) -> LayoutParams {
    LayoutParams {
        size: Xy::new(size(rng, Lu::px(120), Lu::px(420)), size(rng, Lu::px(80), Lu::px(300))),
        padding: Xy::new([rng.between(Lu::ZERO, Lu::px(30)), rng.between(Lu::ZERO, Lu::px(30))], [rng.between(Lu::ZERO, Lu::px(30)), rng.between(Lu::ZERO, Lu::px(30))]),
        children_layout: layout(rng),
        grid_rows: if rng.chance(3) { rows(rng) } else { None },
        // Its parent's rows, where its parent is a grid.
        subgrid_rows: rng.chance(5),
        containment: if rng.1 { Containment::Box } else { rng.pick(&[Containment::Box, Containment::AvoidCorners, Containment::AvoidCorners, Containment::AvoidCornersPerItem, Containment::AvoidCornersPerItem]) },
        outline: outline(rng),
        contour_spacing: !rng.1 && rng.chance(3),
        ..LayoutParams::DEFAULT
    }
}

fn item(rng: &mut Rng) -> LayoutParams {
    LayoutParams {
        size: Xy::new(size(rng, Lu::px(10), Lu::px(90)), size(rng, Lu::px(8), Lu::px(60))),
        outline: if rng.chance(3) { outline(rng) } else { Outline::Rect },
        ..LayoutParams::DEFAULT
    }
}

/// One field of `p` changed, by name.
fn edit(rng: &mut Rng, p: LayoutParams) -> (&'static str, LayoutParams) {
    let spaced = |spacing: Lu, cross: Lu| match p.children_layout {
        ChildrenLayout::Sequence { axis, arrange, lines, .. } => ChildrenLayout::Sequence { axis, arrange, spacing, lines },
        ChildrenLayout::Grid { columns, main_axis, backfill, lanes, .. } => ChildrenLayout::Grid { columns, spacing_x: spacing, spacing_y: cross, main_axis, backfill, lanes },
        other => other,
    };
    match rng.below(24) {
        0 => ("size x", LayoutParams { size: Xy::new(size(rng, Lu::px(60), Lu::px(420)), p.size.y), ..p }),
        1 => ("size y", LayoutParams { size: Xy::new(p.size.x, size(rng, Lu::px(40), Lu::px(300))), ..p }),
        2 => ("min x", LayoutParams { min_size: Xy::new(if rng.chance(3) { None } else { Some(Size::Pixels(rng.between(Lu::px(20), Lu::px(300)))) }, p.min_size.y), ..p }),
        3 => ("min y", LayoutParams { min_size: Xy::new(p.min_size.x, if rng.chance(3) { None } else { Some(Size::Pixels(rng.between(Lu::px(20), Lu::px(300)))) }), ..p }),
        4 => ("max x", LayoutParams { max_size: Xy::new(if rng.chance(3) { None } else { Some(Size::Pixels(rng.between(Lu::px(20), Lu::px(300)))) }, p.max_size.y), ..p }),
        5 => ("max y", LayoutParams { max_size: Xy::new(p.max_size.x, if rng.chance(3) { None } else { Some(Size::Pixels(rng.between(Lu::px(20), Lu::px(300)))) }), ..p }),
        6 => ("padding x", LayoutParams { padding: Xy::new([rng.between(Lu::ZERO, Lu::px(40)), rng.between(Lu::ZERO, Lu::px(40))], p.padding.y), ..p }),
        7 => ("padding y", LayoutParams { padding: Xy::new(p.padding.x, [rng.between(Lu::ZERO, Lu::px(40)), rng.between(Lu::ZERO, Lu::px(40))]), ..p }),
        8 | 9 => ("spacing", LayoutParams { children_layout: spaced(rng.between(Lu::ZERO, Lu::px(40)), rng.between(Lu::ZERO, Lu::px(24))), ..p }),
        10 => ("margin", LayoutParams { margin: Xy::new([px(rng.between(Lu::ZERO, Lu::px(14))), px(rng.between(Lu::ZERO, Lu::px(14)))], [px(rng.between(Lu::ZERO, Lu::px(14))), px(rng.between(Lu::ZERO, Lu::px(14)))]), ..p }),
        11 => ("outline", LayoutParams { outline: outline(rng), ..p }),
        12 if !rng.1 => ("containment", LayoutParams { containment: rng.pick(&[Containment::Box, Containment::AvoidCorners, Containment::AvoidCornersPerItem]), ..p }),
        13 if !rng.1 => ("contour spacing", LayoutParams { contour_spacing: !p.contour_spacing, ..p }),
        12 | 13 => ("anchor", LayoutParams { anchor: Xy::new(rng.pick(&[Anchor::Start, Anchor::Center, Anchor::End]), rng.pick(&[Anchor::Start, Anchor::Center, Anchor::End])), ..p }),
        14 => ("flipped", LayoutParams { children_origin_flipped: Xy::new(rng.chance(2), rng.chance(2)), ..p }),
        15 => ("position", LayoutParams { position: Xy::new(rng.pick(&[Pos::Start, Pos::Center, Pos::End]), rng.pick(&[Pos::Start, Pos::Center, Pos::End])), ..p }),
        16 => ("layout", LayoutParams { children_layout: layout(rng), ..p }),
        17 => ("weight", LayoutParams { fill_weight: rng.between(Lu::HALF, Lu::px(4)), ..p }),
        18 => ("rows", LayoutParams { grid_rows: rows(rng), ..p }),
        19 => ("turned", LayoutParams { turned: !p.turned, ..p }),
        20 => ("span", LayoutParams { grid_span: Xy::new(1 + rng.below(2) as u16, 1 + rng.below(2) as u16), ..p }),
        // Scrolling decides whether an automatic minimum is a floor (found
        // by edit seeding's read sets: no slot lists it).
        21 => ("scrolls", LayoutParams { scrolls: Xy::new(rng.chance(2), rng.chance(2)), ..p }),
        22 => ("automatic minimum", LayoutParams { min_size: Xy::new(if rng.chance(2) { Some(Size::Automatic) } else { p.min_size.x }, if rng.chance(2) { Some(Size::Automatic) } else { p.min_size.y }), ..p }),
        _ => ("implicit", LayoutParams { implicit_tracks: Xy::new(None, if rng.chance(2) { Some(Track::px(rng.between(Lu::px(10), Lu::px(50)))) } else { None }), ..p }),
    }
}

/// The scene's parameters, in build order: the shaped container, its items
/// (the last of them a nested shaped container), then the nested one's.
struct Scene {
    container: LayoutParams,
    items: Vec<LayoutParams>,
    nested: Vec<LayoutParams>,
}

impl Scene {
    fn new(rng: &mut Rng) -> Self {
        let mut items: Vec<_> = (0..2 + rng.below(4)).map(|_| item(rng)).collect();
        // Something that follows the content region on both axes.
        items.push(LayoutParams { size: Xy::new_symm(Size::Fill), ..LayoutParams::DEFAULT });
        items.push(LayoutParams { size: Xy::new(size(rng, Lu::px(60), Lu::px(160)), size(rng, Lu::px(40), Lu::px(120))), ..container(rng) });
        Self { container: container(rng), items, nested: (0..2 + rng.below(2)).map(|_| item(rng)).collect() }
    }

    fn count(&self) -> usize { 1 + self.items.len() + self.nested.len() }

    fn params(&mut self, index: usize) -> &mut LayoutParams {
        match index {
            0 => &mut self.container,
            i if i <= self.items.len() => &mut self.items[i - 1],
            i => &mut self.nested[i - 1 - self.items.len()],
        }
    }

    fn build(&self) -> (LayoutTree, Vec<NodeId>) {
        let mut tree: LayoutTree = LayoutTree::new();
        let root = tree.root();
        tree.update_node_params(&root, LayoutParams {
            size: Xy::new_symm(Size::Fill),
            children_layout: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::px(3), lines: None },
            ..LayoutParams::DEFAULT
        }).unwrap();
        let container: NodeId = tree.add_node(&root, self.container).unwrap().into();
        let mut nodes = vec![container.clone()];
        for &item in &self.items {
            nodes.push(tree.add_node(&container, item).unwrap().into());
        }
        let nested = nodes[self.items.len()].clone();
        for &item in &self.nested {
            nodes.push(tree.add_node(&nested, item).unwrap().into());
        }
        (tree, nodes)
    }
}

/// Whether the last solve collapsed a size to break a dependency cycle:
/// such a layout depends on where the cycle was cut, so only the report is
/// compared (as the golden corpus does).
fn cyclic(tree: &LayoutTree) -> bool {
    tree.warnings().iter().any(|warning| matches!(warning, LayoutWarning::Cycle { .. }))
}

fn frame(tree: &mut LayoutTree, nodes: &[NodeId]) -> Vec<Option<[[i64; 2]; 2]>> {
    tree.solve_layout(WINDOW).unwrap();
    nodes.iter().map(|node| tree.layout(node).ok().map(|r| [r.x.map(Lu::units), r.y.map(Lu::units)])).collect()
}

/// What a scene's node declares, without the defaults.
fn brief(p: &LayoutParams) -> String {
    let rows = p.grid_rows.map(|rows| rows.tracks().to_vec());
    let columns = match p.children_layout {
        ChildrenLayout::Grid { columns: MainAxisCellSize::Tracks(t), main_axis, spacing_x, spacing_y, backfill, lanes } =>
            format!(" main {main_axis:?} gaps {spacing_x} {spacing_y} backfill {backfill} lanes {lanes} columns {:?}", t.tracks()),
        ChildrenLayout::Grid { columns, main_axis, spacing_x, spacing_y, backfill, lanes } => format!(" grid {columns:?} main {main_axis:?} gaps {spacing_x} {spacing_y} backfill {backfill} lanes {lanes}"),
        other => format!(" {other:?}"),
    };
    format!(
        "size {:?} {:?} min {:?} {:?} max {:?} {:?} pad {:?} {:?} margin {:?} weight {} pos {:?} {:?} anchor {:?} {:?} span {:?} {:?} flipped {} {} turned {} {:?} {:?} contour {} implicit {:?} subrows {} rows {rows:?}{columns}",
        p.size.x, p.size.y, p.min_size.x, p.min_size.y, p.max_size.x, p.max_size.y, p.padding.x, p.padding.y,
        (p.margin.x != LayoutParams::DEFAULT.margin.x) || (p.margin.y != LayoutParams::DEFAULT.margin.y), p.fill_weight, p.position.x, p.position.y, p.anchor.x, p.anchor.y,
        p.grid_span.x, p.grid_span.y, p.children_origin_flipped.x, p.children_origin_flipped.y, p.turned, p.containment, p.outline, p.contour_spacing,
        p.implicit_tracks.y.is_some(), p.subgrid_rows,
    )
}

fn run(seeds: std::ops::Range<u64>, steps: usize, plain: bool) {
    let mut failures = Vec::new();
    // `SHAPED_SEED=n` runs that scene alone and prints it.
    let only: Option<u64> = std::env::var("SHAPED_SEED").ok().and_then(|n| n.parse().ok());
    for seed in seeds {
        if only.is_some_and(|only| only != seed) { continue; }
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1, plain);
        let mut scene = Scene::new(&mut rng);
        let (mut tree, nodes) = scene.build();
        // Solving a solved tree again changes nothing.
        let first = frame(&mut tree, &nodes);
        if frame(&mut tree, &nodes) != first && !cyclic(&tree) {
            failures.push(format!("seed {seed}: the second solve of the fresh tree differs from the first"));
            continue;
        }
        let mut history = Vec::new();
        for step in 0..steps {
            // The container most of the time: its reads are the ones under test.
            let index = if rng.chance(3) { 1 + rng.below(scene.count() as u32 - 1) as usize } else { 0 };
            let old = *scene.params(index);
            let (name, new) = edit(&mut rng, old);
            *scene.params(index) = new;
            history.push((index, name));
            let before = if only.is_some() { frame(&mut tree, &nodes) } else { Vec::new() };
            tree.update_node_params(&nodes[index], new).unwrap();
            let warm = frame(&mut tree, &nodes);
            let (mut fresh, fresh_nodes) = scene.build();
            let cold = frame(&mut fresh, &fresh_nodes);
            if only.is_some() {
                println!("step {step}: {name} on node {index} (before == warm: {}, before == fresh: {})\n  from {}\n  to   {}", before == warm, before == cold, brief(&old), brief(&new));
                for i in 0..scene.count() {
                    let rect = |r: Option<[[i64; 2]; 2]>| r.map(|r| r.map(|a| a.map(Lu::from_units)));
                    println!("  {i}{} {}\n      warm {:?}{}", if i == 0 { " container" } else if i == scene.items.len() { " nested" } else if i > scene.items.len() { " in nested" } else { "" },
                        brief(scene.params(i)), rect(warm[i]), if warm[i] == cold[i] { String::new() } else { format!("\n      COLD {:?}", rect(cold[i])) });
                }
            }
            if cyclic(&tree) != cyclic(&fresh) {
                failures.push(format!("seed {seed} step {step}: {history:?}\n    a cycle is reported {} and {} on a fresh tree", if cyclic(&tree) { "warm" } else { "only fresh" }, if cyclic(&fresh) { "also" } else { "not" }));
                break;
            }
            if warm != cold && !cyclic(&tree) {
                let stale: Vec<usize> = (0..warm.len()).filter(|&i| warm[i] != cold[i]).collect();
                let c = &scene.container;
                let rect = |r: Option<[[i64; 2]; 2]>| r.map(|r| r.map(|a| a.map(Lu::from_units)));
                failures.push(format!(
                    "seed {seed} step {step}: {history:?}\n    first: warm {:?} fresh {:?}\n    stale nodes {stale:?} of {}; container {:?} {:?} contour {} turned {} flipped {:?} rows {} size {:?}\n    layout {:?}\n    edited from {:?}",
                    rect(warm[stale[0]]), rect(cold[stale[0]]), warm.len(), c.containment, c.outline, c.contour_spacing, c.turned, c.children_origin_flipped, c.grid_rows.is_some(), c.size, c.children_layout,
                    (old.children_layout, old.padding, old.containment),
                ));
                break;
            }
        }
    }
    assert!(failures.is_empty(), "{} stale scenes, the first:\n{}", failures.len(), failures.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
}

/// `SHAPED_EDITS=n` runs `n` times as many scenes.
fn scale() -> u64 {
    std::env::var("SHAPED_EDITS").ok().and_then(|n| n.parse().ok()).unwrap_or(1)
}

#[test]
fn single_edits_match_fresh_trees() {
    run(0..6000 * scale(), 1, false);
}

#[test]
fn edit_sequences_match_fresh_trees() {
    run(10_000_000..10_000_000 + 2000 * scale(), 6, false);
}

/// The same scenes and edits with no shapes: boxes in boxes.
#[test]
fn plain_edits_match_fresh_trees() {
    run(20_000_000..20_000_000 + 6000 * scale(), 1, true);
    run(30_000_000..30_000_000 + 2000 * scale(), 6, true);
}
