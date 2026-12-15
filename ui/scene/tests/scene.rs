//! Style and layout as stages over an element space: on demand, precise,
//! and equal to a from-scratch build.

use craft_layout::{Arrange, Axis, BoxRules, ChildrenLayout, ChildrenParams, ItemParams, LayoutParams, MainAxisCellSize, Lu, Measure, Size, TextContent, Xy, XyRect};
use craft_scene::{El, Grammar, Scene, ROOT};
use rand::{Rng, SeedableRng};
use std::collections::BTreeMap;

/// A small style language: inherited font size and color, a stack's axis
/// or a grid's columns, a fixed width, padding, gap and the columns an item
/// spans in a grid.
struct Toy;

#[derive(Clone, PartialEq, Default, Debug)]
struct Style { font: Option<i32>, color: Option<u32>, row: bool, width: Option<i32>, height: Option<i32>, fill: bool, pad: i32, gap: i32, grid: Option<u32>, span: u16 }

#[derive(Clone, PartialEq, Debug)]
struct Resolved { font: i32, color: u32 }

const BASE: Resolved = Resolved { font: 10, color: 0 };

std::thread_local! {
    /// Whether this test's scenes lay out with craft_flat.
    static FLAT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether long lists' rows shift together in runs.
    static SHIFTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl Grammar for Toy {
    fn flat(&self) -> bool { FLAT.with(|f| f.get()) }
    fn shifts(&self) -> bool { SHIFTS.with(|f| f.get()) }

    type Style = Style;
    type Content = String;
    type Inherited = Resolved;
    /// Its style and font: what layout reads (its color it does not).


    fn step(&self, passed: &Resolved, style: &Style) -> Resolved {
        Resolved { font: style.font.unwrap_or(passed.font), color: style.color.unwrap_or(passed.color) }
    }

    fn params<'a>(&self, style: &'a Style, content: Option<&String>, _: &Resolved) -> craft_scene::Lent<'a> {
        let axis = if style.row { Axis::X } else { Axis::Y };
        let width = if style.fill { Size::Fill } else { style.width.map_or(Size::FitContent, |w| Size::Pixels(Lu::px(w))) };
        LayoutParams {
            rules: BoxRules { size: Xy::new(width, style.height.map_or(Size::FitContent, |h| Size::Pixels(Lu::px(h)))), padding: Xy::new([Lu::px(style.pad); 2], [Lu::px(style.pad); 2]), ..LayoutParams::DEFAULT.rules },
            // A text lays out no children.
            layout: if content.is_some() { LayoutParams::DEFAULT.layout } else { ChildrenParams { arrangement: match style.grid {
                Some(n) => ChildrenLayout::Grid { columns: MainAxisCellSize::Count(n), spacing_x: Lu::px(style.gap), spacing_y: Lu::px(style.gap), main_axis: Axis::X, backfill: false, lanes: false },
                None => ChildrenLayout::Sequence { arrange: Arrange::Start, axis, spacing: Lu::px(style.gap), lines: None },
            }, ..LayoutParams::DEFAULT.layout } },
            item: ItemParams { grid_span: Xy::new(style.span, 1), ..LayoutParams::DEFAULT.item },
            measure: Measure { text: if content.is_some() { TextContent::Fixed } else { TextContent::None }, ..LayoutParams::DEFAULT.measure },
            ..LayoutParams::DEFAULT
        }.into()
    }

    /// Half the font size a character, one font size a line.
    fn measure(&self, content: &String, resolved: &Resolved, _: Option<Lu>) -> Xy<Lu> {
        Xy::new(Lu::px(content.chars().count() as i32 * resolved.font / 2), Lu::px(resolved.font))
    }
}

fn window() -> Xy<Lu> { Xy::new(Lu::px(800), Lu::px(600)) }

fn new_scene() -> Scene<Toy> {
    <Scene<Toy>>::new(Toy, Style { pad: 4, gap: 2, ..Style::default() }, BASE, window())
}

