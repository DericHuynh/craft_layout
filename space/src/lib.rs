//! An element space (`ui/docs/design/OWNERSHIP.md` §3.1): dense slots with
//! generations, a tree's links and depths, and a log of what was relinked.
//!
//! One `Space` is the one record of a tree's structure that its users share
//! (craft_ui's store, the scene's rules, craft_flat's solve): each reads it
//! in place, none keeps a copy. It is written and read through `&Space`:
//! its values sit in chunks that double and never move, each value an
//! atomic read and written relaxed, so a reader holds no borrow that a
//! writer could trip over, a read is an index (no borrow flag, no
//! `unsafe`), and with `std` a solve's threads read it at once (`Space` is
//! `Sync`; one thread writes, between the reads). A [`Column`] keeps plain
//! cells: one thread's.
//!
//! Links are a list per parent: first and last child, next and previous
//! sibling, so inserting before any sibling, appending and removing are
//! O(1). A slot's depth is kept with its links (the root's 0): moving a
//! subtree to another depth rewrites its depths, nothing else does.
#![no_std]

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::Cell;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

/// A chunk made once: shared by threads with `std`.
#[cfg(feature = "std")]
type Once<T> = std::sync::OnceLock<T>;
#[cfg(not(feature = "std"))]
type Once<T> = core::cell::OnceCell<T>;

/// A value changed under a lock with `std` (threads may share its owner),
/// a `RefCell` without.
#[cfg(feature = "std")]
#[derive(Default)]
struct Guard<T>(std::sync::Mutex<T>);
#[cfg(feature = "std")]
impl<T> Guard<T> {
    fn new(v: T) -> Self { Guard(std::sync::Mutex::new(v)) }
    #[inline]
    fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R { f(&mut self.0.lock().unwrap_or_else(|e| e.into_inner())) }
}
#[cfg(not(feature = "std"))]
#[derive(Default)]
struct Guard<T>(core::cell::RefCell<T>);
#[cfg(not(feature = "std"))]
impl<T> Guard<T> {
    fn new(v: T) -> Self { Guard(core::cell::RefCell::new(v)) }
    #[inline]
    fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R { f(&mut self.0.borrow_mut()) }
}

/// A cell holding a `T`: a plain `Cell`, or an atomic one (`Space`'s).
pub trait CellOf<T: Copy> {
    fn of(v: T) -> Self;
    fn get(&self) -> T;
    fn set(&self, v: T);
}

impl<T: Copy> CellOf<T> for Cell<T> {
    #[inline(always)]
    fn of(v: T) -> Self { Cell::new(v) }
    #[inline(always)]
    fn get(&self) -> T { Cell::get(self) }
    #[inline(always)]
    fn set(&self, v: T) { Cell::set(self, v) }
}

impl CellOf<u32> for AtomicU32 {
    #[inline(always)]
    fn of(v: u32) -> Self { AtomicU32::new(v) }
    #[inline(always)]
    fn get(&self) -> u32 { self.load(Relaxed) }
    #[inline(always)]
    fn set(&self, v: u32) { self.store(v, Relaxed) }
}

impl CellOf<bool> for AtomicBool {
    #[inline(always)]
    fn of(v: bool) -> Self { AtomicBool::new(v) }
    #[inline(always)]
    fn get(&self) -> bool { self.load(Relaxed) }
    #[inline(always)]
    fn set(&self, v: bool) { self.store(v, Relaxed) }
}

/// A slot's links, each atomic.
pub struct LinkCell([AtomicU32; 5]);

impl CellOf<Link> for LinkCell {
    #[inline(always)]
    fn of(l: Link) -> Self { LinkCell([l.parent, l.first, l.last, l.next, l.prev].map(AtomicU32::new)) }
    #[inline(always)]
    fn get(&self) -> Link {
        let [parent, first, last, next, prev] = &self.0;
        Link {
            parent: parent.load(Relaxed), first: first.load(Relaxed), last: last.load(Relaxed),
            next: next.load(Relaxed), prev: prev.load(Relaxed),
        }
    }
    #[inline(always)]
    fn set(&self, l: Link) {
        for (a, v) in self.0.iter().zip([l.parent, l.first, l.last, l.next, l.prev]) { a.store(v, Relaxed); }
    }
}

/// No link.
pub const NONE: u32 = u32::MAX;

/// Slots in the first chunk; each next chunk twice the one before.
const FIRST: usize = 64;
/// Chunks enough for every `u32` slot.
const CHUNKS: usize = 27;

