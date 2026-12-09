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

/// Slots to lengths, for what a propagation touches: a power-of-two table,
/// so a read or write takes constant time and the table grows with what is
/// touched, not with the tree. Cleared in time proportional to what it
/// held, so a solve's tables are reused.
///
/// Two ways to place a slot. **Direct**: the slot is its place, in a table
/// larger than every slot (the tree's, its `universe`): no collisions, read
/// in slot order. Taken where a table holds a large part of the tree (a
/// solve of most of it). **Hashed**: open addressing, a slot placed by a
/// multiplicative hash (Fibonacci's) and probed linearly, for a table that
/// holds a few slots of a large tree. Slots come in runs and strides (a
/// list's rows, each so many slots apart): placed by their low bits in a
/// small table, they would pile into long runs of probes.
#[derive(Clone, Default)]
pub struct Members {
    keys: Vec<u32>,
    values: Vec<Len>,
    /// The places written, in the order first written: iteration, clearing.
    order: Vec<u32>,
    /// Whether a slot is its place.
    direct: bool,
    /// The slots of the tree solved (every slot is below): 0 where not
    /// known, and the table never direct.
    universe: usize,
}

const EMPTY: u32 = u32::MAX;

impl Members {
    pub fn new() -> Self { Members::default() }

    /// Room for `n` slots without growing (hashed).
    pub fn with_capacity(n: usize) -> Self {
        let capacity = (n * 2).next_power_of_two().max(16);
        Members { keys: alloc::vec![EMPTY; capacity], values: alloc::vec![0; capacity], order: Vec::with_capacity(n), direct: false, universe: 0 }
    }

    /// Whether `n` slots of the universe are enough of it to place them
    /// directly.
    fn worth_direct(&self, n: usize) -> bool {
        self.universe > 0 && n * 4 >= self.universe
    }

    /// Tells it the tree's slot count: what a direct table must hold.
    pub fn set_universe(&mut self, universe: usize) {
        self.universe = universe;
        if self.direct && self.keys.len() < universe { self.grow_direct(universe); }
    }

    pub fn len(&self) -> usize { self.order.len() }

    pub fn is_empty(&self) -> bool { self.order.is_empty() }

    /// Its table's size.
    pub fn capacity(&self) -> usize { self.keys.len() }

    /// Makes room for `n` slots without growing (emptied).
    pub fn reserve(&mut self, n: usize) {
        if self.direct && self.keys.len() >= self.universe {
            self.clear();
        } else if self.worth_direct(n) {
            self.clear();
            self.grow_direct(self.universe);
        } else if self.keys.len() < n * 2 || self.direct {
            let universe = self.universe;
            *self = Members::with_capacity(n);
            self.universe = universe;
        } else {
            self.clear();
        }
    }

    /// Makes room for `n` more slots, keeping those it holds.
    pub fn make_room(&mut self, n: usize) {
        if self.direct { return; }
        if self.worth_direct(self.len() + n) {
            self.grow_direct(self.universe);
        } else if self.keys.len() < (self.len() + n) * 2 {
            self.rehash((self.len() + n) * 2);
        }
    }

    /// Empties it, keeping its table.
    pub fn clear(&mut self) {
        if self.order.len() * 4 >= self.keys.len() {
            self.keys.fill(EMPTY);
        } else {
            for &at in &self.order { self.keys[at as usize] = EMPTY; }
        }
        self.order.clear();
    }

    /// A hashed slot's place: the top bits of its product with the golden
    /// ratio.
    #[inline]
    fn place(&self, s: u32) -> usize {
        let bits = self.keys.len().trailing_zeros();
        (s.wrapping_mul(0x9E37_79B9) as u64 >> (32 - bits)) as usize & (self.keys.len() - 1)
    }

