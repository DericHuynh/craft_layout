//! The query engine and highlighting.

use craft_syntax::highlight::{Class, Highlighter};
use craft_syntax::langs::{json, markdown, rust};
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

#[test]
fn anchors() {
    let src = r#"[1, "x", [2, 3], {}]"#;
    assert_eq!(captures(json::language(), "(array . (_) @first)", src), ["first=1", "first=2"]);
    assert_eq!(captures(json::language(), "(array (_) @last .)", src), ["last={}", "last=3"]);
    assert_eq!(captures(json::language(), "(array (number) @a . (string) @b)", src), ["a=1", "b=\"x\""]);
    assert_eq!(captures(json::language(), "(array (number) @a . (array) @b)", src), Vec::<String>::new());
    // Anonymous nodes between do not count.
    assert_eq!(captures(json::language(), "(array \"[\" . (number) @n)", src), ["n=1", "n=2"]);
}

#[test]
fn sibling_sequences_and_groups() {
    let src = r#"[1, "x", [2, 3], {}]"#;
    // At the top level, under any node.
    assert_eq!(captures(json::language(), "((number) @a . (number) @b)", src), ["a=2", "b=3"]);
    assert_eq!(captures(json::language(), "((string) @s (object) @o)", src), ["s=\"x\"", "o={}"]);
    // Among children, with a quantifier over the group.
    assert_eq!(captures(json::language(), "(array ((number) @n \",\")+ (array))", src), ["n=1"]);
    assert_eq!(captures(json::language(), "(array . \"[\" ((_) @e \",\")* (_) @tail .)", src), ["e=1", "e=\"x\"", "e=[2, 3]", "tail={}", "e=2", "tail=3"]);
    let q = Query::new(json::language(), "((number) @n (#set! kind \"num\") (#set! flag))").unwrap();
    assert_eq!(q.property(0, "kind"), Some(Some("num")));
    assert_eq!(q.property(0, "flag"), Some(None));
    assert_eq!(q.property(0, "other"), None);
    assert!(Query::new(json::language(), "((number) (string)) @x").is_err(), "a sequence is not captured");
}

#[test]
fn every_shipped_query_compiles() {
    for name in craft_syntax::langs::NAMES {
        assert!(craft_syntax::langs::highlight_config(name).is_some(), "{name}");
        assert_eq!(craft_syntax::langs::canonical(name), Some(name));
    }
    assert_eq!(craft_syntax::langs::canonical("RS"), Some("rust"));
    assert_eq!(craft_syntax::langs::canonical("md"), Some("markdown"));
    assert_eq!(craft_syntax::langs::canonical("cobol"), None);
}

/// The shipped highlight configs, and a resolver over them.
fn configs() -> Vec<(&'static str, craft_syntax::inject::HighlightConfig)> {
    craft_syntax::langs::NAMES.iter().map(|n| (*n, craft_syntax::langs::highlight_config(n).unwrap())).collect()
}