/// Values by slot in chunks of 64, 128, 256, … slots: a value never moves,
/// and a chunk is made when its first slot is.
pub struct Chunks<T, C = Cell<T>> {
    chunks: [Once<Box<[C]>>; CHUNKS],
    of: core::marker::PhantomData<fn() -> T>,
}

impl<T: Copy, C: CellOf<T>> Default for Chunks<T, C> {
    fn default() -> Self { Chunks { chunks: [const { Once::new() }; CHUNKS], of: core::marker::PhantomData } }
}

/// Slot `i`'s chunk and its place in it.
#[inline(always)]
fn locate(i: usize) -> (usize, usize) {
    let k = i / FIRST + 1;
    let c = (usize::BITS - 1 - k.leading_zeros()) as usize;
    (c, i - FIRST * ((1 << c) - 1))
}

impl<T: Copy, C: CellOf<T>> Chunks<T, C> {
    /// Slot `i`'s cell; its chunk is made.
    #[inline(always)]
    pub fn cell(&self, i: usize) -> &C {
        let (c, at) = locate(i);
        &self.chunks[c].get().expect("a slot made")[at]
    }

    /// Slot `i`'s cell, if its chunk is made.
    #[inline(always)]
    pub fn try_cell(&self, i: usize) -> Option<&C> {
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
        self.chunks[c].get_or_init(|| (0..FIRST << c).map(|_| C::of(fill)).collect());
    }

    /// Bytes its chunks take.
    pub fn bytes(&self) -> usize {
        self.chunks.iter().filter_map(|c| c.get()).map(|c| c.len() * core::mem::size_of::<C>()).sum()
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
    count: AtomicU64,
    entries: Guard<Entries>,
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
    pub fn now(&self) -> u64 { self.count.load(Relaxed) + 1 }

    /// Notes a change of slot `s`.
    pub fn note(&self, s: u32) {
        let n = self.count.load(Relaxed) + 1;
        self.count.store(n, Relaxed);
        self.entries.with(|e| {
            let Entries { changes, at, live, .. } = e;
            let i = s as usize;
            if at.len() <= i { at.resize(i + 1, 0); }
            if at[i] == 0 { *live += 1; }
            at[i] = n;
            changes.push((n, s));
            if changes.len() > 2 * *live + 64 { changes.retain(|&(n, s)| at[s as usize] == n); }
        });
    }

    /// The slots changed since `since` (a count `now` gave), each once, in
    /// the order they last changed; and the count now.
    pub fn changed_since(&self, since: u64) -> (Vec<u32>, u64) {
        let slots = self.entries.with(|e| {
            let (changes, at) = (&e.changes, &e.at);
            let from = changes.partition_point(|&(n, _)| n < since);
            changes[from..].iter().filter(|&&(n, s)| at[s as usize] == n).map(|&(_, s)| s).collect()
        });
        (slots, self.now())
    }

    /// `changed_since`, by reader `reader` (a small number its owner
    /// picks): once every such reader has read past a change, it is dropped.
    /// A reader asking from 0 reads from scratch (it must not need the
    /// changes then).
    pub fn changed_since_as(&self, reader: usize, since: u64) -> (Vec<u32>, u64) {
        let out = self.changed_since(since);
        self.entries.with(|e| {
            if e.readers.len() <= reader { e.readers.resize(reader + 1, 0); }
            e.readers[reader] = out.1;
            let floor = e.readers.iter().copied().min().unwrap_or(0);
            let upto = e.changes.partition_point(|&(n, _)| n < floor);
            if upto > 0 {
                let Entries { changes, at, live, .. } = e;
                for &(n, s) in &changes[..upto] { if at[s as usize] == n { at[s as usize] = 0; *live -= 1; } }
                changes.drain(..upto);
                if changes.capacity() > 4 * changes.len() + 64 { changes.shrink_to(2 * changes.len() + 16); }
            }
        });
        out
    }

    /// Whether anything changed since `since`.
    pub fn changed(&self, since: u64) -> bool { self.count.load(Relaxed) >= since }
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
    links: Chunks<Link, LinkCell>,
    depths: Chunks<u32, AtomicU32>,
    generations: Chunks<u32, AtomicU32>,
    alive: Chunks<bool, AtomicBool>,
    /// Slots made (live or free).
    len: AtomicU32,
    free: Guard<Vec<u32>>,
    /// Slots added, moved, freed, and parents whose children changed.
    relinked: Log,
}

impl Default for Space {
    fn default() -> Self { Space::new() }
}

impl Space {
    pub fn new() -> Space {
        Space { links: Chunks::default(), depths: Chunks::default(), generations: Chunks::default(), alive: Chunks::default(), len: AtomicU32::new(0), free: Guard::new(Vec::new()), relinked: Log::default() }
    }