fn text(s: &str) -> Option<String> { Some(s.to_string()) }

/// x, y, width, height in pixels (a rectangle is each axis' start and end).
fn px(r: XyRect) -> [i32; 4] {
    let [x0, x1, y0, y1] = [r.x[0], r.x[1], r.y[0], r.y[1]].map(|v| v.to_px() as i32);
    [x0, y0, x1 - x0, y1 - y0]
}

/// Reading an element's bounds lays the scene out: no solve call, no
/// phase.
#[test]
fn reading_bounds_lays_out_on_demand() {
    let mut scene = new_scene();
    let a = scene.add(ROOT, Style::default(), text("hello"));
    let b = scene.add(ROOT, Style { font: Some(20), ..Style::default() }, text("hi"));
    assert_eq!(scene.layout_runs(), 0, "nothing read yet");
    assert_eq!(scene.bounds_of(a).map(px), Some([4, 4, 25, 10]));
    // Under `a` (10 high) and the gap (2): b's 2 characters at 20/2 each,
    // centered across the column (the stack's default).
    assert_eq!(scene.bounds_of(b).map(px), Some([6, 16, 20, 20]));
    assert_eq!(scene.layout_runs(), 1);
}

/// A style change below the root changes only the resolved styles and
/// rectangles it reaches. Rectangles are kept from each parent's corner:
/// a parent that moves leaves its children's alone.
#[test]
fn changes_reach_only_their_elements() {
    let mut scene = new_scene();
    scene.rects().track();
    let left = scene.add(ROOT, Style { row: true, ..Style::default() }, None);
    let right = scene.add(ROOT, Style { row: true, ..Style::default() }, None);
    let l1 = scene.add(left, Style::default(), text("one"));
    let r1 = scene.add(right, Style::default(), text("two"));
    let _ = scene.bounds_of(l1);
    let _ = scene.take_resolved_changes();
    let _ = scene.rects().take_befores();
    let moved = |scene: &mut Scene<Toy>| -> Vec<El> { scene.lay_out(); let mut m: Vec<El> = scene.rects().take_befores().into_iter().map(|(s, _)| El::from_index(s)).collect(); m.sort(); m.dedup(); m };

    // A color on `right`: r1's style changes, no rectangle does.
    scene.set_style(right, Style { row: true, color: Some(7), ..Style::default() });
    assert_eq!(scene.take_resolved_changes(), vec![right, r1]);
    assert_eq!(scene.style_of(r1), Some(&Resolved { font: 10, color: 7 }));
    assert_eq!(moved(&mut scene), Vec::<El>::new());
    assert_eq!(scene.last_run().published, 0, "a color moves nothing");

    // A font on `left`: l1 is measured again and grows; `right` sits below
    // `left`, so it moves, and r1 with it, at the same place in `right`:
    // r1's rectangle from its parent stands. Their styles: only l1's.
    let r1_before = scene.bounds_of(r1).map(px).unwrap();
    let r1_local = scene.local_bounds_of(r1);
    scene.set_style(left, Style { row: true, font: Some(16), ..Style::default() });
    let mut changed = scene.take_resolved_changes();
    changed.sort();
    assert_eq!(changed, vec![left, l1]);
    let m = moved(&mut scene);
    assert!(m.contains(&l1) && !m.contains(&r1), "{m:?}");
    assert_eq!(scene.bounds_of(l1).map(px), Some([4, 4, 24, 16]));
    assert!(scene.bounds_of(r1).map(px).unwrap()[1] > r1_before[1], "r1 moved down with `right`");
    assert_eq!(scene.local_bounds_of(r1), r1_local);

    // Content on r1 the same width: nothing moves.
    scene.set_content(r1, text("owt"));
    assert_eq!(moved(&mut scene), Vec::<El>::new());
}

