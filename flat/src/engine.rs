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

use alloc::vec::Vec;

use crate::{Axis, Len};

/// Slots to lengths, for what a propagation touches: open addressing in a
/// power-of-two table (a slot's place is the top bits of a multiplicative
/// hash, probed linearly), so a read or write takes constant time and the
/// table grows with what is touched, not with the tree.
#[derive(Clone, Default)]
pub struct Members {
    keys: Vec<u32>,
    values: Vec<Len>,
    /// The slots in the order they were first written: iteration.
    order: Vec<u32>,
}

const EMPTY: u32 = u32::MAX;

impl Members {
    pub fn new() -> Self { Members::default() }

    /// Room for `n` slots without growing.
    pub fn with_capacity(n: usize) -> Self {
        let capacity = (n * 2).next_power_of_two().max(16);
        Members { keys: alloc::vec![EMPTY; capacity], values: alloc::vec![0; capacity], order: Vec::with_capacity(n) }
    }

    pub fn len(&self) -> usize { self.order.len() }

    pub fn is_empty(&self) -> bool { self.order.is_empty() }

    #[inline]
    fn place(&self, s: u32) -> usize {
        let bits = self.keys.len().trailing_zeros();
        (s.wrapping_mul(0x9E37_79B1) as u64 >> (32 - bits)) as usize
    }

    #[inline]
    fn find(&self, s: u32) -> Option<usize> {
        if self.keys.is_empty() { return None; }
        let mask = self.keys.len() - 1;
        let mut at = self.place(s);
        loop {
            let key = self.keys[at];
            if key == s { return Some(at); }
            if key == EMPTY { return None; }
            at = (at + 1) & mask;
        }
    }

    #[inline]
    pub fn get(&self, s: u32) -> Option<Len> {
        self.find(s).map(|at| self.values[at])
    }

    #[inline]
    pub fn contains(&self, s: u32) -> bool { self.find(s).is_some() }

    /// Writes `s`'s length; its earlier one, if it had one.
    pub fn insert(&mut self, s: u32, value: Len) -> Option<Len> {
        if (self.order.len() + 1) * 2 > self.keys.len() { self.grow(); }
        let mask = self.keys.len() - 1;
        let mut at = self.place(s);
        loop {
            let key = self.keys[at];
            if key == s { return Some(core::mem::replace(&mut self.values[at], value)); }
            if key == EMPTY {
                self.keys[at] = s;
                self.values[at] = value;
                self.order.push(s);
                return None;
            }
            at = (at + 1) & mask;
        }
    }

    fn grow(&mut self) {
        let capacity = (self.keys.len() * 2).max(16);
        let old = core::mem::replace(self, Members { keys: alloc::vec![EMPTY; capacity], values: alloc::vec![0; capacity], order: Vec::with_capacity(capacity / 2) });
        for &s in &old.order {
            let value = old.values[old.find(s).unwrap()];
            self.insert(s, value);
        }
    }

    /// The slots, in the order first written.
    pub fn keys(&self) -> impl Iterator<Item = u32> + '_ { self.order.iter().copied() }
}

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
    /// Whether `s`'s member along `axis` is its fold (it fits its content):
    /// otherwise nothing reads the fold, and it is not computed.
    fn sized_by_content(&self, s: u32, axis: Axis) -> bool { let _ = (s, axis); true }
    /// The fold again from what it gave before: `s`'s member as it stood
    /// (`was`) and the children that changed, as (child, length before,
    /// length now). `None` where every child must be folded again.
    fn fold_changed(&self, s: u32, axis: Axis, was: Len, changes: &[(u32, Len, Len)]) -> Option<Len> {
        let _ = (s, axis, was, changes);
        None
    }
    /// The broadcast to the children that changed (`changes`, as for
    /// [`fold_changed`](Self::fold_changed)) alone, the others' being as they
    /// were: `room_same` when `s`'s member is as it stood. `false` where
    /// every child's must be computed again (nothing given then).
    fn broadcast_changed(&self, s: u32, axis: Axis, own: Len, room_same: bool, changes: &[(u32, Len, Len)], out: &mut dyn FnMut(u32, Len)) -> bool {
        let _ = (s, axis, own, room_same, changes, out);
        false
    }
}

/// What a propagation computed: the members it laid out, by axis.
pub struct Propagated {
    pub lengths: [Members; 2],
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
    let mut edited = Members::with_capacity(stale.len());
    for &s in stale { edited.insert(s, 0); }
    let mut lengths: [Members; 2] = [Members::with_capacity(stale.len()), Members::with_capacity(stale.len())];
    let mut pending: [Vec<u32>; 2] = [stale.to_vec(), stale.to_vec()];
    let mut axis = 0;
    let mut passes = Vec::new();
    for _ in 0..MAX_PASSES {
        if pending[0].is_empty() && pending[1].is_empty() { break; }
        let seeds = core::mem::take(&mut pending[axis]);
        if !seeds.is_empty() {
            let [x, y] = &mut lengths;
            let (new, across) = if axis == 0 { (x, &*y) } else { (y, &*x) };
            let changed = pass(graph, axis, &seeds, &edited, across, new);
            // Members that read this axis across, where it changed: the
            // member's own, or its parent's.
            for &(s, _) in &changed {
                if graph.reads_across(s, 1 - axis) { pending[1 - axis].push(s); }
                if let Some(parent) = graph.parent(s).filter(|&p| graph.reads_children_across(p, 1 - axis)) {
                    pending[1 - axis].push(parent);
                }
            }
            passes.push((axis, changed));
        }
        axis = 1 - axis;
    }
    if !(pending[0].is_empty() && pending[1].is_empty()) {
        NOT_CONVERGED.store(true, core::sync::atomic::Ordering::Relaxed);
    }
    Propagated { lengths, passes }
}

