//! An element space (`ui/OWNERSHIP.md` §3.1): dense slots with
//! generations, a tree's links and depths, and a log of what was relinked.
//!
//! One `Space` is the one record of a tree's structure that its users share
//! (craft_ui's store, the scene's rules, craft_flat's solve): each reads it
//! in place, none keeps a copy. It is written and read through `&Space`:
//! its values sit in chunks that double and never move, each value a
//! `Cell`, so a reader holds no borrow that a writer could trip over, and a
//! read is an index (no borrow flag, no `unsafe`).
//!
//! Links are a list per parent: first and last child, next and previous
//! sibling, so inserting before any sibling, appending and removing are
//! O(1). A slot's depth is kept with its links (the root's 0): moving a
//! subtree to another depth rewrites its depths, nothing else does.
#![no_std]

extern crate alloc;

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::{Cell, OnceCell, RefCell};

/// No link.
pub const NONE: u32 = u32::MAX;

/// Slots in the first chunk; each next chunk twice the one before.
const FIRST: usize = 64;
/// Chunks enough for every `u32` slot.
const CHUNKS: usize = 27;

/// Values by slot in chunks of 64, 128, 256, … slots: a value never moves,
/// and a chunk is made when its first slot is.
pub struct Chunks<T> {
    chunks: [OnceCell<Box<[Cell<T>]>>; CHUNKS],
}

impl<T: Copy> Default for Chunks<T> {
    fn default() -> Self { Chunks { chunks: [const { OnceCell::new() }; CHUNKS] } }
}

/// Slot `i`'s chunk and its place in it.
#[inline(always)]
fn locate(i: usize) -> (usize, usize) {
    let k = i / FIRST + 1;
    let c = (usize::BITS - 1 - k.leading_zeros()) as usize;
    (c, i - FIRST * ((1 << c) - 1))
}

impl<T: Copy> Chunks<T> {
    /// Slot `i`'s cell; its chunk is made.
    #[inline(always)]
    pub fn cell(&self, i: usize) -> &Cell<T> {
        let (c, at) = locate(i);
        &self.chunks[c].get().expect("a slot made")[at]
    }

    /// Slot `i`'s cell, if its chunk is made.
    #[inline(always)]
    pub fn try_cell(&self, i: usize) -> Option<&Cell<T>> {
        let (c, at) = locate(i);
        self.chunks[c].get().map(|chunk| &chunk[at])
    }

    #[inline(always)]
    pub fn get(&self, i: usize) -> T { self.cell(i).get() }

    #[inline(always)]
    pub fn set(&self, i: usize, v: T) { self.cell(i).set(v) }

    /// Makes slot `i`'s chunk, its values `fill`.
    pub fn make(&self, i: usize, fill: T) {
        let (c, _) = locate(i);
        self.chunks[c].get_or_init(|| (0..FIRST << c).map(|_| Cell::new(fill)).collect());
    }

    /// Bytes its chunks take.
    pub fn bytes(&self) -> usize {
        self.chunks.iter().filter_map(|c| c.get()).map(|c| c.len() * core::mem::size_of::<T>()).sum()
    }
}

/// A slot's links.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    pub parent: u32,
    pub first: u32,
    pub last: u32,
    pub next: u32,
    pub prev: u32,
}

impl Link {
    pub const NONE: Link = Link { parent: NONE, first: NONE, last: NONE, next: NONE, prev: NONE };
}

/// Slots that changed, in the order they last changed: a consumer asks for
/// those since the count it last saw (`changed_since`), each listed once.
/// Compacted to the standing changes when they are under half.
#[derive(Default)]
pub struct Log {
    count: Cell<u64>,
    entries: RefCell<Entries>,
}

#[derive(Default)]
struct Entries {
    /// (count, slot), in count order; one stands where it is its slot's
    /// latest (`at`).
    changes: Vec<(u64, u32)>,
    /// Each slot's latest change count (0: none).
    at: Vec<u64>,
    /// Slots changed at least once.
    live: usize,
    /// Where each reader that reads as one (`changed_since_as`) read up
    /// to: what all of them read is dropped.
    readers: Vec<u64>,
}

