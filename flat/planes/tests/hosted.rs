//! craft_flat's engine hosted in craft_planes: a layout edited step by step
//! publishes exactly the rectangles craft_flat's own walk gives its tree,
//! that tree equals one built from scratch from the inputs, a reader of one
//! rectangle runs again only when it changes, and an edit costs what it
//! reaches.

use craft_flat::{Align, Bound, Rule, Arrange as FlatArrange, Decl, Frame, Grid, Item, Leaf, Len, PX, Size, Spec, Stack, Text, Tree};
use craft_flat_planes::{Cx, Id, Layout, Rect, ROOT};
use craft_flat_planes::craft_planes::Dynamic;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

#[path = "../../tests/common/mod.rs"]
mod common;

fn length(rng: &mut StdRng) -> Len { PX * rng.random_range(0..60) + rng.random_range(0..4) * (PX / 4) }

fn random_frame(rng: &mut StdRng) -> Frame {
    let size = |rng: &mut StdRng| match rng.random_range(0..7) {
        0 | 1 => Size::Px(length(rng)),
        2 | 3 => Size::Fill,
        4 => Size::Frac(rng.random_range(0..65536)),
        _ => Size::Fit,
    };
    let pad = |rng: &mut StdRng| if rng.random_range(0..3) == 0 { PX * rng.random_range(0..8) } else { 0 };
    let bound = |rng: &mut StdRng| match rng.random_range(0..4) { 0 => Some(Bound::Px(length(rng))), 1 => Some(Bound::Fill), _ => None };
    // Min-content along x, as craft_ui uses it.
    let bound_x = |rng: &mut StdRng| match rng.random_range(0..5) { 0 => Some(Bound::Px(length(rng))), 1 => Some(Bound::Fill), 2 => Some(Bound::MinContent), _ => None };
    let min_x = |rng: &mut StdRng| if rng.random_range(0..6) == 0 { Some(Bound::Automatic) } else { bound_x(rng) };
    let rule = |rng: &mut StdRng| Rule { content_unit: rng.random_range(0..4) == 0, stretch: rng.random_range(0..4) == 0 };
    let frame = Frame { size: [size(rng), size(rng)], padding: [[pad(rng), pad(rng)], [pad(rng), pad(rng)]], min: [min_x(rng), if rng.random_range(0..6) == 0 { Some(Bound::Automatic) } else { bound(rng) }], max: [bound_x(rng), bound(rng)], hidden: rng.random_range(0..12) == 0, rule: [rule(rng), rule(rng)], flipped: [rng.random_range(0..6) == 0, rng.random_range(0..6) == 0], shape: craft_flat::geometry::Shape::NONE };
    frame
}

fn random_item(rng: &mut StdRng) -> Item {
    let mut align = || match rng.random_range(0..6) { 0 => Align::Center, 1 => Align::End, _ => Align::Start };
    let align = [align(), align()];
    // Weights: mostly one share, sometimes none, a fraction or several.
    let fill_weight = match rng.random_range(0..8) { 0 => 0, 1 => PX / 2 + rng.random_range(0..PX), 2 => PX * rng.random_range(2..4), _ => PX };
    // Margins: mostly none, else a few pixels, now and then negative.
    let mut margin = || match rng.random_range(0..10) { 0..=6 => 0, 7 | 8 => PX * rng.random_range(1..8) / 2, _ => -PX * rng.random_range(1..6) / 2 };
    let margin = [[margin(), margin()], [margin(), margin()]];
    // Now and then placed freely, its margins moving it half the time.
    let free = rng.random_range(0..8) == 0;
    let free_margins = free && rng.random_range(0..2) == 0;
    // Free ones placed at a point now and then.
    let mut at = |rng: &mut StdRng| match rng.random_range(0..8) {
        0 => Some(craft_flat::Place { at: craft_flat::At::Px(length(rng) / 2), anchor: [0, 32768, 65536, 16384][rng.random_range(0..4)] }),
        1 => Some(craft_flat::Place { at: craft_flat::At::FromEnd(length(rng) / 2), anchor: [0, 32768, 65536][rng.random_range(0..3)] }),
        2 => Some(craft_flat::Place { at: craft_flat::At::Frac(rng.random_range(0..65537)), anchor: [0, 32768, 65536][rng.random_range(0..3)] }),
        _ => None,
    };
    let place = if free { [at(rng), at(rng)] } else { [None; 2] };
    Item { align, fill_weight, margin, free, free_margins, place, ..Item::default() }
}

