//! A spreadsheet engine on `craft_planes`: formulas are rules, cells are
//! members of one recursive family, and an edit recomputes what it reaches.
//!
//! [`Sheet`] is the engine, [`formula`] the language, [`csv`] the file
//! format and [`repl`] the commands the `sheet` binary runs.

pub mod csv;
pub mod formula;
pub mod repl;
mod sheet;

pub use formula::{Fault, Formula, Ref, Value};
pub use sheet::{Edit, Sheet};
