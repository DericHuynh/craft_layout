//! The query engine and highlighting.

use craft_syntax::highlight::{Class, Highlighter};
use craft_syntax::langs::{json, rust};
use craft_syntax::query::Query;
use craft_syntax::Document;

/// The captured texts of every match, as `name=text`.
fn captures(lang: std::sync::Arc<craft_syntax::Language>, query: &str, text: &str) -> Vec<String> {
    let q = Query::new(lang.clone(), query).unwrap();
    let doc = Document::parse(lang, text);
    let mut out = Vec::new();
    for m in q.matches(doc.tree(), text) {
        for c in m.captures { out.push(format!("{}={}", q.capture_names()[c.index as usize], &text[c.range])); }
    }
    out
}

#[test]
fn node_field_and_literal_patterns() {
    let src = r#"{"a": 1, "b": [true, null], "c": {"d": "e"}}"#;
    assert_eq!(captures(json::language(), r#"(pair key: (string) @k)"#, src), ["k=\"a\"", "k=\"b\"", "k=\"c\"", "k=\"d\""]);
    assert_eq!(captures(json::language(), r#"(pair key: (string) @k value: (array))"#, src), ["k=\"b\""]);
    assert_eq!(captures(json::language(), r#"(array "[" @open (true) @t)"#, src), ["open=[", "t=true"]);
    assert_eq!(captures(json::language(), r#"(object (pair value: (object) @inner))"#, src), ["inner={\"d\": \"e\"}"]);
}

#[test]
fn wildcards_alternations_and_quantifiers() {
    let src = r#"[1, "x", [2, 3], {}]"#;
    assert_eq!(captures(json::language(), "(array (_) @first)", src).len(), 6, "every named child of every array");
    assert_eq!(captures(json::language(), "[(number) (string)] @atom", src), ["atom=1", "atom=\"x\"", "atom=2", "atom=3"]);
    assert_eq!(captures(json::language(), "(document (array (number)+ @n))", src), ["n=1"]);
    assert_eq!(captures(json::language(), "(array (array (number)* @n))", src), ["n=2", "n=3"]);
    assert_eq!(captures(json::language(), "(array (object)? @o (number) @n)", src), ["n=1", "n=2", "n=3"]);
    assert_eq!(captures(json::language(), "(array _ @any \"]\")", src)[0], "any=[");
}

#[test]
fn predicates() {
    let src = r#"{"name": "x", "NAME": "y", "id": 7, "Mixed": 1}"#;
    assert_eq!(captures(json::language(), r#"((string) @s (#eq? @s "\"x\""))"#, src), ["s=\"x\""]);
    assert_eq!(captures(json::language(), r#"(pair key: (string) @k (#match? @k "^\"[A-Z]+\"$"))"#, src), ["k=\"NAME\""]);
    assert_eq!(captures(json::language(), r#"(pair key: (string) @k (#not-match? @k "[a-z]"))"#, src), ["k=\"NAME\""]);
    assert_eq!(captures(json::language(), r#"(pair key: (string) @k (#any-of? @k "\"id\"" "\"name\""))"#, src), ["k=\"name\"", "k=\"id\""]);
    assert_eq!(captures(json::language(), r#"(pair key: (string) @k value: (string) @v (#not-eq? @k @v))"#, src).len(), 4);
}

#[test]
fn rust_patterns() {
    let src = "fn main() { let v = Vec::<u8>::new(); v.push(1); if x == Foo { bar!(y) } }";
    assert_eq!(captures(rust::language(), "(function_item name: (identifier) @f)", src), ["f=main"]);
    assert_eq!(captures(rust::language(), "(call_expression function: (field_expression field: (field_identifier) @m))", src), ["m=push"]);
    assert_eq!(captures(rust::language(), "(macro_invocation macro: (identifier) @m)", src), ["m=bar"]);
    // The no-struct copies of expressions show the same kinds.
    assert_eq!(captures(rust::language(), "(binary_expression right: (identifier) @r)", src), ["r=Foo"]);
}

#[test]
fn bad_queries_say_where() {
    let lang = json::language();
    assert!(Query::new(lang.clone(), "(nope)").unwrap_err().message.contains("nope"));
    assert!(Query::new(lang.clone(), "(pair nope: (string))").unwrap_err().message.contains("nope"));
    assert!(Query::new(lang.clone(), "(pair").is_err());
    assert!(Query::new(lang.clone(), "((string) @s (#frob? @s))").is_err());
    assert!(Query::new(lang, "\"nope\"").is_err());
}

fn classes(h: &Highlighter, lang: std::sync::Arc<craft_syntax::Language>, text: &str) -> Vec<(Class, String)> {
    let doc = Document::parse(lang, text);
    h.classes(doc.tree(), text).into_iter().map(|(r, c)| (c, text[r].to_string())).collect()
}

#[test]
fn json_highlights_as_the_editor_expects() {
    let h = Highlighter::new(json::language(), json::HIGHLIGHTS).unwrap();
    assert_eq!(classes(&h, json::language(), r#"{"a": [1, true, null]}"#), [
        (Class::String, "\"a\"".into()), (Class::Number, "1".into()), (Class::Keyword, "true".into()), (Class::Keyword, "null".into()),
    ]);
}

#[test]
fn rust_highlights() {
    let h = Highlighter::new(rust::language(), rust::HIGHLIGHTS).unwrap();
    let text = "/// Doc.\npub fn go(x: u32) -> Vec<String> { let s = \"hi\"; println!(\"{s}\"); x.max(2); MAX }";
    let got = classes(&h, rust::language(), text);
    let want: Vec<(Class, String)> = [
        (Class::Comment, "/// Doc."), (Class::Keyword, "pub"), (Class::Keyword, "fn"), (Class::Function, "go"),
        (Class::Type, "u32"), (Class::Type, "Vec"), (Class::Type, "String"), (Class::Keyword, "let"),
        (Class::String, "\"hi\""), (Class::Function, "println!"), (Class::String, "\"{s}\""),
        (Class::Function, "max"), (Class::Number, "2"),
    ].into_iter().map(|(c, s)| (c, s.to_string())).collect();
    assert_eq!(got, want);
}

#[test]
fn spans_are_ordered_and_disjoint_on_the_corpus_and_parallel_agrees() {
    let h = Highlighter::new(rust::language(), rust::HIGHLIGHTS).unwrap();
    let pool = craft_planes::Pool::of(4);
    let mut files = 0;
    for dir in ["../ui/src/rx", "../reactive/planes/src"] {
        for e in std::fs::read_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(dir)).unwrap().flatten() {
            let p = e.path();
            if p.extension().is_none_or(|x| x != "rs") { continue; }
            let text = std::fs::read_to_string(&p).unwrap();
            let doc = Document::parse(rust::language(), &text);
            let spans = h.spans(doc.tree(), &text);
            for w in spans.windows(2) { assert!(w[0].range.end <= w[1].range.start, "{}: {:?}", p.display(), w); }
            assert_eq!(h.spans_parallel(doc.tree(), &text, pool), spans, "{}", p.display());
            files += 1;
        }
    }
    assert!(files > 20);
}