    #[inline]
    fn find(&self, s: u32) -> Option<usize> {
        if self.direct {
            let at = s as usize;
            return (at < self.keys.len() && self.keys[at] == s).then_some(at);
        }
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
    #[inline]
    pub fn insert(&mut self, s: u32, value: Len) -> Option<Len> {
        if self.direct {
            let at = s as usize;
            if at >= self.keys.len() { self.grow_direct(at + 1); }
            if self.keys[at] == s { return Some(core::mem::replace(&mut self.values[at], value)); }
            self.keys[at] = s;
            self.values[at] = value;
            self.order.push(s);
            return None;
        }
        if (self.order.len() + 1) * 2 > self.keys.len() {
            self.grow();
            // Grown into a direct table: placed so.
            if self.direct { return self.insert(s, value); }
        }
        let mask = self.keys.len() - 1;
        let mut at = self.place(s);
        loop {
            let key = self.keys[at];
            if key == s { return Some(core::mem::replace(&mut self.values[at], value)); }
            if key == EMPTY {
                self.keys[at] = s;
                self.values[at] = value;
                self.order.push(at as u32);
                return None;
            }
            at = (at + 1) & mask;
        }
    }

    fn grow(&mut self) {
        let capacity = (self.keys.len() * 2).max(16);
        if self.worth_direct(capacity / 2) { self.grow_direct(self.universe); } else { self.rehash(capacity); }
    }

    /// Hashed again in a table of at least `capacity`.
    fn rehash(&mut self, capacity: usize) {
        let capacity = capacity.next_power_of_two().max(16);
        let universe = self.universe;
        let old = core::mem::replace(self, Members { keys: alloc::vec![EMPTY; capacity], values: alloc::vec![0; capacity], order: Vec::with_capacity(capacity / 2), direct: false, universe });
        for &at in &old.order { self.insert(old.keys[at as usize], old.values[at as usize]); }
    }

    /// Placed directly, in a table above every slot below `at_least`.
    fn grow_direct(&mut self, at_least: usize) {
        let capacity = at_least.max(self.universe).next_power_of_two().max(16);
        let universe = self.universe;
        let old = core::mem::replace(self, Members { keys: alloc::vec![EMPTY; capacity], values: alloc::vec![0; capacity], order: Vec::with_capacity(capacity / 4), direct: true, universe });
        for &at in &old.order { self.insert(old.keys[at as usize], old.values[at as usize]); }
    }

    /// The slots, in the order first written.
    pub fn keys(&self) -> impl Iterator<Item = u32> + '_ { self.order.iter().map(|&at| self.keys[at as usize]) }

    /// The slots and their lengths, in the order first written.
    pub fn iter(&self) -> impl Iterator<Item = (u32, Len)> + '_ { self.order.iter().map(|&at| (self.keys[at as usize], self.values[at as usize])) }
}

/// A tree as the engine reads it: its links, which members are kept, and
/// its rules.
pub trait Graph {
    /// The root slot: where the broadcast starts.
    fn top(&self) -> u32 { 0 }
    /// How many slots it has (every slot is below): 0 where not known.
    fn slots(&self) -> usize { 0 }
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
    /// `content` reads what a parent reads of a slot along the other axis:
    /// its content where it [keeps one](Self::keeps_content), else its member.
    fn fold(&self, s: u32, axis: Axis, other: &dyn Fn(u32, Axis) -> Len, content: &dyn Fn(u32, Axis) -> Len, child: &dyn Fn(u32) -> Len) -> Len;
    /// The broadcast: `s`'s children's members along `axis`, from `s`'s and
    /// its children's contributions (`child`).
    /// `other` reads members along the other axis (a wrap's lines).
    fn broadcast(&self, s: u32, axis: Axis, own: Len, other: &dyn Fn(u32, Axis) -> Len, content: &dyn Fn(u32, Axis) -> Len, child: &dyn Fn(u32) -> Len, out: &mut dyn FnMut(u32, Len));
    /// The root's member along `axis`, given its content length.
    fn root(&self, axis: Axis, content: Len) -> Len;
    /// Whether `s`'s member along `axis` reads its member along the other
    /// axis (a text's height, its width; a column wrap's width, its height).
    fn reads_across(&self, s: u32, axis: Axis) -> bool;
    /// Whether `s`'s member along `axis` reads its children's members along
    /// the other axis (a row wrap's height, where its children's widths
    /// break its lines).
    fn reads_children_across(&self, s: u32, axis: Axis) -> bool;
    /// Whether edited slot `s` changed what its parent reads of it beyond
    /// its fold (its declaration, its place): its parent is folded again.
    fn reshaped(&self, s: u32) -> bool { let _ = s; true }
    /// Whether `s` reads more of its children than their folds (a wrap
    /// breaking lines at their hypothetical sizes), or something above it
    /// reads its subtree so (it lies in a child a wrap lays out
    /// hypothetically): folded again whenever a child is.
    fn reads_folds(&self, s: u32) -> bool { let _ = s; true }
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
    /// Whether `s` keeps its content (its fold) along `axis` beside its
    /// member, because the two differ: a box that fits its content and is
    /// bounded by its parent's room. Its parent reads the content (as
    /// `child` in [`fold`](Self::fold) and [`broadcast`](Self::broadcast)).
    fn keeps_content(&self, s: u32, axis: Axis) -> bool { let _ = (s, axis); false }
    /// `s`'s content along `axis` as of the last solve, where it
    /// [keeps one](Self::keeps_content).
    fn content(&self, s: u32, axis: Axis) -> Len { self.current(s, axis) }
}

/// What a propagation computed, and the tables it computed it in, kept
/// for the next: the members it laid out (`lengths`, by axis) and each
/// pass's changes (for diagnosis).
#[derive(Default)]
pub struct Scratch {
    pub lengths: [Members; 2],
    /// The contents laid out of the slots that keep one, by axis.
    pub contents: [Members; 2],
    /// Each pass: its axis and where its changes end in `changed`.
    passes: Vec<(Axis, usize)>,
    changed: Vec<(u32, Len)>,
    edited: Members,
    /// Of the edited, those whose children changed while their declaration
    /// stood: their room stands (what follows it is compared, not taken as
    /// changed); they are folded and give out lengths from every child.
    relinked: Members,
    seeds: Members,
    pending: [Vec<u32>; 2],
    depth: Members,
    path: Vec<u32>,
    found: Vec<u32>,
    start: Vec<usize>,
    up: Vec<u32>,
    first_kid: Members,
    next_kid: Members,
    fit: Members,
    folded: Members,
    raised: Members,
    tops: Vec<u32>,
    done: Members,
    queue: Vec<(u32, bool, Option<Len>)>,
    givens: Vec<(u32, Len)>,
    changes: Vec<(u32, Len, Len)>,
}

impl Scratch {
    /// The passes of the last propagation: each one's axis and the members
    /// it changed.
    pub fn passes(&self) -> Vec<(Axis, Vec<(u32, Len)>)> {
        let mut at = 0;
        self.passes.iter().map(|&(axis, end)| { let pass = (axis, self.changed[at..end].to_vec()); at = end; pass }).collect()
    }