impl Log {
    /// The count now: changes noted after it are later.
    pub fn now(&self) -> u64 { self.count.get() + 1 }

    /// Notes a change of slot `s`.
    pub fn note(&self, s: u32) {
        let n = self.count.get() + 1;
        self.count.set(n);
        let mut e = self.entries.borrow_mut();
        let Entries { changes, at, live, .. } = &mut *e;
        let i = s as usize;
        if at.len() <= i { at.resize(i + 1, 0); }
        if at[i] == 0 { *live += 1; }
        at[i] = n;
        changes.push((n, s));
        if changes.len() > 2 * *live + 64 { changes.retain(|&(n, s)| at[s as usize] == n); }
    }

    /// The slots changed since `since` (a count `now` gave), each once, in
    /// the order they last changed; and the count now.
    pub fn changed_since(&self, since: u64) -> (Vec<u32>, u64) {
        let e = self.entries.borrow();
        let (changes, at) = (&e.changes, &e.at);
        let from = changes.partition_point(|&(n, _)| n < since);
        (changes[from..].iter().filter(|&&(n, s)| at[s as usize] == n).map(|&(_, s)| s).collect(), self.now())
    }

    /// `changed_since`, by reader `reader` (a small number its owner
    /// picks): once every such reader has read past a change, it is dropped.
    /// A reader asking from 0 reads from scratch (it must not need the
    /// changes then).
    pub fn changed_since_as(&self, reader: usize, since: u64) -> (Vec<u32>, u64) {
        let out = self.changed_since(since);
        let mut e = self.entries.borrow_mut();
        if e.readers.len() <= reader { e.readers.resize(reader + 1, 0); }
        e.readers[reader] = out.1;
        let floor = e.readers.iter().copied().min().unwrap_or(0);
        let upto = e.changes.partition_point(|&(n, _)| n < floor);
        if upto > 0 {
            let Entries { changes, at, live, .. } = &mut *e;
            for &(n, s) in &changes[..upto] { if at[s as usize] == n { at[s as usize] = 0; *live -= 1; } }
            changes.drain(..upto);
            if changes.capacity() > 4 * changes.len() + 64 { changes.shrink_to(2 * changes.len() + 16); }
        }
        out
    }

    /// Whether anything changed since `since`.
    pub fn changed(&self, since: u64) -> bool { self.count.get() >= since }
}

/// A value per slot (`fill` where none was written), and, if made
/// `logged`, a log of the slots whose value changed: one owner writes it,
/// its readers read it in place and ask the log what changed since they
/// last read. A column whose readers follow changes another way keeps no
/// log (sixteen bytes a change, kept until read).
pub struct Column<T: Copy> {
    values: Chunks<T>,
    /// Slots whose chunk is made.
    len: Cell<usize>,
    fill: T,
    logs: bool,
    changed: Log,
}

impl<T: Copy + PartialEq> Column<T> {
    /// A column without a log.
    pub fn new(fill: T) -> Column<T> {
        Column { values: Chunks::default(), len: Cell::new(0), fill, logs: false, changed: Log::default() }
    }

    /// A column whose changes are logged (`changed`).
    pub fn logged(fill: T) -> Column<T> {
        Column { logs: true, ..Column::new(fill) }
    }

    /// Slot `s`'s value.
    #[inline(always)]
    pub fn get(&self, s: u32) -> T {
        match self.values.try_cell(s as usize) { Some(c) => c.get(), None => self.fill }
    }

    /// Writes slot `s`'s value; whether it changed (then it is logged).
    pub fn set(&self, s: u32, v: T) -> bool {
        let i = s as usize;
        if self.values.try_cell(i).is_none() {
            if v == self.fill { return false; }
            self.values.make(i, self.fill);
            self.len.set(self.len.get().max(i + 1));
        }
        let cell = self.values.cell(i);
        if cell.get() == v { return false; }
        cell.set(v);
        if self.logs { self.changed.note(s); }
        true
    }

    /// The log of slots whose value changed (empty unless `logged`).
    pub fn changed(&self) -> &Log { &self.changed }

    /// Bytes its chunks take.
    pub fn bytes(&self) -> usize { self.values.bytes() }
}

