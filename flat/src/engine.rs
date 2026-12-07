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
    fn broadcast(&self, s: u32, axis: Axis, own: Len, child: &dyn Fn(u32) -> Len, out: &mut dyn FnMut(u32, Len));
    /// The root's member along `axis`, given its content length.
    fn root(&self, axis: Axis, content: Len) -> Len;
    /// Whether `s`'s member along a later axis reads its member along an
    /// earlier one (a text's height, its width).
    fn reads_across(&self, s: u32) -> bool;
}

/// What a propagation computed: the members it laid out, by axis.
pub struct Propagated {
    pub lengths: [BTreeMap<u32, Len>; 2],
}

/// Propagates the edits to `stale` (the slots whose declarations, content
/// or children changed) through `graph`, axis by axis.
pub fn propagate(graph: &impl Graph, stale: &[u32]) -> Propagated {
    let edited: BTreeSet<u32> = stale.iter().copied().collect();
    let mut lengths: [BTreeMap<u32, Len>; 2] = [BTreeMap::new(), BTreeMap::new()];
    for axis in 0..2 {
        // Stale along this axis: the edited members, and (a later stratum)
        // those that read a member an earlier axis changed.
        let mut seeds: Vec<u32> = edited.iter().copied().collect();
        if axis == 1 {
            seeds.extend(lengths[0].keys().copied().filter(|&s| graph.reads_across(s)));
        }
        // Up the fold edges: the stale members and their ancestors, deepest
        // first, each from its children (new where computed, else current).
        let mut affected = BTreeSet::new();
        let mut up: Vec<(u32, u32)> = Vec::new();
        for seed in seeds {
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
        {
            let (before, _) = lengths.split_at(axis);
            let other = |s: u32, a: Axis| before.get(a).and_then(|m| m.get(&s)).copied().unwrap_or_else(|| graph.current(s, a));
            for &(_, s) in &up {
                let content = graph.fold(s, axis, &other, &|c| fit.get(&c).copied().unwrap_or_else(|| graph.current(c, axis)));
                fit.insert(s, content);
            }
        }
        // Down the broadcast edges, from the root, with each node's "room
        // changed" bit.
        let root_content = fit.get(&0).copied().unwrap_or_else(|| graph.current(0, axis));
        let new = &mut lengths[axis];
        new.insert(0, graph.root(axis, root_content));
        let mut queue = alloc::vec![(0u32, edited.contains(&0))];
        while let Some((s, room_changed)) = queue.pop() {
            let own = new[&s];
            let mut givens: Vec<(u32, Len)> = Vec::new();
            graph.broadcast(s, axis, own, &|c| fit.get(&c).copied().unwrap_or_else(|| new.get(&c).copied().unwrap_or_else(|| graph.current(c, axis))), &mut |c, given| givens.push((c, given)));
            for (c, given) in givens {
                // Changed: a kept member against what was kept (cutoff); a
                // virtual one when what it follows changed; or one that
                // became kept or stopped being.
                let was = graph.previous(c, axis);
                let kept = graph.kept(c, axis);
                let changed = edited.contains(&c) || kept != was.is_some() || match was {
                    Some(old) => given != old,
                    None => room_changed && graph.follows(c, axis),
                };
                if affected.contains(&c) || changed {
                    new.insert(c, given);
                    queue.push((c, changed || edited.contains(&c)));
                }
            }
        }
    }
    Propagated { lengths }
}
