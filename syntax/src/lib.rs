//! craft_syntax: an incremental, parallel parsing engine for craft_ui,
//! in the manner of tree-sitter and native to craft_planes.
//!
//! - Grammars are Rust values ([`grammar`]) compiled to LALR(1) tables at
//!   startup; conflicts precedence leaves fork the parser (GLR).
//! - The lexer is context-free, so a text is lexed in chunks at once and
//!   an edit relexes only the tokens that looked at changed bytes.
//! - Trees are arenas of node records with ids that outlive reparses:
//!   reused subtrees keep theirs ([`NodeId`]), so anything keyed by node
//!   (craft_planes families, highlight spans, diff rows) runs again only
//!   for new nodes.
//! - A reparse takes every subtree an edit left alone; a parallel parse
//!   parses regions found by a skeleton pass at once and stitches them by
//!   the same reuse ([`parallel`], `std`). Both give exactly the tree a
//!   fresh parse on one thread gives.
//! - Queries ([`query`]) in tree-sitter's pattern language, and
//!   highlighting ([`highlight`]) from highlight queries; injections and
//!   locals, and highlighting in layers ([`inject`]).
//! - [`reactive`]: trees as craft_planes families and members.
//!
//! See DESIGN.md.

#![no_std]
// Without `std` the parallel parse is gone, and with it the users of the
// chunked lexer, the token array and speculation's outcome.
#![cfg_attr(not(feature = "std"), allow(dead_code))]
extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

pub mod grammar;
mod table;
mod lexer;
mod language;
pub mod blob;
mod tree;
mod parser;
mod doc;
pub mod scan;
pub mod langs;
pub mod query;
pub mod highlight;
pub mod inject;
pub mod reactive;
#[cfg(feature = "std")]
pub mod parallel;

pub use grammar::{Grammar, GrammarError, Rule, Scan, Scanner, TokenScanner};
pub use blob::LoadError;
pub use language::Language;
pub use lexer::Token;
pub use tree::{Tree, Node, NodeId, Children, Leaves};
pub use doc::{Document, Edit, Changes, Splice};