fn random_arrange(rng: &mut StdRng) -> FlatArrange {
    match rng.random_range(0..9) { 0 => FlatArrange::Center, 1 => FlatArrange::End, 2 => FlatArrange::SpaceBetween, 3 => FlatArrange::SpaceAround, 4 => FlatArrange::SpaceEvenly, _ => FlatArrange::Start }
}

fn random_stack(rng: &mut StdRng) -> Stack {
    if rng.random_range(0..4) == 0 { return Stack::DEFAULT; }
    Stack {
        frame: random_frame(rng),
        axis: rng.random_range(0..2),
        gap: if rng.random_range(0..2) == 0 { 0 } else { PX * rng.random_range(0..6) },
        arrange: random_arrange(rng),
        wrap: None,
        line_align: FlatArrange::Start,
        line_stretch: false,
        balance: false,
        last_line: None,
    }
}

fn random_grid(rng: &mut StdRng) -> Grid {
    let track = |rng: &mut StdRng| match rng.random_range(0..3) {
        0 => craft_flat::Track::Px(length(rng)),
        1 => craft_flat::Track::Fr(rng.random_range(1..4)),
        _ => craft_flat::Track::Content,
    };
    let template = (rng.random_range(0..2) == 0).then(|| [track(rng), track(rng), track(rng), track(rng)]);
    let mut frame = random_frame(rng);
    // A template's grid fills or is fixed across: how craft_layout sizes a
    // template that fits its content (flexible and content columns at once)
    // is its own, not pinned here.
    if template.is_some() && frame.size[0] == Size::Fit { frame.size[0] = Size::Fill; }
    let columns = rng.random_range(1..5);
    // The template's first `columns` tracks, as the grid once read them.
    let template = template.and_then(|t| craft_flat::Tracks::new(&t[..columns as usize]));
    Grid { frame, columns, gap: [PX * rng.random_range(0..6), PX * rng.random_range(0..6)], template, ..Grid::DEFAULT }
}

/// A row that wraps, its lines `wrap` apart.
fn random_wrap(rng: &mut StdRng) -> Stack {
    let line_align = if rng.random_range(0..2) == 0 { FlatArrange::Start } else { random_arrange(rng) };
    Stack { axis: rng.random_range(0..2), wrap: Some(PX * rng.random_range(0..6)), line_align, line_stretch: rng.random_range(0..4) == 0, ..random_stack(rng) }
}


fn random_leaf(rng: &mut StdRng) -> Leaf {
    if rng.random_range(0..4) == 0 { return Leaf::DEFAULT; }
    Leaf { frame: random_frame(rng), content: (rng.random_range(0..2) == 0).then(|| [length(rng), length(rng)]) }
}

fn random_text(rng: &mut StdRng) -> Text {
    Text { frame: random_frame(rng), line: PX * rng.random_range(8..20), space: PX * rng.random_range(0..6) }
}

fn random_words(rng: &mut StdRng) -> Vec<Len> {
    (0..rng.random_range(1..12)).map(|_| PX * rng.random_range(1..60) + rng.random_range(0..4) * (PX / 4)).collect()
}

fn random_spec(rng: &mut StdRng) -> Spec {
    let decl = match rng.random_range(0..10) {
        0..=2 => Decl::Stack(random_stack(rng)),
        3 => Decl::Stack(random_wrap(rng)),
        4 => Decl::Grid(random_grid(rng)),
        5 | 6 => Decl::Text(random_text(rng)),
        _ => Decl::Leaf(random_leaf(rng)),
    };
    let item = if rng.random_range(0..2) == 0 { Item::default() } else { random_item(rng) };
    Spec { decl, item }
}

fn container(spec: &Spec) -> bool { matches!(spec.decl, Decl::Stack(_) | Decl::Grid(_)) }

