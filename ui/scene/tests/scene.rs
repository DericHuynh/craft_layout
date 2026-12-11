//! Style and layout as one graph: on demand, precise, and equal to a
//! from-scratch build.

use craft_layout::{Arrange, Axis, BoxRules, ChildrenLayout, ChildrenParams, LayoutParams, Lu, Measure, Size, TextContent, Xy, XyRect};
use craft_planes::{root, Cx};
use craft_scene::{El, Grammar, Scene, ROOT};
use rand::{Rng, SeedableRng};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// A small style language: inherited font size and color, a stack's axis,
/// a fixed width, padding and gap.
struct Toy;

#[derive(Clone, PartialEq, Default, Debug)]
struct Style { font: Option<i32>, color: Option<u32>, row: bool, width: Option<i32>, fill: bool, pad: i32, gap: i32 }

#[derive(Clone, PartialEq, Debug)]
struct Resolved { font: i32, color: u32 }

const BASE: Resolved = Resolved { font: 10, color: 0 };

std::thread_local! {
    /// Whether this test's scenes lay out with craft_flat.
    static FLAT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl Grammar for Toy {
    fn flat(&self) -> bool { FLAT.with(|f| f.get()) }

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
            rules: BoxRules { size: Xy::new(width, Size::FitContent), padding: Xy::new([Lu::px(style.pad); 2], [Lu::px(style.pad); 2]), ..LayoutParams::DEFAULT.rules },
            // A text lays out no children.
            layout: if content.is_some() { LayoutParams::DEFAULT.layout } else { ChildrenParams { arrangement: ChildrenLayout::Sequence { arrange: Arrange::Start, axis, spacing: Lu::px(style.gap), lines: None }, ..LayoutParams::DEFAULT.layout } },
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

fn new_scene(cx: &mut Cx) -> (Scene<Toy>, craft_scene::SceneStats) {
    <Scene<Toy>>::new(cx, Toy, Style { pad: 4, gap: 2, ..Style::default() }, BASE, window())
}

fn text(s: &str) -> Option<String> { Some(s.to_string()) }

/// x, y, width, height in pixels (a rectangle is each axis' start and end).
fn px(r: XyRect) -> [i32; 4] {
    let [x0, x1, y0, y1] = [r.x[0], r.x[1], r.y[0], r.y[1]].map(|v| v.to_px() as i32);
    [x0, y0, x1 - x0, y1 - y0]
}

/// A rule that reads an element's bounds lays the scene out by reading it:
/// no solve call, no phase.
#[test]
fn reading_bounds_lays_out_on_demand() {
    root(|cx| {
        let (scene, stats) = new_scene(cx);
        let a = scene.add(cx, ROOT, Style::default(), text("hello"));
        let b = scene.add(cx, ROOT, Style { font: Some(20), ..Style::default() }, text("hi"));
        assert_eq!(stats.layout_runs(), 0, "nothing read yet");
        let a_box = cx.derive(move |cx| scene.bounds_of(cx, a).map(px));
        let b_box = cx.derive(move |cx| scene.bounds_of(cx, b).map(px));
        assert_eq!(cx[a_box], Some([4, 4, 25, 10]));
        // Under `a` (10 high) and the gap (2): b's 2 characters at 20/2
        // each, centered across the column (the stack's default).
        assert_eq!(cx[b_box], Some([6, 16, 20, 20]));
        assert_eq!(stats.layout_runs(), 1);
    });
}

/// A style change below the root reruns only the readers of the elements
/// whose resolved style or rectangle changed. Rectangles are kept from
/// each parent's corner: a parent that moves leaves its children's alone.
#[test]
fn readers_rerun_only_for_their_element() {
    root(|cx| {
        let (scene, stats) = new_scene(cx);
        let left = scene.add(cx, ROOT, Style { row: true, ..Style::default() }, None);
        let right = scene.add(cx, ROOT, Style { row: true, ..Style::default() }, None);
        let l1 = scene.add(cx, left, Style::default(), text("one"));
        let r1 = scene.add(cx, right, Style::default(), text("two"));
        let counts: Rc<[Cell<u32>; 4]> = Rc::new(Default::default());
        let watch = |cx: &mut Cx, el: El, i: usize, bounds: bool| {
            let counts = counts.clone();
            cx.derive(move |cx| {
                counts[i].set(counts[i].get() + 1);
                if bounds { format!("{:?}", scene.local_bounds_of(cx, el).map(px)) } else { format!("{:?}", scene.style_of(cx, el)) }
            })
        };
        let l1_box = watch(cx, l1, 0, true);
        let r1_box = watch(cx, r1, 1, true);
        let l1_style = watch(cx, l1, 2, false);
        let r1_style = watch(cx, r1, 3, false);
        for h in [l1_box, r1_box, l1_style, r1_style] { let _ = cx[h].clone(); }
        let runs_before: Vec<u32> = counts.iter().map(Cell::get).collect();
        assert_eq!(runs_before, [1, 1, 1, 1]);

        // A color on `right`: r1's style changes, no rectangle does.
        scene.set_style(cx, right, Style { row: true, color: Some(7), ..Style::default() });
        for h in [l1_box, r1_box, l1_style, r1_style] { let _ = cx[h].clone(); }
        assert_eq!(counts.iter().map(Cell::get).collect::<Vec<_>>(), [1, 1, 1, 2]);
        assert_eq!(scene.style_of(cx, r1), Some(&Resolved { font: 10, color: 7 }));
        assert_eq!(stats.last_run().published, 0, "a color moves nothing");

        // A font on `left`: l1 is measured again and grows; `right` sits
        // below `left`, so it moves, and r1 with it, at the same place in
        // `right`: r1's rectangle from its parent stands. Their styles:
        // only l1's.
        let r1_before = scene.bounds_of(cx, r1).map(px).unwrap();
        scene.set_style(cx, left, Style { row: true, font: Some(16), ..Style::default() });
        for h in [l1_box, r1_box, l1_style, r1_style] { let _ = cx[h].clone(); }
        assert_eq!(counts.iter().map(Cell::get).collect::<Vec<_>>(), [2, 1, 2, 2]);
        assert_eq!(scene.bounds_of(cx, l1).map(px), Some([4, 4, 24, 16]));
        assert!(scene.bounds_of(cx, r1).map(px).unwrap()[1] > r1_before[1], "r1 moved down with `right`");

        // Content on r1 the same width: its readers stay.
        scene.set_content(cx, r1, text("owt"));
        for h in [l1_box, r1_box, l1_style, r1_style] { let _ = cx[h].clone(); }
        assert_eq!(counts.iter().map(Cell::get).collect::<Vec<_>>(), [2, 1, 2, 2]);
    });
}

/// The root's inherited value (the theme) reaches every element.
#[test]
fn the_root_value_reaches_everything() {
    root(|cx| {
        let (scene, _) = new_scene(cx);
        let a = scene.add(cx, ROOT, Style::default(), None);
        let b = scene.add(cx, a, Style { color: Some(3), ..Style::default() }, text("x"));
        let c = scene.add(cx, a, Style::default(), text("y"));
        assert_eq!(scene.style_of(cx, c), Some(&BASE));
        cx.set(scene.root_value, Resolved { font: 30, color: 9 });
        assert_eq!(scene.style_of(cx, b), Some(&Resolved { font: 30, color: 3 }));
        assert_eq!(scene.style_of(cx, c), Some(&Resolved { font: 30, color: 9 }));
        assert_eq!(scene.bounds_of(cx, c).map(px).unwrap()[3], 30, "measured in the new font");
    });
}

#[test]
fn structure_edits_follow() {
    root(|cx| {
        let (scene, _) = new_scene(cx);
        let a = scene.add(cx, ROOT, Style::default(), text("aaaa"));
        let b = scene.add(cx, ROOT, Style::default(), text("bb"));
        let box_of = |cx: &Cx, el| scene.bounds_of(cx, el).map(px);
        assert_eq!(box_of(cx, b).unwrap()[1], 16);
        // b before a.
        scene.move_to(cx, b, ROOT, 0);
        assert_eq!((box_of(cx, b).unwrap()[1], box_of(cx, a).unwrap()[1]), (4, 16));
        // Into a container with another font.
        let big = scene.add(cx, ROOT, Style { font: Some(20), ..Style::default() }, None);
        scene.move_to(cx, a, big, 0);
        assert_eq!(scene.style_of(cx, a).unwrap().font, 20);
        assert_eq!(box_of(cx, a).unwrap()[2], 40, "four characters at 20/2");
        // Removing the container removes a.
        scene.remove(cx, big);
        assert_eq!((box_of(cx, a), scene.style_of(cx, a)), (None, None));
        assert_eq!(box_of(cx, b).unwrap()[1], 4);
    });
}

#[test]
fn the_window_size_is_an_input() {
    root(|cx| {
        let (scene, _) = <Scene<Toy>>::new(cx, Toy, Style { fill: true, ..Style::default() }, BASE, window());
        let fixed = scene.add(cx, ROOT, Style { width: Some(100), ..Style::default() }, None);
        let w = cx.derive(move |cx| scene.bounds_of(cx, ROOT).map(px));
        let fixed_runs = Rc::new(Cell::new(0));
        let f = fixed_runs.clone();
        let fixed_w = cx.derive(move |cx| { f.set(f.get() + 1); scene.bounds_of(cx, fixed).map(|r| px(r)[2]) });
        assert_eq!((cx[w].unwrap()[2], cx[fixed_w]), (800, Some(100)));
        cx.set(scene.window, Xy::new(Lu::px(1000), Lu::px(700)));
        assert_eq!((cx[w].unwrap()[2], cx[fixed_w]), (1000, Some(100)));
        // The fixed child moved (it is centered), so its reader ran; its
        // width did not change, so nothing read from it changed.
        assert!(fixed_runs.get() <= 2);
    });
}

/// Every resolved style and rectangle of a scene edited step by step equals
/// the one of a scene built at once from its final inputs.
#[test]
fn incremental_equals_from_scratch() {
    for seed in 0..40u64 {
        let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
        root(|cx| {
            let (scene, _) = new_scene(cx);
            let mut els = vec![ROOT];
            for step in 0..60 {
                let n = rng.random_range(1..4);
                cx.transaction(|cx| {
                    for _ in 0..n { edit(cx, scene, &mut els, &mut rng); }
                });
                // Read sometimes, so runs see batches of different sizes.
                if step % 3 == 0 || rng.random_bool(0.3) {
                    check(cx, scene, seed, step);
                }
            }
            check(cx, scene, seed, 60);
        });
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
    let mut flat_runs = 0;
    for seed in 0..40u64 {
        let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
        root(|cx| {
            FLAT.with(|f| f.set(true));
            let (scene, stats) = new_scene(cx);
            let mut els = vec![ROOT];
            for step in 0..60 {
                if std::env::var("EDITS").is_ok() { eprintln!("step {step}"); }
                cx.transaction(|cx| for _ in 0..rng.random_range(1..4) { edit(cx, scene, &mut els, &mut rng); });
                if step % 2 == 0 {
                    let flat: Vec<_> = scene.preorder(cx).into_iter().map(|el| (el, scene.bounds_of(cx, el).map(px))).collect();
                    // Text with children: craft_layout's (and so equal).
                    if !stats.flat_laid_out() { assert!(!stats.flat_uncarried().is_empty()); continue; }
                    flat_runs += 1;
                    FLAT.with(|f| f.set(false));
                    let fresh = rebuilt(cx, scene);
                    let fresh_order = fresh.preorder(cx);
                    for ((el, rect), new) in flat.into_iter().zip(fresh_order) {
                        assert_eq!(rect, fresh.bounds_of(cx, new).map(px), "seed {seed} step {step}: bounds of {el:?}");
                    }
                    FLAT.with(|f| f.set(true));
                }
            }
        });
    }
    assert!(flat_runs > 100, "craft_flat laid out {flat_runs} of 1200 compared runs");
}

/// A fresh scene of `scene`'s inputs, its elements in the same preorder.
fn rebuilt(cx: &mut Cx, scene: Scene<Toy>) -> Scene<Toy> {
    let order = scene.preorder(cx);
    let (fresh, _) = <Scene<Toy>>::new(cx, Toy, cx.get(scene.styles, &ROOT).unwrap().clone(), cx[scene.root_value].clone(), cx[scene.window]);
    let mut map = BTreeMap::from([(ROOT, ROOT)]);
    for &el in &order[1..] {
        let node = cx.get(scene.nodes, &el).unwrap().clone();
        let parent = map[&scene.parent(cx, el).unwrap()];
        map.insert(el, fresh.add(cx, parent, cx.get(scene.styles, &el).unwrap().clone(), node.content));
    }
    fresh
}

fn random_style(rng: &mut impl Rng) -> Style {
    Style {
        font: rng.random_bool(0.3).then(|| rng.random_range(8..24)),
        color: rng.random_bool(0.3).then(|| rng.random_range(0..4)),
        row: rng.random_bool(0.5),
        width: rng.random_bool(0.2).then(|| rng.random_range(20..200)),
        fill: rng.random_bool(0.15),
        pad: rng.random_range(0..4),
        gap: rng.random_range(0..3),
    }
}

fn edit(cx: &mut Cx, scene: Scene<Toy>, els: &mut Vec<El>, rng: &mut impl Rng) {
    els.retain(|el| cx.get(scene.nodes, el).is_some());
    let pick = |rng: &mut dyn rand::RngCore, els: &[El]| els[rng.random_range(0..els.len())];
    match rng.random_range(0..10) {
        0..=3 => {
            let parent = pick(rng, els);
            let at = rng.random_range(0..3);
            let content = rng.random_bool(0.5).then(|| "x".repeat(rng.random_range(1..8)));
            let st = random_style(rng);
            let el = scene.insert(cx, parent, at, st.clone(), content.clone());
            if std::env::var("EDITS").is_ok() { eprintln!("  insert {el:?} < {parent:?} @{at} {st:?} {content:?}"); }
            els.push(el);
        }
        4 | 5 => { let el = pick(rng, els); let st = random_style(rng); if std::env::var("EDITS").is_ok() { eprintln!("  style {el:?} {st:?}"); } scene.set_style(cx, el, st); }
        6 => {
            let el = pick(rng, els);
            if el != ROOT { let c = rng.random_bool(0.7).then(|| "y".repeat(rng.random_range(1..8))); if std::env::var("EDITS").is_ok() { eprintln!("  content {el:?} {c:?}"); } scene.set_content(cx, el, c); }
        }
        7 => {
            let (el, parent) = (pick(rng, els), pick(rng, els));
            if el != ROOT && !scene.is_below(cx, parent, el) { let at = rng.random_range(0..3); if std::env::var("EDITS").is_ok() { eprintln!("  move {el:?} < {parent:?} @{at}"); } scene.move_to(cx, el, parent, at); }
        }
        8 => { let el = pick(rng, els); if el != ROOT && rng.random_bool(0.5) { if std::env::var("EDITS").is_ok() { eprintln!("  remove {el:?}"); } scene.remove(cx, el); } }
        _ => {
            if rng.random_bool(0.3) { cx.set(scene.root_value, Resolved { font: rng.random_range(8..14), color: rng.random_range(0..3) }); }
            if rng.random_bool(0.2) { cx.set(scene.window, Xy::new(Lu::px(rng.random_range(200..900)), Lu::px(600))); }
        }
    }
}

/// The scene's styles and rectangles against a fresh scene of the same
/// inputs, element by element.
fn check(cx: &mut Cx, scene: Scene<Toy>, seed: u64, step: usize) {
    let order = scene.preorder(cx);
    let (fresh, _) = <Scene<Toy>>::new(cx, Toy, cx.get(scene.styles, &ROOT).unwrap().clone(), cx[scene.root_value].clone(), cx[scene.window]);
    let mut map = BTreeMap::from([(ROOT, ROOT)]);
    for &el in &order[1..] {
        let node = cx.get(scene.nodes, &el).unwrap().clone();
        let parent = map[&scene.parent(cx, el).unwrap()];
        map.insert(el, fresh.add(cx, parent, cx.get(scene.styles, &el).unwrap().clone(), node.content));
    }
    for &el in &order {
        let (old, new) = (el, map[&el]);
        assert_eq!(scene.style_of(cx, old), fresh.style_of(cx, new), "seed {seed} step {step}: style of {old:?}");
        assert_eq!(scene.bounds_of(cx, old).map(px), fresh.bounds_of(cx, new).map(px), "seed {seed} step {step}: bounds of {old:?}");
    }
    #[cfg(feature = "oracle")]
    assert_eq!(cx.__oracle(), Vec::<String>::new(), "seed {seed} step {step}: the engine's invariants");
    // Nothing left of removed elements.
    assert_eq!(cx.len(scene.resolved), order.len(), "seed {seed} step {step}: resolved entries");
    { scene.lay_out(cx); let rects = scene.rects(cx); assert_eq!((0..scene.space(cx).len() as u32).filter(|&s| rects.get(s).is_some()).count(), order.len(), "seed {seed} step {step}: bounds entries"); }
}

/// One edit in a long list costs what it reaches: one style computed, one
/// node updated, no rebuild.
#[test]
fn one_edit_in_a_long_list_stays_local() {
    root(|cx| {
        let (scene, stats) = new_scene(cx);
        let list = scene.add(cx, ROOT, Style::default(), None);
        let rows: Vec<El> = (0..1000).map(|i| scene.add(cx, list, Style::default(), text(&format!("row {i}")))).collect();
        let last = *rows.last().unwrap();
        let last_box = cx.derive(move |cx| scene.bounds_of(cx, last).map(px));
        let first_y = cx[last_box].unwrap()[1];
        assert_eq!(stats.last_run().added, 1001);

        // A color: one style, no node.
        scene.set_style(cx, rows[500], Style { color: Some(2), ..Style::default() });
        let _ = cx[last_box];
        let _ = scene.style_of(cx, rows[500]);
        assert_eq!(stats.styles_computed(), 1);
        assert_eq!((stats.last_run().added, stats.last_run().updated, stats.last_run().published), (0, 1, 0));

        // A bigger font on row 500: it and the rows after it move down.
        scene.set_style(cx, rows[500], Style { font: Some(20), ..Style::default() });
        assert_eq!(cx[last_box].unwrap()[1], first_y + 10);
        assert_eq!(stats.styles_computed(), 1);
        assert_eq!((stats.last_run().added, stats.last_run().updated), (0, 1));

        // An insertion at the front: one node attached in its place (the
        // solver is told of it; nothing is reordered).
        let runs = stats.layout_runs();
        let new = scene.insert(cx, list, 0, Style::default(), text("new"));
        assert_eq!(scene.bounds_of(cx, new).map(|r| px(r)[1]), Some(4));
        assert_eq!(stats.layout_runs(), runs + 1);
        assert_eq!((stats.last_run().added, stats.last_run().reordered), (1, 0));
    });
}

/// A parent that stops being a free layout (a text, here, that loses its
/// content) frees its children: craft_flat declares them again, as items
/// of its new layout.
#[test]
fn a_parent_no_longer_free_takes_its_children_back() {
    let mut out = Vec::new();
    for flat in [false, true] {
        root(|cx| {
            FLAT.with(|f| f.set(flat));
            let (scene, stats) = <Scene<Toy>>::new(cx, Toy, Style { pad: 4, ..Style::default() }, BASE, window());
            let holder = scene.add(cx, ROOT, Style { row: true, width: Some(48), pad: 3, ..Style::default() }, text("xxx"));
            let inner = scene.add(cx, holder, Style { row: true, fill: true, pad: 2, ..Style::default() }, None);
            let _ = scene.bounds_of(cx, holder);
            scene.set_content(cx, holder, None);
            out.push((scene.bounds_of(cx, holder).map(px), scene.bounds_of(cx, inner).map(px)));
            assert_eq!(stats.flat_laid_out(), flat);
        });
    }
    assert_eq!(out[0], out[1]);
    assert_eq!(out[0], (Some([4, 4, 48, 10]), Some([7, 7, 42, 4])));
}
