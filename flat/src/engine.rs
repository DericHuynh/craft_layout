//! A reactive engine over a tree whose topology is its graph (`STORAGE.md`
//! §6d): the part of an incremental solve that does not know layout.
//!
//! Members are a node's lengths, one family per axis. Edges are never
//! stored: they are shapes computed from the tree's links. A parent reads
//! its children (a **fold**: its content length) and children read their
//! parent (a **broadcast**: their length from its room). A member is
//! **materialized** (its value kept, so a new value is compared with it:
//! early cutoff) or **virtual** (never stored, computed when read, so it
//! has no earlier value: it changed when what it follows changed, a bit
//! carried down the broadcast edge). The axes are **strata**: the members
//! of one are solved before the other's, whose members may read them (a
//! text's height, its width).
//!
//! The graph's rules ([`Graph`]) say what each member computes; the engine
//! decides which to compute.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use crate::{Axis, Len};

/// A tree as the engine reads it: its links, which members are kept, and
/// its rules.
pub trait Graph {
    /// The root slot: where the broadcast starts.
    fn top(&self) -> u32 { 0 }
    /// Slot `s`'s parent; `None` for the root.
    fn parent(&self, s: u32) -> Option<u32>;
    /// Whether `s`'s member along `axis` is kept (materialized) after the
    /// edits: its declaration decides.
    fn kept(&self, s: u32, axis: Axis) -> bool;
    /// `s`'s member as of the last solve, if it was kept then.
    fn previous(&self, s: u32, axis: Axis) -> Option<Len>;
    /// `s`'s member as it stands: kept, or computed from its parent's.
    fn current(&self, s: u32, axis: Axis) -> Len;
    /// Whether `s`'s member is virtual and follows its parent's room (a
    /// fill across).
    fn follows(&self, s: u32, axis: Axis) -> bool;
    /// The fold: `s`'s content length along `axis`, from its members along
    /// the earlier axes (`other`: a text's width) and its children's
    /// (`child`).
    fn fold(&self, s: u32, axis: Axis, other: &dyn Fn(u32, Axis) -> Len, child: &dyn Fn(u32) -> Len) -> Len;
    /// The broadcast: `s`'s children's members along `axis`, from `s`'s and
    /// its children's contributions (`child`).
    /// `other` reads members along the other axis (a wrap's lines).
    fn broadcast(&self, s: u32, axis: Axis, own: Len, other: &dyn Fn(u32, Axis) -> Len, child: &dyn Fn(u32) -> Len, out: &mut dyn FnMut(u32, Len));
    /// The root's member along `axis`, given its content length.
    fn root(&self, axis: Axis, content: Len) -> Len;
    /// Whether `s`'s member along `axis` reads its member along the other
    /// axis (a text's height, its width; a column wrap's width, its height).
    fn reads_across(&self, s: u32, axis: Axis) -> bool;
    /// Whether `s`'s member along `axis` reads its children's members along
    /// the other axis (a row wrap's height, where its children's widths
    /// break its lines).
    fn reads_children_across(&self, s: u32, axis: Axis) -> bool;
}

/// What a propagation computed: the members it laid out, by axis.
pub struct Propagated {
    pub lengths: [BTreeMap<u32, Len>; 2],
    /// Each pass: its axis and the members it changed, for diagnosis.
    pub passes: Vec<(Axis, Vec<(u32, Len)>)>,
}

/// Most passes a propagation makes: more means members that read across
/// axes in a cycle, whose lengths are then as the last pass left them.
const MAX_PASSES: usize = 8;

