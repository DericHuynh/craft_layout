//! The JSON grammar accepts exactly what serde_json accepts, on generated
//! documents and on mutations of them.

mod common;
use common::*;
use craft_syntax::{langs::json, Document};

fn value(rng: &mut Rng, depth: usize, out: &mut String) {
    let ws = |rng: &mut Rng, out: &mut String| { for _ in 0..rng.below(3) { out.push(*rng.pick(&[' ', '\n', '\t', '\r'])); } };
    match if depth > 6 { rng.below(5) } else { rng.below(7) } {
        0 => out.push_str(rng.pick(&["true", "false", "null"])),
        1 => {
            let n = rng.pick(&["0", "-0", "1", "-12", "3.25", "1e5", "2E-3", "-0.5e+7", "123456789012345678901234567890", "1.5e300", "7"]);
            out.push_str(n);
        }
        2 | 3 | 4 => {
            out.push('"');
            for _ in 0..rng.below(8) {
                out.push_str(rng.pick(&["a", "Z", " ", "\\n", "\\\"", "\\\\", "\\/", "\\u00e9", "\\uD83D\\uDE00", "é", "日本", "\\t", "x y"]));
            }
            out.push('"');
        }
        5 => {
            out.push('[');
            ws(rng, out);
            let n = rng.below(5);
            for i in 0..n {
                if i > 0 { out.push(','); ws(rng, out); }
                value(rng, depth + 1, out);
                ws(rng, out);
            }
            out.push(']');
        }
        _ => {
            out.push('{');
            ws(rng, out);
            let n = rng.below(5);
            for i in 0..n {
                if i > 0 { out.push(','); ws(rng, out); }
                out.push_str(rng.pick(&["\"a\"", "\"key\"", "\"\"", "\"\\u0041\""]));
                ws(rng, out);
                out.push(':');
                ws(rng, out);
                value(rng, depth + 1, out);
                ws(rng, out);
            }
            out.push('}');
        }
    }
}

const SNIPPETS: &[&str] = &["{", "}", "[", "]", ",", ":", "\"", "\\", "\\u12", "\\uD800", "\\uDC00", "1", "-", ".", "e", "+", "0", "01", "tru", "nul", " ", "\u{1}", "\u{a0}", "//", "'"];

#[test]
fn json_acceptance_agrees_with_serde_json() {
    let lang = json::language();
    let (mut accepted, mut rejected) = (0, 0);
    for seed in 0..seeds(3000) {
        let mut rng = Rng::new(seed);
        let mut text = String::new();
        value(&mut rng, 0, &mut text);
        // Half are mutated: an edit or three.
        if seed % 2 == 1 {
            for _ in 0..1 + rng.below(3) {
                let (range, with) = random_edit(&mut rng, &text, SNIPPETS);
                text.replace_range(range, &with);
            }
        }
        let serde = serde_json::from_str::<serde_json::Value>(&text);
        if let Err(e) = &serde && e.to_string().contains("out of range") { continue; }
        let doc = Document::parse(lang.clone(), text.as_str());
        let ours = !doc.tree().has_error();
        assert_eq!(ours, serde.is_ok(), "seed {seed}: {text:?}\nserde: {serde:?}\ntree: {}", doc.tree().to_named_sexp());
        if ours { accepted += 1 } else { rejected += 1 }
    }
    eprintln!("json oracle: {accepted} accepted, {rejected} rejected, all as serde_json");
    assert!(accepted > 100 && rejected > 100);
}

#[test]
fn json_tree_shape() {
    let doc = Document::parse(json::language(), r#"{"a": [1, true], "b": null}"#);
    assert_eq!(doc.tree().to_named_sexp(), "(document (object (pair key: (string) value: (array (number) (true))) (pair key: (string) value: (null))))");
}
