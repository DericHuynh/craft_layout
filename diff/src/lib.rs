//! craft_diff: a content-aware diff.
//!
//! - **Lines** (`lines.rs`): unique lines anchor the diff (a longest rising
//!   run of them, per segment between pairs no move crosses: `anchors.rs`); between
//!   anchors the histogram diff (`histogram.rs`), which falls back to
//!   Myers' (`myers.rs`).
//! - **Moves** (`moves.rs`): changed lines whose grams recur among the
//!   other side's changed lines.
//! - **Within lines** (`intraline.rs`): a changed line paired with its new
//!   version, diffed by atoms from a pluggable source (`atoms.rs`; the
//!   fallback cuts words, whitespace and punctuation; a syntax engine's
//!   leaves plug in there).
//! - **Patch space** (`patch.rs`): `-U0` hunks with git's arithmetic, git's
//!   own patch parsed, and each line's identity in it.
//! - **Edits** (`engine.rs`, `order.rs`, `set.rs`, `live.rs`): two keyed
//!   documents and their diff kept through splices, diffed again only
//!   between the nearest anchors that stand, its answers `Members` sets in
//!   a craft_planes context.
//! - **Output** (`rows.rs`, `render.rs`, `osc.rs`): rows for a view, a
//!   headless text renderer (stacked and side by side), OSC 1717 v1.
//! - **Structure** (`syntax/`, feature `syntax`): a tree diff on
//!   craft_syntax inside the line diff's changed regions: which tokens
//!   truly changed or moved, kept through edits as `Members`.
//!
//! The core is `no_std` with `alloc`; the `craft-diff` command (feature
//! `std`) adds files, git and the terminal (`cli.rs`).

#![no_std]
extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

mod anchors;
pub mod atoms;
pub mod engine;
pub mod histogram;
mod intern;
pub mod intraline;
pub mod lines;
pub mod live;
pub mod moves;
pub mod myers;
pub mod order;
pub mod osc;
pub mod patch;
pub mod render;
pub mod rows;
pub mod set;
#[cfg(feature = "std")]
pub mod cli;
#[cfg(feature = "syntax")]
pub mod syntax;

pub use atoms::{Atom, Atoms, Words};
pub use engine::{Edit, Engine, Line, Side, Work};
pub use intern::{display, split_lines, Interner};
pub use lines::{Hunk, LineDiff};
pub use live::LiveDiff;
pub use order::{Order, Splice};
pub use patch::{Ident, Kind, PatchMap};
pub use rows::{layout, layout_with, side_by_side, Finer, LineSpans, Region, Row, RowKind, SideRow};
pub use set::LineSet;

/// Diffs two texts from scratch: their lines interned, then
/// [`LineDiff::new`].
pub fn diff_texts(before: &[u8], after: &[u8]) -> (LineDiff, Interner) {
    let mut interner = Interner::new();
    let b: alloc::vec::Vec<u32> = split_lines(before).iter().map(|l| interner.intern(l)).collect();
    let a: alloc::vec::Vec<u32> = split_lines(after).iter().map(|l| interner.intern(l)).collect();
    (LineDiff::new(&b, &a, &interner), interner)
}