/// Set when a propagation stopped at `MAX_PASSES` with members still
/// changing: for tests.
#[doc(hidden)]
pub static NOT_CONVERGED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Propagates the edits to `stale` (the slots whose declarations, content
/// or children changed) through `graph`: a pass along x, one along y, then
/// passes alternating while members that read the other axis see it change
/// (a column wrap's width follows its height, a text's height its width).
pub fn propagate(graph: &impl Graph, stale: &[u32]) -> Propagated {
    let edited: BTreeSet<u32> = stale.iter().copied().collect();
    let mut lengths: [BTreeMap<u32, Len>; 2] = [BTreeMap::new(), BTreeMap::new()];
    let mut pending: [Vec<u32>; 2] = [edited.iter().copied().collect(), edited.iter().copied().collect()];
    let mut axis = 0;
    let mut passes = Vec::new();
    for _ in 0..MAX_PASSES {
        if pending[0].is_empty() && pending[1].is_empty() { break; }
        let seeds = core::mem::take(&mut pending[axis]);
        if !seeds.is_empty() {
            let mut new = core::mem::take(&mut lengths[axis]);
            let before = new.clone();
            pass(graph, axis, &seeds, &edited, &lengths[1 - axis], &mut new);
            // Members that read this axis across, where it changed: the
            // member's own, or its parent's.
            passes.push((axis, new.iter().filter(|&(s, v)| before.get(s) != Some(v)).map(|(&s, &v)| (s, v)).collect()));
            for (&s, v) in &new {
                if before.get(&s) == Some(v) { continue; }
                if graph.reads_across(s, 1 - axis) { pending[1 - axis].push(s); }
                if let Some(parent) = graph.parent(s).filter(|&p| graph.reads_children_across(p, 1 - axis)) {
                    pending[1 - axis].push(parent);
                }
            }
            lengths[axis] = new;
        }
        axis = 1 - axis;
    }
    if !(pending[0].is_empty() && pending[1].is_empty()) {
        NOT_CONVERGED.store(true, core::sync::atomic::Ordering::Relaxed);
    }
    Propagated { lengths, passes }
}

/// One pass along `axis`, from `seeds`: up the fold edges, then down the
/// broadcast edges, into `new`; `across` the other axis's new lengths.
fn pass(graph: &impl Graph, axis: Axis, seeds: &[u32], edited: &BTreeSet<u32>, across: &BTreeMap<u32, Len>, new: &mut BTreeMap<u32, Len>) {
    // Up the fold edges: the seeds and their ancestors, deepest first, each
    // from its children (new where computed, else current).
    let mut affected = BTreeSet::new();
    let mut up: Vec<(u32, u32)> = Vec::new();
    for &seed in seeds {
        let mut at = Some(seed);
        while let Some(s) = at {
            if !affected.insert(s) { break; }
            let depth = core::iter::successors(graph.parent(s), |&p| graph.parent(p)).count() as u32;
            up.push((depth, s));
            at = graph.parent(s);
        }
    }
    up.sort_unstable_by(|a, b| b.cmp(a));
    let mut fit: BTreeMap<u32, Len> = BTreeMap::new();
    for &(_, s) in &up {
        let read = |c: u32, a: Axis| {
            let map = if a == axis { &*new } else { across };
            map.get(&c).copied().unwrap_or_else(|| graph.current(c, a))
        };
        let child = |c: u32| fit.get(&c).copied().unwrap_or_else(|| read(c, axis));
        let content = graph.fold(s, axis, &read, &child);
        fit.insert(s, content);
    }
    // Down the broadcast edges, from the root, with each node's "room
    // changed" bit.
    let top = graph.top();
    let root_content = fit.get(&top).copied().unwrap_or_else(|| new.get(&top).copied().unwrap_or_else(|| graph.current(top, axis)));
    new.insert(top, graph.root(axis, root_content));
    let mut queue = alloc::vec![(top, edited.contains(&top))];
    while let Some((s, room_changed)) = queue.pop() {
        let own = new[&s];
        let mut givens: Vec<(u32, Len)> = Vec::new();
        {
            let child = |c: u32| fit.get(&c).copied().unwrap_or_else(|| new.get(&c).copied().unwrap_or_else(|| graph.current(c, axis)));
            let read = |c: u32, a: Axis| {
                let map = if a == axis { &*new } else { across };
                map.get(&c).copied().unwrap_or_else(|| graph.current(c, a))
            };
            graph.broadcast(s, axis, own, &read, &child, &mut |c, given| givens.push((c, given)));
        }
        for (c, given) in givens {
            // Changed: a kept member against what was kept (cutoff); a
            // virtual one when what it follows changed; or one that became
            // kept or stopped being.
            let was = graph.previous(c, axis);
            let kept = graph.kept(c, axis);
            let changed = edited.contains(&c) || kept != was.is_some() || match was {
                Some(old) => given != old,
                None => room_changed && graph.follows(c, axis),
            };
            if affected.contains(&c) || changed || new.get(&c).is_some_and(|&v| v != given) {
                new.insert(c, given);
                queue.push((c, changed || edited.contains(&c)));
            }
        }
    }
}