/// One pass along `axis`, from `seeds`: up the fold edges, then down the
/// broadcast edges, into `new`; `across` the other axis's new lengths. The
/// members whose lengths it changed.
fn pass(graph: &impl Graph, axis: Axis, seeds: &[u32], edited: &Members, across: &Members, new: &mut Members) -> Vec<(u32, Len)> {
    // Up the fold edges: the seeds and their ancestors, deepest first, each
    // from its children (new where computed, else current). A depth is the
    // parent's plus one, memoized: a seed walks up only to the first slot
    // already found.
    let mut depth = Members::with_capacity(seeds.len());
    let mut path: Vec<u32> = Vec::new();
    let mut found: Vec<u32> = Vec::new();
    for &seed in seeds {
        let mut at = Some(seed);
        let mut base = -1;
        while let Some(s) = at {
            if let Some(d) = depth.get(s) { base = d; break; }
            path.push(s);
            at = graph.parent(s);
        }
        for s in path.drain(..).rev() {
            base += 1;
            depth.insert(s, base);
            found.push(s);
        }
    }
    // Deepest first: a counting sort by depth.
    let deepest = found.iter().map(|&s| depth.get(s).unwrap()).max().unwrap_or(0) as usize;
    let mut start = alloc::vec![0usize; deepest + 2];
    for &s in &found { start[deepest - depth.get(s).unwrap() as usize + 1] += 1; }
    for d in 1..start.len() { start[d] += start[d - 1]; }
    let mut up = alloc::vec![0u32; found.len()];
    for &s in &found {
        let d = deepest - depth.get(s).unwrap() as usize;
        up[start[d]] = s;
        start[d] += 1;
    }
    // Each affected slot's affected children: what changed under it.
    let mut kids_at = Members::new();
    let mut kids: Vec<Vec<u32>> = Vec::new();
    for &s in &found {
        if let Some(p) = graph.parent(s).filter(|&p| depth.contains(p)) {
            let at = match kids_at.get(p) {
                Some(at) => at as usize,
                None => { kids_at.insert(p, kids.len() as Len); kids.push(Vec::new()); kids.len() - 1 }
            };
            kids[at].push(s);
        }
    }
    // A child's length before this pass, and now: its fold where it has one.
    let before = |new: &Members, c: u32| new.get(c).unwrap_or_else(|| graph.current(c, axis));
    let changes = |new: &Members, fit: &Members, s: u32| -> Vec<(u32, Len, Len)> {
        kids_at.get(s).map_or(Vec::new(), |at| kids[at as usize].iter().map(|&c| {
            let old = before(new, c);
            (c, old, fit.get(c).unwrap_or(old))
        }).collect())
    };
    let mut fit = Members::with_capacity(up.len());
    for &s in &up {
        if !graph.sized_by_content(s, axis) { continue; }
        let again = if edited.contains(s) { None } else {
            graph.fold_changed(s, axis, before(new, s), &changes(new, &fit, s))
        };
        let content = again.unwrap_or_else(|| {
            let read = |c: u32, a: Axis| {
                let map = if a == axis { &*new } else { across };
                map.get(c).unwrap_or_else(|| graph.current(c, a))
            };
            let child = |c: u32| fit.get(c).unwrap_or_else(|| read(c, axis));
            graph.fold(s, axis, &read, &child)
        });
        fit.insert(s, content);
    }
    // Down the broadcast edges, from the root, with each node's "room
    // changed" bit.
    let mut changed = Vec::new();
    let top = graph.top();
    let root_content = fit.get(top).unwrap_or_else(|| new.get(top).unwrap_or_else(|| graph.current(top, axis)));
    let root = graph.root(axis, root_content);
    let top_before = before(new, top);
    if new.insert(top, root) != Some(root) { changed.push((top, root)); }
    // Each with its "room changed" bit and its member before this pass.
    let mut queue = alloc::vec![(top, edited.contains(top), top_before)];
    let mut givens: Vec<(u32, Len)> = Vec::new();
    while let Some((s, room_changed, was)) = queue.pop() {
        let own = new.get(s).unwrap();
        givens.clear();
        // Only the children that changed, where the graph can tell. Its member
        // stood when it did not change since the last solve (the bit: a
        // virtual member's earlier value cannot be read back) nor since the
        // last pass.
        let partial = !edited.contains(s)
            && graph.broadcast_changed(s, axis, own, !room_changed && own == was, &changes(new, &fit, s), &mut |c, given| givens.push((c, given)));
        if !partial {
            givens.clear();
            let child = |c: u32| fit.get(c).unwrap_or_else(|| new.get(c).unwrap_or_else(|| graph.current(c, axis)));
            let read = |c: u32, a: Axis| {
                let map = if a == axis { &*new } else { across };
                map.get(c).unwrap_or_else(|| graph.current(c, a))
            };
            graph.broadcast(s, axis, own, &read, &child, &mut |c, given| givens.push((c, given)));
        }
        for &(c, given) in &givens {
            // Changed: a kept member against what was kept (cutoff); a
            // virtual one when what it follows changed; or one that became
            // kept or stopped being.
            let was = graph.previous(c, axis);
            let kept = graph.kept(c, axis);
            let is_edited = edited.contains(c);
            let differs = is_edited || kept != was.is_some() || match was {
                Some(old) => given != old,
                None => room_changed && graph.follows(c, axis),
            };
            let earlier = new.get(c);
            if depth.contains(c) || differs || earlier.is_some_and(|v| v != given) {
                let was = earlier.unwrap_or_else(|| graph.current(c, axis));
                new.insert(c, given);
                if earlier != Some(given) { changed.push((c, given)); }
                queue.push((c, differs, was));
            }
        }
    }
    changed
}