    /// Slots made so far (every live slot is below).
    #[inline(always)]
    pub fn len(&self) -> usize { self.len.load(Relaxed) as usize }

    pub fn is_empty(&self) -> bool { self.len.load(Relaxed) == 0 }

    /// A new slot, alone (no parent, no children), depth 0: a freed one
    /// first, its generation bumped.
    pub fn make(&self) -> u32 {
        // (A freed slot made again by number, `make_at`, stays listed: skipped.)
        let popped = self.free.with(|free| loop { match free.pop() { Some(s) if self.alive.get(s as usize) => continue, f => break f } });
        let s = match popped {
            Some(s) => {
                self.generations.set(s as usize, self.generations.get(s as usize).wrapping_add(1));
                s
            }
            None => {
                let s = self.len.load(Relaxed);
                self.len.store(s + 1, Relaxed);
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
        let again = s < self.len.load(Relaxed);
        while self.len.load(Relaxed) <= s {
            let t = self.len.load(Relaxed);
            self.len.store(t + 1, Relaxed);
            self.links.make(t as usize, Link::NONE);
            self.depths.make(t as usize, 0);
            self.generations.make(t as usize, 0);
            self.alive.make(t as usize, false);
            self.alive.set(t as usize, false);
            if t != s { self.free.with(|free| free.push(t)); }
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
        self.free.with(|free| free.push(s));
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

    /// Each step of a walk reads just the edge it follows. Loading an entire
    /// Link here would require five atomic loads even for one edge.
    #[inline(always)]
    fn parent_raw(&self, s: u32) -> u32 { self.links.cell(s as usize).0[0].load(Relaxed) }
    #[inline(always)]
    fn last_raw(&self, s: u32) -> u32 { self.links.cell(s as usize).0[2].load(Relaxed) }

    /// Slot `s`'s first child, next and previous sibling (`NONE` for none).
    #[inline(always)]
    pub fn first_raw(&self, s: u32) -> u32 { self.links.cell(s as usize).0[1].load(Relaxed) }
    #[inline(always)]
    pub fn next_raw(&self, s: u32) -> u32 { self.links.cell(s as usize).0[3].load(Relaxed) }
    #[inline(always)]
    pub fn prev_raw(&self, s: u32) -> u32 { self.links.cell(s as usize).0[4].load(Relaxed) }

    #[inline(always)]
    fn some(link: u32) -> Option<u32> { (link != NONE).then_some(link) }

    #[inline(always)]
    pub fn parent(&self, s: u32) -> Option<u32> { Self::some(self.parent_raw(s)) }
    #[inline(always)]
    pub fn first_child(&self, s: u32) -> Option<u32> { Self::some(self.first_raw(s)) }
    #[inline(always)]
    pub fn last_child(&self, s: u32) -> Option<u32> { Self::some(self.last_raw(s)) }
    #[inline(always)]
    pub fn next_sibling(&self, s: u32) -> Option<u32> { Self::some(self.next_raw(s)) }
    #[inline(always)]
    pub fn prev_sibling(&self, s: u32) -> Option<u32> { Self::some(self.prev_raw(s)) }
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
            Some(b) => (self.prev_raw(b), b),
            None => (self.last_raw(parent), NONE),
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
        self.links.bytes() + self.depths.bytes() + self.generations.bytes() + self.alive.bytes() + self.free.with(|free| free.capacity()) * 4
    }
}

/// A solve's threads read the space at once.
#[cfg(feature = "std")]
const _: () = { const fn sync<T: Sync + Send>() {} sync::<Space>() };

/// A vector in fixed pages of [`PAGE`] values: it grows a page at a time,
/// so what it keeps unused is less than a page, and nothing it holds ever
/// moves (a `Vec` keeps up to as much again as it holds, and copies all of
/// it as it doubles). For a store's per-slot records.
pub struct Paged<T> {
    pages: Vec<Vec<T>>,
    len: usize,
}

/// Values in each of a [`Paged`]'s pages.
pub const PAGE: usize = 1 << PAGE_BITS;
const PAGE_BITS: u32 = 10;

impl<T> Default for Paged<T> {
    fn default() -> Self { Paged::new() }
}

impl<T> Paged<T> {
    pub const fn new() -> Self { Paged { pages: Vec::new(), len: 0 } }

    #[inline]
    pub fn len(&self) -> usize { self.len }

    #[inline]
    pub fn is_empty(&self) -> bool { self.len == 0 }

    /// The first page grows as a `Vec` does, up to a page (a small store
    /// keeps a small one); every later page is made whole.
    pub fn push(&mut self, value: T) {
        if self.len % PAGE == 0 { self.pages.push(if self.len == 0 { Vec::new() } else { Vec::with_capacity(PAGE) }); }
        let page = self.pages.last_mut().expect("a page");
        if page.len() == page.capacity() { page.reserve_exact(page.capacity().max(4).min(PAGE - page.len())); }
        page.push(value);
        self.len += 1;
    }

    #[inline]
    pub fn get(&self, i: usize) -> Option<&T> {
        self.pages.get(i >> PAGE_BITS)?.get(i & (PAGE - 1))
    }

    #[inline]
    pub fn get_mut(&mut self, i: usize) -> Option<&mut T> {
        self.pages.get_mut(i >> PAGE_BITS)?.get_mut(i & (PAGE - 1))
    }

    /// Grows it to `n` values with `fill`'s (shrinks it with `truncate`).
    pub fn resize_with(&mut self, n: usize, mut fill: impl FnMut() -> T) {
        while self.len < n { self.push(fill()); }
        self.truncate(n);
    }

    pub fn truncate(&mut self, n: usize) {
        while self.len > n {
            let page = self.pages.last_mut().expect("a page");
            page.pop();
            self.len -= 1;
            if page.is_empty() { self.pages.pop(); }
        }
    }

    pub fn clear(&mut self) { self.pages.clear(); self.len = 0; }

    pub fn iter(&self) -> impl Iterator<Item = &T> + '_ { self.pages.iter().flatten() }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> + '_ { self.pages.iter_mut().flatten() }
}

impl<T: Clone> Paged<T> {
    pub fn resize(&mut self, n: usize, value: T) { self.resize_with(n, || value.clone()) }
}

impl<T> core::ops::Index<usize> for Paged<T> {
    type Output = T;
    #[inline]
    fn index(&self, i: usize) -> &T {
        &self.pages[i >> PAGE_BITS][i & (PAGE - 1)]
    }
}

impl<T> core::ops::IndexMut<usize> for Paged<T> {
    #[inline]
    fn index_mut(&mut self, i: usize) -> &mut T {
        &mut self.pages[i >> PAGE_BITS][i & (PAGE - 1)]
    }
}

impl<'a, T> IntoIterator for &'a Paged<T> {
    type Item = &'a T;
    type IntoIter = core::iter::Flatten<core::slice::Iter<'a, Vec<T>>>;
    fn into_iter(self) -> Self::IntoIter { self.pages.iter().flatten() }
}

impl<'a, T> IntoIterator for &'a mut Paged<T> {
    type Item = &'a mut T;
    type IntoIter = core::iter::Flatten<core::slice::IterMut<'a, Vec<T>>>;
    fn into_iter(self) -> Self::IntoIter { self.pages.iter_mut().flatten() }
}

impl<T> FromIterator<T> for Paged<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut paged = Paged::new();
        for value in iter { paged.push(value); }
        paged
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn paged_against_a_vec() {
        let mut paged = super::Paged::new();
        let mut model = Vec::new();
        for n in [3usize, 1500, 2048, 2049, 700, 0, 5000] {
            while model.len() < n { let v = model.len() as u64 * 7; model.push(v); paged.push(v); }
            paged.truncate(n); model.truncate(n);
            assert_eq!(paged.len(), model.len());
            for (i, v) in model.iter().enumerate() { assert_eq!(paged[i], *v); }
            assert!(paged.iter().eq(model.iter()));
            assert!(paged.get(n).is_none());
            assert!(paged.pages.iter().all(|p| p.capacity() <= super::PAGE));
        }
        paged.resize(10, 1); assert_eq!(paged.len(), 10); paged[9] = 2; assert_eq!(paged[9], 2);
    }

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
                    let links = space.link(s);
                    assert_eq!(space.parent(s), Space::some(links.parent));
                    assert_eq!(space.first_child(s), Space::some(links.first));
                    assert_eq!(space.last_child(s), Space::some(links.last));
                    assert_eq!(space.next_sibling(s), Space::some(links.next));
                    assert_eq!(space.prev_sibling(s), Space::some(links.prev));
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
