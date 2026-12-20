//! A solve split over threads (`Tree::set_split`) lays out as one on the
//! calling thread: a list of rows with texts, some measured by measures
//! bound to the solve's thread, which no worker calls.

use craft_flat::{Frame, Item, Leaf, Len, Measure, PX, Size, Split, Stack, Text, Tree};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Scoped threads for each call.
struct Threads(usize);

impl Split for Threads {
    fn threads(&self) -> usize { self.0 }
    fn run(&self, runs: usize, f: &(dyn Fn(usize) + Sync)) {
        std::thread::scope(|s| {
            for t in 0..self.0.min(runs) {
                let n = self.0.min(runs);
                s.spawn(move || { let mut k = t; while k < runs { f(k); k += n; } });
            }
        });
    }
}

static OFF_THREAD: AtomicUsize = AtomicUsize::new(0);

/// Words broken greedily into lines 16 px high; `bound`: only the thread
/// that made it may measure it (counted where another does).
struct Words { words: Vec<Len>, bound: bool, home: std::thread::ThreadId }

impl Measure for Words {
    fn measure(&self, wrap: Option<Len>) -> (Len, Len) {
        if self.bound && std::thread::current().id() != self.home { OFF_THREAD.fetch_add(1, Ordering::Relaxed); }
        let (mut widest, mut line, mut lines) = (0, 0, 1);
        for &w in &self.words {
            if line > 0 && wrap.is_some_and(|limit| line + 4 * PX + w > limit) { lines += 1; line = 0; }
            line += if line > 0 { 4 * PX } else { 0 } + w;
            widest = widest.max(line);
        }
        (widest, lines * 16 * PX)
    }
    fn any_thread(&self) -> bool { !self.bound }
}

/// A column of `n` rows: a measured text (every third bound), a text of
/// words, a fixed leaf, and a nested stack of two leaves.
fn list(n: usize, split: Option<usize>) -> (Tree, Vec<craft_flat::Node>) {
    let (mut tree, root) = Tree::new(Stack { frame: Frame { size: [Size::Fill, Size::Fill], ..Frame::DEFAULT }, ..Stack::DEFAULT });
    tree.set_split(split.map(|t| Arc::new(Threads(t)) as Arc<dyn Split>), 4);
    let column = tree.add(root, None, Stack::DEFAULT).unwrap();
    let mut nodes = vec![column];
    for i in 0..n {
        let row = tree.add(column, None, Stack { axis: 0, gap: 8 * PX, ..Stack::DEFAULT }).unwrap();
        let words: Vec<Len> = (0..3 + i % 7).map(|w| PX * (18 + ((i * 7 + w) % 40) as i64)).collect();
        let measure = Arc::new(Words { words: words.clone(), bound: i % 3 == 0, home: std::thread::current().id() });
        nodes.push(row);
        nodes.push(tree.add_measured(row, None, Text { frame: Frame { size: [Size::Fill, Size::Fit], ..Frame::DEFAULT }, ..Text::DEFAULT }, Item::default(), measure).unwrap());
        nodes.push(tree.add_text(row, None, Text { frame: Frame { size: [Size::Fit, Size::Fit], ..Frame::DEFAULT }, ..Text::DEFAULT }, Item::default(), &words[..2]).unwrap());
        nodes.push(tree.add(row, None, Leaf { frame: Frame { size: [Size::Px(24 * PX), Size::Px((20 + i as i64 % 9) * PX)], ..Frame::DEFAULT }, content: None }).unwrap());
        let inner = tree.add(row, None, Stack { axis: 1, gap: 2 * PX, ..Stack::DEFAULT }).unwrap();
        nodes.push(inner);
        for k in 0..2 { nodes.push(tree.add(inner, None, Leaf { frame: Frame { size: [Size::Px((10 + k) * PX), Size::Px(6 * PX)], ..Frame::DEFAULT }, content: None }).unwrap()); }
    }
    (tree, nodes)
}

fn sizes(tree: &Tree, nodes: &[craft_flat::Node]) -> Vec<[Len; 2]> { nodes.iter().map(|&n| tree.size_of(n)).collect() }

#[test]
fn a_split_solve_lays_out_as_one_thread_does() {
    let levels = craft_flat::engine::SPLIT_LEVELS.load(Ordering::Relaxed);
    for window in [[400 * PX, 600 * PX], [173 * PX, 300 * PX]] {
        let (mut one, nodes) = list(300, None);
        let (mut four, nodes4) = list(300, Some(4));
        one.solve(window);
        four.solve(window);
        assert_eq!(sizes(&one, &nodes), sizes(&four, &nodes4), "solved at {window:?}");
        // Edits: words of some rows, a narrower window, a row removed.
        for (k, n) in [(3usize, 9usize), (40, 2), (299, 5)] {
            let words: Vec<Len> = (0..n).map(|w| PX * (25 + w as i64)).collect();
            let row = 1 + 7 * k;
            one.set_words(nodes[row + 2], &words);
            four.set_words(nodes4[row + 2], &words);
        }
        let narrow = [window[0] - 31 * PX, window[1]];
        one.solve(narrow);
        four.solve(narrow);
        assert_eq!(sizes(&one, &nodes), sizes(&four, &nodes4), "edited, at {narrow:?}");
        one.solve_from_scratch(narrow);
        four.solve_from_scratch(narrow);
        assert_eq!(sizes(&one, &nodes), sizes(&four, &nodes4), "from scratch at {narrow:?}");
    }
    assert!(craft_flat::engine::SPLIT_LEVELS.load(Ordering::Relaxed) > levels, "levels split");
    assert!(craft_flat::engine::SPLIT_MISSES.load(Ordering::Relaxed) > 0, "bound texts measured on the solve's thread");
    assert_eq!(OFF_THREAD.load(Ordering::Relaxed), 0, "a bound measure called off its thread");
}

/// A persistent pool, as a host's.
struct Pool(rayon_core::ThreadPool, usize);

impl Split for Pool {
    fn threads(&self) -> usize { self.1 }
    fn run(&self, runs: usize, f: &(dyn Fn(usize) + Sync)) {
        self.0.scope(|s| for k in 0..runs { s.spawn(move |_| f(k)); });
    }
}

/// Wall times of a solve from scratch of `SP_N` rows, on 1 thread and on a
/// pool of 2 and 4 (ms, best of 7): `cargo test --release --test split --
/// --ignored --nocapture`.
#[test]
#[ignore]
fn split_times() {
    let n = std::env::var("SP_N").ok().and_then(|v| v.parse().ok()).unwrap_or(5000);
    let window = [400 * PX, 600 * PX];
    // 0: split, on a pool of one thread (what splitting costs).
    for threads in [1, 0, 2, 4] {
        let (mut tree, _) = list(n, None);
        if threads != 1 {
            let pool = rayon_core::ThreadPoolBuilder::new().num_threads(threads.max(1)).build().unwrap();
            tree.set_split(Some(Arc::new(Pool(pool, threads.max(2)))), 64);
        }
        let best = (0..7).map(|_| { let t = std::time::Instant::now(); tree.solve_from_scratch(window); t.elapsed().as_secs_f64() * 1e3 }).fold(f64::MAX, f64::min);
        println!("rows {n}, threads {threads}: solve from scratch {best:.2} ms");
    }
}