/// The root's inherited value (the theme) reaches every element.
#[test]
fn the_root_value_reaches_everything() {
    let mut scene = new_scene();
    let a = scene.add(ROOT, Style::default(), None);
    let b = scene.add(a, Style { color: Some(3), ..Style::default() }, text("x"));
    let c = scene.add(a, Style::default(), text("y"));
    assert_eq!(scene.style_of(c), Some(&BASE));
    scene.set_root_value(Resolved { font: 30, color: 9 });
    assert_eq!(scene.style_of(b), Some(&Resolved { font: 30, color: 3 }));
    assert_eq!(scene.style_of(c), Some(&Resolved { font: 30, color: 9 }));
    assert_eq!(scene.bounds_of(c).map(px).unwrap()[3], 30, "measured in the new font");
}

#[test]
fn structure_edits_follow() {
    let mut scene = new_scene();
    let a = scene.add(ROOT, Style::default(), text("aaaa"));
    let b = scene.add(ROOT, Style::default(), text("bb"));
    let box_of = |scene: &mut Scene<Toy>, el| scene.bounds_of(el).map(px);
    assert_eq!(box_of(&mut scene, b).unwrap()[1], 16);
    // b before a.
    scene.move_to(b, ROOT, 0);
    assert_eq!((box_of(&mut scene, b).unwrap()[1], box_of(&mut scene, a).unwrap()[1]), (4, 16));
    // Into a container with another font.
    let big = scene.add(ROOT, Style { font: Some(20), ..Style::default() }, None);
    scene.move_to(a, big, 0);
    assert_eq!(scene.style_of(a).unwrap().font, 20);
    assert_eq!(box_of(&mut scene, a).unwrap()[2], 40, "four characters at 20/2");
    // Removing the container removes a.
    scene.remove(big);
    assert_eq!((box_of(&mut scene, a), scene.style_of(a).cloned()), (None, None));
    assert_eq!(box_of(&mut scene, b).unwrap()[1], 4);
}

#[test]
fn the_window_size_is_an_input() {
    let mut scene = <Scene<Toy>>::new(Toy, Style { fill: true, ..Style::default() }, BASE, window());
    let fixed = scene.add(ROOT, Style { width: Some(100), ..Style::default() }, None);
    assert_eq!(scene.bounds_of(ROOT).map(|r| px(r)[2]), Some(800));
    assert_eq!(scene.bounds_of(fixed).map(|r| px(r)[2]), Some(100));
    scene.set_window(Xy::new(Lu::px(1000), Lu::px(700)));
    assert_eq!(scene.bounds_of(ROOT).map(|r| px(r)[2]), Some(1000));
    assert_eq!(scene.bounds_of(fixed).map(|r| px(r)[2]), Some(100));
}

/// Every resolved style and rectangle of a scene edited step by step equals
/// the one of a scene built at once from its final inputs.
#[test]
fn incremental_equals_from_scratch() {
    for seed in 0..40u64 {
        let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
        let mut scene = new_scene();
        let mut els = vec![ROOT];
        for step in 0..60 {
            let n = rng.random_range(1..4);
            for _ in 0..n { edit(&mut scene, &mut els, &mut rng); }
            // Read sometimes, so runs see batches of different sizes.
            if step % 3 == 0 || rng.random_bool(0.3) {
                check(&mut scene, seed, step);
            }
        }
        check(&mut scene, seed, 60);
    }
}

/// The same with craft_flat laying out: edited step by step, it equals a
/// scene built at once (also by craft_flat).
#[test]
fn incremental_equals_from_scratch_on_craft_flat() {
    FLAT.with(|f| f.set(true));
    incremental_equals_from_scratch();
}

/// The same with every level resolved over four threads (a thread per
/// item): the values one thread gives.
#[test]
fn incremental_equals_from_scratch_on_threads() {
    craft_scene::set_threads(4);
    craft_scene::__set_least(1);
    incremental_equals_from_scratch();
    FLAT.with(|f| f.set(true));
    incremental_equals_from_scratch();
}

