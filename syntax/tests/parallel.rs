//! A parallel parse gives exactly the tree a parse on one thread gives:
//! on the Rust corpus (all of it, as one text), on large JSON, and on both
//! with errors put in.

mod common;
use common::*;
use craft_planes::Pool;
use craft_syntax::langs::{json, rust};
use craft_syntax::{parallel, Document};
use std::path::Path;

/// The UI crate's and craft_planes' sources, as one text.
pub fn rust_corpus() -> String {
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
    for f in files {
        // Inner attributes only lead a file: as one text, they go.
        for line in std::fs::read_to_string(f).unwrap().lines() {
            if !line.trim_start().starts_with("#![") { text.push_str(line); text.push('\n'); }
        }
    }
    text
}

fn big_json(seed: u64, items: usize) -> String {
    let mut rng = Rng::new(seed);
    let mut s = String::from("[\n");
    for i in 0..items {
        if i > 0 { s.push_str(",\n"); }
        match rng.below(4) {
            0 => s.push_str(&format!("{{\"id\": {i}, \"name\": \"n{i}\", \"tags\": [\"a\", \"b\"], \"pos\": {{\"x\": 1.5, \"y\": -2}}}}")),
            1 => s.push_str(&format!("[{i}, true, null, {{\"k\": [1, 2, 3]}}]")),
            2 => s.push_str(&format!("{}", i as f64 * 0.25)),
            _ => s.push_str(&format!("{{\"deep\": {{\"deeper\": {{\"deepest\": [{i}]}}}}}}")),
        }
    }
    s.push_str("\n]\n");
    s
}

fn same(lang: std::sync::Arc<craft_syntax::Language>, text: &str, threads: usize) -> parallel::Stats {
    let one = Document::parse(lang.clone(), text);
    let (tree, stats) = parallel::parse_with_stats(&lang, text, Pool::of(threads));
    let (a, b) = (one.tree().to_sexp(), tree.to_sexp());
    if a != b {
        let at = a.bytes().zip(b.bytes()).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
        panic!("parallel differs ({threads} threads) at sexp byte {at}:\none:      {}\nparallel: {}", &a[at.saturating_sub(200)..(at + 200).min(a.len())], &b[at.saturating_sub(200)..(at + 200).min(b.len())]);
    }
    stats
}

#[test]
fn rust_corpus_in_parallel_equals_one_thread() {
    let text = rust_corpus();
    assert!(text.len() > 1_000_000);
    for threads in [2, 4] {
        let stats = same(rust::language(), &text, threads);
        eprintln!("rust {threads} threads: {stats:?}");
        assert!(stats.reused * 2 > stats.boundaries, "most items speculated and taken: {stats:?}");
    }
}

#[test]
fn json_in_parallel_equals_one_thread() {
    for seed in 0..3 {
        let text = big_json(seed, 20_000);
        let stats = same(json::language(), &text, 4);
        assert!(stats.reused > 1000, "{stats:?}");
    }
    // An object at the top: the other class of boundary.
    let mut obj = String::from("{");
    for i in 0..20_000 { if i > 0 { obj.push(','); } obj.push_str(&format!("\"k{i}\": {{\"v\": [{i}, {{}}]}}")); }
    obj.push('}');
    let stats = same(json::language(), &obj, 4);
    assert!(stats.reused > 1000, "{stats:?}");
}

#[test]
fn with_errors_in_parallel_equals_one_thread() {
    let mut rng = Rng::new(7);
    let rust_text = rust_corpus();
    let json_text = big_json(9, 20_000);
    for round in 0..6 {
        let (lang, base) = if round % 2 == 0 { (rust::language(), &rust_text) } else { (json::language(), &json_text) };
        let mut text = base.clone();
        // A few random breakages, spread out.
        for _ in 0..(1 + rng.below(8)) {
            let (range, with) = random_edit(&mut rng, &text, &["{", "}", "(", "[", "\"", "/*", ",", ";", "fn", "'"]);
            text.replace_range(range, &with);
        }
        same(lang, &text, 4);
    }
}

#[test]
fn small_texts_parse_on_one_thread() {
    let stats = same(json::language(), "[1, 2, 3]", 4);
    assert_eq!(stats.tasks, 0);
}
