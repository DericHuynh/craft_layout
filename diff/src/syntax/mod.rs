//! The structural diff, on craft_syntax trees (feature `syntax`).
//!
//! A hybrid: the line diff first, then a tree diff only where lines
//! changed. The line diff's anchors are cheap and exact, and they already
//! cut a file's changes into small regions; inside each, the two sides'
//! subtrees are matched by content hash (top down, as GumTree does), then
//! their remaining tokens by kind and text, brackets kept in pairs; what no
//! region matched is matched across regions as moves. Whitespace lies
//! outside every token, so reindenting or rewrapping changes nothing;
//! comments are tokens, so a changed comment is a change. See the README.
//!
//! - [`SyntaxAtoms`] (`atoms.rs`): the [`Atoms`](crate::Atoms) source from
//!   syntax leaves, with node paths.
//! - [`Matcher`], [`Structure`] (`structure.rs`): the diff, each region's
//!   part cached by the ids of its subtrees.
//! - `matching.rs`: the algorithm; `flat.rs`: regions' subtrees as arrays.
//! - [`LiveSyntax`] (`live.rs`): two documents kept through edits, the
//!   tokens that changed or moved as `Members` sets.

pub mod atoms;
mod flat;
pub mod live;
pub mod matching;
pub mod structure;

pub use atoms::SyntaxAtoms;
pub use live::LiveSyntax;
pub use structure::{line_starts, Lines, Mark, Matcher, SideText, Structure, Work};

use crate::lines::LineDiff;
use alloc::sync::Arc;
use craft_syntax::{Document, Language};

/// The language of a file, by its name's extension: `.rs` and `.json`.
pub fn language_for(path: &str) -> Option<Arc<Language>> {
    let ext = path.rsplit_once('.')?.1;
    match ext {
        "rs" => Some(craft_syntax::langs::rust::language()),
        "json" => Some(craft_syntax::langs::json::language()),
        _ => None,
    }
}

/// The structural diff of two parsed documents from scratch, given their
/// line diff.
pub fn structure(before: &Document, after: &Document, diff: &LineDiff) -> Structure {
    let starts = [line_starts(before.text().as_bytes()), line_starts(after.text().as_bytes())];
    let sides = [
        SideText { text: before.text(), tree: before.tree(), starts: &starts[0] },
        SideText { text: after.text(), tree: after.tree(), starts: &starts[1] },
    ];
    Matcher::new().diff(sides, &diff.hunks())
}
