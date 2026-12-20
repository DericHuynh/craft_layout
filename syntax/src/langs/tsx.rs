//! TSX: TypeScript with JSX ([`super::javascript`]).

use super::javascript::{build, js_highlights, Dialect, SCANNERS};
use super::typescript::ts_highlights;
use crate::grammar::Grammar;
use crate::Language;
use alloc::sync::Arc;

pub const TSX: Dialect = Dialect { name: "tsx", types: true, jsx: true };

/// The grammar.
pub fn grammar() -> Grammar { build(TSX) }

/// The compiled language, read from the tables `build.rs` compiled.
pub fn language() -> Arc<Language> { super::shipped!("tsx", SCANNERS) }

/// The compiled tables, as bytes (a data file's contents).
pub const TABLES: &[u8] = super::tables!("tsx");

/// Highlights: TypeScript's, then JSX's.
pub const HIGHLIGHTS: &str = concat!(ts_highlights!(), js_highlights!(), r#"
(jsx_opening_element name: (identifier) @tag)
(jsx_closing_element name: (identifier) @tag)
(jsx_self_closing_element name: (identifier) @tag)
(jsx_attribute (property_identifier) @attribute)
"#);