/// A tree's slots, links and depths.
pub struct Space {
    links: Chunks<Link>,
    depths: Chunks<u32>,
    generations: Chunks<u32>,
    alive: Chunks<bool>,
    /// Slots made (live or free).
    len: Cell<u32>,
    free: RefCell<Vec<u32>>,
    /// Slots added, moved, freed, and parents whose children changed.
    relinked: Log,
}

impl Default for Space {
    fn default() -> Self { Space::new() }
}

impl Space {
    pub fn new() -> Space {
        Space { links: Chunks::default(), depths: Chunks::default(), generations: Chunks::default(), alive: Chunks::default(), len: Cell::new(0), free: RefCell::new(Vec::new()), relinked: Log::default() }
    }

    /// Slots made so far (every live slot is below).
    #[inline(always)]
    pub fn len(&self) -> usize { self.len.get() as usize }

    pub fn is_empty(&self) -> bool { self.len.get() == 0 }

    /// A new slot, alone (no parent, no children), depth 0: a freed one
    /// first, its generation bumped.
    pub fn make(&self) -> u32 {
        // (A freed slot made again by number, `make_at`, stays listed: skipped.)
        let popped = { let mut free = self.free.borrow_mut(); loop { match free.pop() { Some(s) if self.alive.get(s as usize) => continue, f => break f } } };
        let s = match popped {
            Some(s) => {
                self.generations.set(s as usize, self.generations.get(s as usize).wrapping_add(1));
                s
            }
            None => {
                let s = self.len.get();
                self.len.set(s + 1);
                self.links.make(s as usize, Link::NONE);
                self.depths.make(s as usize, 0);
                self.generations.make(s as usize, 0);
                self.alive.make(s as usize, false);
                s
            }
        };
        self.links.set(s as usize, Link::NONE);
        self.depths.set(s as usize, 0);
        self.alive.set(s as usize, true);
        self.relinked.note(s);
        s
    }

    /// Makes slot `s` (it is not live): numbered by its user, as a tree
    /// mirroring another's numbering. Slots below it not yet made are made
    /// free.
    pub fn make_at(&self, s: u32) {
        let again = s < self.len.get();
        while self.len.get() <= s {
            let t = self.len.get();
            self.len.set(t + 1);
            self.links.make(t as usize, Link::NONE);
            self.depths.make(t as usize, 0);
            self.generations.make(t as usize, 0);
            self.alive.make(t as usize, false);
            self.alive.set(t as usize, false);
            if t != s { self.free.borrow_mut().push(t); }
        }
        debug_assert!(!self.alive.get(s as usize), "slot {s} is not live");
        // Made before (freed, or made free below a later one): a new
        // generation. It stays in the free list, which `make` skips.
        if again { self.generations.set(s as usize, self.generations.get(s as usize).wrapping_add(1)); }
        self.links.set(s as usize, Link::NONE);
        self.depths.set(s as usize, 0);
        self.alive.set(s as usize, true);
        self.relinked.note(s);
    }

    /// Frees slot `s`: it is detached and has no children.
    pub fn free(&self, s: u32) {
        debug_assert!(self.alive(s), "slot {s} is live");
        let l = self.link(s);
        debug_assert!(l.parent == NONE && l.first == NONE, "slot {s} is detached and childless");
        self.alive.set(s as usize, false);
        self.free.borrow_mut().push(s);
        self.relinked.note(s);
    }

    /// Whether slot `s` is live.
    #[inline(always)]
    pub fn alive(&self, s: u32) -> bool {
        (s as usize) < self.len() && self.alive.get(s as usize)
    }

    #[inline(always)]
    pub fn generation(&self, s: u32) -> u32 { self.generations.get(s as usize) }

    #[inline(always)]
    pub fn link(&self, s: u32) -> Link { self.links.get(s as usize) }

    #[inline(always)]
    fn some(link: u32) -> Option<u32> { (link != NONE).then_some(link) }

