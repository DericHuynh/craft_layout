//! The shipped grammars, as `build.rs` compiles them: their files by
//! path, with stand-ins for the macros that read compiled tables (there
//! are none yet when the build script runs).

macro_rules! shipped { ($($t:tt)*) => { unreachable!() }; }
pub(crate) use shipped;
macro_rules! tables { ($($t:tt)*) => { &[] }; }
pub(crate) use tables;

#[path = "../src/langs/json.rs"]
pub mod json;
#[path = "../src/langs/rust.rs"]
pub mod rust;
#[path = "../src/langs/toml.rs"]
pub mod toml;
#[path = "../src/langs/javascript.rs"]
pub mod javascript;
#[path = "../src/langs/typescript.rs"]
pub mod typescript;
#[path = "../src/langs/tsx.rs"]
pub mod tsx;
#[path = "../src/langs/markdown.rs"]
pub mod markdown;
#[path = "../src/langs/markdown_inline.rs"]
pub mod markdown_inline;

/// Each shipped grammar, by the name of its tables' file.
pub fn all() -> alloc::vec::Vec<(&'static str, fn() -> crate::grammar::Grammar)> {
    alloc::vec![("json", json::grammar as fn() -> _), ("rust", rust::grammar), ("toml", toml::grammar),
        ("javascript", javascript::grammar), ("typescript", typescript::grammar), ("tsx", tsx::grammar),
        ("markdown", markdown::grammar), ("markdown_inline", markdown_inline::grammar)]
}
