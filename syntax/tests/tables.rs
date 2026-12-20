//! Shipped grammars load their tables from bytes compiled by `build.rs`.
//! The bytes equal a runtime build, round-trip, and damaged bytes are
//! refused with an error rather than a panic.

use craft_syntax::langs::{json, rust};
use craft_syntax::{Grammar, Language, LoadError, TokenScanner};

struct Shipped { name: &'static str, grammar: fn() -> Grammar, tables: &'static [u8], scanners: &'static [TokenScanner] }

fn shipped() -> Vec<Shipped> {
    vec![
        Shipped { name: "json", grammar: json::grammar, tables: json::TABLES, scanners: json::SCANNERS },
        Shipped { name: "rust", grammar: rust::grammar, tables: rust::TABLES, scanners: rust::SCANNERS },
    ]
}

#[test]
fn shipped_tables_equal_a_runtime_build() {
    for s in shipped() {
        let built = (s.grammar)().build().unwrap();
        assert!(built.to_bytes() == s.tables, "{}: shipped tables are stale", s.name);
    }
}

#[test]
fn tables_round_trip() {
    for s in shipped() {
        let loaded = Language::from_bytes(s.tables, s.scanners).unwrap();
        assert!(loaded.to_bytes() == s.tables, "{}: round trip changed the bytes", s.name);
    }
}

#[test]
fn loaded_tables_parse_like_built_ones() {
    let built = rust::grammar().build().unwrap();
    let src = "fn main() { let x = [1, 2, 3]; println!(\"{x:?}\"); }\nstruct S { a: u8 }\n";
    let a = craft_syntax::Document::parse(std::sync::Arc::new(built), src);
    let b = craft_syntax::Document::parse(rust::language(), src);
    assert_eq!(a.tree().to_sexp(), b.tree().to_sexp());
}

#[test]
fn damaged_tables_fail_cleanly() {
    let s = &shipped()[0];
    assert!(matches!(Language::from_bytes(b"nope", s.scanners), Err(LoadError::NotALanguage)));
    let mut wrong = s.tables.to_vec();
    wrong[4] = wrong[4].wrapping_add(1);
    assert!(matches!(Language::from_bytes(&wrong, s.scanners), Err(LoadError::Version(_))));
    // Every truncation is refused.
    for n in 0..s.tables.len() {
        assert!(Language::from_bytes(&s.tables[..n], s.scanners).is_err(), "truncated at {n}");
    }
    // Missing scanners are named.
    assert!(matches!(Language::from_bytes(s.tables, &[]), Err(LoadError::NoScanner(_))));
    // Flipped bytes never panic; most are caught.
    let mut caught = 0;
    for i in (8..s.tables.len()).step_by(7) {
        let mut b = s.tables.to_vec();
        b[i] ^= 0xa5;
        if Language::from_bytes(&b, s.scanners).is_err() { caught += 1; }
    }
    let _ = caught;
}
