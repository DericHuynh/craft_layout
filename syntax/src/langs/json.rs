//! JSON (RFC 8259, as serde_json reads it): one value, ASCII whitespace,
//! strict numbers and strings. Node kinds as tree-sitter-json's.

use crate::grammar::*;
use crate::scan;
use crate::{choice, seq, Language};
use alloc::sync::Arc;

/// The grammar.
pub fn grammar() -> Grammar {
    let mut g = Grammar::new("json");
    g.rule("document", s("_value"))
        .rule("_value", choice![s("object"), s("array"), s("number"), s("string"), s("true"), s("false"), s("null")])
        .rule("object", seq!["{", sep(s("pair"), ","), "}"])
        .rule("pair", seq![field("key", s("string")), ":", field("value", s("_value"))])
        .rule("array", seq!["[", sep(s("_value"), ","), "]"])
        .rule("true", "true")
        .rule("false", "false")
        .rule("null", "null")
        .tokens(SCANNERS)
        .whitespace(scan::json_whitespace)
        .skeleton(&["{", "["], &["}", "]"], 1, &[","]);
    g
}

/// The named tokens.
pub const SCANNERS: &[TokenScanner] = &[
    ("string", scan::json_string, scan::starts_quote),
    ("number", scan::json_number, scan::starts_json_number),
];

/// The compiled language, read from the tables `build.rs` compiled.
pub fn language() -> Arc<Language> { super::shipped!("json", SCANNERS) }

/// The compiled tables, as bytes (a data file's contents).
pub const TABLES: &[u8] = super::tables!("json");

/// Highlights, tree-sitter-json's names.
pub const HIGHLIGHTS: &str = r#"
(pair key: (string) @string.special.key)
(string) @string
(number) @number
[(true) (false)] @constant.builtin
(null) @constant.builtin
["{" "}" "[" "]"] @punctuation.bracket
["," ":"] @punctuation.delimiter
"#;
