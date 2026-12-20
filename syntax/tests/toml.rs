//! TOML: the forms of the spec, every TOML file of the worktree and the
//! external clones, and the incremental and parallel oracles.

mod common;
use common::*;
use craft_syntax::langs::toml;
use craft_syntax::Document;

const SAMPLE: &str = r#"# A document.
title = "TOML Example"
"quoted key" = 'literal'
a.b.c = 1_000
hex = 0xDEAD_beef
oct = 0o755
bin = 0b1101
flt = -3.14e+10
special = [inf, -inf, nan, +nan]
odt = 1979-05-27T07:32:00Z
odt2 = 1979-05-27 00:32:00.999999-07:00
ldt = 1979-05-27T07:32:00
ld = 1979-05-27
lt = 07:32:00
lt2 = 07:32
ml = """
Roses are red
Violets are "blue" ""
"""
mll = '''
C:\path '' '''
bools = [true, false]
nested = [[1, 2], ["a", 'b'], [[3]], ]
inline = { x = 1, y = { z = "w" }, }

[server]
host = "localhost" # trailing comment
1234 = "numeric key"
true = "boolean key"

[[products]]
name = "Hammer"
sku = 738594937

[[products]]

[dog."tater.man"]
type.name = "pug"
"#;

#[test]
fn the_spec_forms_parse() {
    let doc = Document::parse(toml::language(), SAMPLE);
    assert_eq!(first_error(doc.tree(), SAMPLE), None, "{}", doc.tree().to_sexp());
    let t = doc.tree().to_sexp();
    for k in ["offset_date_time", "local_date_time", "local_date", "local_time", "table_array_element", "inline_table", "dotted_key", "quoted_key", "float", "integer", "boolean"] {
        assert!(t.contains(k), "no {k} in {t}");
    }
}

#[test]
fn corpus_parses_without_errors() {
    let files = corpus_files(&["toml"], &[]);
    assert!(files.len() > 20, "the corpus is missing ({} files)", files.len());
    let (n, bytes, failed) = parse_corpus(&toml::language(), &files);
    println!("{n} files, {bytes} bytes");
    assert_failures(&failed, &[]);
}

#[test]
fn reparses_equal_fresh_parses() {
    let lang = toml::language();
    for seed in 0..seeds(6) {
        check_random_edits(&lang, SAMPLE, &["[", "]", "[[", "]]", "\"", "'''", "=", "1", "a.b", "#", "\n", "{", "}", ",", "1979-05-27", "T07:00:00Z"], seed, 80);
    }
}

#[test]
fn parallel_equals_one_thread() {
    let files = corpus_files(&["toml"], &[]);
    let mut text = joined(&files, 1 << 20);
    while text.len() < 600_000 { let t = text.clone(); text.push_str(&t); }
    for threads in [2, 4] { assert_parallel_same(&toml::language(), &text, threads); }
    assert_parallel_same(&toml::language(), SAMPLE, 4);
}