    #[inline(always)]
    pub fn parent(&self, s: u32) -> Option<u32> { Self::some(self.link(s).parent) }
    #[inline(always)]
    pub fn first_child(&self, s: u32) -> Option<u32> { Self::some(self.link(s).first) }
    #[inline(always)]
    pub fn last_child(&self, s: u32) -> Option<u32> { Self::some(self.link(s).last) }
    #[inline(always)]
    pub fn next_sibling(&self, s: u32) -> Option<u32> { Self::some(self.link(s).next) }
    #[inline(always)]
    pub fn prev_sibling(&self, s: u32) -> Option<u32> { Self::some(self.link(s).prev) }
    #[inline(always)]
    pub fn depth(&self, s: u32) -> u32 { self.depths.get(s as usize) }

    /// `s`'s children, in order.
    pub fn children(&self, s: u32) -> impl Iterator<Item = u32> + '_ {
        core::iter::successors(self.first_child(s), move |&c| self.next_sibling(c))
    }

    /// `s`'s children, last first.
    pub fn children_rev(&self, s: u32) -> impl Iterator<Item = u32> + '_ {
        core::iter::successors(self.last_child(s), move |&c| self.prev_sibling(c))
    }

    fn update(&self, s: u32, f: impl FnOnce(&mut Link)) {
        let cell = self.links.cell(s as usize);
        let mut l = cell.get();
        f(&mut l);
        cell.set(l);
    }

    /// Puts detached `child` under `parent`, before `before` (one of
    /// `parent`'s children), or last.
    pub fn attach(&self, child: u32, parent: u32, before: Option<u32>) {
        debug_assert!(self.alive(child) && self.alive(parent), "live slots");
        debug_assert_eq!(self.link(child).parent, NONE, "slot {child} is detached");
        debug_assert!(before.is_none_or(|b| self.link(b).parent == parent), "`before` is a child of {parent}");
        let (prev, next) = match before {
            Some(b) => (self.link(b).prev, b),
            None => (self.link(parent).last, NONE),
        };
        self.update(child, |l| { l.parent = parent; l.prev = prev; l.next = next; });
        if prev == NONE { self.update(parent, |l| l.first = child) } else { self.update(prev, |l| l.next = child) }
        if next == NONE { self.update(parent, |l| l.last = child) } else { self.update(next, |l| l.prev = child) }
        let depth = self.depth(parent) + 1;
        if self.depth(child) != depth { self.redepth(child, depth); }
        self.relinked.note(child);
        self.relinked.note(parent);
    }

    /// Takes `child` from its parent (its subtree stays with it).
    pub fn detach(&self, child: u32) {
        let l = self.link(child);
        let Some(parent) = Self::some(l.parent) else { return };
        if l.prev == NONE { self.update(parent, |p| p.first = l.next) } else { self.update(l.prev, |p| p.next = l.next) }
        if l.next == NONE { self.update(parent, |p| p.last = l.prev) } else { self.update(l.next, |n| n.prev = l.prev) }
        self.update(child, |c| { c.parent = NONE; c.prev = NONE; c.next = NONE; });
        self.relinked.note(child);
        self.relinked.note(parent);
    }

    /// Moves `child` under `parent` before `before` (or last).
    pub fn move_to(&self, child: u32, parent: u32, before: Option<u32>) {
        if before == Some(child) { return; }
        self.detach(child);
        self.attach(child, parent, before);
    }

    /// Sets `s`'s subtree's depths from `depth` at `s`.
    fn redepth(&self, s: u32, depth: u32) {
        let mut stack = alloc::vec![(s, depth)];
        while let Some((s, d)) = stack.pop() {
            self.depths.set(s as usize, d);
            stack.extend(self.children(s).map(|c| (c, d + 1)));
        }
    }

    /// The log of slots added, moved, freed, and parents whose children
    /// changed.
    pub fn relinked(&self) -> &Log { &self.relinked }

    /// Bytes its columns take.
    pub fn bytes(&self) -> usize {
        self.links.bytes() + self.depths.bytes() + self.generations.bytes() + self.alive.bytes() + self.free.borrow().capacity() * 4
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use alloc::collections::BTreeMap;
    use rand::{Rng, SeedableRng, rngs::StdRng};

    #[test]
    fn chunks_place_every_slot_once() {
        let mut seen = BTreeMap::new();
        for i in 0..100_000usize {
            let (c, at) = locate(i);
            assert!(at < FIRST << c, "{i} within its chunk");
            assert!(seen.insert((c, at), i).is_none());
        }
        assert_eq!(locate(u32::MAX as usize).0, CHUNKS - 1);
    }

    /// Random edits against lists kept plainly: links, depths and the log
    /// agree.
    #[test]
    fn links_depths_and_log_follow_a_plain_model() {
        for seed in 0..40 {
            let mut rng = StdRng::seed_from_u64(seed);
            let space = Space::new();
            let root = space.make();
            let mut kids: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
            let mut parent: BTreeMap<u32, u32> = BTreeMap::new();
            kids.insert(root, Vec::new());
            let mut since = space.relinked().now();
            for _ in 0..400 {
                let mut touched: alloc::collections::BTreeSet<u32> = Default::default();
                let live: Vec<u32> = kids.keys().copied().collect();
                match rng.random_range(0..10) {
                    0..=4 => {
                        let p = live[rng.random_range(0..live.len())];
                        let s = space.make();
                        let at = rng.random_range(0..=kids[&p].len());
                        let before = kids[&p].get(at).copied();
                        space.attach(s, p, before);
                        kids.get_mut(&p).unwrap().insert(at, s);
                        kids.insert(s, Vec::new());
                        parent.insert(s, p);
                        touched.extend([s, p]);
                    }
                    5..=6 if live.len() > 1 => {
                        // Free a leaf.
                        let leaves: Vec<u32> = live.iter().copied().filter(|&s| s != root && kids[&s].is_empty()).collect();
                        let s = leaves[rng.random_range(0..leaves.len())];
                        let p = parent.remove(&s).unwrap();
                        space.detach(s);
                        space.free(s);
                        kids.get_mut(&p).unwrap().retain(|&c| c != s);
                        kids.remove(&s);
                        touched.extend([s, p]);
                    }
                    _ if live.len() > 1 => {
                        // Move a subtree (not under itself).
                        let s = live[rng.random_range(1..live.len())];
                        let mut below = alloc::vec![s];
                        let mut i = 0;
                        while i < below.len() { below.extend(kids[&below[i]].iter().copied()); i += 1; }
                        let targets: Vec<u32> = live.iter().copied().filter(|t| !below.contains(t)).collect();
                        let p = targets[rng.random_range(0..targets.len())];
                        let old = parent[&s];
                        kids.get_mut(&old).unwrap().retain(|&c| c != s);
                        let at = rng.random_range(0..=kids[&p].len());
                        let before = kids[&p].get(at).copied();
                        space.move_to(s, p, before);
                        kids.get_mut(&p).unwrap().insert(at, s);
                        parent.insert(s, p);
                        touched.extend([s, p, old]);
                    }
                    _ => {}
                }
                // Links and depths.
                for (&s, list) in &kids {
                    assert!(space.alive(s));
                    assert_eq!(space.children(s).collect::<Vec<_>>(), *list, "seed {seed}: children of {s}");
                    let mut rev: Vec<u32> = space.children_rev(s).collect();
                    rev.reverse();
                    assert_eq!(rev, *list);
                    assert_eq!(space.parent(s), parent.get(&s).copied());
                    let mut d = 0;
                    let mut at = s;
                    while let Some(&p) = parent.get(&at) { d += 1; at = p; }
                    assert_eq!(space.depth(s), d, "seed {seed}: depth of {s}");
                }
                // The log lists what was touched since.
                let (changed, now) = space.relinked().changed_since(since);
                let changed: alloc::collections::BTreeSet<u32> = changed.into_iter().collect();
                assert!(touched.is_subset(&changed), "seed {seed}: {touched:?} within {changed:?}");
                since = now;
                assert!(!space.relinked().changed(since));
            }
        }
    }

    #[test]
    fn numbered_slots_and_generations() {
        let space = Space::new();
        space.make_at(5);
        assert!(space.alive(5) && !space.alive(3));
        space.make_at(3);
        assert!(space.alive(3));
        assert_eq!(space.generation(3), 1, "a slot made free, then numbered");
        let g = space.generation(5);
        space.free(5);
        let s = space.make();
        assert_eq!((s, space.generation(5)), (5, g + 1));
    }
}
