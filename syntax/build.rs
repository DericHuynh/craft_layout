//! Compiles the shipped grammars' tables (`src/langs/`) to bytes in
//! `OUT_DIR`, so a program reads them at startup instead of building
//! them (`Language::from_bytes`; see `src/blob.rs`).
//!
//! The grammar DSL, the table generator, the lexer's tables and the byte
//! format are the crate's own modules, compiled here by path: the bytes
//! are exactly what `Grammar::build` makes at run time (a test checks).

#![allow(dead_code, unused_imports, unused_macros)]
extern crate alloc;

#[path = "src/grammar.rs"]
pub mod grammar;
#[path = "src/table.rs"]
mod table;
#[path = "src/lexer.rs"]
mod lexer;
#[path = "src/language.rs"]
mod language;
#[path = "src/blob.rs"]
mod blob;
#[path = "src/scan.rs"]
pub mod scan;

pub use language::Language;

#[path = "build/langs.rs"]
mod langs;

fn main() {
    // Each file by name: a directory's entry is not reliably checked for
    // changes to the files in it.
    for f in ["build.rs", "build/langs.rs", "src/grammar.rs", "src/table.rs", "src/lexer.rs", "src/language.rs", "src/blob.rs", "src/scan.rs"] {
        println!("cargo:rerun-if-changed={f}");
    }
    for e in std::fs::read_dir("src/langs").expect("src/langs").flatten() {
        println!("cargo:rerun-if-changed={}", e.path().display());
    }
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    for (name, grammar) in langs::all() {
        let lang = grammar().build().unwrap_or_else(|e| panic!("the {name} grammar does not compile: {e:?}"));
        std::fs::write(out.join(format!("{name}.lang")), lang.to_bytes()).expect("write the tables");
    }
}
