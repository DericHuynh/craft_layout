//! The grammars that ship, each with its highlight query.
//!
//! Their tables are compiled by `build.rs` (the same table generator
//! [`crate::Grammar::build`] runs) and read at startup with
//! [`crate::Language::from_bytes`]: no table is built at run time. Each
//! language's `TABLES` are those bytes, for shipping a grammar as a data
//! file; its `grammar()` is the grammar itself, for building at run time.
//!
//! The grammar files are also compiled into `build.rs` (by path), so they
//! use only the DSL, the scanners and these macros.

pub mod javascript;
pub mod json;
pub mod markdown;
pub mod markdown_inline;
pub mod rust;
pub mod toml;
pub mod tsx;
pub mod typescript;

/// Build the Rust reference parser for comparisons with [`rust::language`].
/// Only the optional `ts-compare` feature needs Tree-sitter's native grammar.
#[cfg(feature = "ts-compare")]
pub fn tree_sitter_rust_parser() -> Result<tree_sitter::Parser, tree_sitter::LanguageError> {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_rust::LANGUAGE.into())?;
    Ok(parser)
}

use crate::Language;
use alloc::sync::Arc;

/// The shipped languages' names.
pub const NAMES: [&str; 8] = ["json", "rust", "toml", "javascript", "typescript", "tsx", "markdown", "markdown_inline"];

/// The shipped language a name means: its own (`rust`), or a common
/// other name or file extension (`rs`, `js`, `jsx`, `ts`, `md`, ...), any
/// case.
pub fn canonical(name: &str) -> Option<&'static str> {
    let lower = name.trim().to_ascii_lowercase();
    Some(match lower.as_str() {
        "json" | "jsonc" | "json5" => "json",
        "rust" | "rs" => "rust",
        "toml" => "toml",
        "javascript" | "js" | "jsx" | "mjs" | "cjs" | "node" => "javascript",
        "typescript" | "ts" | "mts" | "cts" => "typescript",
        "tsx" => "tsx",
        "markdown" | "md" | "gfm" => "markdown",
        "markdown_inline" => "markdown_inline",
        _ => return None,
    })
}

/// The shipped language a name means ([`canonical`]).
pub fn by_name(name: &str) -> Option<Arc<Language>> {
    Some(match canonical(name)? {
        "json" => json::language(),
        "rust" => rust::language(),
        "toml" => toml::language(),
        "javascript" => javascript::language(),
        "typescript" => typescript::language(),
        "tsx" => tsx::language(),
        "markdown" => markdown::language(),
        _ => markdown_inline::language(),
    })
}

/// A shipped language's queries: highlights, injections and locals (empty
/// where it has none).
pub fn queries(name: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match canonical(name)? {
        "json" => (json::HIGHLIGHTS, "", ""),
        "rust" => (rust::HIGHLIGHTS, rust::INJECTIONS, rust::LOCALS),
        "toml" => (toml::HIGHLIGHTS, "", ""),
        "javascript" => (javascript::HIGHLIGHTS, "", javascript::LOCALS),
        "typescript" => (typescript::HIGHLIGHTS, "", javascript::LOCALS),
        "tsx" => (tsx::HIGHLIGHTS, "", javascript::LOCALS),
        "markdown" => (markdown::HIGHLIGHTS, markdown::INJECTIONS, ""),
        _ => (markdown_inline::HIGHLIGHTS, "", ""),
    })
}

/// A shipped language's highlighting, its queries compiled.
pub fn highlight_config(name: &str) -> Option<crate::inject::HighlightConfig> {
    let (h, i, l) = queries(name)?;
    Some(crate::inject::HighlightConfig::new(by_name(name)?, h, i, l).expect("the shipped queries compile"))
}

/// A shipped language: its compiled tables read once per process with
/// `std` (each call otherwise).
macro_rules! shipped {
    ($file:literal, $scanners:expr) => {{
        fn load() -> alloc::sync::Arc<$crate::Language> {
            let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/", $file, ".lang"));
            alloc::sync::Arc::new($crate::Language::from_bytes(bytes, $scanners).expect("the shipped tables read"))
        }
        #[cfg(feature = "std")]
        {
            static LANG: std::sync::OnceLock<alloc::sync::Arc<$crate::Language>> = std::sync::OnceLock::new();
            LANG.get_or_init(load).clone()
        }
        #[cfg(not(feature = "std"))]
        {
            load()
        }
    }};
}
pub(crate) use shipped;

/// A shipped language's compiled tables.
macro_rules! tables {
    ($file:literal) => { include_bytes!(concat!(env!("OUT_DIR"), "/", $file, ".lang")) };
}
pub(crate) use tables;
