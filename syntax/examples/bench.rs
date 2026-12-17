//! Timings: `cargo run --release --example bench [--features ts-compare]`.
//!
//! - building the Rust grammar's tables, and loading the shipped ones;
//! - a full parse of the UI crate's and craft_planes' sources as one text
//!   (about 5 MB), on 1 thread and in parallel on 2 and 4;
//! - highlighting it, on 1 thread and on 4;
//! - a keystroke: one byte typed into a function in a large file, reparsed;
//! - with `ts-compare`, the same parse and keystroke with tree-sitter.

use craft_planes::Pool;
use craft_syntax::highlight::Highlighter;
use craft_syntax::langs::rust;
use craft_syntax::{parallel, Document};
use std::path::Path;
use std::time::{Duration, Instant};

fn corpus() -> String {
    fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() { walk(&p, out) } else if p.extension().is_some_and(|x| x == "rs") { out.push(p) }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    walk(&root.join("ui/src"), &mut files);
    walk(&root.join("reactive/planes/src"), &mut files);
    files.sort();
    let mut text = String::new();
    // Inner attributes only lead a file: as one text, they go. The
    // sources are taken again until the text is 5 MB.
    'fill: loop {
        for f in &files {
            for line in std::fs::read_to_string(f).unwrap().lines() {
                if !line.trim_start().starts_with("#![") { text.push_str(line); text.push('\n'); }
            }
            if text.len() >= 5_000_000 { break 'fill; }
        }
    }
    text
}

/// The best of `n` runs.
fn best<T>(n: usize, mut f: impl FnMut() -> T) -> (Duration, T) {
    let mut out = None;
    let mut best = Duration::MAX;
    for _ in 0..n {
        let t = Instant::now();
        let r = f();
        best = best.min(t.elapsed());
        out = Some(r);
    }
    (best, out.unwrap())
}

fn ms(d: Duration) -> String { format!("{:.2} ms", d.as_secs_f64() * 1e3) }
fn mbs(bytes: usize, d: Duration) -> String { format!("{:.1} MB/s", bytes as f64 / d.as_secs_f64() / 1e6) }

