//! The full solver's depth-first sizing search, for the batch scheduler's
//! back-edge cut (`src/cycle_cut.rs`). The same files are part of `cycles.rs`.
use vstd::prelude::*;

#[path = "../src/cycle_rules.rs"]
pub mod kernel;

#[path = "cycle_events.rs"]
mod events;
pub use events::*;

#[path = "cycle_dfs.rs"]
pub mod dfs;

#[path = "cycle_cut.rs"]
pub mod cut;
