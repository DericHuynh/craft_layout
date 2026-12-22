//! Helpers for the oracle tests: a seeded generator and random edits.
#![allow(dead_code)]

use craft_syntax::{Document, Language};
use std::sync::Arc;

/// xorshift64*: reproducible without a dependency.
pub struct Rng(pub u64);
impl Rng {
    pub fn new(seed: u64) -> Rng { Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1) }
    pub fn next(&mut self) -> u64 { self.0 ^= self.0 >> 12; self.0 ^= self.0 << 25; self.0 ^= self.0 >> 27; self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) }
    pub fn below(&mut self, n: usize) -> usize { (self.next() % n.max(1) as u64) as usize }
    pub fn chance(&mut self, p: f64) -> bool { (self.next() >> 11) as f64 / (1u64 << 53) as f64 <= p }
    pub fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T { &xs[self.below(xs.len())] }
}

pub fn seeds(normal: u64) -> u64 { std::env::var("SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(normal) }

/// The nearest char boundary at or before `i`.
pub fn floor(s: &str, mut i: usize) -> usize {
    i = i.min(s.len());
    while !s.is_char_boundary(i) { i -= 1; }
    i
}

/// A random edit of `text`: a deletion, an insertion of a snippet or a
/// random ASCII byte, or a replacement, mostly small.
pub fn random_edit(rng: &mut Rng, text: &str, snippets: &[&str]) -> (std::ops::Range<usize>, String) {
    let at = floor(text, rng.below(text.len() + 1));
    let len = if rng.chance(0.8) { rng.below(4) } else { rng.below(40) };
    let end = floor(text, (at + len).min(text.len()));
    let with: String = match rng.below(6) {
        0 => String::new(),
        1 => (rng.below(95) as u8 + 32).to_string().chars().take(0).collect::<String>() + &((rng.below(95) as u8 + 32) as char).to_string(),
        2 | 3 => rng.pick(snippets).to_string(),
        4 => text[floor(text, rng.below(text.len() + 1))..].chars().take(rng.below(30)).collect(),
        _ => ["\n", " ", "\"", "{", "}", "(", ")", "[", "]", ",", ";", "/*", "*/", "//", "'", "<", ">", ">>"][rng.below(18)].to_string(),
    };
    (at..end, with)
}

/// Edits `doc` at random, reparsing after every batch, and checks each
/// tree against a fresh parse of the same text; also that ids lead to
/// the nodes the tree shows. Returns (edits, subtrees reused).
pub fn check_random_edits(lang: &Arc<Language>, start: &str, snippets: &[&str], seed: u64, steps: usize) -> (usize, usize) {
    let mut rng = Rng::new(seed);
    let mut doc = Document::parse(lang.clone(), start);
    let mut reused = 0;
    for step in 0..steps {
        let batch = if rng.chance(0.8) { 1 } else { 1 + rng.below(3) };
        let mut applied = Vec::new();
        let before = doc.text().to_string();
        for _ in 0..batch {
            let (range, with) = random_edit(&mut rng, doc.text(), snippets);
            applied.push((range.clone(), with.clone()));
            doc.edit(range, &with);
        }
        if let Ok(dir) = std::env::var("SHOW_STEPS") {
            // The texts before and after, to replay a failure.
            std::fs::write(format!("{dir}/before.txt"), &before).unwrap();
            std::fs::write(format!("{dir}/after.txt"), doc.text()).unwrap();
        }
        let changes = doc.reparse();
        reused += changes.reused;
        let fresh = Document::parse(lang.clone(), doc.text().to_string());
        let (a, b) = (doc.tree().to_sexp(), fresh.tree().to_sexp());
        if a != b {
            panic!("seed {seed} step {step}: incremental differs from fresh after {applied:?}\nbefore: {before:?}\ntext: {:?}\nincremental: {a}\nfresh:       {b}", doc.text());
        }
        if step % 16 == 0 { check_ids(doc.tree()); }
    }
    (steps, reused)
}

/// Every node found by id has the range the walk gives it.
pub fn check_ids(tree: &craft_syntax::Tree) {
    let mut stack = vec![tree.root()];
    while let Some(n) = stack.pop() {
        let by_id = tree.node(n.id()).unwrap_or_else(|| panic!("node {:?} not found by id", n));
        assert_eq!(by_id.range(), n.range(), "{:?}", n.kind());
        for (c, _) in n.children() { stack.push(c); }
    }
}

/// The first error or missing node of a tree, as "line N: kind text".
pub fn first_error(tree: &craft_syntax::Tree, text: &str) -> Option<String> {
    if !tree.has_error() { return None; }
    let mut first: Option<(usize, String)> = None;
    let mut stack = vec![tree.root()];
    while let Some(n) = stack.pop() {
        if n.is_error() || n.is_missing() {
            if first.as_ref().is_none_or(|(s, _)| n.start() < *s) {
                let line = text[..n.start()].matches('\n').count() + 1;
                let near: String = text[n.start()..].chars().take(50).collect();
                first = Some((n.start(), format!("line {line}: {} {near:?}", n.kind())));
            }
        } else if n.has_error() {
            stack.extend(n.children().map(|(c, _)| c));
        }
    }
    first.map(|f| f.1)
}

/// Files of the repository, and of others' that `corpus.sh` put in its
/// `ext` folder, whose extension is one of `exts`, skipping paths
/// containing any of `skip`.
pub fn corpus_files(exts: &[&str], skip: &[&str]) -> Vec<std::path::PathBuf> {
    fn walk(dir: &std::path::Path, exts: &[&str], skip: &[&str], out: &mut Vec<std::path::PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let s = p.to_string_lossy();
            if skip.iter().any(|k| s.contains(k)) { continue; }
            if p.is_dir() {
                walk(&p, exts, skip, out);
            } else if p.extension().is_some_and(|x| exts.iter().any(|e| x == *e)) {
                out.push(p);
            }
        }
    }
    let wt = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut out = Vec::new();
    let always = ["/target", "/node_modules", "/.git/"];
    let skip: Vec<&str> = skip.iter().copied().chain(always).collect();
    walk(&wt, exts, &skip, &mut out);
    out.sort();
    out
}

/// Parses every file: returns (files, bytes, the failures as "path:
/// first error"). Files that are not UTF-8 are skipped.
pub fn parse_corpus(lang: &Arc<Language>, files: &[std::path::PathBuf]) -> (usize, usize, Vec<String>) {
    let mut failed = Vec::new();
    let (mut n, mut bytes) = (0, 0);
    for f in files {
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        n += 1;
        bytes += text.len();
        let doc = Document::parse(lang.clone(), text.as_str());
        if let Some(e) = first_error(doc.tree(), &text) { failed.push(format!("{}: {e}", f.display())); }
    }
    (n, bytes, failed)
}

/// Fails where there are no more than `few` files to read.
pub fn assert_corpus(files: &[std::path::PathBuf], few: usize) {
    assert!(files.len() > few, "the corpus is missing ({} files): run syntax/corpus.sh", files.len());
}

/// Fails unless the failures are exactly those `expected` names (path
/// suffixes): each exception listed, and none left over.
pub fn assert_failures(failed: &[String], expected: &[&str]) {
    for f in failed { println!("FAIL {f}"); }
    let unexpected: Vec<&String> = failed.iter().filter(|f| !expected.iter().any(|e| f.split(": ").next().unwrap().ends_with(e))).collect();
    let fixed: Vec<&&str> = expected.iter().filter(|e| !failed.iter().any(|f| f.split(": ").next().unwrap().ends_with(*e))).collect();
    assert!(unexpected.is_empty(), "{} unexpected failures: {unexpected:#?}", unexpected.len());
    assert!(fixed.is_empty(), "listed as failing but parse: {fixed:?}");
}

/// A parallel parse equals one on one thread.
pub fn assert_parallel_same(lang: &Arc<Language>, text: &str, threads: usize) {
    let one = Document::parse(lang.clone(), text);
    let (tree, _) = craft_syntax::parallel::parse_with_stats(lang, text, craft_planes::Pool::of(threads));
    let (a, b) = (one.tree().to_sexp(), tree.to_sexp());
    if a != b {
        let at = a.bytes().zip(b.bytes()).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
        panic!("parallel differs ({threads} threads) at sexp byte {at}:\none:      {}\nparallel: {}", &a[at.saturating_sub(200)..(at + 200).min(a.len())], &b[at.saturating_sub(200)..(at + 200).min(b.len())]);
    }
}

/// The corpus files' texts joined (UTF-8 ones), up to `max` bytes.
pub fn joined(files: &[std::path::PathBuf], max: usize) -> String {
    let mut s = String::new();
    for f in files {
        if s.len() >= max { break; }
        if let Ok(t) = std::fs::read_to_string(f) { s.push_str(&t); if !s.ends_with('\n') { s.push('\n'); } }
    }
    s
}