/// craft_flat and craft_layout give every scene the same rectangles: a
/// scene edited step by step on craft_flat against one built at once on
/// craft_layout.
#[test]
fn craft_flat_equals_craft_layout() {
    let (mut flat_runs, mut grids) = (0, 0);
    for seed in 0..40u64 {
        let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
        FLAT.with(|f| f.set(true));
        let mut scene = new_scene();
        let mut els = vec![ROOT];
        for step in 0..60 {
            if std::env::var("EDITS").is_ok() { eprintln!("step {step}"); }
            for _ in 0..rng.random_range(1..4) { edit(&mut scene, &mut els, &mut rng); }
            if step % 2 == 0 {
                let flat: Vec<_> = scene.preorder().into_iter().map(|el| (el, scene.bounds_of(el).map(px))).collect();
                // Text with children: craft_layout's (and so equal).
                if !scene.flat_laid_out() { assert!(!scene.flat_uncarried().is_empty()); continue; }
                flat_runs += 1;
                FLAT.with(|f| f.set(false));
                let mut fresh = rebuilt(&scene).0;
                let fresh_order = fresh.preorder();
                for ((el, rect), new) in flat.into_iter().zip(fresh_order) {
                    assert_eq!(rect, fresh.bounds_of(new).map(px), "seed {seed} step {step}: bounds of {el:?}");
                    // A grid's tracks and its items' cells, as gap rules
                    // read them.
                    if scene.grid_geometry(el).is_some() { grids += 1; }
                    assert_eq!(scene.grid_geometry(el), fresh.grid_geometry(new), "seed {seed} step {step}: tracks of {el:?}");
                    assert_eq!(scene.grid_cell(el), fresh.grid_cell(new), "seed {seed} step {step}: cell of {el:?}");
                }
                FLAT.with(|f| f.set(true));
            }
        }
    }
    assert!(flat_runs > 100, "craft_flat laid out {flat_runs} of 1200 compared runs");
    assert!(grids > 50, "{grids} grids compared");
}

/// A fresh scene of `scene`'s inputs, its elements in the same preorder,
/// and each element's in it.
fn rebuilt(scene: &Scene<Toy>) -> (Scene<Toy>, BTreeMap<El, El>) {
    let order = scene.preorder();
    let mut fresh = <Scene<Toy>>::new(Toy, scene.style(ROOT).unwrap().clone(), scene.root_value().clone(), scene.window());
    let mut map = BTreeMap::from([(ROOT, ROOT)]);
    for &el in &order[1..] {
        let parent = map[&scene.parent(el).unwrap()];
        map.insert(el, fresh.add(parent, scene.style(el).unwrap().clone(), scene.content(el).cloned()));
    }
    (fresh, map)
}

fn random_style(rng: &mut impl Rng) -> Style {
    Style {
        font: rng.random_bool(0.3).then(|| rng.random_range(8..24)),
        color: rng.random_bool(0.3).then(|| rng.random_range(0..4)),
        row: rng.random_bool(0.5),
        width: rng.random_bool(0.2).then(|| rng.random_range(20..200)),
        height: None,
        fill: rng.random_bool(0.15),
        pad: rng.random_range(0..4),
        gap: rng.random_range(0..3),
        grid: rng.random_bool(0.3).then(|| rng.random_range(1..4)),
        span: if rng.random_bool(0.2) { rng.random_range(2..4) } else { 1 },
    }
}