fn main() {
    let t = Instant::now();
    let lang = rust::grammar().build().unwrap();
    println!("rust tables: {} states, {} conflict cells, built in {}", lang.states(), lang.conflicts(), ms(t.elapsed()));
    let t = Instant::now();
    let loaded = craft_syntax::Language::from_bytes(rust::TABLES, rust::SCANNERS).unwrap();
    println!("rust tables: loaded from {} bytes in {} (json: {} bytes)", rust::TABLES.len(), ms(t.elapsed()), craft_syntax::langs::json::TABLES.len());
    drop(loaded);
    let lang = rust::language();
    let text = corpus();
    println!("corpus: {} bytes", text.len());

    // What the machine gives now (other work shares its cores): four
    // quarters of the text parsed apart, on one thread and on four.
    let quarters: Vec<&str> = {
        let mut cuts = vec![0];
        for k in 1..4 { let at = text.len() * k / 4; cuts.push(at + text[at..].find("\nfn ").unwrap_or(0) + 1); }
        cuts.push(text.len());
        cuts.windows(2).map(|w| &text[w[0]..w[1]]).collect()
    };
    let (q1, _) = best(3, || quarters.iter().map(|q| Document::parse(lang.clone(), *q).tree().node_count()).sum::<usize>());
    let (q4, _) = best(3, || Pool::of(4).map(&quarters, 1, |q| Document::parse(lang.clone(), *q).tree().node_count()).iter().sum::<usize>());
    println!("machine check: 4 independent parses, 1 thread {} vs 4 threads {}: x{:.2} available", ms(q1), ms(q4), q1.as_secs_f64() / q4.as_secs_f64());

    let (one, doc) = best(5, || Document::parse(lang.clone(), text.as_str()));
    println!("parse, 1 thread:  {}  ({})  {} nodes", ms(one), mbs(text.len(), one), doc.tree().node_count());
    for threads in [2, 4] {
        let pool = Pool::of(threads);
        let (d, (tree, stats)) = best(5, || parallel::parse_with_stats(&lang, &text, pool));
        assert_eq!(tree.to_sexp().len(), doc.tree().to_sexp().len());
        println!("parse, {threads} threads: {}  ({})  x{:.2}  {:?}", ms(d), mbs(text.len(), d), one.as_secs_f64() / d.as_secs_f64(), stats);
    }

    let h = Highlighter::new(lang.clone(), rust::HIGHLIGHTS).unwrap();
    let (h1, spans) = best(3, || h.spans(doc.tree(), &text));
    let (h4, _) = best(3, || h.spans_parallel(doc.tree(), &text, Pool::of(4)));
    println!("highlight, 1 thread: {}  4 threads: {}  x{:.2}  ({} spans)", ms(h1), ms(h4), h1.as_secs_f64() / h4.as_secs_f64(), spans.len());

    // A keystroke: a byte typed into a function body, then deleted.
    // (In the UI crate's `app.rs`: a function whose text parses clean.)
    let at = text.find("pub fn settle() {").map(|i| i + text[i..].find('{').unwrap() + 1).unwrap_or(text.len() / 2);
    let mut doc = doc;
    let mut times = Vec::new();
    let mut reused = 0;
    for i in 0..200 {
        let t = Instant::now();
        if i % 2 == 0 { doc.edit(at..at, "x"); } else { doc.edit(at..at + 1, ""); }
        let c = doc.reparse();
        times.push(t.elapsed());
        reused = c.reused;
    }
    times.sort();
    println!("keystroke reparse (5 MB text): median {}  best {}  ({} subtrees reused)", ms(times[times.len() / 2]), ms(times[0]), reused);
    let file = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/src/rx/mod.rs")).unwrap();
    let mut small = Document::parse(lang.clone(), file.as_str());
    let at = file.len() / 2;
    let at = (at..).find(|&i| file.is_char_boundary(i)).unwrap();
    let mut times = Vec::new();
    for i in 0..200 {
        let t = Instant::now();
        if i % 2 == 0 { small.edit(at..at, " "); } else { small.edit(at..at + 1, ""); }
        small.reparse();
        times.push(t.elapsed());
    }
    times.sort();
    println!("keystroke reparse ({} KB file): median {}", file.len() / 1024, ms(times[times.len() / 2]));

    #[cfg(feature = "ts-compare")]
    {
        let mut p = tree_sitter::Parser::new();
        p.set_language(&tree_sitter_rust::LANGUAGE.into()).unwrap();
        let (d, tree) = best(3, || p.parse(&text, None).unwrap());
        println!("tree-sitter parse, 1 thread: {}  ({})", ms(d), mbs(text.len(), d));
        let mut tree = tree;
        let mut src = text.clone();
        let mut times = Vec::new();
        // (In the UI crate's `app.rs`: a function whose text parses clean.)
    let at = text.find("pub fn settle() {").map(|i| i + text[i..].find('{').unwrap() + 1).unwrap_or(text.len() / 2);
        for i in 0..40 {
            let t = Instant::now();
            let (edit, new_end) = if i % 2 == 0 { src.insert(at, 'x'); (1, at + 1) } else { src.remove(at); (0, at) };
            let old_end = if edit == 1 { at } else { at + 1 };
            let pt = |b: usize| tree_sitter::Point { row: 0, column: b };
            tree.edit(&tree_sitter::InputEdit { start_byte: at, old_end_byte: old_end, new_end_byte: new_end, start_position: pt(at), old_end_position: pt(old_end), new_end_position: pt(new_end) });
            tree = p.parse(&src, Some(&tree)).unwrap();
            times.push(t.elapsed());
        }
        times.sort();
        println!("tree-sitter keystroke reparse (5 MB text): median {}", ms(times[times.len() / 2]));
    }
}