/// The rectangles of a craft_flat tree built from scratch from the layout's
/// inputs, by node.
fn from_scratch(cx: &Cx, layout: &Layout, window: [Len; 2]) -> BTreeMap<Id, Rect> {
    let root = cx.get(layout.nodes, &ROOT).unwrap();
    let (mut tree, node) = Tree::new(root.spec);
    let mut ids = BTreeMap::new();
    ids.insert(node.slot(), ROOT);
    let mut stack = vec![(ROOT, node)];
    while let Some((id, node)) = stack.pop() {
        for &c in cx.get(layout.children, &id).into_iter().flatten() {
            let e = cx.get(layout.nodes, &c).unwrap();
            let made = match e.spec.decl { Decl::Text(t) => tree.add_text(node, None, t, e.spec.item, &e.words), _ => tree.add(node, None, e.spec) };
            if let Some(n) = made { ids.insert(n.slot(), c); stack.push((c, n)); }
        }
    }
    tree.solve(window);
    let mut out = BTreeMap::new();
    tree.walk(|n, r| { out.insert(ids[&n.slot()], r); });
    out
}

/// The rectangles the projection holds, by node.
fn published(cx: &Cx, layout: &Layout) -> BTreeMap<Id, Rect> {
    layout.preorder(cx).into_iter().filter_map(|id| Some((id, layout.bounds_of(cx, id)?))).collect()
}