fn edit(scene: &mut Scene<Toy>, els: &mut Vec<El>, rng: &mut impl Rng) {
    els.retain(|el| scene.has(*el));
    let pick = |rng: &mut dyn rand::RngCore, els: &[El]| els[rng.random_range(0..els.len())];
    match rng.random_range(0..10) {
        0..=3 => {
            let parent = pick(rng, els);
            let at = rng.random_range(0..3);
            let content = rng.random_bool(0.5).then(|| "x".repeat(rng.random_range(1..8)));
            let st = random_style(rng);
            let el = scene.insert(parent, at, st.clone(), content.clone());
            if std::env::var("EDITS").is_ok() { eprintln!("  insert {el:?} < {parent:?} @{at} {st:?} {content:?}"); }
            els.push(el);
        }
        4 | 5 => { let el = pick(rng, els); let st = random_style(rng); if std::env::var("EDITS").is_ok() { eprintln!("  style {el:?} {st:?}"); } scene.set_style(el, st); }
        6 => {
            let el = pick(rng, els);
            if el != ROOT { let c = rng.random_bool(0.7).then(|| "y".repeat(rng.random_range(1..8))); if std::env::var("EDITS").is_ok() { eprintln!("  content {el:?} {c:?}"); } scene.set_content(el, c); }
        }
        7 => {
            let (el, parent) = (pick(rng, els), pick(rng, els));
            if el != ROOT && !scene.is_below(parent, el) { let at = rng.random_range(0..3); if std::env::var("EDITS").is_ok() { eprintln!("  move {el:?} < {parent:?} @{at}"); } scene.move_to(el, parent, at); }
        }
        8 => { let el = pick(rng, els); if el != ROOT && rng.random_bool(0.5) { if std::env::var("EDITS").is_ok() { eprintln!("  remove {el:?}"); } scene.remove(el); } }
        _ => {
            if rng.random_bool(0.3) { scene.set_root_value(Resolved { font: rng.random_range(8..14), color: rng.random_range(0..3) }); }
            if rng.random_bool(0.2) { scene.set_window(Xy::new(Lu::px(rng.random_range(200..900)), Lu::px(600))); }
        }
    }
}

/// The scene's styles and rectangles against a fresh scene of the same
/// inputs, element by element.
fn check(scene: &mut Scene<Toy>, seed: u64, step: usize) {
    let order = scene.preorder();
    let (mut fresh, map) = rebuilt(scene);
    for &el in &order {
        let (old, new) = (el, map[&el]);
        assert_eq!(scene.style_of(old).cloned(), fresh.style_of(new).cloned(), "seed {seed} step {step}: style of {old:?}");
        assert_eq!(scene.bounds_of(old).map(px), fresh.bounds_of(new).map(px), "seed {seed} step {step}: bounds of {old:?}");
    }
    // Nothing left of removed elements.
    assert_eq!(scene.len(), order.len(), "seed {seed} step {step}: elements");
    assert_eq!(order.iter().filter(|el| scene.resolved_of(**el).is_some()).count(), order.len(), "seed {seed} step {step}: resolved entries");
    scene.lay_out();
    let rects = scene.rects();
    assert_eq!((0..scene.space().len() as u32).filter(|&s| rects.get(s).is_some()).count(), order.len(), "seed {seed} step {step}: bounds entries");
}

/// One edit in a long list costs what it reaches: one style computed, one
/// node updated, no rebuild.
#[test]
fn one_edit_in_a_long_list_stays_local() {
    let mut scene = new_scene();
    let list = scene.add(ROOT, Style::default(), None);
    let rows: Vec<El> = (0..1000).map(|i| scene.add(list, Style::default(), text(&format!("row {i}")))).collect();
    let last = *rows.last().unwrap();
    let first_y = scene.bounds_of(last).map(px).unwrap()[1];
    assert_eq!(scene.last_run().added, 1001);

    // A color: one style, no node.
    scene.set_style(rows[500], Style { color: Some(2), ..Style::default() });
    let _ = scene.bounds_of(last);
    let _ = scene.style_of(rows[500]);
    assert_eq!(scene.styles_computed(), 1);
    assert_eq!((scene.last_run().added, scene.last_run().updated, scene.last_run().published), (0, 1, 0));

    // A bigger font on row 500: it and the rows after it move down.
    scene.set_style(rows[500], Style { font: Some(20), ..Style::default() });
    assert_eq!(scene.bounds_of(last).map(px).unwrap()[1], first_y + 10);
    assert_eq!(scene.styles_computed(), 1);
    assert_eq!((scene.last_run().added, scene.last_run().updated), (0, 1));

    // An insertion at the front: one node attached in its place (the
    // solver is told of it; nothing is reordered).
    let runs = scene.layout_runs();
    let new = scene.insert(list, 0, Style::default(), text("new"));
    assert_eq!(scene.bounds_of(new).map(|r| px(r)[1]), Some(4));
    assert_eq!(scene.layout_runs(), runs + 1);
    assert_eq!((scene.last_run().added, scene.last_run().reordered), (1, 0));
}

