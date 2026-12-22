//! Incremental reparsing equals a fresh parse, over thousands of random
//! edits (with errors among them), for each grammar.

mod common;
use common::*;
use craft_syntax::langs::{json, rust};
use craft_syntax::Document;

const JSON_START: &str = r#"{"name": "craft", "list": [1, 2.5, -3e4, true, false, null],
 "nested": {"a": {"b": [{"c": "d\n"}, []]}, "e": {}}, "s": "x\u00e9y"}"#;
const JSON_SNIPPETS: &[&str] = &["{", "}", "[", "]", ",", ":", "\"k\"", "1", "-2.5e3", "true", "null", "{\"a\": 1}", "[1, [2]]", " ", "\n", "\"", "\\"];

#[test]
fn json_incremental_equals_fresh() {
    let lang = json::language();
    let mut total = (0, 0);
    for seed in 0..seeds(40) {
        let (e, r) = check_random_edits(&lang, JSON_START, JSON_SNIPPETS, seed, 100);
        total.0 += e;
        total.1 += r;
    }
    eprintln!("json: {} reparses, {} subtrees reused", total.0, total.1);
    assert!(total.1 > 0);
}

const RUST_START: &str = r#"//! A module.
use std::collections::{HashMap, BTreeMap as Map};

#[derive(Debug, Clone)]
pub struct Point<'a, T: Copy + 'a> { pub x: T, y: &'a [T] }

impl<'a, T: Copy + Into<f64>> Point<'a, T> {
    /// The length.
    pub fn len(&self) -> f64 {
        let (x, y) = (self.x.into(), self.y.len() as f64);
        if let Some(first) = self.y.first() && x > 0.0 { return (*first).into(); }
        match self.y.len() { 0 => 0.0, n @ 1..=3 => n as f64 * 2.5, _ => (x * x + y * y).sqrt() }
    }
}

fn main() {
    let mut m: HashMap<&str, Vec<u8>> = HashMap::new();
    for (i, w) in ["a", "b"].iter().enumerate() { m.entry(w).or_default().push(i as u8 >> 1); }
    let total = m.values().map(|v| v.len()).sum::<usize>();
    println!("{total} {:?}", Point { x: 1u8, y: &[] }.len());
    while total > 0 && !m.is_empty() { break; }
    let s = 'c'; let r = r"raw"; /* block /* nested */ */
}
"#;
const RUST_SNIPPETS: &[&str] = &[
    "{", "}", "(", ")", "[", "]", ";", ",", "<", ">", ">>", "::", "&&", "||", "|", "'a", "'x'", "\"s\"", "//", "/*", "*/",
    "fn f() {}", "let x = 1;", "if a { b } else { c }", "match x { _ => 1 }", "impl X {}", "struct S;", "x.y()",
    "Vec<u8>", "#[test]", "pub ", "mut ", "&", "as u8", "?", "=>", " ", "\n", "1.5", "0x1f", "r#\"x\"#",
];

#[test]
fn rust_incremental_equals_fresh() {
    let lang = rust::language();
    let mut total = (0, 0);
    for seed in 0..seeds(30) {
        let (e, r) = check_random_edits(&lang, RUST_START, RUST_SNIPPETS, seed, 60);
        total.0 += e;
        total.1 += r;
    }
    eprintln!("rust: {} reparses, {} subtrees reused", total.0, total.1);
    assert!(total.1 > 0);
}

/// What is reduced after a recovery is not reused, though a comment came
/// between the two: here `a`'s statement, ended for `b`'s sake.
#[test]
fn a_comment_after_skipped_tokens_ends_no_recovery() {
    let text = "a]\\// c\nb;\nc;\nd = 1";
    let lang = craft_syntax::langs::javascript::language();
    let mut doc = Document::parse(lang.clone(), text);
    doc.edit(text.len()..text.len(), "2");
    doc.reparse();
    assert_eq!(doc.tree().to_sexp(), Document::parse(lang, doc.text().to_string()).tree().to_sexp());
}