    /// Whether the last propagation went back to an axis after the other:
    /// members along x read members along y that changed (a column wrap,
    /// a width from a ratio).
    pub fn fed_back(&self) -> bool { self.passes.len() > 2 }

    /// Tells every table the tree's slot count.
    fn set_universe(&mut self, universe: usize) {
        let [x, y] = &mut self.lengths;
        let [cx, cy] = &mut self.contents;
        for m in [x, y, cx, cy, &mut self.edited, &mut self.seeds, &mut self.depth, &mut self.first_kid, &mut self.next_kid, &mut self.fit, &mut self.folded, &mut self.raised, &mut self.done] {
            m.set_universe(universe);
        }
    }

    /// The largest table it holds.
    pub fn capacity(&self) -> usize {
        [&self.lengths[0], &self.lengths[1], &self.edited, &self.seeds, &self.depth, &self.first_kid, &self.next_kid, &self.fit, &self.folded, &self.raised, &self.done]
            .iter().map(|m| m.capacity()).max().unwrap_or(0)
    }
}

/// What a propagation computed: the members it laid out, by axis.
pub struct Propagated {
    pub lengths: [Members; 2],
    pub contents: [Members; 2],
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

impl Scratch {
    /// The slots of the next propagation's stale ones whose children
    /// changed while their declaration stood ([`Scratch::relinked`]).
    pub fn set_relinked(&mut self, slots: &[u32]) {
        self.relinked.clear();
        self.relinked.make_room(slots.len());
        for &s in slots { self.relinked.insert(s, 0); }
    }
}

/// [`propagate_in`] in tables of its own.
pub fn propagate(graph: &impl Graph, stale: &[u32]) -> Propagated {
    let mut scratch = Scratch::default();
    propagate_in(graph, stale, &mut scratch);
    let passes = scratch.passes();
    Propagated { lengths: core::mem::take(&mut scratch.lengths), contents: core::mem::take(&mut scratch.contents), passes }
}

/// Propagates the edits to `stale` (the slots whose declarations, content
/// or children changed) through `graph`: a pass along x, one along y, then
/// passes alternating while members that read the other axis see it change
/// (a column wrap's width follows its height, a text's height its width).
/// The members laid out are left in `scratch.lengths`.
pub fn propagate_in(graph: &impl Graph, stale: &[u32], scratch: &mut Scratch) {
    scratch.set_universe(graph.slots());
    let [x, y] = &mut scratch.lengths;
    for m in [x, y, &mut scratch.edited] { m.clear(); }
    for m in &mut scratch.contents { m.clear(); }
    scratch.passes.clear();
    scratch.changed.clear();
    scratch.edited.make_room(stale.len());
    for &s in stale { scratch.edited.insert(s, 0); }
    for axis in 0..2 { scratch.pending[axis].clear(); scratch.pending[axis].extend_from_slice(stale); }
    let mut axis = 0;
    for _ in 0..MAX_PASSES {
        if scratch.pending[0].is_empty() && scratch.pending[1].is_empty() { break; }
        if !scratch.pending[axis].is_empty() {
            let from = scratch.changed.len();
            pass(graph, axis, scratch);
            // Members that read this axis across, where it changed: the
            // member's own, or its parent's.
            for k in from..scratch.changed.len() {
                let s = scratch.changed[k].0;
                if graph.reads_across(s, 1 - axis) { scratch.pending[1 - axis].push(s); }
                if let Some(parent) = graph.parent(s).filter(|&p| graph.reads_children_across(p, 1 - axis)) {
                    scratch.pending[1 - axis].push(parent);
                }
            }
            scratch.passes.push((axis, scratch.changed.len()));
        }
        axis = 1 - axis;
    }
    if !(scratch.pending[0].is_empty() && scratch.pending[1].is_empty()) {
        NOT_CONVERGED.store(true, core::sync::atomic::Ordering::Relaxed);
    }
}

/// `s`'s affected children with their lengths before this pass and now
/// (their folds where they have one), into `out`.
fn changes_of(graph: &impl Graph, axis: Axis, s: u32, first_kid: &Members, next_kid: &Members, new: &Members, fit: &Members, contents: &Members, out: &mut Vec<(u32, Len, Len)>) {
    out.clear();
    let mut kid = first_kid.get(s);
    while let Some(c) = kid {
        let c = c as u32;
        let old = if graph.keeps_content(c, axis) { contents.get(c).unwrap_or_else(|| graph.content(c, axis)) } else { new.get(c).unwrap_or_else(|| graph.current(c, axis)) };
        out.push((c, old, fit.get(c).unwrap_or(old)));
        kid = next_kid.get(c);
    }
}

/// One pass along `axis`, from the pending seeds: up the fold edges while
/// folds change, then down the broadcast edges from the highest folded,
/// into `scratch.lengths[axis]` (the other axis's read across); the
/// members it changed appended to `scratch.changed`.
fn pass(graph: &impl Graph, axis: Axis, scratch: &mut Scratch) {
    let Scratch { lengths, contents: both_contents, changed, edited, relinked, seeds: seed_set, pending, depth, path, found, start, up, first_kid, next_kid, fit, folded, raised, tops, done, queue, givens, changes, .. } = scratch;
    let [x, y] = lengths;
    let (new, across) = if axis == 0 { (x, &*y) } else { (y, &*x) };
    let [cx, cy] = both_contents;
    let (contents, contents_across) = if axis == 0 { (cx, &*cy) } else { (cy, &*cx) };
    let seeds = &mut pending[axis];
    for m in [&mut *seed_set, &mut *depth] { m.reserve(seeds.len()); }
    for m in [&mut *first_kid, &mut *next_kid, &mut *raised] { m.clear(); }
    found.clear();
    for &seed in seeds.iter() { seed_set.insert(seed, 0); }
    // The seeds and their ancestors, with depths: a depth is the parent's
    // plus one, memoized, so a seed walks up only to the first slot found.
    for &seed in seeds.iter() {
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
            // Linked under its parent: what changed under it (not under an
            // edited seed, folded and given lengths from every child).
            if let Some(p) = graph.parent(s).filter(|&p| depth.contains(p) && !(seed_set.contains(p) && edited.contains(p))) {
                if let Some(first) = first_kid.insert(p, s as Len) { next_kid.insert(s, first); }
            }
        }
    }
    seeds.clear();
    for m in [&mut *fit, &mut *folded, &mut *done] { m.reserve(found.len()); }
    new.make_room(found.len());
    // Deepest first: a counting sort by depth.
    let deepest = found.iter().map(|&s| depth.get(s).unwrap()).max().unwrap_or(0) as usize;
    start.clear();
    start.resize(deepest + 2, 0);
    for &s in found.iter() { start[deepest - depth.get(s).unwrap() as usize + 1] += 1; }
    for d in 1..start.len() { start[d] += start[d - 1]; }
    up.clear();
    up.resize(found.len(), 0);
    for &s in found.iter() {
        let d = deepest - depth.get(s).unwrap() as usize;
        up[start[d]] = s;
        start[d] += 1;
    }
    // Up the fold edges: a slot is folded again when it is a seed or a
    // child of it raised (its fold moved, or it changed what its parent
    // reads of it); it raises its parent likewise. Where nothing raises,
    // the walk stops: the folds above stand.
    let before = |new: &Members, c: u32| new.get(c).unwrap_or_else(|| graph.current(c, axis));
    // What a parent reads of child `c` where this pass did not fold it: its
    // content where it keeps one, else its member.
    let content_of = |new: &Members, contents: &Members, c: u32| if graph.keeps_content(c, axis) { contents.get(c).unwrap_or_else(|| graph.content(c, axis)) } else { before(new, c) };
    // Along the other axis: a content where kept, else the member.
    let content_across = |c: u32, a: Axis| if graph.keeps_content(c, a) { contents_across.get(c).unwrap_or_else(|| graph.content(c, a)) } else { across.get(c).unwrap_or_else(|| graph.current(c, a)) };
    for &s in up.iter() {
        let mut kid = first_kid.get(s);
        let mut raised_under = false;
        while let Some(c) = kid {
            if raised.contains(c as u32) { raised_under = true; break; }
            kid = next_kid.get(c as u32);
        }
        if !seed_set.contains(s) && !raised_under { continue; }
        folded.insert(s, 0);
        let mut moved = false;
        if graph.sized_by_content(s, axis) {
            let again = if edited.contains(s) { None } else {
                changes_of(graph, axis, s, first_kid, next_kid, new, fit, contents, changes);
                graph.fold_changed(s, axis, content_of(new, contents, s), changes)
            };
            let content = again.unwrap_or_else(|| {
                let read = |c: u32, a: Axis| {
                    let map = if a == axis { &*new } else { across };
                    map.get(c).unwrap_or_else(|| graph.current(c, a))
                };
                let child = |c: u32| fit.get(c).unwrap_or_else(|| content_of(new, contents, c));
                let content = |c: u32, a: Axis| if a == axis { child(c) } else { content_across(c, a) };
                graph.fold(s, axis, &read, &content, &child)
            });
            fit.insert(s, content);
            // Read only where it decides: a seed parent is folded anyway.
            moved = graph.parent(s).is_some_and(|p| !seed_set.contains(p)) && content != content_of(new, contents, s);
        }
        if moved || (edited.contains(s) && graph.reshaped(s)) || graph.parent(s).is_some_and(|p| graph.reads_folds(p)) {
            raised.insert(s, 0);
        }
    }
    // The tops: folded slots whose parents were not (or the root). Their
    // members stand, their parents' inputs being as they were, except the
    // root's, which its fold and the window give.
    tops.clear();
    for &s in up.iter().rev() {
        if folded.contains(s) && graph.parent(s).is_none_or(|p| !folded.contains(p)) { tops.push(s); }
    }
    let top = graph.top();
    for &t in tops.iter() {
        if done.contains(t) { continue; }
        let earlier = new.get(t);
        if t == top {
            let root = graph.root(axis, fit.get(top).unwrap_or_else(|| content_of(new, contents, top)));
            if new.insert(top, root) != Some(root) { changed.push((top, root)); }
        } else if earlier.is_none() {
            new.insert(t, graph.current(t, axis));
        }
        // Down the broadcast edges, each with its "room changed" bit and its
        // member before this pass.
        queue.clear();
        // Its room changed where its declaration did (not where only its
        // children did).
        queue.push((t, edited.contains(t) && !relinked.contains(t), earlier));
        // Each with its member before this pass where it was in this one
        // (else read when asked: as it stood).
        while let Some((s, room_changed, earlier)) = queue.pop() {
            done.insert(s, 0);
            let own = new.get(s).unwrap();
            givens.clear();
            // Only the children that changed, where the graph can tell. Its
            // member stood when it did not change since the last solve (the
            // bit: a virtual member's earlier value cannot be read back) nor
            // since the last pass.
            let partial = !edited.contains(s) && {
                changes_of(graph, axis, s, first_kid, next_kid, new, fit, contents, changes);
                let stood = !room_changed && own == earlier.unwrap_or_else(|| graph.current(s, axis));
                graph.broadcast_changed(s, axis, own, stood, changes, &mut |c, given| givens.push((c, given)))
            };
            if !partial {
                givens.clear();
                let child = |c: u32| fit.get(c).unwrap_or_else(|| content_of(new, contents, c));
                let read = |c: u32, a: Axis| {
                    let map = if a == axis { &*new } else { across };
                    map.get(c).unwrap_or_else(|| graph.current(c, a))
                };
                let content = |c: u32, a: Axis| if a == axis { child(c) } else { content_across(c, a) };
                graph.broadcast(s, axis, own, &read, &content, &child, &mut |c, given| givens.push((c, given)));
            }
            for &(c, given) in givens.iter() {
                // Changed: a kept member against what was kept (cutoff); a
                // virtual one when what it follows changed; or one that
                // became kept or stopped being.
                let previous = graph.previous(c, axis);
                let kept = graph.kept(c, axis);
                let differs = edited.contains(c) || kept != previous.is_some() || match previous {
                    Some(old) => given != old,
                    None => room_changed && graph.follows(c, axis),
                };
                let earlier = new.get(c);
                if folded.contains(c) || differs || earlier.is_some_and(|v| v != given) {
                    new.insert(c, given);
                    if earlier != Some(given) { changed.push((c, given)); }
                    queue.push((c, differs, earlier));
                }
            }
        }
    }
    // The contents folded of the slots that keep one, for the passes and
    // solves after (this pass read them from `fit`).
    for &s in up.iter() {
        if let Some(content) = fit.get(s).filter(|_| graph.keeps_content(s, axis)) { contents.insert(s, content); }
    }
}
