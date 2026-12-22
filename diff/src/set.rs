//! `LineSet`: a set of line keys that is cheap to copy and to compare with
//! its own earlier copies, for `Members`.
//!
//! A `Members` family keeps the set it last settled to and compares the new
//! one with it. Each edit makes a new set; with a plain `BTreeSet` that is a
//! copy of every changed line. Here the set is craft_planes' persistent
//! treap (`PersistentSet`): an insert or removal copies one path
//! (O(log n)), a copy shares everything, and since each key's priority is a
//! hash of the key, a set has one shape whatever the history. So two
//! versions are compared by walking down to where they stop sharing nodes:
//! O(changes · log n), not O(n), and `Members` is told only the keys that
//! changed.

/// A set of line (or token) keys.
pub type LineSet = craft_planes::host::PersistentSet<u64>;
