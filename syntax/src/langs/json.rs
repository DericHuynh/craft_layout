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
        .token("string", scan::json_string, scan::starts_quote)
        .token("number", scan::json_number, scan::starts_json_number)
        .whitespace(scan::json_whitespace)
        .skeleton(&["{", "["], &["}", "]"], 1, &[","]);
    g
}

/// The compiled language.
pub fn language() -> Arc<Language> { super::cached!(grammar) }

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