/// The capture name of the span covering `needle`'s first byte (found
/// from `from`).
fn name_at<'a>(spans: &'a [craft_syntax::inject::NamedSpan<'a>], text: &str, needle: &str) -> Option<&'a str> {
    let at = text.find(needle).unwrap();
    spans.iter().find(|s| s.range.start <= at && at < s.range.end).map(|s| s.name)
}

#[test]
fn injections_and_layers() {
    use craft_syntax::inject::{highlight, injections};
    let cfgs = configs();
    let resolve = |n: &str| craft_syntax::langs::canonical(n).and_then(|c| cfgs.iter().find(|(m, _)| *m == c)).map(|(_, c)| c);
    // Rust doc comments: Markdown, the comments' text joined.
    let src = "/// # Title\n/// Some `code` and a [link](https://x.dev).\n/// ```\n/// let y = 2;\n/// ```\nfn f() {}\n";
    let rust_cfg = resolve("rust").unwrap();
    let doc = Document::parse(rust::language(), src);
    let inj = injections(rust_cfg.injections.as_ref().unwrap(), doc.tree(), src);
    assert_eq!(inj.len(), 1);
    assert_eq!(inj[0].language, "markdown");
    assert_eq!(inj[0].ranges.iter().map(|r| &src[r.clone()]).collect::<Vec<_>>(), [" # Title", " Some `code` and a [link](https://x.dev).", " ```", " let y = 2;", " ```"]);
    let spans = highlight(rust_cfg, doc.tree(), src, &resolve);
    assert_eq!(name_at(&spans, src, "Title"), Some("text.title"));
    assert_eq!(name_at(&spans, src, "`code`"), Some("text.literal"));
    assert_eq!(name_at(&spans, src, "https://"), Some("text.uri"));
    assert_eq!(name_at(&spans, src, "fn f"), Some("keyword"));
    // The joins do not leak: the comment's slashes stay a comment.
    assert_eq!(name_at(&spans, src, "///"), Some("comment"));
    for w in spans.windows(2) { assert!(w[0].range.end <= w[1].range.start, "{spans:?}"); }

    // Markdown: inline text, and a fence's code in its language.
    let md = "# Head\n\nSome *em* and `x`.\n\n```rust\nfn main() { let s = \"str\"; }\n```\n\n```js\nconst a = 1;\n```\n";
    let md_cfg = resolve("markdown").unwrap();
    let doc = Document::parse(markdown::language(), md);
    let spans = highlight(md_cfg, doc.tree(), md, &resolve);
    assert_eq!(name_at(&spans, md, "Head"), Some("text.title"));
    assert_eq!(name_at(&spans, md, "em*"), Some("text.emphasis"));
    assert_eq!(name_at(&spans, md, "`x`"), Some("text.literal"));
    assert_eq!(name_at(&spans, md, "fn main"), Some("keyword"));
    assert_eq!(name_at(&spans, md, "\"str\""), Some("string"));
    assert_eq!(name_at(&spans, md, "const"), Some("keyword"));
    assert_eq!(name_at(&spans, md, "```rust"), Some("punctuation.delimiter"));
}

#[test]
fn locals_resolve_references() {
    use craft_syntax::inject::{highlight, Locals};
    let src = "fn f(a: u32) -> u32 { let b = a; let c = |a| a + 1; b + a }";
    let locals = Locals::new(rust::language(), rust::LOCALS).unwrap();
    let doc = Document::parse(rust::language(), src);
    let pairs: Vec<(usize, usize)> = locals.resolve(doc.tree(), src).into_iter().map(|r| (r.reference.start, r.definition.start)).collect();
    let a_param = src.find("a:").unwrap();
    let b_def = src.find("b =").unwrap();
    let closure_a = src.find("|a|").unwrap() + 1;
    let uses: Vec<usize> = src.match_indices('a').map(|(i, _)| i).filter(|&i| src[i..].starts_with("a;") || src[i..].starts_with("a +") || src[i..].starts_with("a }")).collect();
    assert_eq!(pairs, [(uses[0], a_param), (uses[1], closure_a), (src.find("b +").unwrap(), b_def), (uses[2], a_param)]);
    // A parameter's uses color as the parameter.
    let cfgs = configs();
    let resolve = |n: &str| craft_syntax::langs::canonical(n).and_then(|c| cfgs.iter().find(|(m, _)| *m == c)).map(|(_, c)| c);
    let spans = highlight(resolve("rust").unwrap(), doc.tree(), src, &resolve);
    let at = |i: usize| spans.iter().find(|s| s.range.start <= i && i < s.range.end).map(|s| s.name);
    assert_eq!(at(a_param), Some("variable.parameter"));
    assert_eq!(at(uses[0]), Some("variable.parameter"));
    assert_eq!(at(uses[2]), Some("variable.parameter"));
}
