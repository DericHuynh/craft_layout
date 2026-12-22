//! Changes to a list by place, and the orders that report them.
//!
//! A windowed list keeps its rows' heights by place, so it needs to know
//! how its list changed by place: the key at a place went out, or a key
//! came in at one. [`Splice`] is that change, [`SpliceLog`] keeps the
//! splices of an order's last catch-ups so a reader behind by a few can
//! replay them, and [`Order`] is what such a reader asks of a list kept
//! per changed key (a selection, a group, a syntax tree's items, a diff's
//! lines).
//!
//! These were craft_ui's (`rx/lists.rs`). They live here so a crate that
//! keeps an order of its own (craft_syntax's top-level items, craft_diff's
//! documents) reports it in the shape craft_ui's lists replay.

use super::*;

/// A change to a list's order by place: the key at a place went out, or a
/// key came in at one (each place in the order as it is just then).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Splice<K> {
    /// The key at this place went out.
    Out(usize),
    /// This key came in at this place.
    In(usize, K),
}

impl<K> Splice<K> {
    /// The place it changes.
    pub fn at(&self) -> usize { match self { Splice::Out(i) | Splice::In(i, _) => *i } }

    /// The same change with its key mapped.
    pub fn map<J>(self, f: impl FnOnce(K) -> J) -> Splice<J> {
        match self { Splice::Out(i) => Splice::Out(i), Splice::In(i, k) => Splice::In(i, f(k)) }
    }
}

/// Applies `ops` to `list` in order.
pub fn apply_splices<K: Clone>(list: &mut Vec<K>, ops: &[Splice<K>]) {
    for op in ops {
        match op {
            Splice::Out(i) => { list.remove(*i); }
            Splice::In(i, k) => list.insert(*i, k.clone()),
        }
    }
}

/// The splices of an order's last catch-ups, to replay from any count they
/// started at: none past a catch-up that built the order whole, nor more
/// than a share of the order (a reader that far behind builds its rows
/// again).
#[derive(Clone, Debug)]
pub struct SpliceLog<T> {
    /// Each catch-up's count before it, and its first op.
    marks: Vec<(u64, usize)>,
    ops: Vec<T>,
    /// The count after the last.
    to: u64,
}

impl<T> Default for SpliceLog<T> {
    fn default() -> Self { SpliceLog { marks: Vec::new(), ops: Vec::new(), to: 0 } }
}

impl<T: Clone> SpliceLog<T> {
    /// No changes.
    pub fn new() -> Self { Self::default() }
    /// A catch-up from count `from`.
    pub fn begin(&mut self, from: u64) {
        if self.to != from { self.marks.clear(); self.ops.clear(); }
        self.marks.push((from, self.ops.len()));
    }
    /// An op of the catch-up begun last.
    pub fn push(&mut self, op: T) { self.ops.push(op) }
    /// Ops of the catch-up begun last.
    pub fn extend(&mut self, ops: impl IntoIterator<Item = T>) { self.ops.extend(ops) }
    /// It ended at count `to`, per key or not, the order `len` long.
    pub fn end(&mut self, to: u64, per_key: bool, len: usize) {
        if !per_key || self.ops.len() > 64 + len / 4 { self.marks.clear(); self.ops.clear(); }
        if let Some(&(from, at)) = self.marks.last() && from == to && at == self.ops.len() { self.marks.pop(); }
        self.to = to;
    }
    /// The ops since count `since`: none when not kept.
    pub fn since(&self, since: u64) -> Option<Vec<T>> {
        if since == self.to { return Some(Vec::new()); }
        let &(_, at) = self.marks.iter().find(|(from, _)| *from == since)?;
        Some(self.ops[at..].to_vec())
    }
    /// The count after the last catch-up.
    pub fn to(&self) -> u64 { self.to }
}

/// What a delta region reads of a list kept per changed key: which keys
/// changed since a count, and where a key now stands. `B`: the brand of
/// the context it is read in.
pub trait Order<K, B: Brand = Dynamic> {
    /// The change count now, following every change (for a rule).
    fn stamp(&self, cx: &Cx<Local, B>) -> u64;
    /// The keys changed since count `since` (`None`: not known, read
    /// all) and the count now.
    fn changed(&self, cx: &Cx<Local, B>, since: u64) -> (Option<Vec<K>>, u64);
    /// Where `key` stands: `None` when not shown, else the shown key after
    /// it (`None` when last).
    fn next(&self, cx: &Cx<Local, B>, key: &K) -> Option<Option<K>>;
    /// The shown keys, in order.
    fn keys(&self, cx: &Cx<Local, B>) -> Vec<K>;
    /// Whether none is shown.
    fn is_empty(&self, cx: &Cx<Local, B>) -> bool;
    /// `keys`, all shown, put in order.
    fn sort(&self, cx: &Cx<Local, B>, keys: &mut Vec<K>);
    /// The source collection's change count now, following every change
    /// to it (for a rule): a region keeping rows whose keys left learns
    /// when a key leaves the source too.
    fn source_stamp(&self, cx: &Cx<Local, B>) -> u64;
    /// The source's keys changed since count `since` (`None`: not known)
    /// and its count now.
    fn source_changed(&self, cx: &Cx<Local, B>, since: u64) -> (Option<Vec<K>>, u64);
    /// Whether the source holds `key`.
    fn in_source(&self, cx: &Cx<Local, B>, key: &K) -> bool;
    /// How many keys show.
    fn len(&self, cx: &Cx<Local, B>) -> usize;
    /// The shown keys at places `a..b`.
    fn keys_at(&self, cx: &Cx<Local, B>, a: usize, b: usize) -> Vec<K>;
    /// Where `key` shows, from 0: O(log n).
    fn place(&self, cx: &Cx<Local, B>, key: &K) -> Option<usize>;
    /// The order's changes by place since count `since` (`None`: not
    /// kept, read it whole), and the count now: the count is `stamp`'s.
    fn splices(&self, cx: &Cx<Local, B>, since: u64) -> (Option<Vec<Splice<K>>>, u64);
}
