//! Rust forms the grammar once read wrongly: tuple fields with a
//! visibility and a tuple type, and contextual keywords, as keywords and
//! as identifiers.

mod common;
use common::*;
use craft_syntax::langs::rust;
use craft_syntax::Document;

fn sexp(src: &str) -> String {
    let doc = Document::parse(rust::language(), src);
    assert!(!doc.tree().has_error(), "errors in {src:?}: {}", doc.tree().to_sexp());
    doc.tree().to_sexp()
}

#[test]
fn tuple_fields_with_a_visibility() {
    let t = sexp("struct S(pub (A, B), pub(crate) u32, pub(in crate::x) u8, pub [u8; 2]);");
    assert!(t.contains("(visibility_modifier 9..12 (\"pub\" 9..12)) type: (tuple_type"), "{t}");
    assert_eq!(t.matches("visibility_modifier").count(), 4, "{t}");
    let t = sexp("pub(crate) fn f() {} pub(super) struct T(pub(self) u8);");
    assert_eq!(t.matches("visibility_modifier").count(), 3, "{t}");
}

#[test]
fn contextual_keywords_as_keywords() {
    let t = sexp("union U { a: u32, b: f32 }");
    assert!(t.contains("(union_item 0..26 (\"union\" 0..5) name:"), "{t}");
    sexp("impl<T> Tr for T { default fn f() {} default unsafe fn g() {} default const fn h() {} }");
    sexp("pub unsafe auto trait Send {}");
    sexp("auto trait Marker {}");
    sexp("fn f(x: u8) { let p = &raw const x; let q = &raw mut x; }");
    sexp("unsafe extern \"C\" { safe fn f(); unsafe fn g(); safe static X: u8; static Y: u8; }");
}

#[test]
fn contextual_keywords_as_identifiers() {
    for src in [
        "fn union(a: u8) -> u8 { let union = a; union + union.max(1) }",
        "fn f() { let default = 1; let raw = default; g(&raw, raw.len()); let auto = raw; let safe = auto; }",
        "fn f() { x.union(y); S::default(); let d = Default::default(); }",
        "fn f() { default(); union!(x); auto = 2; }",
        "use std::collections::HashSet; fn f(a: HashSet<u8>) { a.union(&b).count(); }",
        "struct S { union: u8, default: u8, raw: bool, safe: bool, auto: u8 }",
    ] {
        let t = sexp(src);
        assert!(!t.contains("union_item"), "{t}");
    }
}

#[test]
fn contextual_keywords_reparse() {
    let lang = rust::language();
    let src = "union U { a: u8 }\nfn f() { let raw = 1; let p = &raw const raw; default(); }\nimpl T for S { default fn g() {} }\n";
    for seed in 0..seeds(4) {
        check_random_edits(&lang, src, &["union", "raw", " ", "const", "mut", "default", "fn", "x", "(", ")"], seed, 80);
    }
}
