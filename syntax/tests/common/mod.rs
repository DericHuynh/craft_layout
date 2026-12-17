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