/// A parent that stops being a free layout (a text, here, that loses its
/// content) frees its children: craft_flat declares them again, as items
/// of its new layout.
#[test]
fn a_parent_no_longer_free_takes_its_children_back() {
    let mut out = Vec::new();
    for flat in [false, true] {
        FLAT.with(|f| f.set(flat));
        let mut scene = <Scene<Toy>>::new(Toy, Style { pad: 4, ..Style::default() }, BASE, window());
        let holder = scene.add(ROOT, Style { row: true, width: Some(48), pad: 3, ..Style::default() }, text("xxx"));
        let inner = scene.add(holder, Style { row: true, fill: true, pad: 2, ..Style::default() }, None);
        let _ = scene.bounds_of(holder);
        scene.set_content(holder, None);
        out.push((scene.bounds_of(holder).map(px), scene.bounds_of(inner).map(px)));
        assert_eq!(scene.flat_laid_out(), flat);
    }
    assert_eq!(out[0], out[1]);
    assert_eq!(out[0], (Some([4, 4, 48, 10]), Some([7, 7, 42, 4])));
}

/// A row removed from a long list on craft_flat: the rows after it close
/// up through their runs, so the walk visits about as many nodes wherever
/// the row was (not every row before it); and the rectangles are a fresh
/// build's.
#[test]
fn a_removal_walks_the_same_wherever_it_is() {
    FLAT.with(|f| f.set(true));
    SHIFTS.with(|f| f.set(true));
    let mut scene = new_scene();
    // Below the root, its size fixed, as a scrolled list is.
    let frame = scene.add(ROOT, Style::default(), None);
    let list = scene.add(frame, Style { gap: 2, width: Some(200), height: Some(400), ..Style::default() }, None);
    let mut rows: Vec<El> = (0..2000).map(|i| scene.add(list, Style::default(), text(&format!("row {i}")))).collect();
    let _ = scene.bounds_of(rows[0]);
    let same = |scene: &mut Scene<Toy>, what: &str| {
        let (mut fresh, map) = rebuilt(scene);
        for el in scene.preorder() {
            assert_eq!(scene.bounds_of(el).map(px), fresh.bounds_of(map[&el]).map(px), "{what}: bounds of {el:?}");
        }
    };
    // An insert at the top builds the list's runs.
    let first = scene.insert(list, 0, Style::default(), text("first"));
    rows.insert(0, first);
    let _ = scene.bounds_of(rows[0]);
    let top = scene.last_run().visited;
    same(&mut scene, "inserted at the top");
    let mut visits = Vec::new();
    for at in [100, 1900, 1000] {
        scene.remove(rows.remove(at));
        let _ = scene.bounds_of(rows[0]);
        visits.push(scene.last_run().visited);
        same(&mut scene, &format!("removed at {at}"));
    }
    // Two at once, far apart.
    scene.remove_all(&[rows.remove(1500), rows.remove(200)]);
    let _ = scene.bounds_of(rows[0]);
    visits.push(scene.last_run().visited);
    same(&mut scene, "removed at two places");
    for v in visits {
        assert!(v <= top + 4, "a removal visited {v} nodes; an insert at the top {top}");
    }
}