#[test]
fn edits_publish_what_the_engine_walks_and_equal_a_tree_from_scratch() {
    let seeds: u64 = std::env::var("SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(200);
    let (mut walked_total, mut published_total, mut steps) = (0usize, 0usize, 0usize);
    let (mut engine_differs, mut solve_differs, mut structure_differs, mut cycles) = (0, 0, 0, 0);
    let only: Option<u64> = std::env::var("SEED").ok().and_then(|s| s.parse().ok());
    for seed in 0..seeds {
        if only.is_some_and(|o| o != seed) { continue; }
        let mut rng = StdRng::seed_from_u64(seed);
        let mut cx = Cx::new();
        let mut window = [PX * rng.random_range(100..600), PX * rng.random_range(100..600)];
        let (layout, stats) = Layout::<Dynamic>::new(&mut cx, Stack { frame: Frame { size: [Size::Fill, Size::Fill], ..Frame::DEFAULT }, ..Stack::DEFAULT }, window);
        cx[layout.window] = window;
        let mut ids = vec![ROOT];
        for _ in 0..rng.random_range(1..40) {
            let parents: Vec<Id> = ids.iter().copied().filter(|id| container(&cx.get(layout.nodes, id).unwrap().spec)).collect();
            let parent = parents[rng.random_range(0..parents.len())];
            let spec = random_spec(&mut rng);
            let words = random_words(&mut rng);
            ids.push(layout.add(&mut cx, parent, spec, &words));
        }
        for step in 0..30 {
            let before = (snapshot(&cx, &layout), window);
            for _ in 0..rng.random_range(1..4) {
                ids.retain(|id| cx.get(layout.nodes, id).is_some());
                let id = ids[rng.random_range(0..ids.len())];
                let op = rng.random_range(0..12);
                if only.is_some() && step >= 0 { eprintln!("step {step}: op {op} on {id:?}"); }
                match op {
                    0 | 1 => {
                        let parents: Vec<Id> = ids.iter().copied().filter(|id| container(&cx.get(layout.nodes, id).unwrap().spec)).collect();
                        let parent = parents[rng.random_range(0..parents.len())];
                        let at = rng.random_range(0..=cx.get(layout.children, &parent).unwrap().len());
                        let spec = random_spec(&mut rng);
                        let words = random_words(&mut rng);
                        ids.push(layout.insert(&mut cx, parent, at, spec, &words));
                    }
                    2 if id != ROOT => layout.remove(&mut cx, id),
                    3 if id != ROOT => {
                        let parents: Vec<Id> = ids.iter().copied().filter(|p| container(&cx.get(layout.nodes, p).unwrap().spec) && !layout.is_below(&cx, *p, id)).collect();
                        if parents.is_empty() { continue; }
                        let parent = parents[rng.random_range(0..parents.len())];
                        let at = rng.random_range(0..=cx.get(layout.children, &parent).unwrap().len());
                        layout.move_to(&mut cx, id, parent, at);
                    }
                    4 => {
                        // Another declaration of the same kind.
                        let mut spec = cx.get(layout.nodes, &id).unwrap().spec;
                        let fresh = random_spec(&mut rng);
                        if std::mem::discriminant(&fresh.decl) == std::mem::discriminant(&spec.decl) { spec = fresh; } else { spec.item = fresh.item; }
                        layout.set_spec(&mut cx, id, spec);
                    }
                    5 if id != ROOT => layout.set_spec(&mut cx, id, random_spec(&mut rng)),
                    6 | 7 => { let words = random_words(&mut rng); layout.set_words(&mut cx, id, &words); }
                    8 => {
                        // Hidden or shown.
                        let mut spec = cx.get(layout.nodes, &id).unwrap().spec;
                        let frame = match &mut spec.decl { Decl::Stack(s) => &mut s.frame, Decl::Leaf(l) => &mut l.frame, Decl::Text(t) => &mut t.frame, Decl::Grid(g) => &mut g.frame };
                        frame.hidden = !frame.hidden;
                        layout.set_spec(&mut cx, id, spec);
                    }
                    9 if rng.random_range(0..4) == 0 => {
                        window = [PX * rng.random_range(100..600), PX * rng.random_range(100..600)];
                        cx[layout.window] = window;
                    }
                    _ => {
                        // A child list reordered.
                        let parent = cx.get(layout.nodes, &id).unwrap().parent.unwrap_or(ROOT);
                        let n = cx.get(layout.children, &parent).unwrap().len();
                        if n > 1 { let child = cx.get(layout.children, &parent).unwrap()[rng.random_range(0..n)]; layout.move_to(&mut cx, child, parent, rng.random_range(0..n)); }
                    }
                }
            }
            if only.is_some() && std::env::var("DUMP").is_ok_and(|d| d == step.to_string()) {
                for id in layout.preorder(&cx) {
                    let e = cx.get(layout.nodes, &id).unwrap();
                    eprintln!("{id:?} parent {:?} kids {:?} {:?} item {:?}", e.parent, cx.get(layout.children, &id).unwrap(), e.spec.decl, e.spec.item);
                }
            }
            let got = published(&cx, &layout);
            let bad = stats.__check();
            assert!(bad.is_empty(), "seed {seed} step {step}: {bad:?}");
            let run = stats.last_run();
            steps += 1;
            walked_total += run.walked;
            published_total += run.published;
            // Exactly what craft_flat's own walk gives the rule's tree.
            let walked = stats.walked();
            assert_eq!(got, walked, "seed {seed} step {step}: the projection against the engine's walk ({run:?})");
            // That tree equals one built from scratch from the inputs.
            let scratch = from_scratch(&cx, &layout, window);
            if walked != scratch {
                engine_differs += 1;
                eprintln!("seed {seed} step {step}: incremental differs");
                if only.is_some() {
                    for (id, r) in &walked { if scratch.get(id) != Some(r) { eprintln!("  {id:?}: incremental {r:?}, scratch {:?}", scratch.get(id)); } }
                    for id in scratch.keys() { if !walked.contains_key(id) { eprintln!("  {id:?}: only from scratch"); } }
                }
                // The rule's own tree solved from scratch: equal to the one
                // built from the inputs, the engine's incremental solve is
                // what differs; else the rule built another tree.
                let own = stats.__solved_from_scratch();
                if own == scratch {
                    // A cycle LayoutTree reports: a fixed point that depends
                    // on history, not compared. Else craft_flat's defect.
                    let now = snapshot(&cx, &layout);
                    if cyclic(&now, window) { cycles += 1; } else { solve_differs += 1; }
                    if std::env::var("MINIMIZE").is_ok() { minimize(before.0, before.1, now, window); }
                } else {
                    eprintln!("seed {seed} step {step}: the rule's tree is not the inputs' tree");
                    for (id, (kids, spec, words)) in stats.__structure() {
                        let e = cx.get(layout.nodes, &id).unwrap();
                        let want: Vec<Id> = cx.get(layout.children, &id).unwrap().clone();
                        let item = |s: &Spec| s.item;
                        if kids != want && container(&e.spec) { eprintln!("  {id:?}: children {kids:?}, inputs {want:?}"); }
                        if spec.decl != e.spec.decl || item(&spec) != item(&e.spec) { eprintln!("  {id:?}: spec {spec:?}, inputs {:?}", e.spec); }
                        if matches!(e.spec.decl, Decl::Text(_)) && words != e.words { eprintln!("  {id:?}: words differ"); }
                    }
                    structure_differs += 1;
                }
                break;
            }
        }
    }
    println!("{steps} steps: {walked_total} rectangles walked, {published_total} published; {engine_differs} incremental trees differing from scratch: {cycles} where LayoutTree reports a cycle, {solve_differs} by craft_flat's incremental solve, {structure_differs} by the rule's tree");
    assert_eq!(structure_differs, 0, "the rule's tree is the inputs' tree");
    assert_eq!(solve_differs, 0, "craft_flat's incremental solve equals its solve from scratch where there is no cycle");
}

/// A column of `n` rows, each a wrapping text that fills the row and a
/// 24 px icon, in a 400 px window: the texts.
fn list(cx: &mut Cx, n: usize) -> (Layout, craft_flat_planes::Stats, Vec<Id>) {
    let (layout, stats) = Layout::<Dynamic>::new(cx, Stack { frame: Frame { size: [Size::Fill, Size::Fill], ..Frame::DEFAULT }, ..Stack::DEFAULT }, [400 * PX, 600 * PX]);
    let column = layout.add(cx, ROOT, Stack::DEFAULT, &[]);
    let mut texts = Vec::new();
    for i in 0..n {
        let row = layout.add(cx, column, Stack { axis: 0, gap: 8 * PX, ..Stack::DEFAULT }, &[]);
        let words: Vec<Len> = (0..4 + i % 5).map(|w| PX * (20 + ((i + w) % 30) as i64)).collect();
        texts.push(layout.add(cx, row, Text { frame: Frame { size: [Size::Fill, Size::Fit], ..Frame::DEFAULT }, ..Text::DEFAULT }, &words));
        layout.add(cx, row, Leaf { frame: Frame { size: [Size::Px(24 * PX), Size::Px(24 * PX)], ..Frame::DEFAULT }, content: None }, &[]);
    }
    (layout, stats, texts)
}

#[test]
fn an_edit_costs_what_it_reaches() {
    let mut cx = Cx::new();
    let (layout, stats, texts) = list(&mut cx, 1000);
    assert!(layout.bounds_of(&cx, texts[0]).is_some());
    let all = stats.last_run();
    // A text edited to as many lines: its row keeps its height.
    let mut words = cx.get(layout.nodes, &texts[500]).unwrap().words.clone();
    words[0] += PX;
    layout.set_words(&mut cx, texts[500], &words);
    layout.bounds_of(&cx, texts[500]);
    let same = stats.last_run();
    // To more lines: its row grows, and every row below it moves.
    let long: Vec<Len> = (0..40).map(|w| PX * (30 + w % 7)).collect();
    layout.set_words(&mut cx, texts[700], &long);
    layout.bounds_of(&cx, texts[700]);
    let grown = stats.last_run();
    println!("built: {all:?}\nas many lines: {same:?}\nmore lines: {grown:?}");
    assert!(same.laid_out <= 4 && same.walked <= 4 && same.published <= 1, "{same:?}");
    assert!(grown.laid_out <= 8, "{grown:?}");
    // The rows below the grown one move (299 rows of 3 nodes), and only they.
    assert!(grown.published <= 3 * 300 + 4, "{grown:?}");
}

#[test]
fn a_reader_of_one_rectangle_runs_when_it_changes() {
    let mut cx = Cx::new();
    let (layout, _, texts) = list(&mut cx, 50);
    let runs = Rc::new(Cell::new(0));
    let r = runs.clone();
    let watched = texts[40];
    let reader = cx.derive(move |cx| { r.set(r.get() + 1); layout.bounds_of(cx, watched) });
    let first = cx[reader];
    assert!(first.is_some());
    let base = runs.get();
    // An edit below it that does not move it: the reader stays.
    let mut words = cx.get(layout.nodes, &texts[45]).unwrap().words.clone();
    words[0] += PX;
    layout.set_words(&mut cx, texts[45], &words);
    assert_eq!(cx[reader], first);
    assert_eq!(runs.get(), base, "an edit below it");
    // An edit above it that grows a row: it moves, the reader runs once.
    let long: Vec<Len> = (0..40).map(|w| PX * (30 + w % 7)).collect();
    layout.set_words(&mut cx, texts[10], &long);
    let moved = cx[reader];
    assert_ne!(moved, first);
    assert_eq!(runs.get(), base + 1, "an edit above it");
    // Removing the grown row's text puts it back.
    let back = cx.get(layout.nodes, &texts[11]).unwrap().words.clone();
    layout.set_words(&mut cx, texts[10], &back);
    let _ = cx[reader];
    assert!(runs.get() <= base + 2);
}

/// The layout's tree as nodes in preorder: each one's parent (an index
/// before it), declaration and words; by id.
type Snapshot = Vec<(Id, Option<Id>, Spec, Vec<Len>)>;

fn snapshot(cx: &Cx, layout: &Layout) -> Snapshot {
    layout.preorder(cx).into_iter().map(|id| { let e = cx.get(layout.nodes, &id).unwrap(); (id, e.parent, e.spec, e.words.clone()) }).collect()
}

/// craft_flat trees of `nodes` (built in order, each under its parent):
/// rectangles by id, for a tree solved once in `window`.
fn build_tree(nodes: &Snapshot) -> (Tree, BTreeMap<Id, craft_flat::Node>) {
    let (mut tree, root) = Tree::new(nodes[0].2);
    let mut at = BTreeMap::new();
    at.insert(nodes[0].0, root);
    for (id, parent, spec, words) in &nodes[1..] {
        let Some(&p) = parent.and_then(|p| at.get(&p)) else { continue };
        let made = match spec.decl { Decl::Text(t) => tree.add_text(p, None, t, spec.item, words), _ => tree.add(p, None, *spec) };
        if let Some(n) = made { at.insert(*id, n); }
    }
    (tree, at)
}

fn rects(tree: &Tree, at: &BTreeMap<Id, craft_flat::Node>) -> BTreeMap<Id, Rect> {
    let back: BTreeMap<usize, Id> = at.iter().map(|(id, n)| (n.slot(), *id)).collect();
    let mut out = BTreeMap::new();
    tree.walk(|n, r| { out.insert(back[&n.slot()], r); });
    out
}

/// Whether going from `before` to `after` (one node added, specs or words
/// changed, the window changed) incrementally gives other rectangles than
/// `after` from scratch.
fn differs(before: &Snapshot, wb: [Len; 2], after: &Snapshot, wa: [Len; 2]) -> bool {
    let (mut tree, mut at) = build_tree(before);
    tree.solve(wb);
    // The added nodes, under their parents, at their places.
    for (k, (id, parent, spec, words)) in after.iter().enumerate() {
        if at.contains_key(id) {
            let old = before.iter().find(|n| n.0 == *id).unwrap();
            if old.2 != *spec { if !tree.set(at[id], *spec) { return false; } }
            if old.3 != *words { tree.set_words(at[id], words); }
            continue;
        }
        let Some(&p) = parent.and_then(|p| at.get(&p)) else { continue };
        // Before the next sibling already in the tree.
        let next = after[k + 1..].iter().find(|n| n.1 == *parent && at.contains_key(&n.0)).map(|n| at[&n.0]);
        let made = match spec.decl { Decl::Text(t) => tree.add_text(p, next, t, spec.item, words), _ => tree.add(p, next, *spec) };
        if let Some(n) = made { at.insert(*id, n); }
    }
    // Moves, as the rule applies them: each parent's children from the last
    // back, each before the one placed after it, one in place left alone.
    for (pid, _, _, _) in after.iter() {
        let Some(&pn) = at.get(pid) else { continue };
        let mut next: Option<craft_flat::Node> = None;
        for (id, _, _, _) in after.iter().filter(|n| n.1 == Some(*pid)).collect::<Vec<_>>().into_iter().rev() {
            let Some(&n) = at.get(id) else { continue };
            if tree.parent(n) != Some(pn) || tree.next_sibling(n) != next { if !tree.move_to(n, pn, next) { return false; } }
            next = Some(n);
        }
    }
    tree.solve(wa);
    let incremental = rects(&tree, &at);
    let (mut fresh, fat) = build_tree(after);
    fresh.solve(wa);
    incremental != rects(&fresh, &fat)
}

/// Removes subtrees (from both snapshots) while the incremental solve
/// still differs; prints what is left.
fn minimize(mut before: Snapshot, wb: [Len; 2], mut after: Snapshot, wa: [Len; 2]) {
    assert!(differs(&before, wb, &after, wa), "not reproduced on a plain tree");
    let below = |nodes: &Snapshot, top: Id| -> Vec<Id> {
        let mut out = vec![top];
        let mut k = 0;
        while k < out.len() { let p = out[k]; out.extend(nodes.iter().filter(|n| n.1 == Some(p)).map(|n| n.0)); k += 1; }
        out
    };
    loop {
        let mut shrunk = false;
        for id in after.iter().map(|n| n.0).skip(1).collect::<Vec<_>>() {
            let gone = below(&after, id);
            let b: Snapshot = before.iter().filter(|n| !gone.contains(&n.0)).cloned().collect();
            let a: Snapshot = after.iter().filter(|n| !gone.contains(&n.0)).cloned().collect();
            if a.len() < after.len() && differs(&b, wb, &a, wa) { before = b; after = a; shrunk = true; }
        }
        // Declarations made plain where it still differs.
        if !shrunk { break; }
    }
    eprintln!("minimized: window {wb:?} -> {wa:?}");
    for n in &after { eprintln!("  {:?} under {:?}: {:?} words {:?}{}", n.0, n.1, n.2, n.3, if before.iter().any(|b| b.0 == n.0) { "" } else { "   <- added" }); }
    let (mut tree, at) = build_tree(&after);
    tree.solve(wa);
    eprintln!("  from scratch: {:?}", rects(&tree, &at));
    use std::sync::atomic::Ordering::Relaxed;
    craft_flat::engine::NOT_CONVERGED.store(false, Relaxed);
    let (mut t, a) = build_tree(&before);
    t.solve(wb);
    let quiet = !craft_flat::engine::NOT_CONVERGED.load(Relaxed);
    differs(&before, wb, &after, wa);
    eprintln!("  first solve converged: {quiet}; incremental converged: {}", !craft_flat::engine::NOT_CONVERGED.load(Relaxed));
    eprintln!("  LayoutTree reports a cycle: {}", cyclic(&after, wa));
    let _ = (&mut t, a);
}

/// Whether craft_layout's `LayoutTree` reports a cycle laying `nodes` out
/// in `window`: lengths that read each other (a column wrap whose children
/// fill across, `docs/history/STORAGE.md` §6e), whose fixed point can depend on where a
/// solve starts, so incremental and from-scratch solves are not compared
/// there (as `flat/tests/parity.rs` does not compare them).
fn cyclic(nodes: &Snapshot, window: [Len; 2]) -> bool {
    use craft_layout::{LayoutTree, Lu, NodeId, Xy};
    let mut lt: LayoutTree<common::Content> = LayoutTree::new();
    let r = lt.root();
    lt.update_node_params(&r, common::params(&nodes[0].2)).unwrap();
    let mut handles: BTreeMap<Id, NodeId> = BTreeMap::new();
    handles.insert(nodes[0].0, r.into());
    for (id, parent, spec, words) in &nodes[1..] {
        // Under a node that holds no children: laid out by neither.
        let Some(p) = *parent else { continue };
        let Some(&q) = handles.get(&p) else { continue };
        if !nodes.iter().any(|n| n.0 == p && container(&n.2)) { continue; }
        let content = match spec.decl {
            Decl::Text(text) => Some(common::Content::Words { words: words.clone(), space: text.space, line: text.line }),
            Decl::Leaf(Leaf { content: Some(size), .. }) => Some(common::Content::Fixed(size)),
            _ => None,
        };
        let n: NodeId = match content { Some(c) => lt.add_node_with_context(&q, common::params(spec), c), None => lt.add_node(&q, common::params(spec)) }.unwrap().into();
        handles.insert(*id, n);
    }
    lt.solve_layout_with_measure(Xy::new(common::lu(window[0]), common::lu(window[1])), |_, c, wrap| c.map_or(Xy::new(Lu::ZERO, Lu::ZERO), |c| common::measure(c, wrap))).is_err()
        || lt.warnings().iter().any(|w| format!("{w:?}").contains("Cycle"))
}
