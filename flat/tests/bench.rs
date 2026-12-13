//! The prototype against `craft_layout`'s `LayoutTree` for speed and
//! memory: the same trees built in both, the same edits made to both, timed
//! (the median of several runs) and their live heap counted. The rectangles
//! are checked alike first, so both do the same work. From `flat/`:
//! `cargo test --release --test bench -- --nocapture --test-threads 1`

mod common;
use common::*;

use craft_flat::{Decl, Frame, Grid, Item, Leaf, Len, Node, PX, Size, Spec, Stack, Text, Tree};
use craft_layout::{LayoutTree, Lu, NodeId, Xy};
use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::HashMap;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};

struct Counting;

static LIVE: AtomicIsize = AtomicIsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LIVE.fetch_add(layout.size() as isize, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size() as isize, Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        LIVE.fetch_add(size as isize - layout.size() as isize, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn live() -> isize { LIVE.load(Ordering::Relaxed) }

/// One of the two engines, built and edited through the same calls.
trait Engine {
    fn add(&mut self, parent: usize, spec: Spec, words: Option<&[Len]>) -> usize;
    fn set_words(&mut self, node: usize, words: &[Len]);
    fn solve(&mut self, window: [Len; 2]);
    /// Every node's rectangle, by index, as x0 x1 y0 y1.
    fn rects(&self) -> Vec<[Len; 4]>;
}

struct Flat { tree: Tree, nodes: Vec<Node> }

impl Flat {
    fn new(root: Stack) -> Self { let (tree, r) = Tree::new(root); Flat { tree, nodes: vec![r] } }
}

impl Engine for Flat {
    fn add(&mut self, parent: usize, spec: Spec, words: Option<&[Len]>) -> usize {
        let p = self.nodes[parent];
        let node = match (spec.decl, words) {
            (Decl::Text(text), Some(words)) => self.tree.add_text(p, None, text, spec.item, words),
            _ => self.tree.add(p, None, spec),
        }.unwrap();
        self.nodes.push(node);
        self.nodes.len() - 1
    }
    fn set_words(&mut self, node: usize, words: &[Len]) { self.tree.set_words(self.nodes[node], words); }
    fn solve(&mut self, window: [Len; 2]) { self.tree.solve(window); }
    fn rects(&self) -> Vec<[Len; 4]> {
        let mut by: HashMap<Node, [Len; 4]> = HashMap::new();
        self.tree.walk(|node, rect| { by.insert(node, rect); });
        self.nodes.iter().map(|n| by[n]).collect()
    }
}

struct Layout_ { tree: LayoutTree<Content>, nodes: Vec<NodeId> }

impl Layout_ {
    fn new(root: Stack) -> Self {
        let mut tree: LayoutTree<Content> = LayoutTree::new();
        let r = tree.root();
        tree.update_node_params(&r, params(&root.into())).unwrap();
        Layout_ { tree, nodes: vec![r] }
    }
}

impl Engine for Layout_ {
    fn add(&mut self, parent: usize, spec: Spec, words: Option<&[Len]>) -> usize {
        let p = self.nodes[parent];
        let content = match (spec.decl, words) {
            (Decl::Text(text), Some(words)) => Some(Content::Words { words: words.to_vec(), space: text.space, line: text.line }),
            (Decl::Leaf(Leaf { content: Some(size), .. }), _) => Some(Content::Fixed(size)),
            _ => None,
        };
        let id: NodeId = match content {
            Some(content) => self.tree.add_node_with_context(&p, params(&spec), content),
            None => self.tree.add_node(&p, params(&spec)),
        }.unwrap().into();
        self.nodes.push(id);
        self.nodes.len() - 1
    }
    fn set_words(&mut self, node: usize, words: &[Len]) {
        let id = self.nodes[node];
        let Some(Content::Words { space, line, .. }) = self.tree.context(&id).unwrap() else { panic!("not a text") };
        let (space, line) = (*space, *line);
        self.tree.update_node_context(&id, Some(Content::Words { words: words.to_vec(), space, line })).unwrap();
    }
    fn solve(&mut self, window: [Len; 2]) {
        self.tree.solve_layout_with_measure(Xy::new(lu(window[0]), lu(window[1])), |_, content, wrap| {
            content.map_or(Xy::new(Lu::ZERO, Lu::ZERO), |c| measure(c, wrap))
        }).unwrap();
    }
    fn rects(&self) -> Vec<[Len; 4]> {
        self.nodes.iter().map(|id| { let r = self.tree.layout(id).unwrap(); [r.x[0], r.x[1], r.y[0], r.y[1]].map(|v| v.units()) }).collect()
    }
}

/// A scene: how to build it, and the texts its edits change.
struct Scene { texts: Vec<usize> }

/// A column of `n` rows, each a wrapping text that fills the row and a
/// 24 px icon: a list, as a UI's.
fn list(engine: &mut dyn Engine, n: usize) -> Scene {
    let column = engine.add(0, Stack::DEFAULT.into(), None);
    let mut texts = Vec::new();
    for i in 0..n {
        let row = engine.add(column, Stack { axis: 0, gap: 8 * PX, ..Stack::DEFAULT }.into(), None);
        let words: Vec<Len> = (0..4 + i % 5).map(|w| PX * (20 + ((i + w) % 30) as i64)).collect();
        texts.push(engine.add(row, Spec { decl: Decl::Text(Text { frame: Frame { size: [Size::Fill, Size::Fit], ..Frame::DEFAULT }, ..Text::DEFAULT }), item: Item::default() }, Some(&words)));
        engine.add(row, Leaf { frame: Frame { size: [Size::Px(24 * PX), Size::Px(24 * PX)], ..Frame::DEFAULT }, content: None }.into(), None);
    }
    Scene { texts }
}

/// A three-column grid of `n` cards, each a padded column of a title, a
/// body text and a wrapping row of five tags: a dashboard.
fn cards(engine: &mut dyn Engine, n: usize) -> Scene {
    let grid = engine.add(0, Grid { frame: Frame { size: [Size::Fill, Size::Fit], ..Frame::DEFAULT }, columns: 3, gap: [12 * PX, 12 * PX], template: None, ..Grid::DEFAULT }.into(), None);
    let mut texts = Vec::new();
    for i in 0..n {
        let card = engine.add(grid, Stack { frame: Frame { size: [Size::Fill, Size::Fit], padding: [[8 * PX, 8 * PX], [8 * PX, 8 * PX]], ..Frame::DEFAULT }, gap: 6 * PX, ..Stack::DEFAULT }.into(), None);
        engine.add(card, Leaf { frame: Frame { size: [Size::Fit, Size::Fit], ..Frame::DEFAULT }, content: Some([PX * (60 + (i % 40) as i64), 18 * PX]) }.into(), None);
        let words: Vec<Len> = (0..10 + i % 13).map(|w| PX * (18 + ((i * 7 + w) % 35) as i64)).collect();
        texts.push(engine.add(card, Spec { decl: Decl::Text(Text { frame: Frame { size: [Size::Fill, Size::Fit], ..Frame::DEFAULT }, ..Text::DEFAULT }), item: Item::default() }, Some(&words)));
        let tags = engine.add(card, Stack { frame: Frame { size: [Size::Fill, Size::Fit], ..Frame::DEFAULT }, axis: 0, gap: 4 * PX, wrap: Some(4 * PX), ..Stack::DEFAULT }.into(), None);
        for t in 0..5 {
            engine.add(tags, Leaf { frame: Frame { size: [Size::Fit, Size::Fit], padding: [[4 * PX, 4 * PX], [2 * PX, 2 * PX]], ..Frame::DEFAULT }, content: Some([PX * (24 + ((i + t * 11) % 40) as i64), 12 * PX]) }.into(), None);
        }
    }
    Scene { texts }
}

const ROOT: Stack = Stack { frame: Frame { size: [Size::Fill, Size::Fill], ..Frame::DEFAULT }, ..Stack::DEFAULT };
const WINDOW: [Len; 2] = [900 * PX, 700 * PX];

/// The median of `runs` timings of `f`, given the run's index.
/// Each sample times 64 calls (an even count, so alternating edits end
/// where they started) where one call is under 50 µs: the timer's own cost
/// then does not count.
fn median(runs: usize, mut f: impl FnMut(usize)) -> Duration {
    let t = Instant::now();
    f(0);
    f(1);
    let batch = if t.elapsed() < Duration::from_micros(100) { 64 } else { 1 };
    let mut times: Vec<Duration> = (0..runs).map(|_| {
        let t = Instant::now();
        for k in 0..batch.max(2) { f(k); }
        t.elapsed() / batch.max(2) as u32
    }).collect();
    times.sort();
    times[runs / 2]
}

/// What one engine measured on one scene.
struct Row { build: Duration, first: Duration, bytes: isize, nodes: usize, noop: Duration, same_lines: Duration, more_lines: Duration, resize: Duration }

fn run(make: fn() -> Box<dyn Engine>, scene: fn(&mut dyn Engine, usize) -> Scene, n: usize) -> (Row, Vec<[Len; 4]>) {
    let before = live();
    let t = Instant::now();
    let mut engine = make();
    let scene = scene(&mut *engine, n);
    let build = t.elapsed();
    let t = Instant::now();
    engine.solve(WINDOW);
    let first = t.elapsed();
    let bytes = live() - before;
    let nodes = engine.rects().len();
    let rects = engine.rects();
    // Medians of `BENCH_RUNS` runs (15 by default, so the suite stays quick;
    // raise it for a careful measurement).
    let runs: usize = std::env::var("BENCH_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(15);
    let noop = median(runs, |_| engine.solve(WINDOW));
    // A text edited to as many lines (one word a pixel wider, then back).
    let text = scene.texts[scene.texts.len() / 2];
    let words: Vec<Len> = (0..6).map(|w| PX * (20 + w)).collect();
    engine.set_words(text, &words);
    engine.solve(WINDOW);
    let same_lines = median(runs, |k| {
        let mut w = words.clone();
        w[0] += (k % 2) as Len * PX;
        engine.set_words(text, &w);
        engine.solve(WINDOW);
    });
    // A text edited to more lines and back: its row or card grows.
    let long: Vec<Len> = (0..60).map(|w| PX * (30 + w % 7)).collect();
    let more_lines = median(runs, |k| {
        engine.set_words(text, if k % 2 == 0 { &long } else { &words });
        engine.solve(WINDOW);
    });
    // The window 20 px narrower and back: every text wraps again.
    let resize = median(runs, |k| engine.solve([WINDOW[0] - (k % 2 == 0) as Len * 20 * PX, WINDOW[1]]));
    // Where the edits left it: a long text, a narrower window.
    engine.set_words(text, &long);
    engine.solve([WINDOW[0] - 20 * PX, WINDOW[1]]);
    let edited = engine.rects();
    drop(engine);
    (Row { build, first, bytes, nodes, noop, same_lines, more_lines, resize }, [rects, edited].concat())
}

fn us(d: Duration) -> String {
    let us = d.as_secs_f64() * 1e6;
    if us >= 1000.0 { format!("{:.2} ms", us / 1000.0) } else { format!("{us:.1} µs") }
}

fn compare(name: &str, scene: fn(&mut dyn Engine, usize) -> Scene, n: usize) {
    let (flat, ours) = run(|| Box::new(Flat::new(ROOT)), scene, n);
    let (layout, theirs) = run(|| Box::new(Layout_::new(ROOT)), scene, n);
    // The same rectangles, to a unit (float rounding in LayoutTree).
    let off = ours.iter().zip(&theirs).map(|(a, b)| (0..4).map(|e| (a[e] - b[e]).abs()).max().unwrap()).max().unwrap();
    assert!(off <= 1, "{name}: the engines disagree by {off} units");
    println!("\n{name} ({} nodes)", flat.nodes);
    println!("  {:<22} {:>12} {:>12} {:>8}", "", "craft_flat", "LayoutTree", "ratio");
    let line = |what: &str, a: Duration, b: Duration| println!("  {what:<22} {:>12} {:>12} {:>7.1}x", us(a), us(b), b.as_secs_f64() / a.as_secs_f64());
    line("build", flat.build, layout.build);
    line("first solve", flat.first, layout.first);
    line("solve, nothing edited", flat.noop, layout.noop);
    line("text edit, same lines", flat.same_lines, layout.same_lines);
    line("text edit, more lines", flat.more_lines, layout.more_lines);
    line("window resize", flat.resize, layout.resize);
    println!("  {:<22} {:>10} B {:>10} B {:>7.1}x", "heap per node", flat.bytes / flat.nodes as isize, layout.bytes / layout.nodes as isize, layout.bytes as f64 / flat.bytes as f64);
}

// One test a size, run side by side.
#[test]
fn speed_and_memory_list_1k() { compare("list of 1000 rows", list, 1_000); }
#[test]
fn speed_and_memory_list_10k() { compare("list of 10000 rows", list, 10_000); }
#[test]
fn speed_and_memory_grid_300() { compare("grid of 300 cards", cards, 300); }
#[test]
fn speed_and_memory_grid_3k() { compare("grid of 3000 cards", cards, 3_000); }

/// For a profiler: same-lines text edits in a list of 10,000 rows.
#[test]
#[ignore]
fn profile_edit() {
    let mut engine = Flat::new(ROOT);
    let scene = list(&mut engine, 10_000);
    engine.solve(WINDOW);
    let text = scene.texts[5_000];
    let words: Vec<Len> = (0..6).map(|w| PX * (20 + w)).collect();
    for k in 0..30000 {
        let mut w = words.clone();
        w[0] += (k % 2) as Len * PX;
        engine.set_words(text, &w);
        engine.solve(WINDOW);
    }
}

/// For a profiler: first solves of a grid of 3,000 cards.
#[test]
#[ignore]
fn profile_first() {
    for _ in 0..5 {
        let mut engine = Flat::new(ROOT);
        cards(&mut engine, 3_000);
        engine.solve(WINDOW);
    }
}

/// For a profiler: window resizes on a grid of 3,000 cards.
#[test]
#[ignore]
fn profile_resize() {
    let mut engine = Flat::new(ROOT);
    cards(&mut engine, 3_000);
    engine.solve(WINDOW);
    for k in 0..20 { engine.solve([WINDOW[0] - (k % 2) as Len * 20 * PX, WINDOW[1]]); }
}
