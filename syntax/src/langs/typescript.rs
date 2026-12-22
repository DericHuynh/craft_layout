//! TypeScript: JavaScript's grammar with types ([`super::javascript`]),
//! without JSX.

use super::javascript::{build, js_highlights, Dialect, SCANNERS};
use crate::grammar::Grammar;
use crate::Language;
use alloc::sync::Arc;

pub const TYPESCRIPT: Dialect = Dialect { name: "typescript", types: true, jsx: false };

/// The grammar.
pub fn grammar() -> Grammar { build(TYPESCRIPT) }

/// The compiled language, read from the tables `build.rs` compiled.
pub fn language() -> Arc<Language> { super::shipped!("typescript", SCANNERS) }

/// The compiled tables, as bytes (a data file's contents).
pub const TABLES: &[u8] = super::tables!("typescript");

macro_rules! ts_highlights {
    () => {
        r#"
(type_identifier) @type
((type_identifier) @type.builtin
  (#match? @type.builtin "^(string|number|boolean|any|unknown|never|void|object|symbol|bigint|undefined)$"))
(type_parameter name: (type_identifier) @type.parameter)
(interface_declaration name: (type_identifier) @type)
(type_alias_declaration name: (type_identifier) @type)
(enum_declaration name: (identifier) @type)
(property_signature name: (property_identifier) @property)
(method_signature name: (property_identifier) @function.method)
(accessibility_modifier) @keyword
(override_modifier) @keyword
[
  "abstract" "declare" "enum" "implements" "interface" "keyof" "namespace" "module" "private" "protected"
  "public" "readonly" "type" "infer" "is" "asserts" "satisfies" "global" "unique" "override" "accessor" "out"
] @keyword
["?" "!"] @operator
(optional_chain) @operator
"#
    };
}
pub(crate) use ts_highlights;

/// Highlights: JavaScript's, then the types'.
pub const HIGHLIGHTS: &str = concat!(ts_highlights!(), js_highlights!());
