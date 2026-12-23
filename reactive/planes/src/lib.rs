//! A reactive graph: inputs you write, rules that compute from them, and
//! effects that act on the results. Change an input, and what depends on it
//! is computed again when it is read, and nothing else.
//!
//! ```
//! craft_planes::root(|cx| {
//!     let price = cx.input(20);
//!     let count = cx.input(2);
//!     let total = cx.derive(move |cx| cx[price] * cx[count]);
//!     assert_eq!(cx[total], 40);
//!     cx[count] = 3;
//!     assert_eq!(cx[total], 60);
//! });
//! ```
//!
//! The README is a tutorial. Here, start from:
//!
//! - [`root`], [`fresh`] and [`Cx::new`]: a context, which holds a graph.
//! - [`Cx::input`], [`Cx::derive`], [`Cx::effect`], [`Cx::transaction`],
//!   [`Cx::flush`]: single cells.
//! - [`Cx::keyed`], [`Keyed::incremental_iter`] and [`Chain`], [`Cx::map`],
//!   [`Cx::project`]: collections, and results kept up to date by what
//!   changed in them.
//! - [`Cx::family`], [`Cx::which`]: a cell for each key.
//! - [`Model`](macro@Model): a cell for each field.
//! - [`Cx::scope`], [`Cx::dispose`]: how long things last.
//! - [`Cx::resource`], [`Cx::task`], [`Cx::action`]: async work.
//!
//! # Stability
//!
//! At 0.x, a new minor version may break code. What the documentation shows
//! changes only then, and the changelog says how. [`host`] and [`hot`] may
//! change in any release. Hidden items, and names that start with `__`, are
//! not public.
//!
//! # How it works
//!
//! - **Families by type.** Every `cx.input::<T>` is a slot of one family
//!   per `T`; every `cx.derive(f)` (and `cx.effect`) of one closure type a
//!   slot of one family, whose column holds each instance's closure (its
//!   captures) and value: no node, no box.
//! - **Marks are planes.** Dirty, check, computing, present and so on: a bit
//!   per slot, 64 slots to a word.
//! - **Edges.** A slot's readers are one word: a reader in place, or an
//!   index of reader sets by family. A write reaches a family's readers a
//!   word of 64 at a time.
//! - **Reads pull.** A write marks; a read brings what it needs up to date,
//!   stopping where a value comes out equal.
//!
//! `DESIGN.md` has the rest.

#![no_std]
#![warn(missing_docs)]
extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

mod sorted;
mod arrivals;
use sorted::Sorted;
use arrivals::{Arrivals, InOrder, Linked};
pub mod hot;
mod scope;
mod around;
#[doc(hidden)]
pub use around::Around;
pub use scope::{Scope, Child, Parent, Dispose, Effect, Handler};
mod chain;
pub mod reducers;
mod chunk_place;
#[cfg(kani)]
mod kani_checks;
mod fold_tree;
mod fold_address;
mod batch_tree;
mod hold_groups;
mod map_fold;
mod group_by;
pub use map_fold::MapChain;
pub use group_by::Groups;
mod sort_by;
pub use chain::{Chain, Ordered, Bag, Stage, Same};
use chain::Agg;
mod project;
pub use project::{Collection, Draft, Entry};
#[cfg(feature = "diagnostics")]
mod diagnostics;
#[cfg(feature = "diagnostics")]
pub use diagnostics::{CellId, Checkpoint, Dependency, DependencyReport, DependencyState, DiagnosticTarget};
mod inspect;
pub use inspect::{Trace, Mismatch, Census, DEFAULT_ROUND_LIMIT};
mod bindings;
#[cfg(feature = "std")]
pub use cycle::Cycle;
pub use idle::{ByKey, CellAt};
mod rows;
pub mod host;
mod app;
pub use app::{App, Lens, LensPlace, LensPlaceMut, lens};
mod idle;
mod log;
mod model;
pub use model::{Model, ModelCells, Lendable, Field, Mut, Lend, __lend_cells};
/// `#[derive(Model)]`: a struct whose fields are cells of their own.
pub use craft_macros::Model;
#[doc(hidden)]
pub use alloc::vec::Vec as __Vec;
mod tasks;
mod trace;
mod stack;
mod cycle;
#[cfg(feature = "std")]
pub use trace::panicking;
pub use tasks::NotReady;
#[cfg(feature = "std")]
pub use tasks::{track, untrack};
mod actions;
mod work;
#[doc(hidden)]
pub mod unified;
pub use work::{Cancellation, CancelGuard, Mutation, staged, try_staged};
pub use futures_core::Stream;
pub use actions::{Task, Action, Joined, Resource, Optimistic};
#[cfg(feature = "std")]
mod level_cuts;
#[cfg(feature = "std")]
mod par;
#[cfg(feature = "std")]
mod shared;
mod measured;
mod runs;
mod rank_step;
mod effect_bits;
use effect_bits::{CHECK, DEAD, DIRTY, PENDING, visit_bits};
mod ranked;
mod members;
pub use members::{Members, MemberSet, KeySet};
mod pset;
mod splice;
#[cfg(feature = "std")]
pub use shared::{SharedCx, Writer};
#[cfg(feature = "std")]
pub use par::{Pool, Part, Spawner};
#[cfg(feature = "std")]
#[doc(hidden)]
pub use par::{__always_on_threads, __parallel_runs};

/// The README's examples, as tests.
#[cfg(all(doctest, feature = "std"))]
#[doc = include_str!("../README.md")]
pub struct Readme;

#[cfg(feature = "dioxus")]
pub mod dioxus;

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::any::TypeId;
use core::cell::UnsafeCell;
use core::marker::PhantomData;
use core::mem::MaybeUninit;
use core::ops::{Add, Index, IndexMut, Sub};

// ---------------------------------------------------------------- ids

/// A run's reads are deduplicated as they come up to this many; past it,
/// sorted at the end (and a source list that long is kept sorted).
const SMALL: usize = 8;

/// A slot of a family: the family in the high half, the slot in the low.
type Id = u64;
const NONE: u64 = u64::MAX;
/// In a reader or source word: an index of an overflow list.
const OVER: u64 = 1 << 63;
/// `running` while rules run on several threads (`Cx::settle`): a read is
/// kept in the reading thread's own list, and one that would refresh or
/// change the graph stops the rule (it runs again alone).
const PAR: u64 = u64::MAX - 1;
/// Creation numbers of bindings: after every effect's.
pub(crate) const LATE: u64 = 1 << 63;
/// No rule runs, in a context with async cells: a read outside rules there
/// looks whether a hold covers what it reads (in the branch `PAR` takes:
/// no test of its own for other contexts).
const OUTA: u64 = u64::MAX - 2;

/// Whether `running` is no rule's (outside every rule).
#[inline(always)]
fn outside(running: u64) -> bool { running == NONE || running == OUTA }

#[inline(always)]
fn id(fam: u32, slot: u32) -> Id { (fam as u64) << 32 | slot as u64 }
#[inline(always)]
fn fam_of(i: Id) -> u32 { (i >> 32) as u32 }
#[inline(always)]
fn slot_of(i: Id) -> u32 { i as u32 }

// ---------------------------------------------------------------- planes

/// A bit per slot.
#[derive(Default, Clone)]
struct Plane { words: Vec<u64> }

impl Plane {
    #[inline(always)]
    fn contains(&self, i: u32) -> bool {
        match self.words.get((i >> 6) as usize) { Some(w) => w >> (i & 63) & 1 != 0, None => false }
    }
    /// Sets bit `i`; whether it was clear.
    #[inline(always)]
    fn insert(&mut self, i: u32) -> bool {
        let w = (i >> 6) as usize;
        if w >= self.words.len() { self.words.resize(w + 1, 0); }
        let b = 1u64 << (i & 63);
        let was = self.words[w] & b != 0;
        self.words[w] |= b;
        !was
    }
    /// Clears bit `i`; whether it was set.
    #[inline(always)]
    fn remove(&mut self, i: u32) -> bool {
        let w = (i >> 6) as usize;
        match self.words.get_mut(w) {
            Some(word) => { let b = 1u64 << (i & 63); let was = *word & b != 0; *word &= !b; was }
            None => false,
        }
    }
}

/// A family's marks: its planes interleaved by block of 64 slots, so a
/// slot's marks share one cache line (a bit per plane per slot).
#[derive(Default)]
struct Marks {
    blocks: Vec<Block>,
    // An effect block joins this list when its first pending bit is set.
    pending_blocks: Vec<u32>,
}

/// One block of marks: 64 slots' planes, a cache line, aligned to one.
#[repr(C, align(64))]
#[derive(Clone, Copy, Default)]
struct Block([u64; 8]);

impl core::ops::Deref for Block {
    type Target = [u64; 8];
    #[inline(always)]
    fn deref(&self) -> &[u64; 8] { &self.0 }
}

impl core::ops::DerefMut for Block {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut [u64; 8] { &mut self.0 }
}

const COMPUTING: usize = 2;
/// A derived slot holds a value; an entry of a collection is there.
const PRESENT: usize = 3;
/// An effect whose value changed, to deliver.
const DELIVER: usize = 5;
/// A sink to fold again whole (a cell its map reads changed).
const GENERAL: usize = 6;
/// A collection's slot whose key has no entry: made by a missing key's
/// read, or left by a removed entry. Another key may take it once nothing
/// reads it or owes it anything (`Cx::slot_owed`). An insert leaves the
/// mark (it counts only while not present). A plane sinks and effects use,
/// never a collection.
const GHOST: usize = GENERAL;
/// A collection's slot held for good: its entry's model cells name it
/// (`cells_of`). A plane effects use, never a collection.
const PINNED: usize = DELIVER;
/// A slot on its family's `free` list, so that it is there once (a
/// collection's, a transient family's). A plane effects use alone.
const FREED: usize = PENDING;
/// `PENDING` on a sink's slot: a cell it read may have changed (it was
/// raised to check, whatever its other marks), to settle before it runs by
/// differences (`Cx::settle_sink`).
const LOOK: usize = PENDING;
/// A `writable` holding what was written to it, not its rule's value
/// (audit builds: `Cx::__audit` passes over it). A plane sinks and
/// effects use, never a derived cell.
#[cfg(feature = "audit")]
const WRITTEN: usize = GENERAL;
/// Slots a collection lets its sinks owe before it has them start over
/// (`Cx::recover_owed`), at least.
const OWED: usize = 64;
/// How many times a sink folds again in one run (`Cx::refold`) before it
/// is left to fold whole at its next run.
const REFOLD_LIMIT: usize = 8;

impl Marks {
    /// Makes room for slot `s` (every slot of the family is made so).
    fn ensure(&mut self, s: u32) {
        let b = (s >> 6) as usize;
        if b >= self.blocks.len() { self.blocks.resize(b + 1, Block::default()); }
    }
    #[inline(always)]
    fn get(&self, p: usize, s: u32) -> bool {
        // SAFETY: `s` is a slot of the family, made with `ensure`.
        unsafe { self.blocks.get_unchecked((s >> 6) as usize)[p] >> (s & 63) & 1 != 0 }
    }
    /// Sets the mark; whether it was clear.
    #[inline(always)]
    fn set(&mut self, p: usize, s: u32) -> bool {
        let w = unsafe { &mut self.blocks.get_unchecked_mut((s >> 6) as usize)[p] };
        let b = 1u64 << (s & 63);
        let was = *w & b != 0;
        *w |= b;
        !was
    }
    /// Clears the mark; whether it was set.
    #[inline(always)]
    fn clear(&mut self, p: usize, s: u32) -> bool {
        let w = unsafe { &mut self.blocks.get_unchecked_mut((s >> 6) as usize)[p] };
        let b = 1u64 << (s & 63);
        let was = *w & b != 0;
        *w &= !b;
        was
    }
    /// Slot `s`'s block of marks and its bit there: for several marks of one
    /// slot at once.
    #[inline(always)]
    fn block(&mut self, s: u32) -> (&mut [u64; 8], u64) {
        // SAFETY: `s` is a slot of the family, made with `ensure`.
        let (word, bit) = effect_bits::address(s);
        (unsafe { &mut self.blocks.get_unchecked_mut(word as usize).0 }, bit)
    }

    /// Slot `s` dirty (not check: dirty and check at once is dead).
    #[inline(always)]
    fn dirty(&mut self, s: u32) {
        let (b, bit) = self.block(s);
        b[DIRTY] |= bit;
        b[CHECK] &= !bit;
    }

    #[inline(always)]
    fn pend(&mut self, slot: u32) {
        let (word, bit) = effect_bits::address(slot);
        self.pend_word(word, bit);
    }

    #[inline(always)]
    fn pend_word(&mut self, word: u32, bits: u64) {
        debug_assert_ne!(bits, 0);
        effect_bits::pend_word(&mut self.blocks[word as usize].0, &mut self.pending_blocks, word, bits);
    }

    fn drain_pending(&mut self, mut visit: impl FnMut(u32)) {
        self.drain_words(|word, bits| visit_bits(word, bits, &mut visit));
    }

    #[inline]
    fn take_pending(block: &mut Block) -> u64 {
        effect_bits::take_pending(&mut block.0)
    }

    fn drain_words(&mut self, mut visit: impl FnMut(u32, u64)) {
        self.pending_blocks.sort_unstable();
        for word in self.pending_blocks.drain(..) {
            let bits = Self::take_pending(&mut self.blocks[word as usize]);
            if bits != 0 { visit(word, bits); }
        }
    }

    /// Slot `s`, dead, made a fresh cell's: not dead, dirty or check.
    #[inline(always)]
    fn revive(&mut self, s: u32) {
        let (b, bit) = self.block(s);
        b[DEAD] &= !bit;
        b[DIRTY] &= !bit;
        b[CHECK] &= !bit;
    }

    /// Plane `p` alone.
    fn plane(&self, p: usize) -> Plane { Plane { words: self.blocks.iter().map(|b| b[p]).collect() } }
}

/// A set of a family's reader slots. Small sets stay compact. Larger sets
/// store only occupied words, so a high slot or churn cannot extend a scan.
enum Set { Small(u32, [u32; 3]), List(Vec<u32>), Words(BTreeMap<u32, u64>) }

impl Set {
    fn one(s: u32) -> Set { Set::Small(1, [s, 0, 0]) }
    fn insert(&mut self, s: u32) {
        match self {
            Set::Small(n, a) => {
                if a[..*n as usize].contains(&s) { return; }
                if (*n as usize) < 3 { a[*n as usize] = s; *n += 1; return; }
                let mut v = alloc::vec![a[0], a[1], a[2], s];
                v.sort_unstable();
                *self = Set::List(v);
            }
            Set::List(v) => {
                let Err(at) = v.binary_search(&s) else { return };
                v.insert(at, s);
                if v.len() == 32 {
                    let mut words = BTreeMap::new();
                    for &slot in v.iter() { Self::insert_bit(&mut words, slot); }
                    *self = Set::Words(words);
                }
            }
            Set::Words(words) => Self::insert_bit(words, s),
        }
    }
    fn remove(&mut self, s: u32) {
        match self {
            Set::Small(n, a) => if let Some(k) = a[..*n as usize].iter().position(|&x| x == s) { a[k] = a[*n as usize - 1]; *n -= 1; },
            Set::List(v) => if let Ok(at) = v.binary_search(&s) { v.remove(at); },
            Set::Words(words) => if let alloc::collections::btree_map::Entry::Occupied(mut entry) = words.entry(s >> 6) {
                *entry.get_mut() &= !(1 << (s & 63));
                if *entry.get() == 0 { entry.remove(); }
            },
        }
    }
    fn is_empty(&self) -> bool {
        match self { Set::Small(n, _) => *n == 0, Set::List(v) => v.is_empty(), Set::Words(words) => words.is_empty() }
    }

    fn single(&self) -> Option<u32> {
        match self {
            Self::Small(1, slots) => Some(slots[0]),
            Self::List(slots) if slots.len() == 1 => Some(slots[0]),
            Self::Words(words) if words.len() == 1 => {
                let (&word, &bits) = words.first_key_value()?;
                bits.is_power_of_two().then(|| word << 6 | bits.trailing_zeros())
            }
            _ => None,
        }
    }
    /// The `j`th slot of a list (none past its end, or of another kind).
    #[inline(always)]
    fn list_at(&self, j: usize) -> Option<u32> { match self { Set::List(v) => v.get(j).copied(), _ => None } }

    fn insert_bit(words: &mut BTreeMap<u32, u64>, slot: u32) {
        *words.entry(slot >> 6).or_default() |= 1 << (slot & 63);
    }

    /// Copies a bounded run of words so raising their readers can borrow
    /// the graph mutably without looking up every word again.
    fn word_batch<'a>(&self, next: u32, buffer: &'a mut [(u32, u64)]) -> &'a [(u32, u64)] {
        let Self::Words(words) = self else { return &[]; };
        let mut len = 0;
        for (output, (&word, &bits)) in buffer.iter_mut().zip(words.range(next..)) {
            *output = (word, bits);
            len += 1;
        }
        &buffer[..len]
    }

    fn for_each(&self, mut visit: impl FnMut(u32)) {
        match self {
            Self::Small(n, slots) => slots[..*n as usize].iter().copied().for_each(visit),
            Self::List(slots) => slots.iter().copied().for_each(visit),
            Self::Words(words) => for (&word, &bits) in words {
                let mut bits = bits;
                while bits != 0 {
                    visit(word << 6 | bits.trailing_zeros());
                    bits &= bits - 1;
                }
            },
        }
    }
}

/// Reader slots grouped by family. A few families fit in a sorted vector;
/// at larger fan-out, updating an edge uses a tree lookup and no shifts.
enum ReaderGroups {
    Small(Vec<(u32, Set)>),
    Many(BTreeMap<u32, Set>),
}

impl ReaderGroups {
    fn new() -> Self { Self::Small(Vec::new()) }

    fn insert(&mut self, reader: Id) {
        let (family, slot) = (fam_of(reader), slot_of(reader));
        match self {
            Self::Small(groups) => match groups.iter_mut().find(|group| group.0 == family) {
                Some((_, set)) => set.insert(slot),
                None => {
                    groups.push((family, Set::one(slot)));
                    if groups.len() > 8 { *self = Self::Many(groups.drain(..).collect()); }
                }
            },
            Self::Many(groups) => match groups.entry(family) {
                alloc::collections::btree_map::Entry::Occupied(mut entry) => entry.get_mut().insert(slot),
                alloc::collections::btree_map::Entry::Vacant(entry) => { entry.insert(Set::one(slot)); }
            },
        }
    }

    fn remove(&mut self, reader: Id) {
        let (family, slot) = (fam_of(reader), slot_of(reader));
        match self {
            Self::Small(groups) => if let Some(index) = groups.iter().position(|group| group.0 == family) {
                let readers = &mut groups[index].1;
                readers.remove(slot);
                if readers.is_empty() { groups.swap_remove(index); }
            },
            Self::Many(groups) => if let alloc::collections::btree_map::Entry::Occupied(mut entry) = groups.entry(family) {
                entry.get_mut().remove(slot);
                if entry.get().is_empty() { entry.remove(); }
            },
        }
    }

    fn is_empty(&self) -> bool {
        match self { Self::Small(groups) => groups.is_empty(), Self::Many(groups) => groups.is_empty() }
    }

    fn single(&self) -> Option<Id> {
        let (family, readers) = match self {
            Self::Small(groups) if groups.len() == 1 => (groups[0].0, &groups[0].1),
            Self::Many(groups) if groups.len() == 1 => { let (&family, readers) = groups.first_key_value()?; (family, readers) },
            _ => return None,
        };
        readers.single().map(|slot| id(family, slot))
    }

    fn clear(&mut self) {
        match self { Self::Small(groups) => groups.clear(), Self::Many(groups) => groups.clear() }
    }

    /// The next group and cursor across graph writes. Small groups use
    /// their vector position, large groups use the family ID.
    #[inline]
    fn next(&self, cursor: u32) -> Option<(u32, &Set, u32)> {
        match self {
            Self::Small(groups) => groups.get(cursor as usize).map(|(f, set)| (*f, set, cursor + 1)),
            Self::Many(groups) => groups.range(cursor..).next().map(|(&f, set)| (f, set, f + 1)),
        }
    }

    #[inline]
    fn get(&self, cursor: u32, family: u32) -> &Set {
        match self {
            Self::Small(groups) => &groups[cursor as usize].1,
            Self::Many(groups) => &groups[&family],
        }
    }

    fn for_each(&self, mut visit: impl FnMut(Id)) {
        match self {
            Self::Small(groups) => for (family, set) in groups { set.for_each(|slot| visit(id(*family, slot))); },
            Self::Many(groups) => for (&family, set) in groups { set.for_each(|slot| visit(id(family, slot))); },
        }
    }
}

// ---------------------------------------------------------------- columns

/// A `Vec` indexed without bounds checks where the index is a known slot
/// (checked in debug builds).
struct Col<T>(Vec<T>);

impl<T> Col<T> {
    const fn new() -> Self { Col(Vec::new()) }
    fn push(&mut self, v: T) { self.0.push(v) }
    fn len(&self) -> usize { self.0.len() }
}

impl<T> core::ops::Index<usize> for Col<T> {
    type Output = T;
    #[inline(always)]
    fn index(&self, i: usize) -> &T { debug_assert!(i < self.0.len()); unsafe { self.0.get_unchecked(i) } }
}

impl<T> core::ops::IndexMut<usize> for Col<T> {
    #[inline(always)]
    fn index_mut(&mut self, i: usize) -> &mut T { debug_assert!(i < self.0.len()); unsafe { self.0.get_unchecked_mut(i) } }
}

/// A cache line: chunks start on one, and parallel work is split in whole
/// lines, so no two threads write one line (false sharing).
const LINE: usize = 64;

// Where a slot's value is (`src/chunk_place.rs`, verified as shipped).
use chunk_place::{locate, chunk_len};

/// Values that never move: chunks of 16, 32, 64, … slots, each starting on
/// a cache line and kept as a raw pointer to its allocation, so a slot's
/// pointer may be written through while others are borrowed (no reference
/// to a whole chunk is ever made).
#[repr(C)]
struct Chunks<E> { chunks: UnsafeCell<Vec<*mut MaybeUninit<E>>>, len: core::cell::Cell<u32> }

impl<E> Chunks<E> {
    fn new() -> Self { Chunks { chunks: UnsafeCell::new(Vec::new()), len: core::cell::Cell::new(0) } }
    #[inline(always)]
    fn locate(s: u32) -> (usize, usize) { locate(s) }
    /// Chunk `c`'s layout: its slots, starting on a cache line.
    fn layout(c: usize) -> core::alloc::Layout {
        core::alloc::Layout::array::<MaybeUninit<E>>(chunk_len(c)).unwrap().align_to(LINE).unwrap()
    }
    /// A new slot holding `e`.
    fn push(&self, e: E) -> u32 {
        let s = self.len.get();
        let (c, o) = Self::locate(s);
        // SAFETY: the list of chunk pointers is touched here and read by
        // `at`, never borrowed across either.
        let chunks = unsafe { &mut *self.chunks.get() };
        if c == chunks.len() {
            let layout = Self::layout(c);
            let chunk = if layout.size() == 0 {
                core::ptr::NonNull::<MaybeUninit<E>>::dangling().as_ptr()
            } else {
                new_chunk(layout) as *mut MaybeUninit<E>
            };
            chunks.push(chunk);
        }
        unsafe { (*chunks.as_ptr().add(c)).add(o).write(MaybeUninit::new(e)) };
        self.len.set(s + 1);
        s
    }
    /// Slot `s` (pushed, its element dropped) holding `e` again.
    fn put(&self, s: u32, e: E) {
        // SAFETY: slot `s` was pushed; its element is gone.
        unsafe { self.at(s).write(e) }
    }
    /// No slots (their elements dropped by the owner); the chunks stay.
    fn empty(&self) { self.len.set(0) }
    #[inline(always)]
    fn at(&self, s: u32) -> *mut E { self.at_in(Self::locate(s)) }
    /// The slot at `locate`'s place: for columns of one family's slots,
    /// located once.
    #[inline(always)]
    fn at_in(&self, (c, o): (usize, usize)) -> *mut E {
        // SAFETY: the slot was pushed.
        unsafe { (*(*self.chunks.get()).as_ptr().add(c)).add(o) as *mut E }
    }
}

/// A chunk's memory (`Chunks::push`), of non-zero size: one copy for
/// every element type.
#[cold]
fn new_chunk(layout: core::alloc::Layout) -> *mut u8 {
    // SAFETY: a layout of non-zero size.
    let p = unsafe { alloc::alloc::alloc(layout) };
    if p.is_null() { alloc::alloc::handle_alloc_error(layout) }
    p
}

/// Chunks that own an element in every slot: a collection's keys and values.
/// None moves as others are added, so a rule's borrows of them, and a loop
/// over them, hold while it asks for a key that is not there (which gets a
/// slot). `repr`: as `Chunks`, whose layout does not depend on its element.
#[repr(transparent)]
struct Held<E>(Chunks<E>);

impl<E> Held<E> {
    fn new() -> Self { Held(Chunks::new()) }
    #[inline(always)]
    fn len(&self) -> usize { self.0.len.get() as usize }
    fn push(&mut self, e: E) { self.0.push(e); }
    /// Slot `s`'s place (pushed): a pointer other borrows of it outlive.
    #[inline(always)]
    fn at(&self, s: u32) -> *mut E { self.0.at(s) }
    #[inline(always)]
    fn get(&self, i: usize) -> Option<&E> { (i < self.len()).then(|| &self[i]) }
    /// Those there now, in order.
    fn iter(&self) -> HeldIter<'_, E> { HeldIter { all: &self.0, chunk: 0, at: core::ptr::null(), here: 0, left: self.len() } }
    fn iter_mut(&mut self) -> impl Iterator<Item = &mut E> {
        // SAFETY: below the length; each slot once, borrowed from `self`.
        (0..self.0.len.get()).map(|s| unsafe { &mut *self.0.at(s) })
    }
    fn clear(&mut self) {
        /// Those from `.1` to `.2`: the rest go too when one panics.
        struct Rest<'a, E>(&'a Chunks<E>, u32, u32);
        impl<E> Rest<'_, E> {
            fn go(&mut self) {
                while self.1 < self.2 {
                    let s = self.1;
                    self.1 += 1;
                    // SAFETY: it was there, and is no longer.
                    unsafe { core::ptr::drop_in_place(self.0.at(s)) }
                }
            }
        }
        impl<E> Drop for Rest<'_, E> { fn drop(&mut self) { self.go() } }
        let n = self.0.len.replace(0);
        if core::mem::needs_drop::<E>() { Rest(&self.0, 0, n).go(); }
    }
}
impl<E> Default for Held<E> { fn default() -> Self { Held::new() } }
impl<E> Drop for Held<E> { fn drop(&mut self) { self.clear() } }
impl<E> core::ops::Index<usize> for Held<E> {
    type Output = E;
    #[inline(always)]
    fn index(&self, i: usize) -> &E {
        debug_assert!(i < self.len());
        // SAFETY: a slot of this collection's, pushed; it stays put.
        unsafe { &*self.0.at(i as u32) }
    }
}
impl<E> core::ops::IndexMut<usize> for Held<E> {
    #[inline(always)]
    fn index_mut(&mut self, i: usize) -> &mut E {
        debug_assert!(i < self.len());
        // SAFETY: as `index`.
        unsafe { &mut *self.0.at(i as u32) }
    }
}

/// `Held::iter`: a chunk at a time.
struct HeldIter<'a, E> { all: &'a Chunks<E>, chunk: usize, at: *const E, here: usize, left: usize }
impl<'a, E> Iterator for HeldIter<'a, E> {
    type Item = &'a E;
    #[inline]
    fn next(&mut self) -> Option<&'a E> {
        if self.left == 0 { return None; }
        if self.here == 0 {
            self.at = self.all.at_in((self.chunk, 0));
            self.here = chunk_len(self.chunk);
            self.chunk += 1;
        }
        // SAFETY: `here` slots of this chunk and `left` in all are ahead.
        let e = unsafe { &*self.at };
        self.at = unsafe { self.at.add(1) };
        self.here -= 1;
        self.left -= 1;
        Some(e)
    }
    fn size_hint(&self) -> (usize, Option<usize>) { (self.left, Some(self.left)) }
}

/// The chunks' memory goes; their elements are their owner's to drop (a
/// column's `release`: a freed slot's element is gone already).
impl<E> Drop for Chunks<E> {
    fn drop(&mut self) {
        for (c, &p) in self.chunks.get_mut().iter().enumerate() {
            let layout = Self::layout(c);
            // SAFETY: allocated in `push` with this layout.
            if layout.size() != 0 { unsafe { alloc::alloc::dealloc(p as *mut u8, layout) } }
        }
    }
}

/// `state` cells: packed by rank in blocks of 64, a cell at its default
/// costing its bit.
struct Packed<T> { default: T, blocks: Vec<(u64, Vec<T>)>, len: u32 }

impl<T> Packed<T> {
    #[inline(always)]
    fn get(&self, s: u32) -> &T {
        let (bits, vals) = &self.blocks[(s >> 6) as usize];
        let b = 1u64 << (s & 63);
        if bits & b == 0 { &self.default } else { &vals[(bits & (b - 1)).count_ones() as usize] }
    }
    /// Slot `s` back at the default (its value, if stored, dropped: last,
    /// as its drop may panic).
    fn reset(&mut self, s: u32) {
        let (bits, vals) = &mut self.blocks[(s >> 6) as usize];
        let b = 1u64 << (s & 63);
        if *bits & b != 0 { let _old = vals.remove((*bits & (b - 1)).count_ones() as usize); *bits &= !b; }
    }
}

impl<T: PartialEq> Packed<T> {
    /// `None` if the value is the same; else what it replaced and, back at
    /// the default, `v`: the caller's to drop once the change is told (a
    /// drop may panic).
    fn set(&mut self, s: u32, v: T) -> Option<(Option<T>, Option<T>)> {
        let (bits, vals) = &mut self.blocks[(s >> 6) as usize];
        let b = 1u64 << (s & 63);
        let at = (*bits & (b - 1)).count_ones() as usize;
        if *bits & b != 0 {
            if vals[at] == v { return None; }
            if v == self.default { *bits &= !b; Some((Some(vals.remove(at)), Some(v))) } else { Some((Some(core::mem::replace(&mut vals[at], v)), None)) }
        } else {
            if v == self.default { return None; }
            vals.insert(at, v);
            *bits |= b;
            Some((None, None))
        }
    }
    fn push(&mut self) -> u32 {
        let s = self.len;
        if s & 63 == 0 { self.blocks.push((0, Vec::new())); }
        self.len += 1;
        s
    }
}

// ---------------------------------------------------------------- families

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind { Input, State, Keyed, Derived, Effect, Member, #[cfg_attr(not(feature = "std"), allow(dead_code))] Async, Whole, Sum, MapFold, Project, Aspect, Fan, Retired }

/// What a family's typed column does, seen by the graph.
trait Ops<M: Mode, B: Brand> {
    /// Pure caches with a patchable compute. In particular, skip watchers
    /// (which deliver unconditionally), async work and stored inputs.
    #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
    fn reloadable(&self) -> bool { false }
    /// Runs slot `s`'s rule and keeps its result: whether it changed.
    /// `at`: the slot's place in its columns' chunks (`locate(s)`; a block
    /// run finds it from the block's). `had`: it holds a value; `full`: a
    /// sink folds everything again.
    fn run(&self, _cx: &Cx<M, B>, _s: u32, _at: (usize, usize), _had: bool, _full: bool) -> bool { unreachable!() }
    /// Whether slot `s`'s rule, run now, gives other than the value kept
    /// (`__audit`): nothing stored. A rule's second call site, so only in
    /// `audit` builds (it keeps the rule from being inlined into `run`).
    #[cfg(feature = "audit")]
    fn audit(&self, _cx: &Cx<M, B>, _s: u32, _at: (usize, usize)) -> bool { false }
    /// Delivers effect slot `s`'s value.
    fn apply(&self, _cx: &mut Cx<M, B>, _s: u32) {}
    /// A `which` family (`f`): marks the members whose answer the choice
    /// moved; whether anything reads one.
    fn settle(&self, _cx: &Cx<M, B>, _f: u32) -> bool { false }
    /// A sink: entry `slot` of its source is about to change (`old`: a
    /// pointer to its value before, if it had one).
    fn note(&self, _slot: u32, _old: Option<*const ()>) {}
    /// A sink: whether it has yet to take off what it last folded for
    /// entry `slot` of its source (gone since), which it needs the entry's
    /// key for.
    fn owes(&self, _slot: u32) -> bool { false }
    /// Whether the slot's run under way has only pulled what its collection
    /// is written by so far, its own fold as it was: `owes` tells then what
    /// a run at some entry cannot.
    fn pulling(&self) -> bool { false }
    /// A sink: entry `slot` of its source is gone, and another key takes
    /// the slot. `col`: the source's `KeyedData`, the old key still there.
    fn leaves(&self, _slot: u32, _col: *const ()) {}
    /// A sink: cell `x`, which it read, changed. Whether it noted the
    /// entries that read it (then it runs those alone; else it folds
    /// everything again).
    fn cell_changed(&self, _x: Id) -> bool { false }
    /// The oracle: a collection's key index against its keys (one-to-one:
    /// each key's slot holds that key, every slot's key is indexed).
    #[cfg(feature = "oracle")]
    fn oracle_index(&self) -> Result<(), alloc::string::String> { Ok(()) }
    /// The cells' value type (its id with lifetimes erased): what a read in
    /// a future checks a handle against (asked only there, so kept here, not
    /// in the family's record, which every access indexes).
    #[cfg(feature = "std")]
    fn value(&self) -> TypeId { TypeId::of::<()>() }
    /// A watcher: the cell it watches (`NONE`: gone, or not a watcher).
    fn watched(&self, _slot: u32) -> Id { NONE }
    /// A watcher: its cell is gone. The place may be another cell's next.
    fn unwatch(&self, _slot: u32) {}
    /// Test a wake before restarting a dirty slot that might have been reused.
    fn current_run(&self, _slot: u32, _run: u32) -> bool { false }
    /// An async family: polls slot `s`'s future of run `run` (`None`: no
    /// such future); whether its answer changed.
    fn poll(&self, _cx: &Cx<M, B>, _s: u32, _run: u32) -> Option<bool> { None }
    /// An async slot's landed answer not committed yet (null: none).
    fn stashed(&self, _s: u32) -> *const () { core::ptr::null() }
    /// Commits slot `s`'s landed answer: whether its value changed.
    fn commit(&self, _cx: &Cx<M, B>, _s: u32) -> bool { false }
    /// Drops what the slots hold, when the context ends: values of the
    /// present ones, rules and keys of those not `dead` (a freed slot's are
    /// gone already).
    fn release(&mut self, _present: &Plane, _dead: &Plane) {}
    /// Frees slot `s` (its cell disposed): drops its rule, and its value if
    /// `present`. Its slot is then reused.
    fn free(&self, _s: u32, _present: bool) {}
    /// Empties the family (disposed whole, its handle may outlive it):
    /// drops every value and key, and forgets its slots; it works on,
    /// empty. `dead`: slots freed already, as `release`'s.
    fn clear(&mut self, present: &Plane, dead: &Plane) { self.release(present, dead) }
    /// A collection: where entry `s`'s value is.
    fn entry(&self, _s: u32) -> *const () { unreachable!() }
    /// The column's type (lifetimes erased).
    fn column(&self) -> TypeId { type_key::<Self>() }
    /// Where its values are, for the reads by type (`Fam::vals`).
    fn vals(&self) -> *const ();
    /// Slot `s`'s key, where it can be shown (a cycle's panic).
    fn describe(&self, _cx: &Cx<M, B>, _s: u32) -> Option<alloc::string::String> { None }
    /// The column's type: which code made it (`__census`, `__audit`).
    fn site(&self) -> &'static str { site_name::<Self>() }
}

/// `settle`: runs the slots left of a claimed block of column `ops`
/// (`par::run_block`). From block 1 on, a block's 64 slots are in one chunk
/// of each column: their places are the block's first, plus the slot
/// within the block. One copy for every column: a slot's run is a call
/// through the column's vtable, as its rule is through the rules'.
#[cfg(feature = "std")]
fn run_block<M: Mode, B: Brand>(ops: &dyn Ops<M, B>, cx: &Cx<M, B>, w: par::Work, r: &mut par::Run) {
    let _through = trace::Through::new(ops, "rule");
    if w.block == 0 { return par::run_block(cx, w, r, |s, had| ops.run(cx, s, locate(s), had, false)); }
    let (c, o) = locate(w.block << 6);
    par::run_block(cx, w, r, |s, had| ops.run(cx, s, (c, o + (s & 63) as usize), had, false))
}

/// Type `T`'s name, for `Ops::site`. `compact` builds keep no type names:
/// every site reads `?`.
pub(crate) fn site_name<T: ?Sized>() -> &'static str {
    #[cfg(feature = "compact")]
    { "?" }
    #[cfg(not(feature = "compact"))]
    { core::any::type_name::<T>() }
}

/// Keeps `v` in `slot` (holding a value when `had`), the value of the rule
/// running: whether it changed.
#[inline(always)]
fn keep<M: Mode, B: Brand, T: PartialEq>(cx: &Cx<M, B>, slot: &mut MaybeUninit<T>, v: T, had: bool) -> bool {
    if had {
        // SAFETY: a slot that had a value holds it.
        let old = unsafe { slot.assume_init_mut() };
        if *old == v { return false; }
        if core::mem::needs_drop::<T>() {
            // Its destructor may panic, with the new value in place: the
            // rule runs again, and finds it as it is.
            let told = Told(cx, cx.gr().running);
            drop(core::mem::replace(old, v));
            core::mem::forget(told);
        } else { *old = v; }
    } else { slot.write(v); }
    true
}

/// Dropped by a panic after rule `.1`'s new value was kept: its readers are
/// told now. (One that ran beside others is told of by [`par`].)
struct Told<'a, M: Mode, B: Brand>(&'a Cx<M, B>, Id);

impl<M: Mode, B: Brand> Drop for Told<'_, M, B> {
    #[cold]
    fn drop(&mut self) {
        let Told(cx, x) = *self;
        if x == NONE { return; }
        #[cfg(feature = "std")]
        if x == PAR { return par::kept_as_it_fell(); }
        cx.kept_as_it_fell(x);
    }
}

/// Where a family is in its end (`scope.rs`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ended {
    No,
    /// Its scope ended; its column is still to be emptied (`bury`).
    Retired,
    /// Emptied. Its place waits for the families over it to end too.
    Emptied,
    /// Its place is another's to take (`Scopes::places`).
    Free,
}

struct Fam<M: Mode, B: Brand> {
    kind: Kind,
    marks: Marks,
    /// Each slot's readers: one in place, `OVER | i` for list `i`, `NONE`.
    readers: Col<u64>,
    readers_over: Vec<ReaderGroups>,
    /// Each slot's sources, likewise.
    sources: Col<u64>,
    sources_over: Vec<Vec<Id>>,
    /// Overflow source lists no slot uses, to reuse.
    sources_free: Vec<u32>,
    /// Overflow reader lists no slot uses, to reuse.
    readers_free: Vec<u32>,
    /// Slots freed (their cells disposed), to reuse.
    free: Vec<u32>,
    /// An effect family whose slots were reused: their creation order is
    /// no longer theirs.
    reused: bool,
    /// Its rule has used `untrack`: run again on what it read, it may give
    /// something else (a chain's sink folds it all again: `FoldCol::run`).
    untracks: bool,
    /// A family whose members nothing reads are freed, to reuse (`which`'s:
    /// one per key asked, as Solid's `createSelector`).
    transient: bool,
    /// One told to forget the members nothing reads (`idle.rs`; `transient`
    /// too): they wait here for a safe time, and only then are free.
    idle: Option<Box<idle::Idle<M, B>>>,
    /// What a change to the family as a whole reaches: sinks folding it
    /// (`incremental_iter().map(f).sum()`, told each entry's value before it changes)
    /// and its proxy. One list, so a write tests once.
    notify: Vec<Id>,
    /// The family as a whole, a cell (a slot of the graph's `Whole`
    /// family; `NONE` until first read whole): what `depend_on`, iterating
    /// and a missing key read. A collection's proxy is raised by its
    /// writes; a family's reads every member (an edge each), so a member's
    /// change reaches it as any reader's.
    proxy: u32,
    /// A collection's members, a cell (a slot of the `Whole` family, as
    /// `proxy`; `NO_PROXY` until first read): what reading its keys or its
    /// length reads. Raised when an entry arrives or goes, not when one
    /// changes.
    members: u32,
    /// Queued with the graph's effect families.
    queued: bool,
    /// Fenced by its host (`Cx::fence`): what its new members deliver
    /// first changes what a host's round hook reads, which waits for them.
    fenced: bool,
    /// A fenced family's member made since it last delivered: its first
    /// value is still to come.
    fresh: bool,
    /// A row table's (`Kind::Fan`): the site families its rows' slots
    /// stand for (`rows.rs`). A raise of row `r` raises slot `r` of each.
    fan_to: Vec<u32>,
    /// A site family's slots are placed by its row table (`rows.rs`): a
    /// freed one is not reused by another binding.
    placed: bool,
    /// A projection's collection: the next family's slot 0 writes it, and
    /// its proxy reads that producer (checked through it, the producer's
    /// writes raise it before a reader walks past).
    produced: bool,
    /// A projection's producer: the family before it is its collection.
    produces: bool,
    /// The families it is over (a sum's collection, a map's source, a
    /// site's table), which it is on the lists of (`notify`, `fan_to`);
    /// and how many are over it.
    uses: Vec<u32>,
    users: u32,
    /// A sink's: how many cells it read when it last folded everything. (Its
    /// runs by differences add to them, and take none off.)
    read_whole: u32,
    /// Its owner ended (`scope.rs`).
    ended: Ended,
    /// Its column's type: a family that ended leaves its place to one of
    /// the same.
    column: TypeId,

    /// An effect family's slots' creation numbers: the flush delivers in
    /// creation order across families.
    made: Col<u64>,
    /// How many families have ended at this place, and how many cells at
    /// each slot (up to the last that let one go): what a [`Dynamic`]
    /// handle names besides its place.
    generation: u32,
    generations: Vec<u32>,
    /// Its typed column, owned (`Box::into_raw`; freed with the graph): a
    /// raw pointer, so pointers into it stay valid as the tables move.
    ops: *mut dyn Ops<M, B>,
    /// The typed column's values (by kind).
    vals: *const (),
}

impl<M: Mode, B: Brand> Fam<M, B> {
    fn new(kind: Kind, ops: Box<dyn Ops<M, B>>) -> Fam<M, B> {
        let ops = Box::into_raw(ops);
        // SAFETY: just made.
        let vals = unsafe { (*ops).vals() };
        Fam {
            kind, marks: Marks::default(),
            readers: Col::new(), readers_over: Vec::new(), sources: Col::new(), sources_over: Vec::new(), sources_free: Vec::new(),
            readers_free: Vec::new(), free: Vec::new(), reused: false, untracks: false, transient: false, idle: None,
            notify: Vec::new(), proxy: NO_PROXY, members: NO_PROXY, queued: false, fenced: false, fresh: false, fan_to: Vec::new(), placed: false, produced: false, produces: false, uses: Vec::new(), users: 0, read_whole: 0, ended: Ended::No,
            // SAFETY: just made.
            column: unsafe { (*ops).column() }, made: Col::new(), generation: 0, generations: Vec::new(), ops, vals,
        }
    }
    fn slot(&mut self) {
        self.marks.ensure(self.readers.len() as u32);
        self.readers.push(NONE);
        if !matches!(self.kind, Kind::Input | Kind::State | Kind::Keyed) { self.sources.push(NONE); }
    }
    /// Slot `s`'s cell is gone: the slot is another's to take.
    fn vacate_slot(&mut self, s: u32) {
        // An effect's handle tells by its creation number.
        if B::CHECKED && self.kind != Kind::Effect && !self.next_generation(s) { return; }
        self.free.push(s);
    }
    /// What was at slot `s` is gone, and its handles are refused; whether
    /// the slot may be used again (its count has not run out).
    fn next_generation(&mut self, s: u32) -> bool {
        let at = s as usize;
        if self.generations.len() <= at { self.generations.resize(at + 1, self.generation); }
        self.generations[at] += 1;
        self.generations[at] != LAST_GENERATION
    }
}

// ---------------------------------------------------------------- the graph


struct Graph<M: Mode, B: Brand> {
    #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
    code_version: u64,
    #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
    code_sites: hot::Sites,
    #[cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]
    automatic: hot::Bindings,
    #[cfg(feature = "diagnostics")]
    diagnostics: diagnostics::Diagnostics,
    fams: Col<Fam<M, B>>,
    by_type: BTreeMap<(u8, TypeId), u32>,
    /// The running rule (`NONE` outside one) and where its reads begin on
    /// `reads`; an outer run's are kept on the Rust stack (`run`).
    running: Id,
    running_from: usize,
    /// The running rules' reads, each rule's after its frame's `start`.
    reads: Vec<Id>,
    /// Cells that changed under a running sink (it, reading a projection,
    /// brought that up to date) and that it has not read since: the sink
    /// and the cell. Its value missed them (`Cx::run` folds it again).
    missed: Vec<(Id, Id)>,
    /// How many times a read marked cells stale, other than by a value that
    /// changed: a member made of a family read whole, an async cell started
    /// or answered (`resettle`).
    stirred: u32,
    /// How many sinks are marked `LOOK` (or more, some ended since): a run
    /// asks this, not its own mark.
    looks: u32,
    /// Members of families read whole, made but not computed yet (a first
    /// run that panicked, or stopped at an async cell): their families'
    /// proxies have still to read them (`Cx::at`).
    unseen: Vec<Id>,
    /// A rule's sources before its run, while they are compared.
    scratch: Vec<Id>,
    /// The rule (its id: unique among the runs under way, a rule running
    /// twice being a cycle) whose reads an untrack block is cutting (`NONE`:
    /// none; not where its reads start, which a nested run may share), and
    /// the reads of track blocks inside it, put back after its cut
    /// (`Cx::untrack`, `Cx::track`).
    untracking: Id,
    kept: Vec<Id>,
    /// The slots being checked, each with the next of its sources to look
    /// at: the pull is a loop, not a recursion.
    checks: Vec<(Id, u32)>,
    /// The innermost rule running: what a cycle's panic starts from.
    frame: *const cycle::Frame,
    /// [`Cx::catch_cycle`]s running.
    #[cfg(feature = "std")]
    catching_cycles: u32,
    /// The rules that have called it.
    #[cfg(feature = "std")]
    catchers: alloc::collections::BTreeSet<Id>,
    work: Vec<Id>,
    pending: Vec<u32>,
    depth: u32,
    /// This context's number (`ROOTS`).
    root: u64,
    /// The same while none of its places has changed hands; then a number
    /// no handle carries.
    first: u64,
    /// The next effect's creation number.
    made: u64,
    /// Effects of the flush running that panicked.
    failed: Option<Box<Failed>>,
    /// The clone an effect was to be given panicked (`Undelivered`).
    undelivered: bool,
    /// Scratch for a delivery round (see Delivery).
    round: Vec<(u64, Id)>,
    /// Edits sent from other threads (`Cx::writer`), applied at the next
    /// flush.
    #[cfg(feature = "std")]
    inbox: Option<alloc::sync::Arc<shared::Inbox<M, B>>>,
    /// Scopes (`scope.rs`).
    sc: scope::Scopes<M, B>,
    /// The `Whole` family: proxies of the families read whole.
    whole: u32,
    /// Async cells (`tasks.rs`); whether there are any (a run then catches
    /// a stop).
    tasks: tasks::Tasks,
    /// Rounds a flush may take ([`Cx::set_round_limit`]).
    round_limit: u32,
    /// Past the limit, what is pending waits for the next flush instead
    /// of panicking ([`Cx::defer_past_round_limit`]).
    round_defer: bool,
    /// A flush stopped at the limit since `take_deferred` last looked.
    deferred: bool,
    /// Runs before each flush round ([`Cx::on_round`]).
    round_hook: Option<fn(&mut Cx<M, B>)>,
    /// The round of the flush running, from 0 ([`Cx::round_number`]).
    round_now: u32,
    /// Collections' change logs (`changed_since`), by collection family;
    /// and the highest count of any whose collection ended (a later log
    /// counts on from it, so a count is of one log).
    logs: BTreeMap<u32, u32>,
    logs_ended: u64,
    /// `which` families: each one's choice is looked at before a read from
    /// outside rules and before each flush round (`settle_whiches`).
    whiches: Vec<u32>,


    /// Tasks, actions, optimistic undos (`actions.rs`).
    acts: actions::Acts<M, B>,
    /// Whether it ever made an async cell: without one, only a host's
    /// request holds anything.
    has_async: bool,
    // Keep last. Jobs, handlers and cleanup closures may borrow these
    // values, including in their destructors when the graph is dropped.
    root_allocations: scope::RootAllocations,
}

// ---------------------------------------------------------------- modes

/// How a context may be shared between threads: [`Local`] or [`Shared`].
pub trait Mode: 'static {}

/// A context that stays on its thread: cells, rules and effects may hold
/// anything (`Rc`, `RefCell`, a UI's handles). The default.
pub enum Local {}

/// A context that may move to another thread (`Cx<Shared>: Send`): every
/// value, rule and effect it holds is `Send`, which its creating methods
/// require. Rules and effects receive a `Cx<Shared>`, so what they make
/// inside is held to the same.
///
/// ```compile_fail
/// craft_planes::root_shared(|cx| {
///     let shared = std::rc::Rc::new(1u64);
///     cx.derive(move |_| *shared); // an `Rc` is not `Send`
/// });
/// ```
///
/// ```compile_fail
/// craft_planes::root_shared(|cx| {
///     let x = cx.input(1u64);
///     cx.effect(move |cx| cx[x], |cx, _| {
///         let local = std::rc::Rc::new(2u64);
///         cx.derive(move |_| *local); // nor inside an effect
///     });
/// });
/// ```
pub enum Shared {}

impl Mode for Local {}
impl Mode for Shared {}

/// The rules and effects a context in mode `M` may hold: anything in
/// [`Local`], what is `Send` in [`Shared`] (a rule is called by one thread
/// at a time: it moves, it is not shared).
pub trait Holds<M: Mode> {}
impl<T: ?Sized> Holds<Local> for T {}
impl<T: ?Sized + Send> Holds<Shared> for T {}

/// The values a context in mode `M` may hold: anything in [`Local`], what
/// is `Send + Sync` in [`Shared`] (rules on several threads may read one
/// value at once: `parallel`).
pub trait Shares<M: Mode> {}
impl<T: ?Sized> Shares<Local> for T {}
impl<T: ?Sized + Send + Sync> Shares<Shared> for T {}

// SAFETY: everything a shared context holds is `Send` (its creating
// methods require `Holds<Shared>`), and the context is owned: moving it
// moves all of it. It is not `Sync`: a read through `&Cx` may refresh.
// (What it runs its closures within, too: nothing, `()`.)
unsafe impl<B: Brand<Around = ()>> Send for Cx<Shared, B> {}

// ---------------------------------------------------------------- brands

/// Which context a handle belongs to, so a handle cannot be used with
/// another (which would read another context's slots, of another type
/// maybe). [`Dynamic`], the default: each handle carries its context's
/// number, checked on every access (in release builds too). A named brand
/// ([`brand!`]): the type system tells contexts apart, so handles carry
/// nothing and nothing is checked; for that to hold, a brand names one
/// context in the whole process (made twice, the second panics).
pub trait Brand {
    #[doc(hidden)]
    type Stamp: Copy + PartialEq + 'static;
    /// What its contexts' closures run within: `()`, but for a host's.
    #[doc(hidden)]
    type Around: Around;
    /// `f`, a run of a rule, within what is `around` it.
    #[doc(hidden)]
    #[inline(always)]
    fn rule<M: Mode, R>(_around: &Self::Around, _cx: &Cx<M, Self>, f: impl FnOnce() -> R) -> R where Self: Sized { f() }
    #[doc(hidden)]
    fn stamp(root: u64, generation: u32) -> Self::Stamp;
    #[doc(hidden)]
    fn check(stamp: Self::Stamp, root: u64);
    /// Whether a handle is of a place never another's, in a context none
    /// of whose places have changed hands (`Graph::first`): one compare.
    #[doc(hidden)]
    fn first(stamp: Self::Stamp, first: u64) -> bool;
    /// Which of its place's owners a handle names, if it says.
    #[doc(hidden)]
    fn generation(stamp: Self::Stamp) -> Option<u32>;
    /// Whether a handle tells what it was made for from what took its place
    /// since (a [`Dynamic`] one: [`generation`](Self::generation)).
    #[doc(hidden)]
    const CHECKED: bool = false;
    /// A disposed input's value goes with its scope: no handle reads it
    /// after (a named brand's may, until its place is another's).
    #[doc(hidden)]
    const DROPS: bool;
    #[doc(hidden)]
    fn claim();
    /// Its scopes have lifetimes of their own ([`Fresh`]): what a flush's
    /// effects make is the context's (`flush`).
    #[doc(hidden)]
    const SCOPED: bool = false;
}

/// The default brand: handles carry their context's number and which of
/// their place's owners they name, both checked: a handle used after what
/// it named was disposed panics, whatever has the place since.
pub enum Dynamic {}

/// The bits of a [`Dynamic`] handle's stamp that are its context's number;
/// the rest are its place's generation.
const ROOT_BITS: u32 = 40;
/// A place's last generation: it is not reused past it, so no handle ever
/// names another's cell.
const LAST_GENERATION: u32 = (1 << (64 - ROOT_BITS)) - 1;

impl Brand for Dynamic {
    type Stamp = u64;
    type Around = ();
    #[inline(always)]
    fn stamp(root: u64, generation: u32) -> u64 { root | (generation as u64) << ROOT_BITS }
    #[inline(always)]
    fn check(stamp: u64, root: u64) {
        if (stamp ^ root) << (64 - ROOT_BITS) != 0 { wrong_context() }
    }
    #[inline(always)]
    fn first(stamp: u64, first: u64) -> bool { stamp == first }
    #[inline(always)]
    fn generation(stamp: u64) -> Option<u32> { Some((stamp >> ROOT_BITS) as u32) }
    const CHECKED: bool = true;
    const DROPS: bool = true;
    fn claim() {}
}

#[cold]
#[inline(never)]
fn wrong_context() -> ! { panic!("a handle used with a context other than its own") }

#[cold]
#[inline(never)]
fn disposed() -> ! { panic!("a handle used after its scope was disposed (or an entry's cells, after it was removed)") }

/// A fresh brand: the context [`fresh`] makes, told apart by a lifetime of
/// its own (`'b`, which no other context has: each call gives a new one).
/// Handles carry nothing and nothing is checked, and as many contexts may
/// be made as wanted. What its cells hold need only outlive `'b`: a rule
/// may borrow from around the `fresh` call. Its handles cannot leave the
/// closure, nor be used with another context:
///
/// ```compile_fail
/// let x = craft_planes::fresh(|cx| cx.input(1u64));
/// ```
///
/// ```compile_fail
/// craft_planes::fresh(|a| craft_planes::fresh(|b| { let x = a.input(1u64); let _ = b[x]; }));
/// ```
///
/// A rule borrowing from outside:
///
/// ```
/// let words = vec!["a", "bb", "ccc"];
/// craft_planes::fresh(|cx| {
///     let i = cx.input(1usize);
///     let words = &words;
///     let len = cx.derive(move |cx| words[cx[i]].len());
///     assert_eq!(cx[len], 2);
/// });
/// ```
/// `'r` is the context's own (each `fresh` call's): handles of one context
/// are no other's. `'s` is the scope's: the root's is `'r`, a child scope's
/// one of its build's own (`Cx::scope`), within its parent's `'p`
/// (`&'s &'p ()` makes `'p: 's` implied; the root's parent is the caller's
/// `'env`). A handle works in its own scope and those within it
/// ([`Under`]): a parent's handle in a child, never a child's in its
/// parent, where it would outlive its scope. The root lifetime stays
/// invariant to distinguish contexts; the scope and parent lifetimes
/// are covariant so plain data containing handles can narrow in Rust:
///
/// ```compile_fail
/// craft_planes::fresh(|cx| {
///     let mut kept = None;
///     cx.scope(|cx| kept = Some(cx.input(1u64)));
///     let _ = cx[kept.unwrap()];
/// });
/// ```
///
/// ```
/// craft_planes::fresh(|cx| {
///     let a = cx.input(1u64);
///     let (s, sum) = cx.scope(|cx| {
///         let b = cx.input(2u64);
///         let d = cx.derive(move |cx| cx[a] + cx[b]);
///         cx[d]
///     });
///     assert_eq!(sum, 3);
///     cx.dispose(s);
/// });
/// ```
///
/// `A` is what its closures run within, for a host that gives them
/// something (a UI: the values provided where they were made); leave it out.
pub struct Fresh<'r, 's, 'p, A = ()>(PhantomData<(fn(&'r ()) -> &'r (), &'s &'p (), fn() -> A)>);

impl<'r, 's, 'p, A: Around> Brand for Fresh<'r, 's, 'p, A> {
    type Stamp = ();
    type Around = A;
    #[inline(always)]
    fn rule<M: Mode, R>(around: &A, cx: &Cx<M, Self>, f: impl FnOnce() -> R) -> R { around.rule(cx, f) }
    #[inline(always)]
    fn stamp(_: u64, _: u32) {}
    #[inline(always)]
    fn check(_: (), _: u64) {}
    #[inline(always)]
    fn first(_: (), _: u64) -> bool { true }
    #[inline(always)]
    fn generation(_: ()) -> Option<u32> { None }
    const DROPS: bool = true;
    fn claim() { panic!("a fresh brand's context is made by `fresh` alone") }
    const SCOPED: bool = true;
}

/// What a cell of a context of brand `B` may hold, or a rule capture: what
/// outlives the brand. `'static` for [`Dynamic`] and named brands (their
/// handles go anywhere); the scope's `'s` for [`Fresh<'r, 's, 'p>`](Fresh),
/// so what outlives the caller's `'env`.
pub trait Outlives<B> {}
impl<T: ?Sized + 'static> Outlives<Dynamic> for T {}
impl<T: ?Sized + 'static, N: Named> Outlives<N> for T {}
impl<'r, 's, 'p, T: ?Sized + 's, A: Around> Outlives<Fresh<'r, 's, 'p, A>> for T {}

/// A brand whose scopes are the context's brand (handles of a scope are
/// told apart from others' at run time: [`Dynamic`] and named brands).
/// A fresh brand's scopes have lifetimes of their own instead.
pub trait Persistent: Brand {}
impl Persistent for Dynamic {}
impl<N: Named> Persistent for N {}

/// Handles of brand `Self` work in a context of brand `B`: the same brand;
/// for fresh ones, the same context, and a scope within the handle's.
///
/// The stamps agree (`restamp` is the identity); it is a method, not an
/// equality bound on `Stamp`, so stable's trait solver does not recurse
/// through it.
pub trait Under<B: Brand>: Brand {
    #[doc(hidden)]
    fn restamp(stamp: Self::Stamp) -> B::Stamp;
}
impl Under<Dynamic> for Dynamic {
    #[inline(always)]
    fn restamp(stamp: u64) -> u64 { stamp }
}
impl<N: Named> Under<N> for N {
    #[inline(always)]
    fn restamp(stamp: <N as Brand>::Stamp) -> <N as Brand>::Stamp { stamp }
}
impl<'r, 's, 'p, 't, 'q, A: Around> Under<Fresh<'r, 't, 'q, A>> for Fresh<'r, 's, 'p, A> where 's: 't {
    #[inline(always)]
    fn restamp(_: ()) {}
}

/// Runs `f` with a new context of a fresh brand ([`Fresh`]); delivers the
/// effects pending at its end.
pub fn fresh<'env, R>(f: impl for<'r> FnOnce(&mut Cx<Local, Fresh<'r, 'r, 'env>>) -> R) -> R {
    let mut cx = Cx::<Local, Fresh<'_, '_, 'env>>::make();
    let r = f(&mut cx);
    cx.flush();
    r
}

/// A context of a fresh brand that lives as long as its owner wants (a UI's
/// root, kept in a thread-local across events): [`fresh`]'s, its
/// lifetimes `'static`. Its scopes are still fresh (`Cx::scope` gives each
/// build a lifetime of its own, so a scope's handles cannot outlive it),
/// but the root's brand is the same type for every such context.
///
/// # Safety
///
/// Handles of one such root are never used with another (two roots alive
/// at once, a window's and another's: each keeps its handles to itself).
/// The brand, which would tell them apart for a `fresh` call, does not:
/// another root's handle would index this root's families.
#[inline]
pub unsafe fn __fresh_root<A: Around>() -> Cx<Local, Fresh<'static, 'static, 'static, A>> { Cx::<Local, Fresh<'static, 'static, 'static, A>>::make() }

/// [`fresh`] for a context that may move between threads (scoped ones: its
/// handles cannot outlive the call).
pub fn fresh_shared<'env, R>(f: impl for<'r> FnOnce(&mut Cx<Shared, Fresh<'r, 'r, 'env>>) -> R) -> R {
    let mut cx = Cx::<Shared, Fresh<'_, '_, 'env>>::make();
    let r = f(&mut cx);
    cx.flush();
    r
}

/// A type's id with its lifetimes taken as `'static`: a family's key. In
/// one context every handle's lifetime is the context's, so types told
/// apart by lifetimes alone are one (the technique of dtolnay's `typeid`).
fn type_key<T: ?Sized>() -> TypeId {
    trait NonStatic { fn key(&self) -> TypeId where Self: 'static; }
    impl<T: ?Sized> NonStatic for PhantomData<T> { fn key(&self) -> TypeId where Self: 'static { TypeId::of::<T>() } }
    let p = PhantomData::<T>;
    // SAFETY: only the lifetime bound of the object changes; `key` reads no
    // data (a `PhantomData`), and gives `T`'s id as if `'static`.
    let o = unsafe { core::mem::transmute::<&dyn NonStatic, &(dyn NonStatic + 'static)>(&p) };
    o.key()
}

/// A column made for a context of brand `B`, its lifetime bound erased: it
/// lives in the graph, which cannot outlive what the column holds
/// (`Outlives<B>`; a fresh context ends within its `fresh` call).
fn erase<'a, M: Mode, B: Brand>(ops: Box<dyn Ops<M, B> + 'a>) -> Box<dyn Ops<M, B>> {
    // SAFETY: the same object with a longer bound; see above.
    unsafe { core::mem::transmute::<Box<dyn Ops<M, B> + 'a>, Box<dyn Ops<M, B>>>(ops) }
}

/// A rule's return, which picks the cell `derive` makes: a value now (a
/// derived cell), or a future of one (an async cell). `Mk`
/// tells the two impls apart ([`Now`], [`Later`]); a value type needs
/// `PartialEq` (the cutoff), which no future has, so one applies.
#[diagnostic::on_unimplemented(
    message = "a rule of `derive` returns `{Self}`, which cannot be compared",
    label = "what this rule returns has no `PartialEq`",
    note = "a derived value is compared with the one before it, so that what reads it runs again only when it changed: add `#[derive(PartialEq)]` to `{Self}` (or to the type inside it that lacks it)",
    note = "a rule may also return a future, for an async cell (with the `std` feature)"
)]
pub trait Value<Mk>: Sized {
    /// The cell's value.
    type Out;
    /// The cell's handle.
    type Cell<B: Brand>;
    #[doc(hidden)]
    #[cfg_attr(any(feature = "diagnostics", all(feature = "hot-reload", debug_assertions, not(target_family = "wasm"))), track_caller)]
    fn derive_in<M: Mode, B: Brand, F: Fn(&Cx<M, B>) -> Self + Holds<M> + Outlives<B>>(cx: &mut Cx<M, B>, f: F) -> Self::Cell<B> where Self::Out: Shares<M> + Outlives<B>, Self: Holds<M> + Outlives<B>;
}

/// [`Value`]'s marker for a rule returning a value.
pub enum Now {}
/// [`Value`]'s marker for a rule returning a future.
pub enum Later {}

impl<T: PartialEq> Value<Now> for T {
    type Out = T;
    type Cell<B: Brand> = Derived<T, B>;
    #[inline(always)]
    fn derive_in<M: Mode, B: Brand, F: Fn(&Cx<M, B>) -> T + Holds<M> + Outlives<B>>(cx: &mut Cx<M, B>, f: F) -> Derived<T, B> where T: Shares<M> + Outlives<B> {
        // Only synchronous user rules have a directly patchable source site.
        // Internal derives and future constructors use different lifecycles.
        let cell = cx.derive_now(f);
        #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
        cx.g.get_mut().code_sites.insert(core::panic::Location::caller(), cell.id);
        cell
    }
}

/// A named brand, declared with [`brand!`]: its context is told apart by
/// its type alone.
pub trait Named: 'static {}

impl<N: Named> Brand for N {
    type Around = ();
    type Stamp = ();
    #[inline(always)]
    fn stamp(_: u64, _: u32) {}
    #[inline(always)]
    fn check(_: (), _: u64) {}
    #[inline(always)]
    fn first(_: (), _: u64) -> bool { true }
    #[inline(always)]
    fn generation(_: ()) -> Option<u32> { None }
    const DROPS: bool = false;
    fn claim() { claim_brand(TypeId::of::<N>(), core::any::type_name::<N>()) }
}

/// Declares a named brand: `brand!(pub App);` then `Cx::<Local, App>::new()`
/// (once in the process) and handles typed `Input<T, App>`.
///
/// A handle used with a context of another brand does not compile:
///
/// ```compile_fail
/// craft_planes::brand!(A);
/// craft_planes::brand!(B);
/// let mut a = craft_planes::Cx::<craft_planes::Local, A>::new();
/// let mut b = craft_planes::Cx::<craft_planes::Local, B>::new();
/// let x = a.input(1u64);
/// let _ = b[x];
/// ```
///
/// nor with a context of the default brand:
///
/// ```compile_fail
/// craft_planes::brand!(A);
/// let mut a = craft_planes::Cx::<craft_planes::Local, A>::new();
/// let mut b = craft_planes::Cx::<craft_planes::Local>::new();
/// let x = a.input(1u64);
/// let _ = b[x];
/// ```
#[macro_export]
macro_rules! brand {
    ($(#[$m:meta])* $v:vis $name:ident) => {
        $(#[$m])*
        $v enum $name {}
        impl $crate::Named for $name {}
    };
}

/// The named brands whose context has been made: each names one, ever (a
/// handle outlives its context, so a later context of the same brand could
/// be handed it).
struct Claims { lock: core::sync::atomic::AtomicBool, brands: UnsafeCell<alloc::collections::BTreeSet<TypeId>> }

// SAFETY: `brands` is touched only while `lock` is held.
unsafe impl Sync for Claims {}

static CLAIMS: Claims = Claims { lock: core::sync::atomic::AtomicBool::new(false), brands: UnsafeCell::new(alloc::collections::BTreeSet::new()) };

fn claim_brand(brand: TypeId, name: &str) {
    use core::sync::atomic::Ordering;
    while CLAIMS.lock.compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() { core::hint::spin_loop(); }
    // SAFETY: the lock is held.
    let fresh = unsafe { (*CLAIMS.brands.get()).insert(brand) };
    CLAIMS.lock.store(false, Ordering::Release);
    assert!(fresh, "brand `{name}` names one context, and one was made already");
}

/// Each context's number: what a [`Dynamic`] handle carries.
static ROOTS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// The reactive context: reads through `&Cx`, writes and creation through
/// `&mut Cx`. `M`: whether it may move between threads ([`Local`],
/// [`Shared`]). `B`: how its handles are told from other contexts'
/// ([`Dynamic`], or a named brand).
pub struct Cx<M: Mode = Local, B: Brand = Dynamic> { g: UnsafeCell<Graph<M, B>> }

impl<M: Mode, B: Brand> Cx<M, B> {
    /// A new, empty context, owned (`root` scopes one to a closure). With a
    /// named brand, the only one there will be of it.
    pub fn new() -> Self {
        B::claim();
        Self::make()
    }

    /// A new context, its brand not claimed (`fresh`'s, `new`'s).
    fn make() -> Self {
        let root = ROOTS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        assert!(root < 1 << ROOT_BITS, "too many contexts made");
        let mut cx = Cx { g: UnsafeCell::new(Graph {
            #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
            code_version: hot::version(),
            #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
            code_sites: Default::default(),
            #[cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]
            automatic: Default::default(),
            #[cfg(feature = "diagnostics")] diagnostics: Default::default(), fams: Col::new(), by_type: BTreeMap::new(), running: NONE, running_from: 0, reads: Vec::new(), missed: Vec::new(), stirred: 0, looks: 0, unseen: Vec::new(), scratch: Vec::new(), untracking: NONE, kept: Vec::new(), checks: Vec::new(), frame: core::ptr::null(), #[cfg(feature = "std")] catching_cycles: 0, #[cfg(feature = "std")] catchers: Default::default(), work: Vec::new(), pending: Vec::new(), depth: 0, root, first: root, made: 1, failed: None, undelivered: false, round: Vec::new(), #[cfg(feature = "std")] inbox: None, sc: scope::Scopes::new(), whole: 0, round_limit: inspect::DEFAULT_ROUND_LIMIT, round_defer: false, deferred: false, round_hook: None, round_now: 0, logs: BTreeMap::new(), logs_ended: 0, whiches: Vec::new(), tasks: tasks::Tasks::new(), acts: actions::Acts::new(), root_allocations: Default::default(), has_async: false }) };
        let w = cx.new_fam(Kind::Whole, Box::new(WholeCol));
        cx.g.get_mut().whole = w;
        cx
    }

    #[inline(always)]
    fn root_id(&self) -> u64 { self.gr().root }

    /// The stamp of a handle to what is at `x` now.
    #[inline(always)]
    fn stamp_at(&self, x: Id) -> B::Stamp {
        let g = self.gr();
        B::stamp(g.root, g.generation(x))
    }

    /// Checks that a handle stamped `stamp` is this context's, and that `x`
    /// is still what it was made for.
    #[inline(always)]
    fn check_at(&self, stamp: B::Stamp, x: Id) {
        if !B::first(stamp, self.gr().first) { self.check_place(stamp, x); }
        // A self-disposing callback can still have a fresh context's handle.
        // Do not let it repopulate a detached family, even while its
        // closure is pinned by the active owner.
        if B::SCOPED && self.gr().fams[fam_of(x) as usize].kind == Kind::Retired { disposed(); }
    }

    /// Whether what handle `h` names is still there: not disposed, by its
    /// scope or by itself. (A named brand's handle, which is not checked,
    /// says so only until its place is another's.)
    pub fn is_alive(&self, h: impl Lives<B>) -> bool {
        let (stamp, x) = h.__place();
        self.alive_at(stamp, x)
    }

    fn alive_at(&self, stamp: B::Stamp, x: Id) -> bool {
        B::check(stamp, self.root_id());
        let g = self.gr();
        let fam = &g.fams[fam_of(x) as usize];
        if B::generation(stamp).is_some_and(|n| g.generation(x) != n) || fam.ended != Ended::No { return false; }
        slot_of(x) == WHOLE || !fam.marks.get(DEAD, slot_of(x))
    }

    #[inline(always)]
    fn check_place(&self, stamp: B::Stamp, x: Id) {
        B::check(stamp, self.root_id());
        self.check_owner(B::generation(stamp), x);
    }

    #[inline(always)]
    fn check_owner(&self, generation: Option<u32>, x: Id) {
        if let Some(n) = generation && self.gr().generation(x) != n { disposed() }
    }
}

impl<M: Mode, B: Brand> Graph<M, B> {
    /// How many times `x`'s place has changed hands: its slot's, or its
    /// family's (a family's or collection's handle, a sum's).
    #[inline(always)]
    fn generation(&self, x: Id) -> u32 {
        let fam = &self.fams[fam_of(x) as usize];
        match fam.generations.get(slot_of(x) as usize) { Some(&n) => n, None => fam.generation }
    }
}

impl<M: Mode, B: Brand> Default for Cx<M, B> {
    fn default() -> Self { Self::new() }
}

/// Runs `f` with a new context; delivers the effects pending at its end.
pub fn root<R>(f: impl FnOnce(&mut Cx) -> R) -> R {
    let mut cx = Cx::<Local>::new();
    let r = f(&mut cx);
    cx.flush();
    r
}

/// [`root`] for a context that may move between threads.
pub fn root_shared<R>(f: impl FnOnce(&mut Cx<Shared>) -> R) -> R {
    let mut cx = Cx::<Shared>::new();
    let r = f(&mut cx);
    cx.flush();
    r
}

impl<M: Mode, B: Brand> Drop for Cx<M, B> {
    fn drop(&mut self) {
        #[cfg_attr(not(feature = "std"), allow(unused_mut))]
        let mut thrown = self.end_root();
        #[cfg(feature = "std")]
        if let Some(inbox) = &self.g.get_mut().inbox && let Err(p) = tasks::catch(|| inbox.close()) { thrown.get_or_insert(p); }
        for fam in &mut self.g.get_mut().fams.0 {
            let (present, dead) = (fam.marks.plane(PRESENT), fam.marks.plane(DEAD));
            // SAFETY: the graph owns the column; nothing reads it any more.
            unsafe { (*fam.ops).release(&present, &dead); drop(Box::from_raw(fam.ops)); }
        }
        // (Not over a panic that is ending the context.)
        #[cfg(feature = "std")]
        if std::thread::panicking() { return; }
        if let Some(p) = thrown { tasks::rethrow(p) }
    }
}

/// A cell's handle: an index of a slot, for what reads any cell
/// (`on_change`, `is_pending`, the Dioxus bridge). Cells only: a family's
/// or a collection's handle names no slot.
///
/// ```compile_fail
/// craft_planes::root(|cx| {
///     let c = cx.keyed::<u32, u64>();
///     cx.on_change(c, |_| ());
/// });
/// ```
pub trait Handle<B: Brand>: Copy {
    #[doc(hidden)]
    fn raw(self) -> u64;
    #[doc(hidden)]
    fn __check_root(self, _root: u64) {}
    #[doc(hidden)]
    fn __owner(self) -> Option<(u64, u32)> { None }
}

/// What [`Cx::is_alive`] asks after: every handle (a cell's, a family's, a
/// collection's, a model's field's).
pub trait Lives<B: Brand>: Copy {
    #[doc(hidden)]
    fn __place(self) -> (B::Stamp, u64);
}

impl<M: Mode, B: Brand> Cx<M, B> {
    // Handle is public and safe to implement. A raw coordinate from it
    // cannot be passed directly to the graph's unchecked column indices.
    #[inline]
    fn handle_id(&self, h: impl Handle<B>) -> Id {
        h.__check_root(self.root_id());
        let x = h.raw();
        let fam = self.gr().fams.0.get(fam_of(x) as usize).expect("invalid cell family");
        let s = slot_of(x);
        assert!((s as usize) < fam.readers.len() && !fam.marks.get(DEAD, s), "invalid or disposed cell");
        if let Some((x, n)) = h.__owner() { self.check_owner(Some(n), x); }
        x
    }
}

macro_rules! handle {
    ($(#[$m:meta])* $name:ident <$($t:ident),*>) => {
        $(#[$m])*
        pub struct $name<$($t,)* B: Brand = Dynamic, Stamp = <B as Brand>::Stamp> {
            id: Id,
            /// Its context's number ([`Dynamic`]), or nothing (a named brand).
            /// A separate type parameter avoids making the brand invariant via
            /// an associated type. Only the real brand stamp has constructors.
            stamp: Stamp,
            /// Invariant in the value types (a handle shortened to a value
            /// type of a shorter lifetime could store a value its original
            /// reads after that value is gone); covariant in the brand.
            _t: PhantomData<(fn(($($t,)*)) -> ($($t,)*), fn() -> B)>,
        }
        impl<'r, 's, 'p, $($t,)* A: Around> $name<$($t,)* Fresh<'r, 's, 'p, A>> {
            /// This handle as one of a scope within its own (`'t` inside
            /// `'s`): what reading it there allows already ([`Under`]),
            /// as a type, to pass to code of that scope. Never the other
            /// way: a handle cannot outlive its scope.
            ///
            /// ```compile_fail
            /// craft_planes::fresh(|cx| {
            ///     let x = cx.input(1u64);
            ///     let (child, selected) = cx.scope(|cx| {
            ///         let y = cx.input(2u64);
            ///         if cx[x] == 1 { y.within() } else { x }
            ///     });
            ///     cx.dispose(child);
            ///     let _ = cx[selected];
            /// });
            /// ```
            #[inline(always)]
            pub fn within<'t, 'q>(self) -> $name<$($t,)* Fresh<'r, 't, 'q, A>> where 's: 't { $name { id: self.id, stamp: (), _t: PhantomData } }
        }
        impl<$($t,)* B: Brand> Clone for $name<$($t,)* B> { fn clone(&self) -> Self { *self } }
        impl<$($t,)* B: Brand> Copy for $name<$($t,)* B> {}
        // A handle is an index: it may go to any thread (its context
        // decides what it may hold).
        unsafe impl<$($t,)* B: Brand> Send for $name<$($t,)* B> {}
        unsafe impl<$($t,)* B: Brand> Sync for $name<$($t,)* B> {}
        impl<$($t,)* B: Brand> PartialEq for $name<$($t,)* B> {
            // A place's earlier owner is another cell.
            fn eq(&self, other: &Self) -> bool { self.id == other.id && self.stamp == other.stamp }
        }
        impl<$($t,)* B: Brand> Eq for $name<$($t,)* B> {}
        impl<$($t,)* B: Brand> core::fmt::Debug for $name<$($t,)* B> {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result { write!(f, "{}({}:{})", stringify!($name), fam_of(self.id), slot_of(self.id)) }
        }
        impl<$($t,)* B: Brand> $name<$($t,)* B> {
            #[inline(always)]
            // `Async::at` makes async cells only, which need `std`.
            #[cfg_attr(not(feature = "std"), allow(dead_code))]
            fn at<M: Mode>(id: Id, cx: &Cx<M, B>) -> Self { $name { id, stamp: cx.stamp_at(id), _t: PhantomData } }
            /// The handle's slot, checked to be `cx`'s: by its number
            /// ([`Dynamic`]), or by its type alone (a named brand).
            #[inline(always)]
            fn of<M: Mode, C: Brand>(self, cx: &Cx<M, C>) -> Id where B: Under<C> {
                cx.check_at(<B as Under<C>>::restamp(self.stamp), self.id);
                self.id
            }
        }
    };
}
macro_rules! lives {
    ($($name:ident <$($t:ident),*>),*) => {$(
        impl<$($t,)* B: Brand, C: Brand> Lives<C> for $name<$($t,)* B> where B: Under<C> {
            fn __place(self) -> (C::Stamp, u64) { (<B as Under<C>>::restamp(self.stamp), self.id) }
        }
    )*};
}
lives!(Input<T>, State<T>, Derived<T>, Async<T>, Writable<T>, Family<K, V>, Keyed<K, V>, Projection<K, V>, Map<K, W>, ProjectedMap<K, W>);
/// The cells' handles are [`Handle`]s.
macro_rules! cell_handle {
    ($name:ident) => {
        impl<T, B: Brand, C: Brand> Handle<C> for $name<T, B> where B: Under<C> {
            #[inline(always)]
            fn raw(self) -> u64 { self.id }
            #[inline(always)]
            fn __check_root(self, root: u64) { C::check(<B as Under<C>>::restamp(self.stamp), root); }
            #[inline(always)]
            fn __owner(self) -> Option<(u64, u32)> { B::generation(self.stamp).map(|n| (self.id, n)) }
        }
    };
}
cell_handle!(Input);
cell_handle!(State);
cell_handle!(Derived);
cell_handle!(Writable);
cell_handle!(Async);

/// A family's or a collection's slot in its handle: no slot's (its family
/// is what its handle names).
const WHOLE: u32 = u32::MAX;

handle!(
    /// A cell written through `&mut Cx`.
    ///
    /// Its value type is fixed (invariant): a handle cannot be taken as
    /// one of a shorter-lived value type, so no write stores a value that
    /// is gone when the original handle reads it:
    ///
    /// ```compile_fail
    /// craft_planes::root(|cx| {
    ///     let h: craft_planes::Input<&'static str> = cx.input("static");
    ///     {
    ///         let local = String::from("local");
    ///         let short: craft_planes::Input<&str> = h;
    ///         cx.set(short, local.as_str());
    ///     }
    ///     let _ = cx[h];
    /// });
    /// ```
    Input<T>);
handle!(
    /// A cell with a default, stored only when it differs (`cx.state`).
    State<T>);
handle!(
    /// A cached value computed from other cells.
    Derived<T>);
handle!(
    /// An async cell: `derive` of a rule returning a future (`tasks.rs`).
    /// Its value is its last answer.
    Async<T>);
handle!(
    /// A derived cell written locally too (`cx.writable`): a write holds
    /// until a cell its rule read changes.
    Writable<T>);
handle!(
    /// A family of derived values, one per key.
    Family<K, V>);
handle!(
    /// A collection: keys to values, written through `&mut Cx`.
    Keyed<K, V>);
handle!(
    /// A collection a cell writes: `cx.project(rule)`, or a chain's
    /// `collect` by key. Read as a collection (`get`, `iter`, `len`,
    /// chains), never written.
    Projection<K, V>);
handle!(
    /// `cx.map(collection, f)`: a value per entry of a collection, `f` of
    /// the entry's key and value (and the cells it reads), kept while read.
    Map<K, W>);
handle!(
    /// `cx.map(projection, f)`: a [`Map`] over a projection (its reads
    /// bring the producer up to date first). A type of its own, so a plain
    /// map's reads test nothing.
    ProjectedMap<K, W>);

/// A map handle: [`Map`] or [`ProjectedMap`].
pub trait MapOf<B: Brand>: Copy {
    /// The collection's keys.
    type K;
    /// What it maps each entry to.
    type W;
    /// Over a projection.
    const PRODUCED: bool;
    #[doc(hidden)]
    fn fam_in<M: Mode>(self, cx: &Cx<M, B>) -> u32;
    /// Its handle's id and stamp.
    #[doc(hidden)]
    fn place(self) -> (u64, B::Stamp);
}
impl<B: Brand, H: Under<B>, K, W> MapOf<B> for Map<K, W, H> {
    type K = K;
    type W = W;
    const PRODUCED: bool = false;
    #[inline(always)]
    fn fam_in<M: Mode>(self, cx: &Cx<M, B>) -> u32 { fam_of(self.of(cx)) }
    fn place(self) -> (u64, B::Stamp) { (self.id, H::restamp(self.stamp)) }
}
impl<B: Brand, H: Under<B>, K, W> MapOf<B> for ProjectedMap<K, W, H> {
    type K = K;
    type W = W;
    const PRODUCED: bool = true;
    #[inline(always)]
    fn fam_in<M: Mode>(self, cx: &Cx<M, B>) -> u32 { fam_of(self.of(cx)) }
    fn place(self) -> (u64, B::Stamp) { (self.id, H::restamp(self.stamp)) }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    #[allow(clippy::mut_from_ref)]
    #[inline(always)]
    fn g(&self) -> &mut Graph<M, B> {
        // SAFETY: a borrow of the graph never lasts across a call into a
        // user's closure or another `g()`.
        unsafe { &mut *self.g.get() }
    }

    /// The graph, to read: what the read paths use, so threads running
    /// rules at once (`settle`) only ever share it.
    #[inline(always)]
    fn gr(&self) -> &Graph<M, B> {
        // SAFETY: as `g`; while threads share the context nothing writes
        // the graph.
        unsafe { &*self.g.get() }
    }

    /// The family of `kind` for type key `t`, made by `make` if new.
    #[inline(always)]
    fn fam_for<'a>(&mut self, kind: Kind, t: TypeId, make: impl FnOnce() -> Box<dyn Ops<M, B> + 'a>) -> u32 {
        match self.fam_of_type(kind, t) {
            Some(f) => f,
            None => self.add_fam_of_type(kind, t, make()),
        }
    }

    /// The family of `kind` keyed by type `t`, if made (`fam_for`).
    fn fam_of_type(&self, kind: Kind, t: TypeId) -> Option<u32> { self.gr().by_type.get(&(kind as u8, t)).copied() }

    /// A new family of `kind` keyed by type `t` (`fam_for`).
    fn add_fam_of_type<'a>(&mut self, kind: Kind, t: TypeId, ops: Box<dyn Ops<M, B> + 'a>) -> u32 {
        let g = self.g.get_mut();
        let f = g.fams.len() as u32;
        g.fams.push(Fam::new(kind, erase(ops)));
        g.by_type.insert((kind as u8, t), f);
        f
    }

    /// A family of its own (a `family`, a `keyed`, a sum), owned by the
    /// scope being built.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    fn new_fam<'a>(&mut self, kind: Kind, ops: Box<dyn Ops<M, B> + 'a>) -> u32 {
        self.assert_building_live();
        let f = self.place_fam(kind, ops);
        #[cfg(feature = "diagnostics")]
        if matches!(kind, Kind::Sum | Kind::MapFold) { self.g.get_mut().diagnostics.created(id(f, 0), None); }
        self.own_fam(f);
        f
    }

    /// A new family of its own, nobody's yet: at the place of one with a
    /// column of the same type that ended, or after the last.
    fn place_fam<'a>(&self, kind: Kind, ops: Box<dyn Ops<M, B> + 'a>) -> u32 {
        let new = Fam::new(kind, erase(ops));
        match self.free_place(new.column) {
            Some(f) => { self.replace_fam(f, new); f }
            None => { let g = self.g(); g.fams.push(new); g.fams.len() as u32 - 1 }
        }
    }

    /// Family `f` is over the families `of`: on their lists.
    fn fam_over(&self, f: u32, of: &[u32]) {
        let g = self.g();
        for &u in of { g.fams[u as usize].users += 1; }
        g.fams[f as usize].uses.extend_from_slice(of);
    }

    // ------------------------------------------------------------ edges

    /// Records that the running rule read `target`.
    #[inline(always)]
    fn record(&self, target: Id) {
        // One compare in a rule: `PAR` and `NONE` are the two largest ids.
        if self.gr().running >= OUTA { return self.record_outside(target); }
        self.record_in(target)
    }

    /// `record` in a rule.
    #[inline(always)]
    fn record_in(&self, target: Id) {
        let g = self.g();
        if !g.missed.is_empty() { let r = g.running; g.missed.retain(|&m| m != (r, target)); }
        let srcs = &g.reads[g.running_from..];
        if srcs.len() <= SMALL && srcs.contains(&target) { return; }
        g.reads.push(target);
    }

    /// `record` outside a rule (nothing), or on a thread of `settle`.
    #[inline(always)]
    fn record_outside(&self, _target: Id) {
        #[cfg(feature = "std")]
        if self.gr().running == PAR { par::record(_target) }
    }

    fn sources_of(g: &Graph<M, B>, x: Id) -> &[Id] { Self::sources_in(&g.fams, x) }

    /// Runs `f` in the running rule with its reads apart: `into` gets
    /// what `f` read; they stay the rule's reads (each once: `old`, the
    /// rule's reads before, `new` those added since).
    pub(crate) fn reads_apart<R>(&self, old: usize, new: &mut alloc::collections::BTreeSet<Id>, into: &mut Vec<Id>, f: impl FnOnce() -> R) -> R {
        let g = self.g();
        let a = g.reads.len();
        let from = core::mem::replace(&mut g.running_from, a);
        let r = f();
        let g = self.g();
        g.running_from = from;
        into.clear();
        let (head, tail) = g.reads.split_at(a);
        let before = &head[from..old];
        let mut keep = Vec::new();
        for &x in tail {
            into.push(x);
            let had = if before.len() > SMALL { before.binary_search(&x).is_ok() } else { before.contains(&x) };
            if !had && new.insert(x) { keep.push(x); }
        }
        g.reads.truncate(a);
        g.reads.extend_from_slice(&keep);
        r
    }

    fn sources_in(fams: &Col<Fam<M, B>>, x: Id) -> &[Id] {
        let fam = &fams[fam_of(x) as usize];
        let w = &fam.sources[slot_of(x) as usize];
        if *w == NONE { &[] } else if *w & OVER == 0 { core::slice::from_ref(w) } else { &fam.sources_over[(*w & !OVER) as usize] }
    }

    fn subscribe_edge(fams: &mut Col<Fam<M, B>>, target: Id, reader: Id) {
        let fam = &mut fams[fam_of(target) as usize];
        // An ended family's readers went with it.
        let Some(w) = fam.readers.0.get_mut(slot_of(target) as usize) else { return };
        match *w {
            NONE => *w = reader,
            x if x & OVER == 0 => {
                if x == reader { return; }
                let i = match fam.readers_free.pop() {
                    Some(i) => i as usize,
                    None => { fam.readers_over.push(ReaderGroups::new()); fam.readers_over.len() - 1 }
                };
                let groups = &mut fam.readers_over[i];
                groups.insert(x);
                groups.insert(reader);
                *w = OVER | i as u64;
            }
            x => fam.readers_over[(x & !OVER) as usize].insert(reader),
        }
    }

    fn unsubscribe(fams: &mut Col<Fam<M, B>>, target: Id, reader: Id) {
        let fam = &mut fams[fam_of(target) as usize];
        // An ended family's readers went with it.
        let Some(w) = fam.readers.0.get_mut(slot_of(target) as usize) else { return };
        match *w {
            NONE => {}
            x if x & OVER == 0 => if x == reader { *w = NONE },
            x => {
                let index = (x & !OVER) as usize;
                let groups = &mut fam.readers_over[index];
                groups.remove(reader);
                if groups.is_empty() {
                    *w = NONE;
                    fam.readers_free.push(index as u32);
                } else if let Some(reader) = groups.single() {
                    *w = reader;
                    groups.clear();
                    fam.readers_free.push(index as u32);
                }
            }
        }
        Self::left_unread(fam, slot_of(target));
    }

    /// A missing key's slot, or a transient member, that nothing reads now is
    /// free, to reuse.
    fn left_unread(fam: &mut Fam<M, B>, s: u32) {
        if ((fam.kind == Kind::Keyed && fam.marks.get(GHOST, s) && !fam.marks.get(PRESENT, s)) || fam.transient) && Self::unread(fam, s) && fam.marks.set(FREED, s) {
            match &mut fam.idle { Some(idle) => idle.list.push(s), None => fam.free.push(s) }
        }
    }

    /// Slot `x` reads nothing any more: off its sources' readers, its list
    /// empty.
    fn cut(fams: &mut Col<Fam<M, B>>, x: Id) {
        let mut k = 0;
        while let Some(&src) = Self::sources_in(fams, x).get(k) { Self::unsubscribe(fams, src, x); k += 1; }
        let fam = &mut fams[fam_of(x) as usize];
        let w = &mut fam.sources[slot_of(x) as usize];
        if *w != NONE && *w & OVER != 0 { let i = (*w & !OVER) as usize; fam.sources_over[i].clear(); fam.sources_free.push(i as u32); }
        *w = NONE;
    }

    /// Whether nothing reads slot `s` (subscribed: a read in a run not
    /// reconciled yet is on the graph's `reads`, which a reuse looks at
    /// too).
    fn unread(fam: &Fam<M, B>, s: u32) -> bool {
        match fam.readers[s as usize] { NONE => true, w if w & OVER == 0 => false, w => fam.readers_over[(w & !OVER) as usize].is_empty() }
    }

    /// Replaces `reader`'s sources with the reads on the stack from
    /// `start` (deduplicated), changing the readers of those that came or
    /// went; the stack is cut back to `start`. Allocates nothing once the
    /// lists have grown.
    #[inline(always)]
    fn reconcile(&self, reader: Id, start: usize) {
        let g = self.g();
        let n = g.reads.len() - start;
        let w = g.fams[fam_of(reader) as usize].sources[slot_of(reader) as usize];
        // The common cases: the same one source, or none, as before.
        if n == 1 && w == g.reads[start] { g.reads.truncate(start); return; }
        if n == 0 && w == NONE { return; }
        // Several, the same as before in the same order (small lists are
        // kept in read order, large ones sorted: cells read in the order
        // made): one compare, no copy, no sort.
        if n > 1 && w & OVER != 0 && w != NONE {
            let fam = &g.fams[fam_of(reader) as usize];
            if fam.sources_over[(w & !OVER) as usize][..] == g.reads[start..] { g.reads.truncate(start); return; }
        }
        self.reconcile_slow(reader, start, w);
    }

    /// A map fold's reads are the membership proxy and the contiguous
    /// prefix of member ids, in creation order. Only the suffix is new.
    fn append_members(&self, reader: Id, start: usize) {
        let g = self.g();
        if g.reads.len() == start { return; }
        let (f, s) = (fam_of(reader) as usize, slot_of(reader) as usize);
        let word = g.fams[f].sources[s];
        if word == NONE || word & OVER == 0 {
            if word != NONE { g.reads.insert(start, word); }
            return self.reconcile(reader, start);
        }
        let index = (word & !OVER) as usize;
        debug_assert!(g.fams[f].sources_over[index].last() < g.reads[start..].first());
        debug_assert!(g.reads[start..].windows(2).all(|p| p[0] < p[1]));
        for &member in &g.reads[start..] {
            Self::subscribe_edge(&mut g.fams, member, reader);
        }
        g.fams[f].sources_over[index].extend_from_slice(&g.reads[start..]);
        g.reads.truncate(start);
    }

    /// Sink `reader` reads what is on the stack from `start` besides its
    /// sources (one that already is costs a lookup, not a pass over them:
    /// a chain may read a cell of each entry).
    #[inline(never)]
    pub(crate) fn add_sources(&self, reader: Id, start: usize) {
        let g = self.g();
        if g.reads.len() == start { return; }
        let (f, s) = (fam_of(reader) as usize, slot_of(reader) as usize);
        let word = g.fams[f].sources[s];
        if word == NONE || word & OVER == 0 {
            if word != NONE && !g.reads[start..].contains(&word) { g.reads.push(word); }
            return self.reconcile(reader, start);
        }
        let list = (word & !OVER) as usize;
        for i in start..g.reads.len() {
            let x = g.reads[i];
            let mine = &mut g.fams[f].sources_over[list];
            if mine.len() > SMALL {
                let Err(at) = mine.binary_search(&x) else { continue };
                mine.insert(at, x);
            } else {
                if mine.contains(&x) { continue; }
                mine.push(x);
                if mine.len() > SMALL { mine.sort_unstable(); }
            }
            Self::subscribe_edge(&mut g.fams, x, reader);
        }
        g.reads.truncate(start);
    }

    #[inline(never)]
    fn reconcile_slow(&self, reader: Id, start: usize, w: u64) {
        let Graph { fams, reads, scratch, tasks, .. } = self.g();
        if w != NONE { tasks.regroup(); }
        let n = reads.len() - start;
        // Conditional reads often keep the condition and swap the second source.
        if n == 2 && w != NONE && w & OVER != 0 {
            let family = fam_of(reader) as usize;
            let index = (w & !OVER) as usize;
            let previous = &fams[family].sources_over[index];
            if previous.len() == 2 && previous[0] == reads[start] {
                let (old, new) = (previous[1], reads[start + 1]);
                Self::unsubscribe(fams, old, reader);
                Self::subscribe_edge(fams, new, reader);
                fams[family].sources_over[index][1] = new;
                reads.truncate(start);
                return;
            }
        }
        if n > SMALL {
            reads[start..].sort_unstable();
            let mut k = start + 1;
            for i in start + 1..reads.len() { if reads[i] != reads[k - 1] { reads[k] = reads[i]; k += 1; } }
            reads.truncate(k);
        }
        scratch.clear();
        scratch.extend_from_slice(Self::sources_in(fams, reader));
        let new = &reads[start..];
        if scratch[..] == *new { reads.truncate(start); return; }
        let has = |list: &[Id], x: Id| if list.len() > SMALL { list.binary_search(&x).is_ok() } else { list.contains(&x) };
        for &o in scratch.iter() { if !has(new, o) { Self::unsubscribe(fams, o, reader); } }
        for &x in new { if !has(scratch, x) { Self::subscribe_edge(fams, x, reader); } }
        let fam = &mut fams[fam_of(reader) as usize];
        let over = if w != NONE && w & OVER != 0 { Some((w & !OVER) as usize) } else { None };
        let word = match new.len() {
            0 | 1 => {
                if let Some(i) = over { fam.sources_over[i].clear(); fam.sources_free.push(i as u32); }
                new.first().copied().unwrap_or(NONE)
            }
            _ => {
                let i = match over.or_else(|| fam.sources_free.pop().map(|i| i as usize)) {
                    Some(i) => i,
                    None => { fam.sources_over.push(Vec::new()); fam.sources_over.len() - 1 }
                };
                let list = &mut fam.sources_over[i];
                list.clear();
                list.extend_from_slice(new);
                OVER | i as u64
            }
        };
        fam.sources[slot_of(reader) as usize] = word;
        reads.truncate(start);
    }

    // ------------------------------------------------------------ marks

    /// A map fold keeps its member edges for the lifetime of the slots.
    /// Queue checks as well as changes. A member can still be waiting on
    /// a transitive dependency, and the fold pulls only those queued.
    #[inline]
    fn mark_map_fold(fam: &Fam<M, B>, source: Id) {
        // SAFETY: the family owns the live column. This callback only
        // updates its pending queue, including during a nested refresh.
        unsafe { (*fam.ops).cell_changed(source); }
    }

    /// Raises slot `s` of family `f` to dirty (`dirty`) or check; whether it
    /// was clean (its readers still to mark).
    #[inline(always)]
    fn raise(g: &mut Graph<M, B>, f: u32, s: u32, dirty: bool) -> bool {
        let fam = &mut g.fams[f as usize];
        let kind = fam.kind;
        if kind == Kind::Fan { Self::fan_out(g, f, s); return false; }
        let (b, bit) = fam.marks.block(s);
        if !effect_bits::raise_one(b, bit, dirty) && tasks::take_suspended(kind, b, bit) == 0 { return false; }
        // CHECK effects already have a turn (or await an async wake).
        // Promoting one while pulling its source must not queue it twice.
        if kind == Kind::Effect {
            fam.marks.pend(s);
            effect_bits::enqueue_family(&mut fam.queued, &mut g.pending, f);
        }
        true
    }

    /// `x`'s value changed: its readers dirty, theirs check.
    #[inline(always)]
    /// Rule `x` has a new value and was cut short by a panic since: its
    /// readers are told, or its value delivered.
    #[cold]
    fn kept_as_it_fell(&self, x: Id) {
        if self.gr().fams[fam_of(x) as usize].kind == Kind::Effect { self.g().fams[fam_of(x) as usize].marks.set(DELIVER, slot_of(x)); }
        else { self.changed(x); }
    }

    fn changed(&self, x: Id) {
        #[cfg(feature = "diagnostics")]
        self.g().diagnostics.changed(x);
        let w = self.g().fams[fam_of(x) as usize].readers[slot_of(x) as usize];
        if w == NONE { return; }
        // A map fold that is the only reader is pulling this value
        // itself. Its pending bit stays set until it consumes the value.
        let g = self.gr();
        if w == g.running && w & OVER == 0 && g.fams[fam_of(w) as usize].kind == Kind::MapFold && g.work.is_empty() { return; }
        self.changed_readers(x, w);
    }

    #[inline(never)]
    fn changed_readers(&self, x: Id, w: u64) {
        let g = self.g();
        if w & OVER == 0 {
            let (rf, rs) = (fam_of(w), slot_of(w));
            let fam = &mut g.fams[rf as usize];
            let kind = fam.kind;
            if kind == Kind::Fan { Self::fan_out(g, rf, rs); if !g.work.is_empty() { self.propagate(); } return; }
            if kind == Kind::MapFold {
                Self::mark_map_fold(fam, x);
            }
            let has_readers = fam.readers[rs as usize] != NONE;
            let (b, bit) = fam.marks.block(rs);
            if kind == Kind::Sum {
                if b[COMPUTING] & bit != 0 { b[GENERAL] |= bit; g.missed.push((w, x)); }
                else if b[GENERAL] & bit == 0 && !unsafe { (*fam.ops).cell_changed(x) } { fam.marks.set(GENERAL, rs); }
            }
            let fam = &mut g.fams[rf as usize];
            let (b, bit) = fam.marks.block(rs);
            if effect_bits::raise_one(b, bit, true) || tasks::take_suspended(kind, b, bit) != 0 {
                if kind == Kind::Effect {
                    fam.marks.pend(rs);
                    effect_bits::enqueue_family(&mut fam.queued, &mut g.pending, rf);
                }
                if has_readers { g.work.push(w); }
            }
        } else {
            Self::raise_overflow::<true>(g, x, (w & !OVER) as usize);
        }
        if !self.g().work.is_empty() { self.propagate(); }
    }

    /// Walks only the source's reader families and their occupied words.
    /// A mark changes queues and slot state, never the subscription index.
    fn raise_overflow<const DIRTY: bool>(g: &mut Graph<M, B>, source: Id, index: usize) {
        let source_family = fam_of(source) as usize;
        let mut cursor = 0;
        while let Some((family, readers, next)) = g.fams[source_family].readers_over[index].next(cursor) {
            let slot = |g: &mut Graph<M, B>, reader: u32| {
                if DIRTY && g.fams[family as usize].kind == Kind::Sum {
                    let fam = &mut g.fams[family as usize];
                    if fam.marks.get(COMPUTING, reader) {
                        fam.marks.set(GENERAL, reader);
                        g.missed.push((id(family, reader), source));
                    } else if !fam.marks.get(GENERAL, reader) && !unsafe { (*fam.ops).cell_changed(source) } {
                        fam.marks.set(GENERAL, reader);
                    }
                }
                if !DIRTY && g.fams[family as usize].kind == Kind::Sum { g.looks += g.fams[family as usize].marks.set(LOOK, reader) as u32; }
                let fold = g.fams[family as usize].kind == Kind::MapFold;
                if fold { Self::mark_map_fold(&g.fams[family as usize], source); }
                if Self::raise(g, family, reader, DIRTY || fold) && g.fams[family as usize].readers[reader as usize] != NONE {
                    g.work.push(id(family, reader));
                }
            };
            match readers {
                Set::Small(n, slots) => {
                    let (n, slots) = (*n, *slots);
                    for &reader in &slots[..n as usize] { slot(g, reader); }
                }
                // A sorted list of nearby readers fits in one batch even
                // before it grows into a persistent word index.
                Set::List(slots) if !slots.is_empty() && slots[0] >> 6 == slots[slots.len() - 1] >> 6 => {
                    let word = slots[0] >> 6;
                    let bits = slots.iter().fold(0, |bits, s| bits | (1u64 << (s & 63)));
                    Self::raise_word::<DIRTY>(g, source, family, word, bits);
                }
                Set::List(_) => {
                    let mut at = 0;
                    while let Some(reader) = g.fams[source_family].readers_over[index].get(cursor, family).list_at(at) {
                        slot(g, reader);
                        at += 1;
                    }
                }
                Set::Words(_) => {
                    let mut next_word = 0;
                    let mut buffer = [(0, 0); 16];
                    loop {
                        let capacity = buffer.len();
                        let batch = g.fams[source_family].readers_over[index].get(cursor, family).word_batch(next_word, &mut buffer);
                        for &(word, bits) in batch {
                            Self::raise_word::<DIRTY>(g, source, family, word, bits);
                        }
                        if batch.len() < capacity { break; }
                        next_word = batch[capacity - 1].0 + 1;
                    }
                }
            }
            cursor = next;
        }
    }

    /// Mark an occupied word in one pass, either for a possible change
    /// or a confirmed change. Only clean readers need to propagate.
    fn raise_word<const CHANGED: bool>(g: &mut Graph<M, B>, source: Id, family: u32, word: u32, bits: u64) {
        let at = word as usize;
        let fam = &mut g.fams[family as usize];
        let kind = fam.kind;
        // Folds have one reader slot per family, always a small set.
        debug_assert!(!matches!(kind, Kind::MapFold | Kind::Sum));
        if CHANGED && kind == Kind::Sum {
            visit_bits(word, bits & fam.marks.blocks[at][COMPUTING], |slot| {
                g.missed.push((id(family, slot), source));
            });
        }
        if kind == Kind::Fan {
            visit_bits(word, bits, |slot| Self::fan_out(g, family, slot));
            return;
        }
        let block = &mut fam.marks.blocks[at];
        let retry = tasks::take_suspended(kind, block, bits);
        if bits & !block[DIRTY] == 0 && retry == 0 { return; }
        let (dirty, check, was_clean) = effect_bits::raise(block[DIRTY], block[CHECK], bits, CHANGED);
        if CHANGED {
            if kind == Kind::Sum { block[GENERAL] |= dirty & !block[DIRTY]; }
            block[DIRTY] = dirty;
        }
        block[CHECK] = check;
        let propagate = was_clean | retry;
        if propagate == 0 { return; }
        if kind == Kind::Effect {
            fam.marks.pend_word(word, propagate);
            effect_bits::enqueue_family(&mut fam.queued, &mut g.pending, family);
            // Effects are terminal. Their outputs only go to apply.
            return;
        }
        visit_bits(word, propagate, |slot| {
            if fam.readers[slot as usize] != NONE { g.work.push(id(family, slot)); }
        });
    }

    /// Row `s` of row table `f` read what changed (or may have): slot `s`
    /// of each of its site families dirty, whatever the raise (a site's
    /// member does not keep the row's reads among its sources, so it
    /// cannot check them: it runs again).
    #[inline(never)]
    fn fan_out(g: &mut Graph<M, B>, f: u32, s: u32) {
        for k in 0..g.fams[f as usize].fan_to.len() {
            let t = g.fams[f as usize].fan_to[k];
            let fam = &g.fams[t as usize];
            if s as usize >= fam.readers.len() || fam.marks.get(DEAD, s) { continue; }
            Self::raise(g, t, s, true);
        }
    }

    /// Follow a source's reader edge now. Queue only its readers' own
    /// outgoing work, keeping long chains on the explicit stack.
    #[inline(always)]
    fn propagate_readers(g: &mut Graph<M, B>, x: Id, w: u64) {
        if w == NONE { return; }
        if w & OVER == 0 {
            let (family, slot) = (fam_of(w), slot_of(w));
            let fold = g.fams[family as usize].kind == Kind::MapFold;
            if fold { Self::mark_map_fold(&g.fams[family as usize], x); }
            if g.fams[family as usize].kind == Kind::Sum { g.looks += g.fams[family as usize].marks.set(LOOK, slot) as u32; }
            if Self::raise(g, family, slot, fold) && g.fams[family as usize].readers[slot as usize] != NONE {
                g.work.push(w);
            }
        } else {
            Self::raise_overflow::<false>(g, x, (w & !OVER) as usize);
        }
    }

    /// Marks check everything that reads what is on the work list.
    fn propagate(&self) {
        let g = self.g();
        while let Some(x) = g.work.pop() {
            let w = g.fams[fam_of(x) as usize].readers[slot_of(x) as usize];
            Self::propagate_readers(g, x, w);
        }
    }

    // ------------------------------------------------------------ pulling

    /// Brings derived slot `x` up to date.
    #[inline]
    fn refresh(&self, x: Id) {
        let (f, s) = (fam_of(x), slot_of(x));
        let fam = &self.gr().fams[f as usize];
        // SAFETY: `s` is a slot of the family.
        let b = unsafe { fam.marks.blocks.get_unchecked((s >> 6) as usize) };
        // Fresh, the common case: one load, one test.
        if (b[DIRTY] | b[CHECK]) >> (s & 63) & 1 == 0 { return; }
        if b[DIRTY] >> (s & 63) & 1 != 0 {
            // Dirty and check: dead.
            if b[CHECK] >> (s & 63) & 1 != 0 { disposed() }
            self.run(x)
        } else { self.check(x) }
    }

    /// Settles check slot `x`: its sources looked at in turn, deepest
    /// first, on an explicit stack. A source marked dirty runs (and, if it
    /// changed, makes its readers dirty); one marked check is checked first;
    /// a slot found dirty runs, its sources then all fresh; one whose
    /// sources all stood is clean. Runs therefore go upward, each reading
    /// only fresh values.
    /// Looks at each `which` family's choice ([`WhichTask`]): before a
    /// read from outside rules, a member's readers are marked as a
    /// dependency on the choice would have marked them.
    #[inline(never)]
    fn settle_whiches_outside(&self) {
        #[cfg(feature = "std")]
        if self.gr().running == PAR { return; }
        self.settle_whiches();
    }

    /// The same before what refreshes a cell without reading it: a write
    /// over its value, a look at its answer.
    #[inline(always)]
    pub(crate) fn choices_first(&self) { if self.gr().running >= OUTA && !self.gr().whiches.is_empty() { self.settle_whiches_outside(); } }

    /// Looks at the choices until none moves: one may ask of another's.
    /// Whether one that something asks of has.
    pub(crate) fn settle_whiches(&self) -> bool {
        let (mut i, mut moved) = (0, 0);
        while let Some(&f) = self.gr().whiches.get(i) {
            i += 1;
            if self.settle_which(f) { moved = i; }
        }
        // The choice of one before it may ask of the last that moved.
        if moved > 1 { self.settle_whiches_again(i - moved + 1) }
        moved != 0
    }

    /// Goes round the choices until each has been looked at since the last
    /// one moved: `still` have. (Each round settles one more for good, but
    /// where they move each other for ever.)
    #[cold]
    #[inline(never)]
    fn settle_whiches_again(&self, mut still: usize) {
        let n = self.gr().whiches.len();
        for i in 0..n * n {
            if still >= n { break; }
            still = if self.settle_which(self.gr().whiches[i % n]) { 1 } else { still + 1 };
        }
    }

    fn settle_which(&self, f: u32) -> bool {
        let ops: *const dyn Ops<M, B> = self.gr().fams[f as usize].ops;
        // SAFETY: the family stands (`retire_family` takes it off the list).
        tasks::catch(|| unsafe { (*ops).settle(self, f) }).unwrap_or_else(|_| self.no_choice(f))
    }

    /// The choice of `which` family `f` panicked (or stopped at an async
    /// cell): that is for those who read it, not for whoever reads or
    /// flushes now. Its members are to run again, and meet it. Whether
    /// anything read one that was not to yet.
    #[cold]
    fn no_choice(&self, f: u32) -> bool {
        self.reset_frames();
        let mut told = false;
        for s in 0..self.gr().fams[f as usize].readers.len() as u32 {
            let g = self.g();
            let fam = &mut g.fams[f as usize];
            if fam.marks.get(DEAD, s) || fam.marks.get(DIRTY, s) { continue; }
            fam.marks.dirty(s);
            if fam.readers[s as usize] != NONE { g.work.push(id(f, s)); told = true; }
        }
        self.propagate();
        told
    }

    /// Marks the members `slots` of `f` (`Early`), taken off the list;
    /// whether anything reads one.
    #[cold]
    fn run_again(&self, f: u32, slots: &mut Vec<u32>) -> bool {
        let g = self.g();
        let mut told = false;
        for s in slots.drain(..) {
            let fam = &mut g.fams[f as usize];
            if fam.marks.get(DEAD, s) { continue; }
            fam.marks.dirty(s);
            if fam.readers[s as usize] != NONE { g.work.push(id(f, s)); told = true; }
        }
        self.propagate();
        told
    }

    #[inline(never)]
    fn check(&self, x: Id) {
        #[cfg(feature = "std")]
        if self.gr().running == PAR { if par::past(x) || par::pull(self, x) { return } par::wait_for(x) }
        self.check_in(x)
    }

    /// Refreshes cell `x` and records the read: the read path. Outside a
    /// rule (the same compare `record` makes) it is guarded: a panic in a
    /// rule it runs resets the graph's frames.
    #[inline(always)]
    fn fetch(&self, x: Id) {
        // One compare in a rule: `PAR` and `NONE` are the two largest ids.
        if self.gr().running >= OUTA { return self.fetch_outside(x); }
        self.refresh(x);
        self.record_in(x);
    }

    #[inline(always)]
    fn fetch_outside(&self, x: Id) {
        if !self.gr().whiches.is_empty() { self.settle_whiches_outside(); }
        // `PAR` (a thread of `settle`) or `OUTA` (outside rules, async
        // cells about: a cell under an open hold shows its last value).
        #[cfg(feature = "std")]
        if self.gr().running != NONE { return self.fetch_other(x); }
        self.outermost(|| self.refresh(x))
    }

    /// `fetch_outside` on a thread of `settle`, or outside rules with async
    /// cells about (a cell under an open hold shows its last value).
    #[cfg(feature = "std")]
    #[inline(never)]
    fn fetch_other(&self, x: Id) {
        if self.gr().running == PAR { self.refresh(x); return par::record(x); }
        // Holds that ended by neither a flush nor a poll (a scope's end).
        if !self.gr().tasks.lent.is_empty() && !self.holds_open() { self.unlend(); }
        if self.held_outside(x) { self.g().tasks.lent.entry(x).or_insert(false); return; }
        self.outermost(|| self.refresh(x))
    }

    /// Whether a read outside rules of cell `x` shows its last value (a
    /// hold is open over it, and it has one).
    #[cfg(feature = "std")]
    #[cold]
    #[inline(never)]
    pub(crate) fn held_outside(&self, x: Id) -> bool {
        let fam = &self.gr().fams[fam_of(x) as usize];
        let b = &fam.marks.blocks[(slot_of(x) >> 6) as usize];
        let bit = 1u64 << (slot_of(x) & 63);
        (b[DIRTY] | b[CHECK]) & bit != 0 && b[PRESENT] & bit != 0 && self.held(x)
    }

    /// What `running` is outside every rule: `OUTA` once async cells are
    /// about.
    #[inline]
    fn top(g: &Graph<M, B>) -> u64 {
        #[cfg(feature = "std")]
        if g.has_async { return OUTA; }
        let _ = g;
        NONE
    }

    /// What reads `x`, directly.
    pub(crate) fn readers_list(&self, x: Id) -> Vec<Id> {
        let g = self.gr();
        let fam = &g.fams[fam_of(x) as usize];
        if slot_of(x) as usize >= fam.readers.len() { return Vec::new(); }
        let w = fam.readers[slot_of(x) as usize];
        if w == NONE { return Vec::new(); }
        if w & OVER == 0 { return alloc::vec![w]; }
        let mut out = Vec::new();
        fam.readers_over[(w & !OVER) as usize].for_each(|reader| out.push(reader));
        out
    }

    /// `f`, from outside any rule: a panic in a rule unwinds through a
    /// guard that resets the graph's frames (`reset_frames`). Nothing on
    /// the path that returns: the guard is forgotten.
    #[inline(always)]
    fn outermost(&self, f: impl FnOnce()) {
        let guard = FrameGuard(self as *const Self);
        f();
        core::mem::forget(guard);
    }

    /// After a panic in a rule, caught outside every rule: no frame runs.
    /// (Each run took its own down as it unwound, `cycle::Running` or
    /// `unwound`: nothing is left computing.)
    #[cold]
    #[inline(never)]
    fn reset_frames(&self) {
        let g = self.g();
        g.running = Self::top(g);
        g.running_from = 0;
        g.reads.clear();
        g.checks.clear();
        g.untracking = NONE;
        g.kept.clear();
        g.frame = core::ptr::null();
        debug_assert!(g.fams.0.iter().all(|fam| fam.marks.blocks.iter().all(|b| b[COMPUTING] == 0)));
    }

    #[inline(always)]
    fn check_in(&self, x: Id) {
        let base = self.g().checks.len();
        self.g().checks.push((x, 0));
        if let Err(p) = self.tried(|| self.check_from(base)) { self.unchecked(base, p); }
    }

    /// Runs `f`, which brings what a rule read last time up to date, if it
    /// can. A cell that panics then is for the rule to meet, if it reads
    /// it still, where it may catch it. (A stop goes on.)
    #[inline(always)]
    fn tried(&self, f: impl FnOnce()) -> Result<(), tasks::Caught> {
        let reads = self.gr().reads.len();
        let Err(p) = tasks::catch(f) else { return Ok(()) };
        #[cfg(feature = "std")]
        if trace::is_stop(&p) { trace::rethrow(p) }
        self.g().reads.truncate(reads);
        Err(p)
    }

    /// A cell panicked as the sources of those checked from `base` on were
    /// looked at. They are to run, the first of them now: the others as it
    /// reads them, each of a deep chain once.
    #[cold]
    #[inline(never)]
    fn unchecked(&self, base: usize, panic: tasks::Caught) {
        let g = self.g();
        // It was the first of them that ran, and panicked.
        if g.checks.len() <= base { tasks::rethrow(panic) }
        drop(panic);
        let x = g.checks[base].0;
        for (n, _) in g.checks.drain(base..) {
            let (fam, s) = (&mut g.fams[fam_of(n) as usize], slot_of(n));
            // (One that ended is dirty and to be checked.)
            if fam.marks.get(DIRTY, s) { continue; }
            fam.marks.clear(CHECK, s);
            fam.marks.set(DIRTY, s);
            if matches!(fam.kind, Kind::Sum | Kind::MapFold) { fam.marks.set(GENERAL, s); }
        }
        self.run(x);
    }

    #[inline(always)]
    fn check_from(&self, base: usize) {
        while self.g().checks.len() > base {
            let g = self.g();
            let top = g.checks.len() - 1;
            let (n, i) = g.checks[top];
            let (f, s) = (fam_of(n), slot_of(n));
            if g.fams[f as usize].marks.get(DIRTY, s) || Self::catches(g, n) {
                g.checks.pop();
                self.run(n);
                continue;
            }
            let srcs = Self::sources_of(g, n);
            let Some(&src) = srcs.get(i as usize) else {
                let fam = &mut g.fams[f as usize];
                fam.marks.clear(CHECK, s);
                #[cfg(feature = "std")]
                if g.has_async { fam.marks.clear(tasks::suspended(fam.kind), s); }
                g.checks.pop();
                continue;
            };
            g.checks[top].1 = i + 1;
            let marks = &g.fams[fam_of(src) as usize].marks;
            if marks.get(DIRTY, slot_of(src)) {
                if marks.get(CHECK, slot_of(src)) {
                    // A source disposed: as if it changed. The slot runs
                    // again (and drops it, or panics reading it).
                    g.checks.pop();
                    self.run(n);
                    continue;
                }
                self.run(src);
            }
            else if marks.get(CHECK, slot_of(src)) { g.checks.push((src, 0)); }
        }
    }

    /// Runs derived (or effect) slot `x`'s rule.
    #[inline(never)]
    fn run(&self, x: Id) { stack::deep(|| self.run_rule::<false>(x)) }

    // The synchronous delivery loop knows the family kind. Share the
    // tracking and cleanup code while compiling out the fold machinery.
    #[inline(always)]
    fn run_rule<const EFFECT: bool>(&self, x: Id) {
        let (f, s) = (fam_of(x), slot_of(x));
        let g = self.g();
        #[cfg(feature = "std")]
        if g.running == PAR { if par::past(x) || par::pull(self, x) { return } par::wait_for(x) }
        #[cfg(feature = "std")]
        if !EFFECT && g.has_async && !g.tasks.lent.is_empty() && self.stays(x) { return; }
        if !EFFECT && g.looks != 0 && g.fams[f as usize].kind == Kind::Sum && g.fams[f as usize].marks.clear(LOOK, s) {
            g.looks -= 1;
            // One that panics as it is settled: the sink is to look again.
            let look = LookAgain(self, x);
            self.settle_sink(x);
            core::mem::forget(look);
        }
        let g = self.g();
        let fam = &mut g.fams[f as usize];
        let (b, bit) = fam.marks.block(s);
        if b[COMPUTING] & bit != 0 { self.cycle(x) }
        // Dirty while computing: a rule reading its own slot comes back here
        // (and stops), never to a value not yet made.
        // (One that catches cycles runs though it is only to be checked.)
        b[CHECK] &= !bit;
        b[DIRTY] |= bit;
        b[COMPUTING] |= bit;
        let had = b[PRESENT] & bit != 0;
        // Present from now (with the other marks, one write): a rule that
        // reads its own slot stops on `COMPUTING` first; an async cell left
        // with no answer clears it, a stop puts it back.
        b[PRESENT] |= bit;
        debug_assert!(!EFFECT || fam.kind == Kind::Effect);
        let kind = if EFFECT { Kind::Effect } else { fam.kind };
        let ops: *const dyn Ops<M, B> = fam.ops;
        if !g.tasks.probes.is_empty() { g.tasks.forget_probes(x); }
        let start = g.reads.len();
        let stirred = g.stirred;
        let frame = cycle::Frame { x, checked: g.checks.len() as u32, outer: g.frame };
        g.frame = &frame;
        let full = if kind == Kind::MapFold {
            // A suspended pull must rebuild its subscriptions on retry.
            let retry = b[GENERAL] & bit != 0;
            b[GENERAL] |= bit;
            retry
        } else if kind == Kind::Sum {
            let full = b[GENERAL] & bit != 0;
            b[GENERAL] &= !bit;
            full
        } else { false };
        let outer = (core::mem::replace(&mut g.running, x), core::mem::replace(&mut g.running_from, start));
        // Takes the run down if it unwinds.
        let run = cycle::Running { cx: self, frame: &frame, outer, start, had };
        // SAFETY: a family's column lives as long as the graph.
        let through = trace::Through::new(unsafe { &*ops }, if kind == Kind::Effect { "effect" } else { "rule" });
        #[cfg(feature = "std")]
        let changed = if !EFFECT && g.has_async {
            g.fams[f as usize].marks.clear(tasks::suspended(kind), s);
            // A first run while a hold is open: it reads committed answers
            // (no last value of its own to show while held).
            let first = !had && matches!(kind, Kind::Derived | Kind::Member) && self.holds_open();
            if first { self.g().tasks.first_runs += 1; }
            // A rule may stop (an async cell with no answer): its frame
            // comes down, it stays dirty, and the stop goes on.
            let r = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| unsafe { (*ops).run(self, s, locate(s), had, full) }));
            if first { self.g().tasks.first_runs -= 1; }
            match r {
                Ok(changed) => changed,
                Err(p) if tasks::stopped(&p) => { trace::caught(); core::mem::forget(run); self.unwound(x, outer, start, had, frame.outer, p) }
                Err(p) => trace::rethrow(p),
            }
        } else { unsafe { (*ops).run(self, s, locate(s), had, full) } };
        #[cfg(not(feature = "std"))]
        let changed = unsafe { (*ops).run(self, s, locate(s), had, full) };
        let (changed, retry, whole) = if kind == Kind::Sum && !self.gr().missed.is_empty() {
            self.refold(x, start, ops, changed)
        } else { (changed, false, false) };
        drop(through);
        core::mem::forget(run);
        let g = self.g();
        g.frame = frame.outer;
        (g.running, g.running_from) = outer;
        let fam = &mut g.fams[f as usize];
        let (b, bit) = fam.marks.block(s);
        b[COMPUTING] &= !bit;
        b[DIRTY] &= !bit;
        b[CHECK] &= !bit;
        #[cfg(feature = "audit")]
        if kind == Kind::Derived { b[WRITTEN] &= !bit; }
        // Reading a missed cell again can empty the list during the
        // run. In that case its GENERAL mark must still be cleared.
        let fold = !EFFECT && matches!(kind, Kind::Sum | Kind::MapFold);
        if fold && !retry { b[GENERAL] &= !bit; }
        if fold && had && !full && !whole {
            // A sink applying differences reads only the changed entries'
            // cells: what it read before stays read.
            if kind == Kind::MapFold { self.append_members(x, start) } else if self.gr().reads.len() != start {
                self.add_sources(x, start);
                self.trim_sources(x);
            }
        } else {
            self.reconcile(x, start);
            if fold { let g = self.g(); g.fams[f as usize].read_whole = Self::sources_of(g, x).len() as u32; }
        }
        if changed {
            if kind == Kind::Effect {
                #[cfg(feature = "diagnostics")]
                self.g().diagnostics.changed(x);
                self.g().fams[f as usize].marks.set(DELIVER, s);
            } else {
                self.changed(x);
                // (One that only asked whether it is pending has read it stale.)
                if kind == Kind::Async { let g = self.g(); g.stirred = g.stirred.wrapping_add(1); }
            }
        }
        if self.gr().stirred != stirred { self.resettle(x); }
    }

    /// As rule `x` ran, cells were marked stale by a read (`Graph::stirred`):
    /// if one it had read before is among them (or reads one), `x` ended clean
    /// over it. `x` is checked as after a write.
    #[cold]
    #[inline(never)]
    fn resettle(&self, x: Id) {
        let g = self.g();
        let stale = |&src: &Id| {
            let fam = &g.fams[fam_of(src) as usize];
            let (m, s) = (&fam.marks, slot_of(src));
            !matches!(fam.kind, Kind::Input | Kind::State | Kind::Keyed | Kind::Async) && m.get(DIRTY, s) != m.get(CHECK, s) && !m.get(COMPUTING, s)
        };
        if !Self::sources_of(g, x).iter().any(stale) { return; }
        g.fams[fam_of(x) as usize].marks.set(CHECK, slot_of(x));
        self.check_in(x);
    }

    /// Sink `x` reads more cells than when it last folded everything: some
    /// may be of entries gone since, which it would keep (and what it reads
    /// of them) for good. Past twice as many, and one for each entry, its
    /// next run folds everything and reads what it needs.
    fn trim_sources(&self, x: Id) {
        let g = self.g();
        let fam = &g.fams[fam_of(x) as usize];
        let entries = fam.uses.first().map_or(0, |&u| g.fams[u as usize].readers.len());
        if Self::sources_of(g, x).len() > 2 * fam.read_whole as usize + entries + 64 { g.fams[fam_of(x) as usize].marks.set(GENERAL, slot_of(x)); }
    }

    /// Sink `x` is about to run. Raised by its entries, it may read cells
    /// that are not up to date: it applies differences only while every
    /// cell it read stands as it was, so they are settled first (one that
    /// changed has it fold everything again). A family's member counts as
    /// changed: often an entry's own, it may have nothing to be computed
    /// from once that is gone. So does any cell where one may stop.
    fn settle_sink(&self, x: Id) {
        let (f, s) = (fam_of(x) as usize, slot_of(x));
        let mut i = 0;
        loop {
            let g = self.g();
            let marks = &g.fams[f].marks;
            if !marks.get(PRESENT, s) || marks.get(GENERAL, s) || marks.get(COMPUTING, s) { return; }
            let Some(&src) = Self::sources_of(g, x).get(i) else { return };
            i += 1;
            let from = &g.fams[fam_of(src) as usize];
            if matches!(from.kind, Kind::Input | Kind::State | Kind::Keyed) || !(from.marks.get(DIRTY, slot_of(src)) || from.marks.get(CHECK, slot_of(src))) { continue; }
            #[cfg(feature = "std")]
            let stops = g.has_async;
            #[cfg(not(feature = "std"))]
            let stops = false;
            // (Nor is one looked at here for a stage that catches cycles.)
            if !stops && !Self::catches(g, x) && from.kind != Kind::Member && self.tried(|| self.refresh(src)).is_ok() { continue; }
            // SAFETY: the family owns its live column.
            if !unsafe { (*g.fams[f].ops).cell_changed(src) } { self.g().fams[f].marks.set(GENERAL, s); }
        }
    }

    /// Sink `x`'s run brought a source up to date (a projection it reads
    /// by key) whose writes changed cells `x` had read and did not read
    /// again (`missed`): it folds every entry again, until none is missed;
    /// whether any run reported a change, whether to retry next time, and
    /// whether it folded everything (what it read is all it reads).
    #[cold]
    fn refold(&self, x: Id, start: usize, ops: *const dyn Ops<M, B>, mut changed: bool) -> (bool, bool, bool) {
        let mut whole = false;
        for _ in 0..REFOLD_LIMIT {
            let g = self.g();
            let n = g.missed.len();
            g.missed.retain(|m| m.0 != x);
            if g.missed.len() == n { break; }
            g.reads.truncate(start);
            whole = true;
            // SAFETY: as `run`'s call.
            changed |= unsafe { (*ops).run(self, slot_of(x), locate(slot_of(x)), true, true) };
        }
        let g = self.g();
        if g.missed.iter().any(|m| m.0 == x) {
            // Still missing cells: left to fold whole at its next run.
            g.missed.retain(|m| m.0 != x);
            return (changed, true, whole);
        }
        (changed, false, whole)
    }

    // ------------------------------------------------------------ effects

    /// Delivers the effects whose values changed.
    #[inline]
    pub fn flush(&mut self) {
        #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
        self.reload_at_boundary();
        #[cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]
        self.auto_boundary();
        // Pure pulls need no delivery frame. Scope retirement, a mailbox,
        // host hooks and choice families can all bring work to an empty round.
        let g = self.g.get_mut();
        #[cfg(feature = "std")]
        if g.inbox.is_some() { return self.flush_rounds(|_| ()); }
        if g.pending.is_empty() && !g.tasks.released && g.whiches.is_empty() && g.round_hook.is_none() && !g.sc.needs_burial() {
            g.round_now = 0;
            return;
        }
        self.flush_rounds(|_| ());
    }

    /// Delivers round after round until none is pending, `before` run ahead
    /// of each (`flush_in` computes on its threads there).
    fn flush_rounds(&mut self, before: impl Fn(&mut Self)) {
        self.g.get_mut().sc.flushing += 1;
        // A flush in an apply of another: that one's panic is not this one's.
        let failed = self.g.get_mut().failed.take();
        // A root effect may run during a child build. The apply must
        // register new work with the owner of the effect. Root is the
        // default here, child effects re-enter their scope on delivery.
        let outer = if B::SCOPED { core::mem::replace(&mut self.g.get_mut().sc.building, scope::ROOT) } else { 0 };
        let mut guard = FlushGuard(self as *const Self, outer, failed);
        #[cfg(feature = "std")]
        self.unlend();
        // An edit that panicked is as an effect that did: the first panic,
        // for the flush's end.
        #[cfg(feature = "std")]
        if let Some(payload) = self.receive_in_flush() { self.g.get_mut().failed = Some(Box::new(Failed { payload, pending: Vec::new() })); }
        // Effects deliver in creation order. Writes from an apply queue
        // work for the next round, even on the single-word fast path.
        for rounds in 0.. {
            // A bug in the program (effects that keep writing what they
            // read): a panic, the graph left sound.
            if rounds == self.g.get_mut().round_limit {
                if self.g.get_mut().round_defer {
                    // The effects wait for the next flush; the bindings
                    // deliver now, so what they show keeps up.
                    let g = self.g.get_mut();
                    let pending = core::mem::take(&mut g.pending);
                    let (effects, bindings): (Vec<u32>, Vec<u32>) = pending.into_iter().partition(|&f| g.fams[f as usize].made.0.first().is_some_and(|&m| m < LATE));
                    g.pending = bindings;
                    let deferred = DeferredEffects(self, effects);
                    deferred.0.deliver_round();
                    break
                }
                self.rounds_exceeded()
            }
            self.g.get_mut().round_now = rounds;
            before(self);
            if !self.deliver_round() && !self.deliver_released() { break; }
        }
        self.g.get_mut().round_now = 0;
        let failed = guard.2.take();
        core::mem::forget(guard);
        if B::SCOPED { self.g.get_mut().sc.building = outer; }
        self.flushed();
        let failed = core::mem::replace(&mut self.g.get_mut().failed, failed);
        if let Some(failed) = failed { self.fail(*failed); }
    }

    /// An effect panicked in the flush just ended: the others have been
    /// delivered. One whose compute panicked is pending still, for the next
    /// flush to try again. The flush panics as the first effect did.
    #[cold]
    #[inline(never)]
    fn fail(&mut self, failed: Failed) {
        let g = self.g.get_mut();
        for x in failed.pending { Self::pend_again(g, x); }
        #[cfg(feature = "std")]
        std::panic::resume_unwind(failed.payload);
    }

    /// Queues effect `x` for the next round, unless it ended.
    fn pend_again(g: &mut Graph<M, B>, x: Id) {
        let (f, s) = (fam_of(x), slot_of(x));
        let fam = &mut g.fams[f as usize];
        if fam.kind != Kind::Effect || s as usize >= fam.readers.len() || fam.marks.get(DEAD, s) { return; }
        fam.marks.pend(s);
        effect_bits::enqueue_family(&mut fam.queued, &mut g.pending, f);
    }

    /// Refresh an effect on the synchronous delivery path. Disposed
    /// effects are clean and have nothing left to deliver.
    #[inline(always)]
    fn refresh_effect(&self, x: Id) {
        let (f, s) = (fam_of(x), slot_of(x));
        let fam = &self.gr().fams[f as usize];
        if fam.marks.get(DIRTY, s) {
            self.run_rule::<true>(x);
        } else if fam.marks.get(CHECK, s) {
            // A sibling may already have pulled this effect's only source.
            // A changed source would have promoted us to DIRTY.
            if let &[source] = Self::sources_of(self.gr(), x) {
                let m = &self.gr().fams[fam_of(source) as usize].marks;
                // The only source is fresh or definitely dirty. Pull it
                // directly, then test the promotion, just as check_in does.
                // A checked or disposed source needs the general walk.
                if !m.get(CHECK, slot_of(source)) && !Self::catches(self.gr(), x) {
                    if m.get(DIRTY, slot_of(source)) { self.run(source); }
                    let marks = &mut self.g().fams[f as usize].marks;
                    if marks.get(DIRTY, s) { self.run_rule::<true>(x); }
                    else { marks.clear(CHECK, s); }
                    return;
                }
            }
            self.check(x);
        }
    }

    /// No effect is pending: the holds with nothing left in flight let go,
    /// and what waited on them is delivered; whether anything was.
    #[inline]
    pub(crate) fn deliver_released(&mut self) -> bool {
        while self.let_go() { if self.deliver_round() { return true; } }
        false
    }

    /// Delivers the effects pending now, in creation order; whether there
    /// were any.
    #[inline]
    fn deliver_round(&mut self) -> bool {
        // What the host brings up to date before a round (a UI's layout,
        // which rules then read as it is now): its writes join the round.
        if let Some(hook) = self.g.get_mut().round_hook { hook(self); }
        if !self.gr().whiches.is_empty() { self.settle_whiches(); }
        if self.gr().pending.is_empty() { return false; }
        self.deliver_pending();
        true
    }

    fn deliver_pending(&mut self) {
        let g = self.g.get_mut();
        // A single word is already sorted. Keep the snapshot on the
        // stack so callbacks can freely queue another round.
        if let &[f] = g.pending.as_slice() {
            let fam = &mut g.fams[f as usize];
            if !fam.reused && fam.marks.pending_blocks.len() == 1 {
                g.pending.clear();
                fam.queued = false;
                fam.fresh = false;
                let word = fam.marks.pending_blocks.pop().unwrap();
                let bits = Marks::take_pending(&mut fam.marks.blocks[word as usize]);
                let snapshot = [(bits, id(f, word))];
                self.deliver_snapshot(Delivery::Words(&snapshot));
                return;
            }
        }
        let mut round = core::mem::take(&mut g.round);
        round.clear();
        // One family without reused slots is already in creation
        // order. Keep its sparse pending words packed until delivery.
        let packed = g.pending.len() == 1 && !g.fams[g.pending[0] as usize].reused;
        while let Some(f) = g.pending.pop() {
            let fam = &mut g.fams[f as usize];
            fam.queued = false;
            fam.fresh = false;
            if packed {
                fam.marks.drain_words(|word, bits| round.push((bits, id(f, word))));
            } else {
                fam.marks.drain_pending(|s| round.push((fam.made[s as usize], id(f, s))));
            }
        }
        if !packed { round.sort_by_key(|e| e.0); }
        let delivery = if packed { Delivery::Words(&round) } else { Delivery::Ordered(&round) };
        self.deliver_snapshot(delivery);
        // Reuse small snapshots without retaining a large peak.
        if round.capacity() <= 1024 { self.g.get_mut().round = round; }
    }

    /// Delivers every effect of a round. One that panics stops no other:
    /// its panic is kept for the flush's end (`fail`).
    #[cfg(feature = "std")]
    fn deliver_snapshot(&mut self, delivery: Delivery<'_>) {
        self.g.get_mut().tasks.held_now = None;
        // One catch for the round, entered again past an effect that
        // panicked, `now`: the round's rest is then in a list.
        let now = core::cell::Cell::new(NONE);
        let mut rest: Option<alloc::vec::IntoIter<Id>> = None;
        loop {
            let ran = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| match &mut rest {
                None => delivery.visit(|x| { now.set(x); self.deliver_one(x); }),
                Some(rest) => for x in rest { now.set(x); self.deliver_one(x); },
            }));
            let Err(payload) = ran else { return };
            let x = now.get();
            if rest.is_none() {
                let mut after = Vec::new();
                let mut met = false;
                delivery.visit(|y| if met { after.push(y) } else { met = y == x });
                rest = Some(after.into_iter());
            }
            self.reset_frames();
            let g = self.g.get_mut();
            let failed = g.failed.get_or_insert_with(|| Box::new(Failed { payload, pending: Vec::new() }));
            // Its compute panicked: still to run (its apply: it has been
            // delivered this value; the clone of it: it has not).
            // Listed again if it fails in a later round: pending twice is
            // pending.
            let marks = &mut g.fams[fam_of(x) as usize].marks;
            let undelivered = core::mem::take(&mut g.undelivered);
            if undelivered { marks.set(DELIVER, slot_of(x)); }
            if (slot_of(x) >> 6) < marks.blocks.len() as u32 && (undelivered || marks.get(DIRTY, slot_of(x)) || marks.get(CHECK, slot_of(x))) { failed.pending.push(x); }
        }
    }

    /// Delivers every effect of a round. (A panic cannot be caught: those
    /// not visited wait for the next flush.)
    #[cfg(not(feature = "std"))]
    fn deliver_snapshot(&mut self, delivery: Delivery<'_>) { self.visit_snapshot(delivery, Self::deliver_one) }

    /// Round-limit cleanup invokes user rules too. If one unwinds, restore
    /// the whole snapshot, including the unvisited tail.
    fn visit_snapshot(&mut self, delivery: Delivery<'_>, mut visit: impl FnMut(&mut Self, Id)) {
        self.g.get_mut().tasks.held_now = None;
        let guard = Repend(self, delivery);
        delivery.visit(|x| visit(guard.0, x));
        core::mem::forget(guard);
    }

    #[inline]
    fn deliver_one(&mut self, x: Id) {
        let (f, s) = (fam_of(x), slot_of(x));
        if B::SCOPED && self.gr().fams[f as usize].kind == Kind::Retired { return; }
        // One disposed by an apply before it, this round, looks fresh
        // and has nothing to deliver.
        if self.holds_open() && !self.g.get_mut().tasks.drivers.contains(&x) && self.waits_held(x) {
            self.effect_waits(x, true);
            return;
        }
        if self.gr().tasks.held_now.is_some() { self.g.get_mut().tasks.held_now = None; }
        #[cfg(feature = "std")]
        if self.g.get_mut().has_async {
            // Its compute may stop (an async cell with no answer): it
            // waits, looked at again when an answer lands.
            if self.try_read(|cx| cx.refresh(x)).is_none() { self.effect_waits(x, false); return; }
        } else { self.refresh_effect(x); }
        #[cfg(not(feature = "std"))]
        self.refresh_effect(x);
        // Its run may have opened a hold, or be its first in one (nothing
        // told before what it reads): it waits like the others.
        if self.gr().fams[f as usize].marks.get(DELIVER, s) && self.holds_open() && !self.g.get_mut().tasks.drivers.contains(&x) && self.mixed(x) {
            self.effect_waits(x, true);
            return;
        }
        if self.g.get_mut().fams[f as usize].marks.clear(DELIVER, s) {
            let ops: *const dyn Ops<M, B> = self.g.get_mut().fams[f as usize].ops;
            let _through = trace::Through::new(unsafe { &*ops }, "effect");
            unsafe { (*ops).apply(self, s) };
        }
    }

    /// Whether effects (not bindings) are pending: a binding about to
    /// deliver waits for them.
    pub(crate) fn effects_pending(&self) -> bool {
        let g = self.gr();
        g.pending.iter().any(|&f| g.fams[f as usize].made.0.first().is_some_and(|&m| m < LATE))
    }

    /// Slot `x` (an effect's) delivers in a later round: pending again.
    pub(crate) fn repend(&mut self, x: Id) {
        let g = self.g.get_mut();
        let fam = &mut g.fams[fam_of(x) as usize];
        fam.marks.pend(slot_of(x));
        fam.marks.set(DELIVER, slot_of(x));
        effect_bits::enqueue_family(&mut fam.queued, &mut g.pending, fam_of(x));
    }

    /// Writes deliver nothing by themselves: effects wait for `flush` or a
    /// transaction's end.
    #[inline(always)]
    fn before_write(&mut self) {}

    #[inline(always)]
    fn after_write(&mut self) {}

    // A callback can unwind. Restore nesting without running user
    // effects during unwinding. Writes stay visible, so the next flush
    // delivers them even when the caller caught a nested panic.
    #[inline]
    fn without_delivery<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        struct Depth<'a, M: Mode, B: Brand>(&'a mut Cx<M, B>);
        impl<M: Mode, B: Brand> Drop for Depth<'_, M, B> {
            fn drop(&mut self) { self.0.g.get_mut().depth -= 1; }
        }
        self.g.get_mut().depth += 1;
        let guard = Depth(self);
        f(guard.0)
    }

    /// Group writes and deliver effects once when the outermost transaction ends.
    /// An ordinary closure reads its writes immediately and returns its own result.
    /// Use [`staged`] or [`try_staged`] to queue writes across awaits without
    /// borrowing this context. Only successful work publishes its queue.
    ///
    /// ```
    /// use craft_planes::{root, staged};
    /// root(|cx| {
    ///     let count = cx.input(0);
    ///     cx.transaction(|tx| tx.set(count, 1));
    ///     cx.transaction(staged(async move |mut tx| {
    ///         let delta = async { 2 }.await;
    ///         tx.update(count, move |n| *n += delta);
    ///     }));
    ///     assert_eq!(cx[count], 3);
    /// });
    /// ```
    pub fn transaction<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        self.before_write();
        let r = self.without_delivery(f);
        let g = self.g.get_mut();
        // Inside a flush (an effect's apply), the flush's next round
        // delivers what this made pending: no nested flush, so mounting
        // inside an effect cannot recurse.
        if g.depth == 0 && g.sc.flushing == 0 { self.flush(); }
        r
    }
}

// ---------------------------------------------------------------- whole

/// Dropped only while unwinding (forgotten otherwise): resets the frames of
/// the graph it points to (`Cx::reset_frames`).
struct FrameGuard<M: Mode, B: Brand>(*const Cx<M, B>);

impl<M: Mode, B: Brand> Drop for FrameGuard<M, B> {
    // SAFETY: made from a live `&Cx`, dropped within its borrow.
    fn drop(&mut self) { unsafe { (*self.0).reset_frames() } }
}

/// `flush`'s: the frames reset, and the flush ends (what failed in the one
/// it runs in is that one's again).
struct FlushGuard<M: Mode, B: Brand>(*const Cx<M, B>, u32, Option<Box<Failed>>);

impl<M: Mode, B: Brand> Drop for FlushGuard<M, B> {
    fn drop(&mut self) {
        // SAFETY: made from a live `&mut Cx`, dropped within its borrow.
        let cx = unsafe { &*self.0 };
        cx.reset_frames();
        let g = cx.g();
        if let Some(failed) = g.failed.take() { for x in failed.pending { Cx::pend_again(g, x); } }
        g.failed = self.2.take();
        let sc = &mut g.sc;
        if B::SCOPED { sc.building = self.1; }
        sc.flushing -= 1;
    }
}

/// What effects that panicked leave for the end of their flush: the first
/// one's panic, and those whose compute panicked, to try again.
struct Failed {
    #[cfg(feature = "std")]
    payload: Box<dyn core::any::Any + Send>,
    pending: Vec<Id>,
}

/// A snapshot of this round. Callbacks can enqueue work for the next one.
#[derive(Clone, Copy)]
enum Delivery<'a> {
    /// (mask, family and word index)
    Words(&'a [(u64, Id)]),
    /// (creation number, effect id)
    Ordered(&'a [(u64, Id)]),
}

impl Delivery<'_> {
    fn visit(self, mut visit: impl FnMut(Id)) {
        match self {
            Self::Words(words) => for &(bits, x) in words {
                visit_bits(slot_of(x), bits, |s| visit(id(fam_of(x), s)));
            },
            Self::Ordered(slots) => for &(_, x) in slots { visit(x); },
        }
    }
}

/// Temporarily hide deferred families from bindings. Their queued flags
/// stay set, so even if a hook or binding unwinds we must restore the
/// indices alongside any work queued during the final round.
struct DeferredEffects<'a, M: Mode, B: Brand>(&'a mut Cx<M, B>, Vec<u32>);

impl<M: Mode, B: Brand> Drop for DeferredEffects<'_, M, B> {
    fn drop(&mut self) {
        let g = self.0.g.get_mut();
        effect_bits::restore_families(&mut g.pending, &mut self.1);
        g.deferred = true;
    }
}

/// On a panic, queue the snapshot again. Already delivered slots are fresh.
struct Repend<'a, M: Mode, B: Brand>(&'a mut Cx<M, B>, Delivery<'a>);

impl<M: Mode, B: Brand> Drop for Repend<'_, M, B> {
    fn drop(&mut self) {
        let g = self.0.g.get_mut();
        self.1.visit(|x| {
            let fam = &mut g.fams[fam_of(x) as usize];
            fam.marks.pend(slot_of(x));
            effect_bits::enqueue_family(&mut fam.queued, &mut g.pending, fam_of(x));
        });
    }
}

/// `Fam::proxy` of a family not read whole. (A slot of the `Whole`
/// family, not an id: it fits the record's padding.)
const NO_PROXY: u32 = u32::MAX;

/// The proxies: a family read as a whole, each a cell. A proxy runs only
/// when raised to dirty: a member's value changed, a member was made, an
/// entry inserted, written or removed. So a run is a change; it brings the
/// other members up to date, so their changes are in it. A slot whose
/// family's place is freed goes to the next proxy.
struct WholeCol;

impl<M: Mode, B: Brand> Ops<M, B> for WholeCol {
    fn vals(&self) -> *const () { core::ptr::null() }
    fn run(&self, cx: &Cx<M, B>, s: u32, _: (usize, usize), _: bool, _: bool) -> bool {
        // Its members read again, each brought up to date (raised to
        // dirty by the first that changed, the rest may be raised still).
        let p = id(cx.gr().whole, s);
        let members = Cx::<M, B>::sources_of(cx.g(), p).to_vec();
        for m in members {
            // A member disposed (dirty and check): no longer read.
            let marks = &cx.gr().fams[fam_of(m) as usize].marks;
            if marks.get(DIRTY, slot_of(m)) && marks.get(CHECK, slot_of(m)) { continue; }
            cx.refresh(m);
            cx.record(m);
        }
        true
    }
}

// ---------------------------------------------------------------- inputs

// A scoped input may borrow a scope allocation. Its value goes at burial,
// leaving a hole until reuse. Persistent brands keep stale handles readable,
// so every slot of their column stays initialized until context teardown.
struct InputCol<T> { vals: UnsafeCell<Vec<MaybeUninit<T>>> }

impl<M: Mode, B: Brand, T> Ops<M, B> for InputCol<T> {
    fn vals(&self) -> *const () { &self.vals as *const _ as *const () }
    #[cfg(feature = "std")]
    fn value(&self) -> TypeId { type_key::<T>() }

    fn free(&self, s: u32, present: bool) {
        if B::DROPS && present {
            // SAFETY: retirement took PRESENT. Burial runs once, before
            // the slot can be reused and while its borrowed data is live.
            unsafe { (&mut *self.vals.get())[s as usize].assume_init_drop(); }
        }
    }

    fn release(&mut self, present: &Plane, _: &Plane) {
        if !core::mem::needs_drop::<T>() { return; }
        let vals = self.vals.get_mut();
        if B::DROPS {
            for (s, value) in vals.iter_mut().enumerate() {
                if present.contains(s as u32) {
                    // SAFETY: only initialized slots retain PRESENT.
                    unsafe { value.assume_init_drop(); }
                }
            }
        } else {
            // SAFETY: free kept every value initialized, even in dead slots.
            // Drop as a slice so unwinding also drops the remaining values.
            let all = core::ptr::slice_from_raw_parts_mut(vals.as_mut_ptr().cast::<T>(), vals.len());
            unsafe { core::ptr::drop_in_place(all); }
        }
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// A new input cell.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn input<T: Shares<M> + Outlives<B>>(&mut self, v: T) -> Input<T, B> { self.input_in(v) }

    /// `input`, its bounds checked by the caller.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub(crate) fn input_in<T>(&mut self, v: T) -> Input<T, B> {
        self.before_write();
        let f = self.fam_for(Kind::Input, type_key::<T>(), || {
            let col = Box::new(InputCol::<T> { vals: UnsafeCell::new(Vec::new()) });
            col
        });
        let fam = &mut self.g.get_mut().fams[f as usize];
        // SAFETY: the column is `InputCol<T>` (its family is `T`'s).
        let vals = unsafe { &mut *(*(fam.vals as *const UnsafeCell<Vec<MaybeUninit<T>>>)).get() };
        let s = match fam.free.pop() {
            Some(s) => {
                let slot = &mut vals[s as usize];
                if B::DROPS { slot.write(v); }
                // SAFETY: persistent slots still hold the previous value.
                else { unsafe { *slot.assume_init_mut() = v; } }
                fam.marks.revive(s);
                s
            }
            None => { vals.push(MaybeUninit::new(v)); fam.slot(); vals.len() as u32 - 1 }
        };
        if B::DROPS { fam.marks.set(PRESENT, s); }
        self.own(id(f, s));
        Input::at(id(f, s), self)
    }

    #[inline(always)]
    fn input_vals<T>(&self, x: Id) -> *mut Vec<MaybeUninit<T>> {
        let fam = &self.gr().fams[fam_of(x) as usize];
        if B::SCOPED && !fam.marks.get(PRESENT, slot_of(x)) { disposed(); }
        unsafe { (*(fam.vals as *const UnsafeCell<Vec<MaybeUninit<T>>>)).get() }
    }

    /// SAFETY: x identifies an input of type T in this context.
    #[inline(always)]
    unsafe fn input_ref<T>(&self, x: Id) -> &T {
        unsafe { (&*self.input_vals::<T>(x)).get_unchecked(slot_of(x) as usize).assume_init_ref() }
    }

    /// SAFETY: x identifies an input of type T in this context.
    #[inline(always)]
    unsafe fn input_mut<T>(&mut self, x: Id) -> &mut T {
        unsafe { (&mut *self.input_vals::<T>(x)).get_unchecked_mut(slot_of(x) as usize).assume_init_mut() }
    }
}

impl<M: Mode, B: Brand, H: Under<B>, T> Index<Input<T, H>> for Cx<M, B> {
    type Output = T;
    #[inline(always)]
    fn index(&self, h: Input<T, H>) -> &T {
        let x = h.of(self);
        self.record(x);
        unsafe { self.input_ref(x) }
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// Writes cell `h` (an input or a state cell): a change only if `v`
    /// differs from its value (an equal value marks nothing, and wakes
    /// nothing). `cx[h] = v` and in-place edits through `cx[h]` always
    /// count as a change: the value is handed out before it is written, so
    /// nothing is compared.
    #[inline]
    pub fn set<H: Settable<B>>(&mut self, h: H, v: H::Value) { h.set_in(self, v) }

    /// Runs `f` with its reads untracked: the running rule does not depend
    /// on what `f` reads (cells are brought up to date all the same), so a
    /// change to it does not run the rule again. A rule's body is a track
    /// block: [`track`](Self::track) inside `f` tracks again, at any depth.
    /// Any read works inside (cells, keys, collections, helpers), and what
    /// `f` returns may borrow (`cx.untrack(|cx| &cx[h])`). A read of an
    /// async cell with no answer still stops the rule. Outside a rule, `f`.
    ///
    /// The reads are cut when `f` ends, unwinding too: nothing is checked
    /// on the read path.
    pub fn untrack<'a, R>(&'a self, f: impl FnOnce(&'a Self) -> R) -> R {
        let running = self.gr().running;
        if outside(running) { return f(self); }
        #[cfg(feature = "std")]
        if running == PAR { return par::untrack(|| f(self)); }
        let g = self.g();
        let frame = g.running;
        let outer = core::mem::replace(&mut g.untracking, frame);
        if frame < crate::inspect::TRACE { g.fams[fam_of(frame) as usize].untracks = true; }
        struct Back<'c, M: Mode, B: Brand> { cx: &'c Cx<M, B>, outer: Id, frame: Id, len: usize, kept: usize }
        impl<M: Mode, B: Brand> Drop for Back<'_, M, B> {
            fn drop(&mut self) {
                let g = self.cx.g();
                g.untracking = self.outer;
                g.reads.truncate(self.len);
                // The outermost untrack block of the frame: its track
                // blocks' reads come back.
                if self.outer != self.frame {
                    while g.kept.len() > self.kept {
                        let x = g.kept.pop().unwrap();
                        let srcs = &g.reads[g.running_from..];
                        if !(srcs.len() <= SMALL && srcs.contains(&x)) { g.reads.push(x); }
                    }
                }
            }
        }
        let _back = Back { cx: self, outer, frame, len: g.reads.len(), kept: g.kept.len() };
        f(self)
    }

    /// Whether the running rule is in an [`untrack`](Self::untrack) block
    /// (and not in a `track` block inside): what it reads gets no reader.
    #[inline]
    fn untracked_now(&self) -> bool { let g = self.gr(); g.untracking != NONE && g.untracking == g.running }

    /// Runs `f` with its reads tracked: what a rule's body is, so this
    /// matters only inside an [`untrack`](Self::untrack) block, where it
    /// makes `f`'s reads dependencies again. Outside a rule, `f`.
    pub fn track<'a, R>(&'a self, f: impl FnOnce(&'a Self) -> R) -> R {
        let g = self.gr();
        #[cfg(feature = "std")]
        if g.running == PAR { return par::track(|| f(self)); }
        if outside(g.running) || g.untracking != g.running { return f(self); }
        let g = self.g();
        let outer = core::mem::replace(&mut g.untracking, NONE);
        struct Back<'c, M: Mode, B: Brand> { cx: &'c Cx<M, B>, outer: Id, start: usize }
        impl<M: Mode, B: Brand> Drop for Back<'_, M, B> {
            fn drop(&mut self) {
                let g = self.cx.g();
                g.untracking = self.outer;
                // Kept: the enclosing untrack block cuts them, then puts
                // them back.
                for i in self.start..g.reads.len() { let x = g.reads[i]; g.kept.push(x); }
            }
        }
        let _back = Back { cx: self, outer, start: g.reads.len() };
        f(self)
    }


    /// Cell `h`'s value, read tracked: `cx[h]` by name (what every read in a
    /// rule is, outside an untrack block).
    #[inline]
    pub fn tracked<H, T>(&self, h: H) -> &T where Self: Index<H, Output = T> { self.track(|cx| &cx[h]) }

    /// Cell `h`'s value, read untracked: `untrack(|cx| &cx[h])`.
    #[inline]
    pub fn untracked<H, T>(&self, h: H) -> &T where Self: Index<H, Output = T> { self.untrack(|cx| &cx[h]) }

    /// The running rule depends on `h` without reading it: when `h` changes,
    /// the rule runs again. A trigger (a reload counter), an async cell (no
    /// stop if it has not answered: the rule runs now, and again when it
    /// does), a whole collection (any insert, removal or change; no walk).
    /// Inside an untrack block, cut like any read. Outside a rule, nothing.
    #[inline]
    pub fn depend_on<H: Depend<B>>(&self, h: H) {
        if outside(self.gr().running) { return; }
        h.depend_in(self)
    }

    /// The running rule reads the whole of collection family `f` (a missing
    /// key, `iter`, `depend_on`): any change to it runs the rule again.
    /// The running rule reads family `f` as a whole: its proxy, made if
    /// need be, brought up to date and read (an ordinary cell from there:
    /// reconciled, untracked, recorded on `settle`'s threads as any).
    #[inline]
    fn read_whole(&self, f: u32) {
        let p = self.proxy_of(f);
        let p = if p == NONE { self.make_proxy(f) } else { p };
        self.fetch(p);
    }

    /// The running rule reads collection `f`'s members: its members cell,
    /// made if it has none.
    fn read_members(&self, f: u32) {
        let s = self.gr().fams[f as usize].members;
        let p = if s == NO_PROXY { self.make_members(f) } else { id(self.gr().whole, s) };
        self.fetch(p);
    }

    /// Collection `f`'s members cell, made: a slot of the `Whole` family
    /// that reads nothing (a projection's, its producer), raised by
    /// `members_changed`.
    #[cold]
    fn make_members(&self, f: u32) -> Id {
        #[cfg(feature = "std")]
        if self.gr().running == PAR { par::conflict() }
        let g = self.g();
        let w = g.whole;
        let s = Self::whole_slot(g);
        let p = id(w, s);
        g.fams[f as usize].members = s;
        if g.fams[f as usize].produced {
            let start = g.reads.len();
            g.reads.push(project::producer(f));
            self.reconcile(p, start);
        }
        p
    }

    /// An entry of collection `f` arrived or went: its members cell (if
    /// any) is raised.
    #[inline(always)]
    pub(crate) fn members_changed(&self, f: u32) {
        let s = self.gr().fams[f as usize].members;
        if s != NO_PROXY { self.raise_members(s) }
    }

    #[inline(never)]
    fn raise_members(&self, s: u32) {
        let g = self.g();
        let p = id(g.whole, s);
        if Self::raise(g, fam_of(p), slot_of(p), true) && g.fams[fam_of(p) as usize].readers[slot_of(p) as usize] != NONE { g.work.push(p); }
        self.propagate();
    }

    /// A slot of the `Whole` family, dirty: one whose family ended, or new.
    fn whole_slot(g: &mut Graph<M, B>) -> u32 {
        let fam = &mut g.fams[g.whole as usize];
        let s = match fam.free.pop() {
            Some(s) => s,
            None => { fam.slot(); fam.readers.len() as u32 - 1 }
        };
        fam.marks.set(DIRTY, s);
        s
    }

    /// Family `f`'s proxy, or `NONE`.
    #[inline]
    pub(crate) fn proxy_of(&self, f: u32) -> Id {
        let g = self.gr();
        let p = g.fams[f as usize].proxy;
        if p == NO_PROXY { NONE } else { id(g.whole, p) }
    }

    /// Family `f`'s proxy, made: a slot of the `Whole` family, reading
    /// every member of a family (a collection's proxy reads nothing: its
    /// writes raise it).
    #[cold]
    fn make_proxy(&self, f: u32) -> Id {
        #[cfg(feature = "std")]
        if self.gr().running == PAR { par::conflict() }
        let g = self.g();
        let w = g.whole;
        let s = Self::whole_slot(g);
        let p = id(w, s);
        let fam = &mut g.fams[f as usize];
        fam.proxy = s;
        fam.notify.push(p);
        if fam.kind != Kind::Keyed {
            let members = fam.readers.len() as u32;
            let start = g.reads.len();
            g.reads.extend((0..members).map(|m| id(f, m)));
            self.reconcile(p, start);
        } else if fam.produced {
            // A projection's: its producer (its run reads its sources again).
            let start = g.reads.len();
            g.reads.push(project::producer(f));
            self.reconcile(p, start);
        }
        p
    }

    /// Member `m` of family `f`, read whole, was made: computed, then seen
    /// by the family's proxy. One whose run does not finish is remembered:
    /// the read that computes it shows it.
    #[cold]
    fn see_member(&self, f: u32, m: Id) {
        if !self.gr().unseen.contains(&m) { self.g().unseen.push(m); }
        self.refresh(m);
        self.g().unseen.retain(|&x| x != m);
        self.member_made(f, m);
    }

    /// Member `m` of family `f` was made (and computed): its proxy reads it
    /// too, and runs now (the membership changed), so its readers are raised
    /// to dirty: one being checked (past the proxy, a source that was
    /// clean) runs again. A rule that read the proxy in its running frame
    /// (it, or a rule it reads, made the member) is not raised: it is
    /// subscribed when its run ends, or cleared then. The member is its own
    /// doing (a family is read whole only by `depend_on`, which has no
    /// value to be stale).
    #[cold]
    fn member_made(&self, f: u32, m: Id) {
        let p = self.proxy_of(f);
        let g = self.g();
        let start = g.reads.len();
        let old = Self::sources_of(g, p).to_vec();
        g.reads.extend_from_slice(&old);
        g.reads.push(m);
        g.stirred = g.stirred.wrapping_add(1);
        self.reconcile(p, start);
        self.family_changed(f);
        self.refresh(p);
    }

    /// Family `f`'s membership changed: its proxy (if any) is raised.
    pub(crate) fn family_changed(&self, f: u32) {
        let p = self.proxy_of(f);
        if p == NONE { return; }
        let g = self.g();
        if Self::raise(g, fam_of(p), slot_of(p), true) && g.fams[fam_of(p) as usize].readers[slot_of(p) as usize] != NONE { g.work.push(p); }
        self.propagate();
    }
}

/// What [`Cx::depend_on`] takes: a cell's, a collection's or a family's
/// handle.
pub trait Depend<B: Brand>: Copy {
    #[doc(hidden)]
    fn depend_in<M: Mode>(self, cx: &Cx<M, B>);
}

impl<B: Brand, H: Under<B>, T> Depend<B> for Input<T, H> {
    fn depend_in<M: Mode>(self, cx: &Cx<M, B>) { cx.record(self.of(cx)) }
}

impl<B: Brand, H: Under<B>, T> Depend<B> for State<T, H> {
    fn depend_in<M: Mode>(self, cx: &Cx<M, B>) { cx.record(self.of(cx)) }
}

impl<B: Brand, H: Under<B>, T> Depend<B> for Derived<T, H> {
    fn depend_in<M: Mode>(self, cx: &Cx<M, B>) {
        // Up to date first: a dependency on a dirty cell would miss its next
        // change (marking goes from clean to dirty).
        let x = self.of(cx);
        cx.refresh(x);
        cx.record(x)
    }
}

#[cfg(feature = "std")]
impl<B: Brand, H: Under<B>, T> Depend<B> for Async<T, H> {
    fn depend_in<M: Mode>(self, cx: &Cx<M, B>) {
        // Its future started if need be; no stop if it has no answer.
        let x = self.of(cx);
        let _ = cx.try_read(|cx| cx.refresh(x));
        cx.record(x)
    }
}

impl<B: Brand, H: Under<B>, K, V> Depend<B> for Keyed<K, V, H> {
    fn depend_in<M: Mode>(self, cx: &Cx<M, B>) { cx.read_whole(fam_of(self.of(cx))) }
}

/// A family, as a group: the rule runs again when a member's value changes
/// or a member is made (by another's read: one made in the rule's own run
/// finds it dirty already).
impl<B: Brand, H: Under<B>, K, V> Depend<B> for Family<K, V, H> {
    fn depend_in<M: Mode>(self, cx: &Cx<M, B>) { cx.read_whole(fam_of(self.of(cx))) }
}

impl<M: Mode, B: Brand, H: Under<B>, T> IndexMut<Input<T, H>> for Cx<M, B> {
    #[inline(always)]
    fn index_mut(&mut self, h: Input<T, H>) -> &mut T {
        h.of(self);
        self.before_write();
        self.changed(h.id);
        self.after_write();
        unsafe { self.input_mut(h.id) }
    }
}

// ---------------------------------------------------------------- state

struct StateCol<T> { packed: UnsafeCell<Packed<T>> }
impl<M: Mode, B: Brand, T> Ops<M, B> for StateCol<T> {
    fn vals(&self) -> *const () { &self.packed as *const _ as *const () }
    #[cfg(feature = "std")]
    fn value(&self) -> TypeId { type_key::<T>() }
    fn free(&self, s: u32, _: bool) {
        // SAFETY: only the graph touches the column, through `&mut Cx`.
        unsafe { (*self.packed.get()).reset(s) }
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// A new cell at `T`'s default, stored only once it differs.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn state<T: Default + PartialEq + Shares<M> + Outlives<B>>(&mut self) -> State<T, B> {
        self.before_write();
        let f = self.fam_for(Kind::State, type_key::<T>(), || {
            let col = Box::new(StateCol::<T> { packed: UnsafeCell::new(Packed { default: T::default(), blocks: Vec::new(), len: 0 }) });
            col
        });
        let fam = &mut self.g.get_mut().fams[f as usize];
        let packed = unsafe { &mut *(*(fam.vals as *const UnsafeCell<Packed<T>>)).get() };
        let s = match fam.free.pop() {
            Some(s) => { fam.marks.revive(s); s }
            None => { let s = packed.push(); fam.slot(); s }
        };
        self.own(id(f, s));
        State::at(id(f, s), self)
    }

}

/// A cell [`Cx::set`] writes, comparing first.
pub trait Settable<B: Brand>: Handle<B> {
    /// What it holds.
    type Value: PartialEq;
    #[doc(hidden)]
    fn set_in<M: Mode>(self, cx: &mut Cx<M, B>, v: Self::Value);
}

impl<B: Brand, H: Under<B>, T: PartialEq> Settable<B> for Input<T, H> {
    type Value = T;
    #[inline]
    fn set_in<M: Mode>(self, cx: &mut Cx<M, B>, v: T) {
        let x = self.of(cx);
        let slot = unsafe { cx.input_mut::<T>(x) };
        if *slot == v { return; }
        // Dropped once the change is told: a drop may panic.
        let _old = core::mem::replace(slot, v);
        cx.changed(x);
    }
}

impl<B: Brand, H: Under<B>, T: PartialEq> Settable<B> for State<T, H> {
    type Value = T;
    #[inline]
    fn set_in<M: Mode>(self, cx: &mut Cx<M, B>, v: T) {
        let x = self.of(cx);
        let fam = &cx.g.get_mut().fams[fam_of(x) as usize];
        if B::SCOPED && fam.marks.get(DEAD, slot_of(x)) { disposed(); }
        let packed = unsafe { &mut *(*(fam.vals as *const UnsafeCell<Packed<T>>)).get() };
        if let Some(_old) = packed.set(slot_of(x), v) { cx.changed(x); }
    }
}

impl<M: Mode, B: Brand, H: Under<B>, T: PartialEq> Index<State<T, H>> for Cx<M, B> {
    type Output = T;
    #[inline(always)]
    fn index(&self, h: State<T, H>) -> &T {
        h.of(self);
        let fam = &self.gr().fams[fam_of(h.id) as usize];
        if B::SCOPED && fam.marks.get(DEAD, slot_of(h.id)) { disposed(); }
        self.record(h.id);
        unsafe { (*(*(fam.vals as *const UnsafeCell<Packed<T>>)).get()).get(slot_of(h.id)) }
    }
}

// ---------------------------------------------------------------- derived

/// A derived family's column (FAMILIES.md step B): its key space `S`
/// (what a slot is besides its value), its values, its task `T` (how a
/// slot's value is computed). `derive`: `Slots` and `PerSlot` (each slot
/// its closure); `family`: `Keys` and `PerKey` (one closure given the
/// key). Monomorphized: each pair compiles to what it was apart. `repr(C)`,
/// space and values first: `at` reads a family's whatever its task
/// (`MemberCol`).
#[repr(C)]
struct DerivedCol<S, V, T> { space: S, vals: Chunks<MaybeUninit<V>>, task: T }

/// A family's column seen from `at`: its keys and values (the task left
/// out: the prefix of any `DerivedCol<Keys<K>, V, _>`).
type MemberCol<K, V> = DerivedCol<Keys<K>, V, ()>;

/// A key space.
trait Space {
    /// Its slots are made by keys, and go only with the family: emptied
    /// when it is.
    const KEYED: bool;
    /// Drops slot `s`'s key (the family goes).
    fn drop_slot(&self, _s: u32) {}
    /// Empties it (the family disposed whole).
    fn empty(&mut self) {}
    /// Slot `s`'s key, where it can be shown (a cycle's panic).
    fn describe<M: Mode, B: Brand>(&self, _cx: &Cx<M, B>, _s: u32) -> Option<alloc::string::String> { None }
    /// Slot `s` has something to compute from (a map's entry is there).
    #[inline(always)]
    fn present<M: Mode, B: Brand>(&self, _cx: &Cx<M, B>, _s: u32) -> bool { true }
}

/// Slots made one at a time (`derive`), nothing but their place.
struct Slots;
impl Space for Slots { const KEYED: bool = false; }

/// Slots made by keys: a sorted index and the keys in slot order.
#[repr(C)]
struct Keys<K> { index: UnsafeCell<Sorted<K>>, keys: Chunks<K> }
impl<K> Keys<K> {
    fn new() -> Self { Keys { index: UnsafeCell::new(Sorted::new()), keys: Chunks::new() } }
}
impl<K> Space for Keys<K> {
    const KEYED: bool = true;
    fn drop_slot(&self, s: u32) { unsafe { core::ptr::drop_in_place(self.keys.at(s)) } }
    // SAFETY: a slot asked of was pushed with its key.
    fn describe<M: Mode, B: Brand>(&self, _: &Cx<M, B>, s: u32) -> Option<alloc::string::String> { cycle::show(unsafe { &*self.keys.at(s) }) }
    fn empty(&mut self) {
        self.keys.empty();
        *self.index.get_mut() = Sorted::new();
    }
}

/// Slots over a collection's (`cx.map`): slot `s` is entry `s`, its key
/// and value the task's input. `fam`: the map's own family.
/// `P`: the collection is a projection's (a cell writes it): a member
/// reads its producer first (an edge: checked through it), so it never
/// runs over entries the producer has yet to write. A constant: a plain
/// collection's maps test nothing.
#[repr(C)]
struct Over<K, V, const P: bool = false> { src: u32, fam: u32, _kv: PhantomData<fn() -> (K, V)> }
impl<K, V, const P: bool> Space for Over<K, V, P> {
    const KEYED: bool = false;
    fn describe<M: Mode, B: Brand>(&self, cx: &Cx<M, B>, s: u32) -> Option<alloc::string::String> { cycle::show(cx.keyed_ref::<K, ()>(self.src).keys.get(s as usize)?) }
    #[inline(always)]
    fn present<M: Mode, B: Brand>(&self, cx: &Cx<M, B>, s: u32) -> bool {
        if P { cx.fetch(project::producer(self.src)) }
        // No such slot: the map ended, then its collection (a map in place
        // has a member only for its slots).
        let blocks = &cx.gr().fams[self.src as usize].marks.blocks;
        blocks.get((s >> 6) as usize).is_some_and(|b| b[PRESENT] >> (s & 63) & 1 != 0)
    }
}

/// How a family over key space `S` computes a slot's value.
trait Work<M: Mode, B: Brand, S, V> {
    /// Slot `s`'s value (at `at`).
    fn call(&self, cx: &Cx<M, B>, space: &S, s: u32, at: (usize, usize)) -> V;
    /// Drops slot `s`'s part of the task (it is freed, or the family goes).
    fn drop_slot(&self, _s: u32) {}
    /// Family `f`'s settle ([`Ops::settle`]).
    fn settle(&self, _cx: &Cx<M, B>, _f: u32, _space: &S) -> bool { false }
    /// The rule's type, when the task hides it (`Ops::site`).
    fn site(&self) -> Option<&'static str> { None }
}

/// A `which` family's task: a key's member is whether the choice is that
/// key. Members read the choice without depending on it (a new choice
/// would otherwise run every member, a check per row); `settle` marks the
/// members of the key the choice left and the key it took.
struct WhichTask<K> { source: Id, last: UnsafeCell<K>, early: Early }

/// The members (slots) that ran since the choice moved and before settle
/// looked: they answered by a choice that may be on its way still (it asks
/// another that is), and that settle, which compares the last with the
/// next, would not know of. They run again.
#[derive(Default)]
struct Early(UnsafeCell<Vec<u32>>);

impl Early {
    /// Member `s` runs.
    #[cold]
    fn note<M: Mode, B: Brand>(&self, _cx: &Cx<M, B>, s: u32) {
        // (On a thread of `settle`: the rule runs alone, after.)
        #[cfg(feature = "std")]
        if _cx.gr().running == PAR { par::conflict() }
        // SAFETY: on the graph's thread; no borrow of it is held.
        unsafe { (*self.0.get()).push(s) }
    }

    /// Marks them, of family `f`; whether anything reads one.
    #[inline(always)]
    fn again<M: Mode, B: Brand>(&self, cx: &Cx<M, B>, f: u32) -> bool {
        // SAFETY: as in `note`.
        let slots = unsafe { &mut *self.0.get() };
        !slots.is_empty() && cx.run_again(f, slots)
    }
}
impl<M: Mode, B: Brand, K: PartialEq + Ord + Clone> Work<M, B, Keys<K>, bool> for WhichTask<K> {
    #[inline(always)]
    fn call(&self, cx: &Cx<M, B>, space: &Keys<K>, s: u32, at: (usize, usize)) -> bool {
        cx.refresh(self.source);
        let now = cx.derived_value::<K>(self.source);
        // SAFETY: only settle writes `last`, and it runs no member.
        if *now != *unsafe { &*self.last.get() } { self.early.note(cx, s) }
        // SAFETY: the slot was pushed with its key (at `at`).
        now == unsafe { &*space.keys.at_in(at) }
    }
    fn settle(&self, cx: &Cx<M, B>, f: u32, space: &Keys<K>) -> bool {
        cx.refresh(self.source);
        let mut told = self.early.again(cx, f);
        let now = cx.derived_value::<K>(self.source);
        // SAFETY: only settle writes `last`, never reentrantly.
        let last = unsafe { &mut *self.last.get() };
        if *now == *last { return told; }
        // SAFETY: the index is not borrowed across these lookups.
        let index = unsafe { &*space.index.get() };
        // The user's code (comparisons, a clone) before the choice is noted:
        // it may panic, and the next settle looks again.
        let moved = [index.get(last), index.get(now)];
        let _old = core::mem::replace(last, now.clone());
        for s in moved.into_iter().flatten() {
            let fam = &mut cx.g().fams[f as usize];
            if fam.marks.get(DEAD, s) { continue; }
            // Dirty, its readers checked through it (as a source that may
            // have changed): they run only if its answer did.
            fam.marks.dirty(s);
            if fam.readers[s as usize] != NONE { cx.g().work.push(id(f, s)); cx.propagate(); told = true; }
        }
        told
    }
}

/// A family's rules, one per slot (each with what is around it), behind one vtable: the column's code
/// is the value type's, shared by every rule of that type, and a rule's
/// own code is its call and its drop.
trait SlotRules<M: Mode, B: Brand, V> {
    /// The rule at `at`, run.
    fn call(&self, cx: &Cx<M, B>, at: (usize, usize)) -> V;
    /// Drops slot `s`'s rule.
    fn drop_slot(&self, s: u32);
    /// The rule's type (`Ops::site`).
    fn site(&self) -> &'static str;
}
impl<M: Mode, B: Brand, V, F: Fn(&Cx<M, B>) -> V> SlotRules<M, B, V> for Chunks<(F, B::Around)> {
    fn call(&self, cx: &Cx<M, B>, at: (usize, usize)) -> V {
        // SAFETY: the slot was pushed (at `at`).
        let (f, around) = unsafe { &*self.at_in(at) };
        B::rule(around, cx, || hot::call(|| f(cx)))
    }
    fn drop_slot(&self, s: u32) { unsafe { core::ptr::drop_in_place(self.at(s)) } }
    fn site(&self) -> &'static str { site_name::<F>() }
}

/// Each slot its own closure, of the family's one type (`derive`'s).
struct PerSlot<'a, M: Mode, B: Brand, V>(Box<dyn SlotRules<M, B, V> + 'a>);
impl<'a, M: Mode, B: Brand, V> PerSlot<'a, M, B, V> {
    fn new<F: Fn(&Cx<M, B>) -> V + 'a>() -> Self { PerSlot(Box::new(Chunks::<(F, B::Around)>::new())) }
    /// The rules, as their type.
    ///
    /// # Safety
    /// `F` is the type the family was made with (`new`).
    unsafe fn rules<F>(&self) -> &Chunks<(F, B::Around)> { unsafe { &*(&*self.0 as *const dyn SlotRules<M, B, V> as *const Chunks<(F, B::Around)>) } }
}
impl<M: Mode, B: Brand, V> Work<M, B, Slots, V> for PerSlot<'_, M, B, V> {
    #[inline(always)]
    fn call(&self, cx: &Cx<M, B>, _: &Slots, _: u32, at: (usize, usize)) -> V { self.0.call(cx, at) }
    fn drop_slot(&self, s: u32) { self.0.drop_slot(s) }
    fn site(&self) -> Option<&'static str> { Some(self.0.site()) }
}

/// One closure, given the slot's key (and what is around it, `A`).
struct PerKey<F, A>(F, A);
impl<M: Mode, B: Brand, K, V, F: Fn(&Cx<M, B>, &K) -> V> Work<M, B, Keys<K>, V> for PerKey<F, B::Around> {
    #[inline(always)]
    fn call(&self, cx: &Cx<M, B>, space: &Keys<K>, _: u32, at: (usize, usize)) -> V {
        // SAFETY: the slot was pushed with its key (at `at`).
        B::rule(&self.1, cx, || hot::call(|| (self.0)(cx, unsafe { &*space.keys.at_in(at) })))
    }
    fn site(&self) -> Option<&'static str> { Some(site_name::<F>()) }
}

/// The same, given the family's own handle too (`recursive_family`).
struct PerKeyOf<F, H, A> { rule: F, around: A, this: core::cell::Cell<Option<H>> }
impl<M: Mode, B: Brand, K, V, F: Fn(&Cx<M, B>, Family<K, V, B>, &K) -> V> Work<M, B, Keys<K>, V> for PerKeyOf<F, Family<K, V, B>, B::Around> {
    #[inline(always)]
    fn call(&self, cx: &Cx<M, B>, space: &Keys<K>, _: u32, at: (usize, usize)) -> V {
        let this = self.this.get().expect("set as the family is made");
        // SAFETY: the slot was pushed with its key (at `at`).
        B::rule(&self.around, cx, || hot::call(|| (self.rule)(cx, this, unsafe { &*space.keys.at_in(at) })))
    }
    fn site(&self) -> Option<&'static str> { Some(site_name::<F>()) }
}

/// One closure, given the source entry's key and value.
struct PerEntry<F, A>(F, A);
impl<M: Mode, B: Brand, K, V, W, F: Fn(&Cx<M, B>, &K, &V) -> W, const P: bool> Work<M, B, Over<K, V, P>, W> for PerEntry<F, B::Around> {
    #[inline(always)]
    fn call(&self, cx: &Cx<M, B>, space: &Over<K, V, P>, s: u32, _: (usize, usize)) -> W {
        let d = cx.keyed_ref::<K, V>(space.src);
        // SAFETY: entry `s` is present (`Over::present`, asked first).
        let (k, v) = (&d.keys[s as usize], unsafe { d.vals[s as usize].assume_init_ref() });
        // (The call holds these two, not `d`: a rule that asks for a missing
        // key of its own collection writes to that.)
        B::rule(&self.1, cx, || hot::call(|| (self.0)(cx, k, v)))
    }
    fn site(&self) -> Option<&'static str> { Some(site_name::<F>()) }
}

/// A map over a map: member `s` reads the source map's member `s` (an
/// ordinary edge, as any read) and gives `f` of its key and value.
struct PerMapped<F, W0, A> { f: F, around: A, from: u32, _w: PhantomData<fn() -> W0> }
impl<M: Mode, B: Brand, K, W0, W, F: Fn(&Cx<M, B>, &K, &W0) -> W, const P: bool> Work<M, B, Over<K, (), P>, W> for PerMapped<F, W0, B::Around> {
    #[inline(always)]
    fn call(&self, cx: &Cx<M, B>, space: &Over<K, (), P>, s: u32, _: (usize, usize)) -> W {
        let x = cx.map_member::<W0>(self.from, s);
        cx.fetch(x);
        let d = cx.keyed_ref::<K, ()>(space.src);
        let (k, v) = (&d.keys[s as usize], cx.mapped_value::<W0>(x));
        B::rule(&self.around, cx, || hot::call(|| (self.f)(cx, k, v)))
    }
    fn site(&self) -> Option<&'static str> { Some(site_name::<F>()) }
}

impl<S: Space, V, T> DerivedCol<S, V, T> {
    /// A map's member of an entry gone: no value (its old one dropped), a
    /// change if it had one. So an entry that comes back is a change again
    /// (a fold over the map sees it), whatever its value.
    #[cold]
    fn absent<M: Mode, B: Brand>(&self, cx: &Cx<M, B>, s: u32, at: (usize, usize), had: bool) -> bool where S: MapSpace {
        // On `settle`'s threads, the slots run are marked present after the
        // block (a thread touches no marks): this one runs on the graph's.
        #[cfg(feature = "std")]
        if cx.gr().running == PAR { par::conflict() }
        // `run` marked it present.
        cx.g().fams[self.space.fam() as usize].marks.clear(PRESENT, s);
        // SAFETY: it held a value when `had`.
        if had { unsafe { (*self.vals.at_in(at)).assume_init_drop() } }
        had
    }
}

/// The family a key space's slots are in, for one whose slots may have
/// nothing to compute from (a map's; the others never ask).
trait MapSpace { fn fam(&self) -> u32 { unreachable!() } }
impl MapSpace for Slots {}
impl<K> MapSpace for Keys<K> {}
impl<K, V, const P: bool> MapSpace for Over<K, V, P> { fn fam(&self) -> u32 { self.fam } }

impl<M: Mode, B: Brand, S: Space + MapSpace, V: PartialEq, T: Work<M, B, S, V>> Ops<M, B> for DerivedCol<S, V, T> {
    #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
    fn reloadable(&self) -> bool { true }
    fn vals(&self) -> *const () { &self.vals as *const _ as *const () }
    fn site(&self) -> &'static str { self.task.site().unwrap_or_else(site_name::<Self>) }
    fn settle(&self, cx: &Cx<M, B>, f: u32) -> bool { self.task.settle(cx, f, &self.space) }
    fn describe(&self, cx: &Cx<M, B>, s: u32) -> Option<alloc::string::String> { self.space.describe(cx, s) }
    #[cfg(feature = "std")]
    fn value(&self) -> TypeId { type_key::<V>() }
    #[inline]
    fn run(&self, cx: &Cx<M, B>, s: u32, at: (usize, usize), had: bool, _: bool) -> bool {
        // A map's member of an entry gone: a change (its readers see the
        // entry missing), its value as it was (none if it had none).
        if !self.space.present(cx, s) { return self.absent(cx, s, at, had) }
        let v = self.task.call(cx, &self.space, s, at);
        #[cfg(feature = "std")]
        if cx.gr().running == PAR { par::returned() }
        // SAFETY: slot `s` was pushed (at `at`); its value is initialized
        // when `had`.
        keep(cx, unsafe { &mut *self.vals.at_in(at) }, v, had)
    }
    #[cfg(feature = "audit")]
    fn audit(&self, cx: &Cx<M, B>, s: u32, at: (usize, usize)) -> bool {
        if !self.space.present(cx, s) { return false }
        let v = self.task.call(cx, &self.space, s, at);
        // SAFETY: a clean present slot holds its value.
        unsafe { (*self.vals.at_in(at)).assume_init_ref() != &v }
    }
    fn release(&mut self, present: &Plane, dead: &Plane) {
        // A keyed slot holds its key until the family goes; a slot's rule
        // goes when it is freed (`dead`). No slots from now: a destructor
        // that panics leaves the rest undropped, none to drop again.
        let slots = self.vals.len.get();
        if S::KEYED { self.space.empty(); }
        self.vals.empty();
        for s in 0..slots {
            if present.contains(s) { unsafe { (*self.vals.at(s)).assume_init_drop() } }
            self.space.drop_slot(s);
            if !dead.contains(s) { self.task.drop_slot(s) }
        }
    }
    fn free(&self, s: u32, present: bool) {
        // SAFETY: slot `s` holds its rule (and its value when `present`);
        // nothing runs it now.
        if present { unsafe { (*self.vals.at(s)).assume_init_drop() } }
        self.task.drop_slot(s);
    }
    fn clear(&mut self, present: &Plane, dead: &Plane) {
        <Self as Ops<M, B>>::release(self, present, dead);
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// A value computed by `f` from the cells it reads, when read. If `f`
    /// returns a future (`|cx| { let id = cx[x]; async move { … } }`), the
    /// cell is async ([`Async`], `std` feature): its value is the future's
    /// answer. Which it is, the compiler decides ([`Value`]): a rule
    /// returning a value is today's derived cell, with no poll and no check.
    #[cfg_attr(any(feature = "diagnostics", all(feature = "hot-reload", debug_assertions, not(target_family = "wasm"))), track_caller)]
    pub fn derive<Mk, R: Value<Mk>, F: Fn(&Cx<M, B>) -> R + Holds<M> + Outlives<B>>(&mut self, f: F) -> R::Cell<B> where R::Out: Shares<M> + Outlives<B>, R: Holds<M> + Outlives<B> {
        R::derive_in(self, f)
    }

    /// A derived cell (`derive` of a rule returning a value).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    fn derive_now<T: PartialEq + Shares<M> + Outlives<B>, F: Fn(&Cx<M, B>) -> T + Holds<M> + Outlives<B>>(&mut self, f: F) -> Derived<T, B> { self.derive_in(f) }

    /// `derive` of a rule returning a value, its bounds checked by the
    /// caller.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub(crate) fn derive_in<T: PartialEq, F: Fn(&Cx<M, B>) -> T>(&mut self, f: F) -> Derived<T, B> {
        self.before_write();
        let fam_id = self.fam_for(Kind::Derived, type_key::<F>(), || {
            Box::new(DerivedCol::<Slots, T, PerSlot<M, B, T>> { space: Slots, vals: Chunks::new(), task: PerSlot::new::<F>() })
        });
        let fam = &self.g.get_mut().fams[fam_id as usize];
        // SAFETY: the family's column is `DerivedCol<Slots, T, PerSlot<M,
        // B, T>>` of rules `F` (its key is `F`'s type, which determines `T`).
        let col = unsafe { &*(fam.ops as *const dyn Ops<M, B> as *const DerivedCol<Slots, T, PerSlot<M, B, T>>) };
        let rules = unsafe { col.task.rules::<F>() };
        let s = match self.reuse_slot(fam_id) {
            Some(s) => { rules.put(s, (f, Around::here())); s }
            None => { let s = rules.push((f, Around::here())); col.vals.push(MaybeUninit::uninit()); self.new_slot(fam_id); s }
        };
        Derived::at(self.derived_made(fam_id, s), self)
    }

    #[inline(always)]
    fn derived_value<T>(&self, x: Id) -> &T {
        // SAFETY: `x` has a value, a `T`.
        unsafe { &*self.derived_place::<T>(x) }
    }

    /// Where computed cell `x`'s value is.
    #[inline(always)]
    fn derived_place<T>(&self, x: Id) -> *mut T {
        let fam = &self.gr().fams[fam_of(x) as usize];
        unsafe { (*(fam.vals as *const Chunks<MaybeUninit<T>>)).at(slot_of(x)) as *mut T }
    }
}

impl<M: Mode, B: Brand, H: Under<B>, T> Index<Derived<T, H>> for Cx<M, B> {
    type Output = T;
    #[inline(always)]
    fn index(&self, h: Derived<T, H>) -> &T {
        h.of(self);
        self.fetch(h.id);
        self.derived_value(h.id)
    }
}

// ---------------------------------------------------------------- in place, writable, which

/// `derive_in_place`'s column: values, and each slot's closure, first
/// value and what is around it.
struct InPlace<F, V, A> { vals: Chunks<MaybeUninit<V>>, task: Chunks<(F, V, A)> }

impl<M: Mode, B: Brand, V: Clone, F: Fn(&Cx<M, B>, &mut V) -> bool> Ops<M, B> for InPlace<F, V, B::Around> {
    #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
    fn reloadable(&self) -> bool { true }
    fn vals(&self) -> *const () { &self.vals as *const _ as *const () }
    #[cfg(feature = "std")]
    fn value(&self) -> TypeId { type_key::<V>() }
    #[inline]
    fn run(&self, cx: &Cx<M, B>, _: u32, at: (usize, usize), had: bool, _: bool) -> bool {
        // Its value is edited as the rule runs: one that stopped midway on a
        // thread of `settle` would edit it again when run alone. Alone from
        // the start.
        #[cfg(feature = "std")]
        if cx.gr().running == PAR { par::conflict() }
        // SAFETY: slot `s` was pushed (at `at`) with its rule and first
        // value; its value is initialized when `had`.
        let (f, init, around) = unsafe { &*self.task.at_in(at) };
        let slot = unsafe { &mut *self.vals.at_in(at) };
        if had { return B::rule(around, cx, || hot::call(|| f(cx, unsafe { slot.assume_init_mut() }))); }
        // The first run (or one after a panic left it without a value)
        // starts from the first value. One that does not return (a panic,
        // an async cell with no answer) leaves no value: it goes.
        struct First<'a, V>(&'a mut MaybeUninit<V>);
        impl<V> Drop for First<'_, V> {
            // SAFETY: written just before it is made.
            fn drop(&mut self) { unsafe { self.0.assume_init_drop() } }
        }
        slot.write(init.clone());
        let first = First(slot);
        B::rule(around, cx, || hot::call(|| f(cx, unsafe { first.0.assume_init_mut() })));
        core::mem::forget(first);
        true
    }
    fn release(&mut self, present: &Plane, dead: &Plane) {
        for s in 0..self.vals.len.get() {
            if present.contains(s) { unsafe { (*self.vals.at(s)).assume_init_drop() } }
            if !dead.contains(s) { unsafe { core::ptr::drop_in_place(self.task.at(s)) } }
        }
    }
    fn free(&self, s: u32, present: bool) {
        if present { unsafe { (*self.vals.at(s)).assume_init_drop() } }
        unsafe { core::ptr::drop_in_place(self.task.at(s)) }
    }
}

/// `which`: the key a cell chooses, and per key whether it is the one.
pub struct Which<K, B: Brand = Dynamic, Stamp = <B as Brand>::Stamp> { source: Derived<K, B, Stamp>, is: Family<K, bool, B, Stamp> }
impl<K, B: Brand> Clone for Which<K, B> { fn clone(&self) -> Self { *self } }
impl<K, B: Brand> Copy for Which<K, B> {}

impl<K: Ord + Clone + PartialEq, B: Brand> Which<K, B> {
    /// Whether `key` is the one chosen: a rule asking runs again only when
    /// the answer for `key` changes (a new choice runs the rules of the
    /// key it left and the key it took).
    /// Outside rules, the source read: no member made.
    pub fn is<M: Mode, C: Brand>(self, cx: &Cx<M, C>, key: &K) -> bool where B: Under<C> {
        if outside(cx.gr().running) || cx.untracked_now() { return cx[self.source] == *key; }
        *cx.at(self.is, key)
    }
    /// The key chosen (a read of the source cell).
    pub fn get<M: Mode, C: Brand>(self, cx: &Cx<M, C>) -> &K where B: Under<C> { &cx[self.source] }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// A derived cell whose rule edits its value in place, starting from
    /// `init`, and returns whether it changed: a reader runs again only
    /// then. For a value worth keeping between runs (a buffer rewritten, a
    /// list updated where it differs) instead of built anew and compared.
    #[cfg_attr(any(feature = "diagnostics", all(feature = "hot-reload", debug_assertions, not(target_family = "wasm"))), track_caller)]
    pub fn derive_in_place<T: Clone + Shares<M> + Outlives<B>, F: Fn(&Cx<M, B>, &mut T) -> bool + Holds<M> + Outlives<B>>(&mut self, init: T, f: F) -> Derived<T, B> {
        self.before_write();
        let fam_id = self.fam_for(Kind::Derived, type_key::<InPlace<F, T, B::Around>>(), || {
            let col = Box::new(InPlace::<F, T, B::Around> { vals: Chunks::new(), task: Chunks::new() });
            col
        });
        let fam = &mut self.g.get_mut().fams[fam_id as usize];
        // SAFETY: the family's column is `InPlace<F, T>` (its key is that
        // type).
        let col = unsafe { &*(fam.ops as *const dyn Ops<M, B> as *const InPlace<F, T, B::Around>) };
        let s = match fam.free.pop() {
            Some(s) => { col.task.put(s, (f, init, Around::here())); fam.marks.revive(s); s }
            None => { let s = col.task.push((f, init, Around::here())); col.vals.push(MaybeUninit::uninit()); fam.slot(); s }
        };
        fam.marks.set(DIRTY, s);
        let x = id(fam_id, s);
        self.own(x);
        #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
        self.g.get_mut().code_sites.insert(core::panic::Location::caller(), x);
        Derived::at(x, self)
    }

    /// A derived cell that may also be written (`cx[w] = v`, `cx.set`): the
    /// write holds until a cell `f` read changes, which computes it again.
    /// A draft of a source (an edited name, reset when the source changes).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn writable<T: PartialEq + Shares<M> + Outlives<B>, F: Fn(&Cx<M, B>) -> T + Holds<M> + Outlives<B>>(&mut self, f: F) -> Writable<T, B> {
        let d = self.derive_in(f);
        Writable::at(d.id, self)
    }

    /// The key `source` chooses, asked per key ([`Which::is`]): a list's
    /// rows ask whether they are the selected one, and a new choice runs
    /// two rows, not all.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn which<K: Ord + Clone + Shares<M> + Outlives<B>, F: Fn(&Cx<M, B>) -> K + Holds<M> + Outlives<B>>(&mut self, source: F) -> Which<K, B> {
        let source = self.derive_now(source);
        // The same as `family`, unbounded: a handle is `Send`, `Sync`, and
        // as long-lived as the brand.
        self.before_write();
        // The choice now, computed (`derive_now` makes the cell dirty: its
        // value is not there to read before it runs).
        self.fetch(source.id);
        let last = UnsafeCell::new(self.derived_value::<K>(source.id).clone());
        let col = Box::new(DerivedCol::<Keys<K>, bool, WhichTask<K>> { space: Keys::new(), vals: Chunks::new(), task: WhichTask { source: source.id, last, early: Early::default() } });
        let fam = self.new_fam(Kind::Member, col);
        self.g.get_mut().fams[fam as usize].transient = true;
        self.g.get_mut().whiches.push(fam);
        Which { source, is: Family::at(id(fam, WHOLE), self) }
    }

    /// Writes `v` to input `h` and returns the value it had.
    pub fn replace<T, H: Under<B>>(&mut self, h: Input<T, H>, v: T) -> T { core::mem::replace(&mut self[h], v) }

    /// Writes `T::default()` to input `h` and returns the value it had.
    pub fn take<T: Default, H: Under<B>>(&mut self, h: Input<T, H>) -> T { core::mem::take(&mut self[h]) }

    /// Whether anything reads cell `h` now: a rule, a derived cell, an
    /// effect or a watcher. A host asks it of an animation clock: no
    /// reader, no frame to schedule. (An entry's cell, from
    /// [`cell_of`](Self::cell_of): also what reads its collection whole.)
    pub fn is_observed<H: Handle<B>>(&self, h: H) -> bool {
        let x = self.handle_id(h);
        let g = self.gr();
        let fam = &g.fams[fam_of(x) as usize];
        if !Self::unread(fam, slot_of(x)) { return true; }
        // What the family's writes tell besides an entry's own readers: a
        // map (its member's readers), a sink, the family's own cell.
        matches!(fam.kind, Kind::Keyed | Kind::Member) && fam.notify.iter().any(|&n| {
            let (over, s) = (&g.fams[fam_of(n) as usize], if slot_of(n) == WHOLE { slot_of(x) } else { slot_of(n) });
            (s as usize) < over.readers.len() && !Self::unread(over, s)
        })
    }

    /// The number of entries of collection `c` (a read of its members: an
    /// entry arriving or going runs the rule again, a change to one does
    /// not).
    pub fn len<C: Collection<B>>(&self, c: C) -> usize {
        let f = c.fam_in(self);
        if C::PRODUCED { self.fetch(project::producer(f)); }
        self.read_members(f);
        self.gr().fams[f as usize].marks.blocks.iter().map(|b| b[PRESENT].count_ones() as usize).sum()
    }

    /// The keys of collection `c`, in `iter`'s order (a read of its members, as
    /// `len`: an edit to an entry does not run the rule again).
    pub fn keys<'a, C: Collection<B>>(&'a self, c: C) -> impl Iterator<Item = &'a C::K> where C::K: Ord + Clone + 'a, C::V: 'a {
        let f = c.fam_in(self);
        if C::PRODUCED { self.fetch(project::producer(f)); }
        self.read_members(f);
        let col = self.keyed_ref::<C::K, C::V>(f);
        // (Not `col`: as `entries`.)
        let keys = &col.keys;
        self.slots_in_order(f, col).map(move |s| &keys[s as usize])
    }
}

impl<M: Mode, B: Brand, H: Under<B>, T> Index<Writable<T, H>> for Cx<M, B> {
    type Output = T;
    #[inline(always)]
    fn index(&self, h: Writable<T, H>) -> &T {
        h.of(self);
        self.fetch(h.id);
        self.derived_value(h.id)
    }
}

impl<M: Mode, B: Brand, H: Under<B>, T> IndexMut<Writable<T, H>> for Cx<M, B> {
    /// The value to write: brought up to date first (a source changed
    /// before would compute it again after, over the write); its readers
    /// run again.
    fn index_mut(&mut self, h: Writable<T, H>) -> &mut T {
        let x = h.of(self);
        self.before_write();
        self.choices_first();
        self.outermost(|| self.refresh(x));
        #[cfg(feature = "audit")]
        self.g.get_mut().fams[fam_of(x) as usize].marks.set(WRITTEN, slot_of(x));
        self.changed(x);
        self.after_write();
        let fam = &self.gr().fams[fam_of(x) as usize];
        // SAFETY: refreshed: the slot holds a value.
        unsafe { (*(*(fam.vals as *const Chunks<MaybeUninit<T>>)).at(slot_of(x))).assume_init_mut() }
    }
}

impl<B: Brand, H: Under<B>, T: PartialEq> Settable<B> for Writable<T, H> {
    type Value = T;
    fn set_in<M: Mode>(self, cx: &mut Cx<M, B>, v: T) {
        let x = self.of(cx);
        cx.choices_first();
        cx.outermost(|| cx.refresh(x));
        if *cx.derived_value::<T>(x) == v { return; }
        cx[self] = v;
    }
}

impl<B: Brand, H: Under<B>, T> Depend<B> for Writable<T, H> {
    fn depend_in<M: Mode>(self, cx: &Cx<M, B>) {
        let x = self.of(cx);
        cx.refresh(x);
        cx.record(x)
    }
}

// ---------------------------------------------------------------- effects

/// An effect family's rules, a `(compute, apply)` pair per slot (with what
/// is around it), behind
/// one vtable: the column's code is the value type's (`SlotRules`).
trait EffectRules<M: Mode, B: Brand, T> {
    /// The compute at `at`, run.
    fn compute(&self, cx: &Cx<M, B>, at: (usize, usize)) -> T;
    /// Slot `s`'s apply, given `v`.
    fn apply(&self, cx: &mut Cx<M, B>, s: u32, v: T);
    /// Drops slot `s`'s pair.
    fn drop_slot(&self, s: u32);
    /// The pair's type (`Ops::site`).
    fn site(&self) -> &'static str;
}
impl<M: Mode, B: Brand, C: Fn(&Cx<M, B>) -> T, A: FnMut(&mut Cx<M, B>, T), T> EffectRules<M, B, T> for Chunks<(C, A, B::Around)> {
    fn compute(&self, cx: &Cx<M, B>, at: (usize, usize)) -> T {
        // SAFETY: the slot was pushed (at `at`).
        let (compute, around) = unsafe { let rule = self.at_in(at); (&(*rule).0, &(*rule).2) };
        B::rule(around, cx, || hot::call(|| compute(cx)))
    }
    fn apply(&self, cx: &mut Cx<M, B>, s: u32, v: T) {
        // SAFETY: only the flush calls a slot's apply, never reentrantly.
        let (apply, around) = unsafe { let rule = self.at(s); (&mut (*rule).1, &(*rule).2) };
        around.run(|| hot::call(|| apply(cx, v)))
    }
    fn drop_slot(&self, s: u32) { unsafe { core::ptr::drop_in_place(self.at(s)) } }
    /// Its compute's type: the apply is made beside it.
    fn site(&self) -> &'static str { site_name::<C>() }
}

struct EffectCol<'a, M: Mode, B: Brand, T> { rules: Box<dyn EffectRules<M, B, T> + 'a>, vals: Chunks<MaybeUninit<T>> }

/// Dropped by a panic of the clone an effect was to be given.
struct Undelivered<'a, M: Mode, B: Brand>(&'a Cx<M, B>);
impl<M: Mode, B: Brand> Drop for Undelivered<'_, M, B> { fn drop(&mut self) { self.0.g().undelivered = true; } }

impl<M: Mode, B: Brand, T: PartialEq + Clone> Ops<M, B> for EffectCol<'_, M, B, T> {
    #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
    fn reloadable(&self) -> bool { true }
    fn vals(&self) -> *const () { &self.vals as *const _ as *const () }
    fn site(&self) -> &'static str { self.rules.site() }
    #[inline]
    fn run(&self, cx: &Cx<M, B>, _: u32, at: (usize, usize), had: bool, _: bool) -> bool {
        let v = self.rules.compute(cx, at);
        #[cfg(feature = "std")]
        if cx.gr().running == PAR { par::returned() }
        keep(cx, unsafe { &mut *self.vals.at_in(at) }, v, had)
    }
    fn apply(&self, cx: &mut Cx<M, B>, s: u32) {
        // SAFETY: a delivered slot holds its value; it does not move.
        let undelivered = Undelivered(cx);
        let v = unsafe { (*self.vals.at(s)).assume_init_ref().clone() };
        core::mem::forget(undelivered);
        self.rules.apply(cx, s, v);
    }
    fn release(&mut self, present: &Plane, dead: &Plane) {
        for s in 0..self.vals.len.get() {
            if present.contains(s) { unsafe { (*self.vals.at(s)).assume_init_drop() } }
            if !dead.contains(s) { self.rules.drop_slot(s) }
        }
    }
    fn free(&self, s: u32, present: bool) {
        // SAFETY: as `DerivedCol`'s; freed after the flush, so its apply is
        // not running.
        if present { unsafe { (*self.vals.at(s)).assume_init_drop() } }
        self.rules.drop_slot(s);
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// Runs `compute` (tracked) and hands its value to `apply` whenever it
    /// changes, when the outermost transaction ends.
    #[cfg_attr(any(feature = "diagnostics", all(feature = "hot-reload", debug_assertions, not(target_family = "wasm"))), track_caller)]
    pub fn effect<T: PartialEq + Clone + Shares<M> + Outlives<B>, C: Fn(&Cx<M, B>) -> T + Holds<M> + Outlives<B>, A: FnMut(&mut Cx<M, B>, T) + Holds<M> + Outlives<B>>(&mut self, compute: C, apply: A) -> Effect<B> {
        let effect = self.effect_in(compute, apply);
        #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
        self.g.get_mut().code_sites.insert(core::panic::Location::caller(), effect.id);
        effect
    }

    /// `effect`, its bounds checked by the caller.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub(crate) fn effect_in<T: PartialEq + Clone, C: Fn(&Cx<M, B>) -> T, A: FnMut(&mut Cx<M, B>, T)>(&mut self, compute: C, apply: A) -> Effect<B> {
        // Only Fresh child rules need an owner in their closure. The
        // lifetime on their captures permits borrowing child allocations.
        if B::SCOPED && self.gr().sc.building != scope::ROOT {
            let owner = self.building();
            let mut apply = apply;
            self.install_effect(compute, move |cx, value| cx.with_owner(owner, |cx| apply(cx, value)))
        } else {
            self.install_effect(compute, apply)
        }
    }

    #[cfg_attr(feature = "diagnostics", track_caller)]
    fn install_effect<T: PartialEq + Clone, C: Fn(&Cx<M, B>) -> T, A: FnMut(&mut Cx<M, B>, T)>(&mut self, compute: C, apply: A) -> Effect<B> {
        self.before_write();
        let fam_id = self.fam_for(Kind::Effect, type_key::<(C, A)>(), || {
            Box::new(EffectCol::<M, B, T> { rules: Box::new(Chunks::<(C, A, B::Around)>::new()), vals: Chunks::new() })
        });
        let fam = &self.g.get_mut().fams[fam_id as usize];
        // SAFETY: the family's column is `EffectCol<M, B, T>` of pairs
        // `(C, A)` (its key is their type, which determines `T`).
        let col = unsafe { &*(fam.ops as *const dyn Ops<M, B> as *const EffectCol<M, B, T>) };
        let rules = unsafe { &*(&*col.rules as *const dyn EffectRules<M, B, T> as *const Chunks<(C, A, B::Around)>) };
        let (s, reused) = match self.reuse_slot(fam_id) {
            Some(s) => { rules.put(s, (compute, apply, Around::here())); (s, true) }
            None => { let s = rules.push((compute, apply, Around::here())); col.vals.push(MaybeUninit::uninit()); self.new_slot(fam_id); (s, false) }
        };
        self.effect_made(fam_id, s, reused)
    }

    /// A freed slot of family `f`, revived, for a new cell's rule (`None`:
    /// none freed; the caller pushes one, then `new_slot`). The rest of a
    /// new cell is its type's; this, every type's.
    fn reuse_slot(&mut self, f: u32) -> Option<u32> {
        let fam = &mut self.g.get_mut().fams[f as usize];
        let s = fam.free.pop()?;
        fam.marks.revive(s);
        Some(s)
    }

    /// A slot pushed to family `f`'s columns: its marks and edges too.
    fn new_slot(&mut self, f: u32) { self.g.get_mut().fams[f as usize].slot() }

    /// Effect slot `s` of family `f`, its rule in place (in a freed slot
    /// when `reused`): queued to run, owned by the scope being built.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    fn effect_made(&mut self, f: u32, s: u32, reused: bool) -> Effect<B> {
        let g = self.g.get_mut();
        let made = g.made;
        g.made += 1;
        let fam = &mut g.fams[f as usize];
        if reused { fam.made[s as usize] = made; fam.reused = true; } else { fam.made.push(made); }
        fam.marks.set(DIRTY, s);
        fam.marks.pend(s);
        effect_bits::enqueue_family(&mut fam.queued, &mut g.pending, f);
        self.own(id(f, s));
        let (scope, generation) = self.building();
        Effect { id: id(f, s), made, scope, generation, stamp: B::stamp(self.root_id(), 0) }
    }

    /// Derived slot `s` of family `f`, its rule in place: dirty, owned by
    /// the scope being built.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    fn derived_made(&mut self, f: u32, s: u32) -> Id {
        self.g.get_mut().fams[f as usize].marks.set(DIRTY, s);
        self.own(id(f, s));
        id(f, s)
    }
}

// ---------------------------------------------------------------- families

// ---------------------------------------------------------------- watchers

/// Calls each slot's `f` when its cell's value changes: an effect without
/// a value of its own (the cell's equality cutoff decides).
struct WatchCol<F, A> { rules: Chunks<(core::cell::Cell<Id>, F, A)> }

impl<M: Mode, B: Brand, F: FnMut(&mut Cx<M, B>)> Ops<M, B> for WatchCol<F, B::Around> {
    fn vals(&self) -> *const () { core::ptr::null() }
    #[inline]
    fn run(&self, cx: &Cx<M, B>, _: u32, at: (usize, usize), had: bool, _: bool) -> bool {
        // Read (and so brought up to date) the cell: its changes reach the
        // watcher only while it is fresh. The first run delivers nothing.
        let target = unsafe { (*self.rules.at_in(at)).0.get() };
        // Its cell is gone, before or since the write that woke it: there
        // is no value to tell of.
        if target == NONE || cx.gr().fams[fam_of(target) as usize].marks.get(DEAD, slot_of(target)) { return false; }
        cx.refresh(target);
        cx.record(target);
        had
    }
    fn apply(&self, cx: &mut Cx<M, B>, s: u32) {
        // SAFETY: only the flush calls a slot's apply.
        let (f, around) = unsafe { let rule = self.rules.at(s); (&mut (*rule).1, &(*rule).2) };
        around.run(|| hot::call(|| f(cx)))
    }
    fn watched(&self, s: u32) -> Id { unsafe { (*self.rules.at(s)).0.get() } }
    fn unwatch(&self, s: u32) { unsafe { (*self.rules.at(s)).0.set(NONE) } }
    fn release(&mut self, _: &Plane, dead: &Plane) {
        for s in 0..self.rules.len.get() { if !dead.contains(s) { unsafe { core::ptr::drop_in_place(self.rules.at(s)) } } }
    }
    fn free(&self, s: u32, _: bool) { unsafe { core::ptr::drop_in_place(self.rules.at(s)) } }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// Calls `f` whenever cell `h`'s value changes (compared, as an
    /// effect's), when the outermost transaction ends or at `flush`.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn on_change<H: Handle<B>, F: FnMut(&mut Cx<M, B>) + Holds<M> + Outlives<B>>(&mut self, h: H, f: F) -> Effect<B> {
        let target = self.handle_id(h);
        if B::SCOPED && self.gr().sc.building != scope::ROOT {
            let owner = self.building();
            let mut f = f;
            self.install_watch(target, move |cx| cx.with_owner(owner, |cx| f(cx)))
        } else {
            self.install_watch(target, f)
        }
    }

    #[cfg_attr(feature = "diagnostics", track_caller)]
    fn install_watch<F: FnMut(&mut Self)>(&mut self, target: Id, f: F) -> Effect<B> {
        let fam_id = self.fam_for(Kind::Effect, type_key::<WatchCol<F, B::Around>>(), || Box::new(WatchCol::<F, B::Around> { rules: Chunks::new() }));
        let g = self.g.get_mut();
        let fam = &mut g.fams[fam_id as usize];
        let col = unsafe { &*(fam.ops as *const dyn Ops<M, B> as *const WatchCol<F, B::Around>) };
        let s = match fam.free.pop() {
            Some(s) => { col.rules.put(s, (core::cell::Cell::new(target), f, Around::here())); fam.marks.revive(s); fam.made[s as usize] = g.made; fam.reused = true; s }
            None => { let s = col.rules.push((core::cell::Cell::new(target), f, Around::here())); fam.slot(); fam.made.push(g.made); s }
        };
        let made = g.made;
        g.made += 1;
        fam.marks.set(DIRTY, s);
        fam.marks.pend(s);
        effect_bits::enqueue_family(&mut fam.queued, &mut g.pending, fam_id);
        // On its cell's readers from now, not from its first run: the cell
        // may be gone by then, and its place another's.
        let start = g.reads.len();
        g.reads.push(target);
        self.reconcile(id(fam_id, s), start);
        self.own(id(fam_id, s));
        let (scope, generation) = self.building();
        Effect { id: id(fam_id, s), made, scope, generation, stamp: B::stamp(self.root_id(), 0) }
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// A value per key, `f`'s for that key, made when a key is first read.
    /// `f` is shared by the members, which `settle` may run on several
    /// threads at once: `Sync` too in a shared context.
    pub fn family<K: Ord + Clone + Shares<M> + Outlives<B>, V: PartialEq + Shares<M> + Outlives<B>, F: Fn(&Cx<M, B>, &K) -> V + Shares<M> + Outlives<B>>(&mut self, f: F) -> Family<K, V, B> { self.family_in(f) }

    /// `family`, its bounds checked by the caller.
    pub(crate) fn family_in<K: Ord + Clone, V: PartialEq, F: Fn(&Cx<M, B>, &K) -> V>(&mut self, f: F) -> Family<K, V, B> {
        self.before_write();
        let col = Box::new(DerivedCol::<Keys<K>, V, PerKey<F, B::Around>> { space: Keys::new(), vals: Chunks::new(), task: PerKey(f, Around::here()) });
        let fam = self.new_fam(Kind::Member, col);
        Family::at(id(fam, WHOLE), self)
    }

    /// A family whose rule may read other keys of the same family (it is
    /// handed its own handle), for attributes defined over a structure (a
    /// node's depth from its parent's, a folder's size from its
    /// children's). A key that reaches itself is a cycle and panics, naming
    /// the keys on the way (numbers, characters and strings; other keys by
    /// their slots). Keys may read each other to any depth: with `std`, a
    /// long chain read for the first time takes more stack as it needs it
    /// (not on wasm, whose stack is fixed: thousands of keys there).
    pub fn recursive_family<K: Ord + Clone + Shares<M> + Outlives<B>, V: PartialEq + Shares<M> + Outlives<B>, F: Fn(&Cx<M, B>, Family<K, V, B>, &K) -> V + Shares<M> + Outlives<B>>(&mut self, rule: F) -> Family<K, V, B> {
        self.before_write();
        type Col<K, V, F, B> = DerivedCol<Keys<K>, V, PerKeyOf<F, Family<K, V, B>, <B as Brand>::Around>>;
        let col = Box::new(Col::<K, V, F, B> { space: Keys::new(), vals: Chunks::new(), task: PerKeyOf { rule, around: Around::here(), this: core::cell::Cell::new(None) } });
        let fam = self.new_fam(Kind::Member, col);
        let this = Family::<K, V, B>::at(id(fam, WHOLE), self);
        let g = self.g.get_mut();
        // SAFETY: just made, a `Col<K, V, F, B>`.
        unsafe { (*(g.fams[fam as usize].ops as *const Col<K, V, F, B>)).task.this.set(Some(this)) };
        this
    }

    /// Family `h`'s value for `key`.
    pub fn at<K: Ord + Clone, V: PartialEq, H: Under<B>>(&self, h: Family<K, V, H>, key: &K) -> &V {
        let f = fam_of(h.of(self));
        #[cfg(feature = "std")]
        if self.gr().running == PAR {
            // Threads share the graph: a member there already, or stop.
            let col = self.gr().fams[f as usize].ops as *const dyn Ops<M, B> as *const MemberCol<K, V>;
            let Some(s) = (unsafe { &*(*col).space.index.get() }).get(key) else { par::conflict() };
            let x = id(f, s);
            self.refresh(x);
            self.record(x);
            return self.derived_value(x);
        }
        let (s, made) = {
            let fam = &mut self.g().fams[f as usize];
            // SAFETY: a family's column begins with its keys and values
            // (`repr(C)`), whatever its task's type: `MemberCol<K, V>`.
            let col = fam.ops as *const dyn Ops<M, B> as *const MemberCol<K, V>;
            let index = unsafe { &mut *(*col).space.index.get() };
            match index.get(key) {
                Some(s) => (s, fam.proxy != NO_PROXY && self.gr().unseen.contains(&id(f, s))),
                None => {
                    // A transient family's members nothing reads, or a
                    // family's forgotten ones (`forget`): reused.
                    let s = if !fam.free.is_empty() { self.reuse_member::<K, V>(f, key) } else { None };
                    let fam = &mut self.g().fams[f as usize];
                    let s = match s {
                        Some(s) => s,
                        None => {
                            let own = key.clone();
                            // Made with its index entry, no code of the
                            // user's between: it may panic.
                            index.get_or_insert(key.clone(), || {
                                let s = unsafe { (*col).space.keys.push(own) };
                                unsafe { (*col).vals.push(MaybeUninit::uninit()) };
                                fam.slot();
                                fam.marks.set(DIRTY, s);
                                s
                            }).0
                        }
                    };
                    fam.marks.set(DIRTY, s);
                    // Read by nothing yet: passed over if something does
                    // by then.
                    if let Some(idle) = &mut fam.idle && fam.marks.set(FREED, s) { idle.list.push(s); }
                    (s, fam.proxy != NO_PROXY)
                }
            }
        };
        let x = id(f, s);
        if made { self.see_member(f, x) }
        self.fetch(x);
        self.derived_value(x)
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// A freed member of transient family `f` nothing reads, made blank:
    /// cut from its sources, its value and key dropped (the key taken off
    /// the index). Those read again since are passed over.
    /// Taken for `key` (its key and index entry set).
    #[cold]
    #[inline(never)]
    fn reuse_member<K: Ord + Clone, V>(&self, f: u32, key: &K) -> Option<u32> {
        let g = self.g();
        loop {
            let s = g.fams[f as usize].free.pop()?;
            g.fams[f as usize].marks.clear(FREED, s);
            let fam = &g.fams[f as usize];
            if fam.marks.get(DEAD, s) || !Self::unread(fam, s) || g.reads.contains(&id(f, s)) { continue; }
            let x = id(f, s);
            let key = key.clone();
            g.acts.undeclare(|y| y == x);
            Self::cut(&mut g.fams, x);
            let fam = &mut g.fams[f as usize];
            // SAFETY: a family's column is `MemberCol<K, V>` (`repr(C)`).
            let col = unsafe { &*(fam.ops as *const dyn Ops<M, B> as *const MemberCol<K, V>) };
            let had = fam.marks.get(PRESENT, s);
            // Blank before anything of the user's runs (a drop or a
            // comparison may panic): with no value, to be computed.
            let (b, bit) = fam.marks.block(s);
            for p in b.iter_mut() { *p &= !bit; }
            fam.marks.set(DIRTY, s);
            unsafe {
                if had { (*col.vals.at(s)).assume_init_drop() }
                let index = &mut *col.space.index.get();
                // A forgotten member's key is off the index already, and may
                // be another slot's since.
                if index.get(&*col.space.keys.at(s)) == Some(s) { index.remove(&*col.space.keys.at(s)); }
                let _old = core::mem::replace(&mut *col.space.keys.at(s), key.clone());
                index.get_or_insert(key, || s);
            }
            return Some(s);
        }
    }
}

// ---------------------------------------------------------------- keyed

/// A sink about to look at what it read: marked to do so again if a panic
/// ends that early.
struct LookAgain<'a, M: Mode, B: Brand>(&'a Cx<M, B>, Id);
impl<M: Mode, B: Brand> Drop for LookAgain<'_, M, B> {
    #[cold]
    fn drop(&mut self) {
        let g = self.0.g();
        g.looks += g.fams[fam_of(self.1) as usize].marks.set(LOOK, slot_of(self.1)) as u32;
    }
}

/// Dropped by a panic among a write's sinks (a clone of what the entry was):
/// what the sinks before it marked is told on.
struct TellOn<'a, M: Mode, B: Brand>(&'a Cx<M, B>);
impl<M: Mode, B: Brand> Drop for TellOn<'_, M, B> {
    #[cold]
    fn drop(&mut self) { self.0.propagate() }
}

/// `repr(C)`: maps read a collection's keys and presence as `KeyedData<K,
/// ()>` (`Held`'s layout does not depend on its element), `came` whatever
/// the keys too (`Cx::entry_leaves`).
#[repr(C)]
struct KeyedData<K, V> {
    index: Sorted<K>,
    keys: Held<K>,
    vals: Held<MaybeUninit<V>>,
    /// Slots of keys gone that something still owed when a new key looked
    /// for one, the oldest first; and how many may gather before the
    /// sinks start over instead.
    owed: Vec<u32>,
    owed_limit: usize,
    /// None owed yet, and the entries' order is the slots': a new key takes
    /// a slot past all others and that is all.
    plain: bool,
    came: Arrivals,
}
impl<K, V> KeyedData<K, V> {
    fn new(index: Sorted<K>) -> Self { KeyedData { index, keys: Held::new(), vals: Held::new(), owed: Vec::new(), owed_limit: OWED, plain: true, came: Arrivals::new() } }
    /// Slot `s`, not yet among the entries' (`marks`), gets one.
    #[inline(always)]
    fn arrives(&mut self, s: u32, marks: &Marks) {
        self.came.add(s, self.keys.len(), marks);
        self.plain &= self.came.by_slot();
    }
}
/// What the oracle needs of a collection's keys: `Ord` (every key type
/// a collection has), nothing in other builds.
#[cfg(feature = "oracle")]
pub(crate) trait KeyOracle: Sized { fn check<V>(d: &KeyedData<Self, V>) -> Result<(), alloc::string::String>; }
#[cfg(feature = "oracle")]
impl<K: Ord + Clone> KeyOracle for K {
    fn check<V>(d: &KeyedData<K, V>) -> Result<(), alloc::string::String> {
        let mut n = 0;
        for (k, s) in d.index.entries() {
            n += 1;
            if d.keys.get(s as usize) != Some(k) { return Err(alloc::format!("index: a key's slot {s} holds another key")); }
        }
        for (s, k) in d.keys.iter().enumerate() {
            if d.index.get(k) != Some(s as u32) { return Err(alloc::format!("index: slot {s}'s key not indexed to it")); }
        }
        if n > d.keys.len() { return Err(alloc::format!("index: {n} keys for {} slots", d.keys.len())); }
        Ok(())
    }
}
#[cfg(not(feature = "oracle"))]
pub(crate) trait KeyOracle {}
#[cfg(not(feature = "oracle"))]
impl<K> KeyOracle for K {}

/// A collection's column, changed in place through `&Cx` (by `UnsafeCell`).
struct KeyedCol<K, V>(UnsafeCell<KeyedData<K, V>>);

impl<M: Mode, B: Brand, K: KeyOracle, V> Ops<M, B> for KeyedCol<K, V> {
    fn vals(&self) -> *const () { self.0.get() as *const () }
    #[cfg(feature = "oracle")]
    fn oracle_index(&self) -> Result<(), alloc::string::String> {
        // SAFETY: the oracle runs with no rule running.
        let d = unsafe { &*self.0.get() };
        K::check(d)
    }
    fn release(&mut self, present: &Plane, _: &Plane) {
        for (s, v) in self.0.get_mut().vals.iter_mut().enumerate() { if present.contains(s as u32) { unsafe { v.assume_init_drop() } } }
    }
    fn entry(&self, s: u32) -> *const () {
        // SAFETY: on the graph's thread, no rule running over the entry; `s`
        // is one of its slots. (No reference to the value: its fields may be
        // lent, `Cx::fields`.)
        unsafe { let vals = &(*self.0.get()).vals; debug_assert!((s as usize) < vals.len()); vals.at(s) as *const () }
    }
    fn free(&self, s: u32, present: bool) {
        // SAFETY: a value taken out of the graph (`bury`), read by nothing.
        if present { unsafe { (&mut (*self.0.get()).vals)[s as usize].assume_init_drop() } }
    }
    fn clear(&mut self, present: &Plane, _: &Plane) {
        // Empty first: a destructor that panics leaves the rest undropped.
        let d = self.0.get_mut();
        let vals = core::mem::take(&mut d.vals);
        d.came = Arrivals::new();
        d.owed.clear();
        d.plain = true;
        let index = d.index.emptied();
        let _gone = (core::mem::replace(&mut d.index, index), core::mem::take(&mut d.keys));
        for s in 0..vals.len() as u32 { if present.contains(s) { unsafe { (*vals.at(s)).assume_init_drop() } } }
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// A new collection.
    pub fn keyed<K: Ord + Clone + Shares<M> + Outlives<B>, V: Shares<M> + Outlives<B>>(&mut self) -> Keyed<K, V, B> {
        self.keyed_in(Sorted::new())
    }

    /// A new collection whose keys are numbered densely by `number` (one
    /// key a number, the numbers small: an element's slot): a key's entry
    /// is found by its number, not searched for.
    pub fn keyed_dense<K: Ord + Clone + Shares<M> + Outlives<B>, V: Shares<M> + Outlives<B>>(&mut self, number: fn(&K) -> u32) -> Keyed<K, V, B> {
        self.keyed_in(Sorted::dense(number))
    }

    fn keyed_in<K: Ord + Clone + Shares<M> + Outlives<B>, V: Shares<M> + Outlives<B>>(&mut self, index: Sorted<K>) -> Keyed<K, V, B> {
        let col = Box::new(KeyedCol::<K, V>(UnsafeCell::new(KeyedData::new(index))));
        let fam = self.new_fam(Kind::Keyed, col);
        Keyed::at(id(fam, WHOLE), self)
    }

    /// Family `f`'s collection: boxed, so it stays put while the graph's
    /// tables change.
    #[allow(clippy::mut_from_ref)]
    fn keyed_col<'a, K: 'a, V: 'a>(&self, f: u32) -> &'a mut KeyedData<K, V> {
        unsafe { &mut *(self.g().fams[f as usize].vals as *mut KeyedData<K, V>) }
    }

    /// The same, to read.
    fn keyed_ref<'a, K: 'a, V: 'a>(&self, f: u32) -> &'a KeyedData<K, V> {
        unsafe { &*(self.gr().fams[f as usize].vals as *const KeyedData<K, V>) }
    }

    /// The sinks folding family `f`: entry `s` is about to change from `old`.
    #[inline(always)]
    fn note_whole(&self, f: u32, s: u32, old: Option<*const ()>) {
        let g = self.g();
        let told = TellOn(self);
        for k in 0..g.fams[f as usize].notify.len() {
            let mut x = g.fams[f as usize].notify[k];
            let target = &g.fams[fam_of(x) as usize];
            if slot_of(x) == WHOLE {
                if s as usize >= target.readers.len() { continue; }
                x = id(fam_of(x), s);
            } else {
                // A dirty fold still needs every entry's first old value.
                // SAFETY: the registered sink knows this column's value type.
                if target.kind == Kind::Sum { unsafe { (*target.ops).note(s, old); } }
                // Fan nodes forward every change, even while dirty.
                if target.kind != Kind::Fan && target.marks.get(DIRTY, slot_of(x)) { continue; }
                if target.kind == Kind::Sum && target.readers[slot_of(x) as usize] == NONE {
                    g.fams[fam_of(x) as usize].marks.dirty(slot_of(x));
                    continue;
                }
            }
            Self::wake_entry(g, x);
        }
        core::mem::forget(told);
        if !g.work.is_empty() { self.propagate(); }
    }

    #[inline(never)]
    fn wake_entry(g: &mut Graph<M, B>, x: Id) {
        if Self::raise(g, fam_of(x), slot_of(x), true) {
            let reader = g.fams[fam_of(x) as usize].readers[slot_of(x) as usize];
            Self::propagate_readers(g, x, reader);
        }
    }

    /// Inserts or replaces `key`'s value.
    pub fn insert<K: Ord + Clone, V, H: Under<B>>(&mut self, c: Keyed<K, V, H>, key: K, v: V) {
        self.before_write();
        let f = fam_of(c.of(self));
        let (s, last) = self.keyed_slot::<K, V>(f, key);
        let col = self.keyed_col::<K, V>(f);
        let had = !last && self.g.get_mut().fams[f as usize].marks.get(PRESENT, s);
        let old = had.then(|| col.vals[s as usize].as_ptr() as *const ());
        self.note_whole(f, s, old);
        let held = had || {
            // (Nothing panics from here until it is marked present.)
            if !last { col.arrives(s, &self.gr().fams[f as usize].marks); }
            self.unbury_entry(f, s)
        };
        let place = &mut col.vals[s as usize];
        // SAFETY: the slot held a value when `held`. Dropped last: a drop may
        // panic, and the slot holds the new one.
        let _old = (core::mem::needs_drop::<V>() && held).then(|| unsafe { place.assume_init_read() });
        place.write(v);
        self.g.get_mut().fams[f as usize].marks.set(PRESENT, s);
        self.changed(id(f, s));
        if !had { self.members_changed(f); }
        self.after_write();
    }

    /// `key`'s value, if it has one (a rule reading a missing key reads a
    /// slot made for it, so the key's arrival wakes that rule alone; the
    /// slot is reused once nothing reads it).
    pub fn get<'a, C: Collection<B>>(&'a self, c: C, key: &C::K) -> Option<&'a C::V> where C::K: Ord + Clone + 'a, C::V: 'a {
        let f = c.fam_in(self);
        if C::PRODUCED { self.fetch(project::producer(f)); }
        let col = self.keyed_ref::<C::K, C::V>(f);
        match col.index.get(key) {
            Some(s) if self.gr().fams[f as usize].marks.get(PRESENT, s) => {
                self.record(id(f, s));
                Some(unsafe { col.vals[s as usize].assume_init_ref() })
            }
            Some(s) => { self.record(id(f, s)); None }
            None => { self.absent_key::<C::K, C::V>(f, key); None }
        }
    }

    /// A rule read `key`, missing from collection `f`: the key takes a slot
    /// (no value), which the rule reads, so its arrival (an insert, a
    /// projection's write) wakes that rule alone. Once nothing reads it
    /// the slot is another key's to take (as Solid's `createSelector` drops
    /// a key with its last listener). Outside a rule, nothing.
    #[cold]
    fn absent_key<K: Ord + Clone, V>(&self, f: u32, key: &K) {
        if outside(self.gr().running) { return; }
        #[cfg(feature = "std")]
        if self.gr().running == PAR { par::conflict() }
        // A slot nobody will read would never be left.
        if self.untracked_now() { return; }
        let (s, _) = self.keyed_slot::<K, V>(f, key.clone());
        self.g().fams[f as usize].marks.set(GHOST, s);
        self.record(id(f, s));
    }

    /// `key`'s slot in collection `f`, made if it has none; whether an entry
    /// there is known to come last by its slot (`Arrivals::add` finds out).
    #[inline(always)]
    pub(crate) fn keyed_slot<K: Ord + Clone, V>(&self, f: u32, key: K) -> (u32, bool) {
        let col = self.keyed_col::<K, V>(f);
        if !(self.gr().fams[f as usize].free.is_empty() && col.plain) { return (self.keyed_reuse::<K, V>(f, key), false); }
        let KeyedData { index, keys, vals, .. } = col;
        // Made with its index entry, no code of the user's between: it may
        // panic.
        index.get_or_insert(key.clone(), || {
            keys.push(key);
            vals.push(MaybeUninit::uninit());
            self.g().fams[f as usize].slot();
            keys.len() as u32 - 1
        })
    }

    /// The same, where keys have gone: a new key takes a slot one left.
    #[inline(never)]
    fn keyed_reuse<K: Ord + Clone, V>(&self, f: u32, key: K) -> u32 {
        /// Dropped by a panic of the keys': the slot is as it was, left by
        /// the key it has (which may be out of the index).
        struct Left<'a, M: Mode, B: Brand>(&'a Cx<M, B>, u32, u32);
        impl<M: Mode, B: Brand> Drop for Left<'_, M, B> {
            #[cold]
            fn drop(&mut self) {
                let fam = &mut self.0.g().fams[self.1 as usize];
                fam.marks.set(GHOST, self.2);
                fam.marks.set(FREED, self.2);
                fam.free.push(self.2);
            }
        }
        let col = self.keyed_col::<K, V>(f);
        if let Some(s) = col.index.get(&key) { return s; }
        let own = key.clone();
        match self.left_slot(f, col) {
            Some(s) => {
                let left = Left(self, f, s);
                self.vacate(f, s, col as *const KeyedData<K, V> as *const ());
                if col.index.get(&col.keys[s as usize]) == Some(s) { col.index.remove(&col.keys[s as usize]); }
                // Its own the moment it is in the index (what is dropped
                // after may panic).
                let KeyedData { index, keys, .. } = col;
                let mut _old = None;
                index.get_or_insert(key, || {
                    core::mem::forget(left);
                    _old = Some(core::mem::replace(&mut keys[s as usize], own));
                    s
                });
                s
            }
            None => {
                let KeyedData { index, keys, vals, .. } = col;
                index.get_or_insert(key, || {
                    keys.push(own);
                    vals.push(MaybeUninit::uninit());
                    self.g().fams[f as usize].slot();
                    keys.len() as u32 - 1
                }).0
            }
        }
    }

    /// A slot of collection `f` that a key left and nothing needs, taken
    /// off its lists. One read again since, or whose key came back, is
    /// passed over (it is freed anew when that ends); one still owed waits.
    fn left_slot<K, V>(&self, f: u32, col: &mut KeyedData<K, V>) -> Option<u32> {
        loop {
            let g = self.g();
            let fam = &mut g.fams[f as usize];
            let Some(s) = fam.free.pop() else {
                if self.recover_owed(f, col) { continue; }
                return None;
            };
            fam.marks.clear(FREED, s);
            if !fam.marks.get(GHOST, s) || fam.marks.get(PRESENT, s) || !Self::unread(fam, s) || g.reads.contains(&id(f, s)) { continue; }
            // (It reads the graph: `fam` is borrowed anew after.)
            if self.slot_owed(f, s) { self.g().fams[f as usize].marks.set(FREED, s); col.owed.push(s); col.plain = false; continue; }
            if self.gr().fams[f as usize].marks.get(PINNED, s) && !self.end_entry(f, s) { continue; }
            self.g().fams[f as usize].marks.clear(GHOST, s);
            self.g().acts.undeclare(|y| y == id(f, s));
            return Some(s);
        }
    }

    /// Whether a sink or a map over collection `f` still holds what it made
    /// of slot `s`'s entry, gone since: a sink has yet to take it off, by
    /// its key; a rule read the map's member and has not run since.
    fn slot_owed(&self, f: u32, s: u32) -> bool {
        let g = self.gr();
        if g.fams[f as usize].marks.get(PINNED, s) && self.entry_read(f, s) { return true; }
        let folded = |x: Id| {
            let (fam, sink) = (&g.fams[fam_of(x) as usize], slot_of(x));
            // SAFETY: the family owns its live column.
            let ops = unsafe { &*fam.ops };
            // Running: it may be at this entry (its marks are the run's).
            if fam.marks.get(COMPUTING, sink) { return !ops.pulling() || ops.owes(s); }
            // Never run, or to fold everything again: it takes nothing off.
            fam.marks.get(PRESENT, sink) && !fam.marks.get(GENERAL, sink) && ops.owes(s)
        };
        let over = &g.fams[f as usize].notify;
        over.iter().any(|&x| {
            let fam = &g.fams[fam_of(x) as usize];
            match fam.kind {
                Kind::Sum => folded(x),
                Kind::Member if (s as usize) < fam.readers.len() => {
                    let member = id(fam_of(x), s);
                    if g.reads.contains(&member) { return true; }
                    if Self::unread(fam, s) { return false; }
                    // A fold keeps its edge for good, settled or not; a map
                    // over this one is looked at in its own turn.
                    self.readers_list(member).into_iter().any(|r| match g.fams[fam_of(r) as usize].kind {
                        Kind::MapFold => folded(r),
                        _ => !over.contains(&id(fam_of(r), WHOLE)),
                    })
                }
                _ => false,
            }
        })
    }

    /// No slot is free: those that were owed, looked at again. Whether
    /// `free` has any now. Sinks settle what they owe as they run; one that
    /// does not run (nothing reads its value) would have the collection
    /// grow with every key it ever held, so past a limit it folds
    /// everything again when it next runs, and owes nothing.
    #[cold]
    fn recover_owed<K, V>(&self, f: u32, col: &mut KeyedData<K, V>) -> bool {
        let Some(&oldest) = col.owed.first() else { return false };
        let full = col.owed.len() >= col.owed_limit;
        if !full && self.slot_owed(f, oldest) { return false; }
        if full { self.start_over(f); }
        let owed = core::mem::take(&mut col.owed);
        for s in owed {
            if self.slot_owed(f, s) { col.owed.push(s); } else { self.g().fams[f as usize].free.push(s); }
        }
        if full {
            // Still owed: rules that have not run since. Twice as many
            // may gather before the next look at them all.
            let live: usize = self.gr().fams[f as usize].marks.blocks.iter().map(|b| b[PRESENT].count_ones() as usize).sum();
            col.owed_limit = OWED.max(live).max(2 * col.owed.len());
        }
        !self.gr().fams[f as usize].free.is_empty()
    }

    /// The sinks over collection `f`, and those over its maps, fold
    /// everything again when they next run.
    fn start_over(&self, f: u32) {
        let mut folds = Vec::new();
        for &x in &self.gr().fams[f as usize].notify {
            let fam = &self.gr().fams[fam_of(x) as usize];
            match fam.kind {
                Kind::Sum => folds.push(x),
                // A fold reads every member.
                Kind::Member if fam.readers.len() > 0 => folds.extend(self.readers_list(id(fam_of(x), 0)).into_iter().filter(|&r| self.gr().fams[fam_of(r) as usize].kind == Kind::MapFold)),
                _ => {}
            }
        }
        for x in folds {
            let marks = &mut self.g().fams[fam_of(x) as usize].marks;
            let s = slot_of(x);
            // One that is up to date owes nothing.
            if marks.get(COMPUTING, s) || !(marks.get(DIRTY, s) || marks.get(CHECK, s)) { continue; }
            marks.dirty(s);
            marks.set(GENERAL, s);
        }
    }

    /// Slot `s` of collection `f` goes to another key: what its sinks and
    /// maps kept of the one it had goes.
    fn vacate(&self, f: u32, s: u32, col: *const ()) {
        for k in 0..self.gr().fams[f as usize].notify.len() {
            let g = self.g();
            let m = fam_of(g.fams[f as usize].notify[k]);
            let fam = &g.fams[m as usize];
            if fam.kind == Kind::Sum { unsafe { (*fam.ops).leaves(s, col) } }
            if fam.kind != Kind::Member || s as usize >= fam.readers.len() { continue; }
            // A map's member starts afresh, its readers (folds) kept: they
            // hear of the new entry through it. The removal left it dirty,
            // or a fold has seen since that it is gone and left it clean:
            // it stays so, for the insert to raise and tell the fold.
            Self::cut(&mut g.fams, id(m, s));
            g.acts.undeclare(|y| y == id(m, s));
            let fam = &mut g.fams[m as usize];
            // SAFETY: a present member holds its value, read by nothing.
            if fam.marks.clear(PRESENT, s) { unsafe { (*fam.ops).free(s, true) } }
            fam.marks.clear(tasks::suspended(Kind::Member), s);
        }
    }

    /// Slot `s` of collection `f` has no entry any more, if it had one: off
    /// the marks and the order at once.
    #[inline(always)]
    pub(crate) fn entry_leaves(&self, f: u32, s: u32) {
        let fam = &mut self.g().fams[f as usize];
        // SAFETY: the column, its keys' and values' types left out (the layout
        // is the same); nothing borrows the order while an entry goes.
        if fam.marks.clear(PRESENT, s) { unsafe { (*(fam.vals as *mut KeyedData<(), ()>)).came.remove(s) } }
    }

    /// Slot `s` of collection `f` has no entry any more: another key's to
    /// take, once nothing reads its entry's model cells.
    pub(crate) fn entry_gone(&self, f: u32, s: u32) {
        self.entry_leaves(f, s);
        let fam = &mut self.g().fams[f as usize];
        // (Where handles are checked, one of the entry's cells is refused
        // from then on: `end_entry`.)
        if fam.marks.get(PINNED, s) && !B::CHECKED { return; }
        fam.marks.set(GHOST, s);
        if Self::unread(fam, s) && fam.marks.set(FREED, s) { fam.free.push(s); }
    }

    /// Wakes the rules that read each of `keys` in `c`, whatever its value
    /// (none, for a source whose values live outside the graph: an owner's
    /// columns, whose stage tells what it changed). A rule reading a key
    /// took a member then (`get`, a missing key's ghost), so only keys some
    /// rule read are found; any other costs a lookup.
    pub fn touch<K: Ord + Clone, V, H: Under<B>>(&mut self, c: Keyed<K, V, H>, keys: impl IntoIterator<Item = K>) {
        self.before_write();
        let f = fam_of(c.of(self));
        let col = self.keyed_ref::<K, V>(f);
        let mut cursor = sorted::Cursor::default();
        for key in keys {
            if let Some(s) = col.index.seek(&mut cursor, &key) { self.changed(id(f, s)); }
        }
        self.after_write();
    }

    /// `key`'s value to change in place.
    #[inline(always)]
    pub fn get_mut<'a, K: Ord + Clone + 'a, V: 'a, H: Under<B>>(&'a mut self, c: Keyed<K, V, H>, key: &K) -> Option<&'a mut V> {
        self.before_write();
        let f = fam_of(c.of(self));
        let col = self.keyed_col::<K, V>(f);
        let s = col.index.get(key)?;
        let value = self.edit_slot(f, s, &mut col.vals[s as usize], None)?;
        self.after_write();
        Some(value)
    }

    #[inline(always)]
    fn edit_slot<'a, V>(
        &self, f: u32, s: u32, value: &'a mut MaybeUninit<V>,
        dirty_sink: Option<&dyn Ops<M, B>>,
    ) -> Option<&'a mut V> {
        if !self.gr().fams[f as usize].marks.get(PRESENT, s) { return None; }
        let old = Some(value.as_ptr() as *const ());
        if let Some(sink) = dirty_sink {
            sink.note(s, old);
        } else {
            self.note_whole(f, s, old);
        }
        self.changed(id(f, s));
        // SAFETY: PRESENT slots in this keyed column contain a live V.
        Some(unsafe { value.assume_init_mut() })
    }

    /// Only a single direct fold can receive the rest of a batch through
    /// one fixed column. Maps must wake a different member for each slot.
    fn sole_sink(&self, f: u32) -> Option<&dyn Ops<M, B>> {
        let fams = &self.gr().fams;
        let &[x] = fams[f as usize].notify.as_slice() else { return None; };
        let target = &fams[fam_of(x) as usize];
        if slot_of(x) == WHOLE || target.kind != Kind::Sum { return None; }
        // SAFETY: the graph owns this boxed column for the entire edit.
        Some(unsafe { &*target.ops })
    }

    /// Edit existing entries in caller order, skipping absent keys and
    /// visiting duplicates each time. Increasing keys share a search cursor.
    /// Each visit notifies readers just like [`get_mut`](Self::get_mut).
    ///
    /// ```
    /// craft_planes::root(|cx| {
    ///     let rows = cx.keyed::<u32, i32>();
    ///     cx.insert(rows, 2, 10);
    ///     cx.update_keys(rows, &[1, 2, 2], |_, v| *v += 1);
    ///     assert_eq!(cx.get(rows, &2), Some(&12));
    /// });
    /// ```
    pub fn update_keys<K: Ord + Clone, V, H: Under<B>>(
        &mut self, c: Keyed<K, V, H>, keys: &[K], mut update: impl FnMut(&K, &mut V)
    ) {
        if let [key] = keys {
            if let Some(value) = self.get_mut(c, key) { update(key, value); }
            return;
        }
        if keys.is_empty() { return; }
        self.before_write();
        let f = fam_of(c.of(self));
        let col = self.keyed_col::<K, V>(f);
        let mut cursor = sorted::Cursor::default();
        // The callback cannot pull a result or change subscriptions while
        // we hold the context. After the first present key wakes readers,
        // a sole fold stays dirty until at least the end of this call.
        let sole = self.sole_sink(f);
        let mut sink = None;
        for key in keys {
            let Some(s) = col.index.seek(&mut cursor, key) else { continue; };
            let Some(value) = self.edit_slot(f, s, &mut col.vals[s as usize], sink) else { continue; };
            sink = sole;
            update(key, value);
        }
        self.after_write();
    }

    /// Removes every entry `keep` refuses, asked in [`iter`](Self::iter)'s
    /// order; how many went. Each goes as
    /// [`remove`](Self::remove) takes it: `cx.retain(tasks, |_, t| !t.done)`.
    pub fn retain<K: Ord + Clone, V, H: Under<B>>(&mut self, c: Keyed<K, V, H>, mut keep: impl FnMut(&K, &V) -> bool) -> usize {
        let gone: Vec<K> = self.iter(c).filter(|(k, v)| !keep(k, v)).map(|(k, _)| k.clone()).collect();
        for key in &gone { self.remove(c, key); }
        gone.len()
    }

    /// Removes `key`'s entry; its value, if it had one. Sums take off its
    /// value, and rules that read the key run again (and see it missing).
    pub fn remove<K: Ord + Clone, V, H: Under<B>>(&mut self, c: Keyed<K, V, H>, key: &K) -> Option<V> {
        self.before_write();
        let f = fam_of(c.of(self));
        let col = self.keyed_col::<K, V>(f);
        let s = col.index.get(key)?;
        if !self.g.get_mut().fams[f as usize].marks.get(PRESENT, s) { return None; }
        // The sinks see the value it had, then it goes.
        let old = col.vals[s as usize].as_ptr() as *const ();
        self.note_whole(f, s, Some(old));
        self.entry_gone(f, s);
        // SAFETY: the entry was present (now marked gone): read out once.
        let v = unsafe { col.vals[s as usize].assume_init_read() };
        self.changed(id(f, s));
        self.members_changed(f);
        self.after_write();
        Some(v)
    }

    /// The keys of `c`, sorted ([`iter`](Self::iter) goes by when they were
    /// added): read from its index, which keeps them so, without a sort.
    pub fn keys_in_order<C: Collection<B>>(&self, c: C) -> Vec<C::K> where C::K: Ord + Clone {
        let f = c.fam_in(self);
        if C::PRODUCED { self.fetch(project::producer(f)); }
        self.read_whole(f);
        let col = self.keyed_ref::<C::K, C::V>(f);
        let present = self.gr().fams[f as usize].marks.plane(PRESENT);
        match col.index.in_order() {
            Some(entries) => entries.filter(|&(_, s)| present.contains(s)).map(|(k, _)| k.clone()).collect(),
            None => {
                let mut keys: Vec<C::K> = col.keys.iter().enumerate().filter(|&(s, _)| present.contains(s as u32)).map(|(_, k)| k.clone()).collect();
                keys.sort_unstable();
                keys
            }
        }
    }

    /// Iterate over the current entries, in the order they were added: a
    /// write to one leaves it where it is, and a key removed and added again
    /// comes last ([`keys_in_order`](Self::keys_in_order) goes by key). A
    /// projection's, in the order its rule first gave them: a run that keeps
    /// a key keeps its place. For a result maintained across edits, start
    /// with [`Keyed::incremental_iter`] or [`Projection::incremental_iter`].
    ///
    /// ```
    /// craft_planes::root(|cx| {
    ///     let tasks = cx.keyed::<u32, &str>();
    ///     for (id, name) in [(7, "wash"), (2, "dry"), (5, "fold")] { cx.insert(tasks, id, name); }
    ///     cx.remove(tasks, &7);
    ///     cx.insert(tasks, 1, "iron");
    ///     assert_eq!(cx.iter(tasks).map(|(id, _)| *id).collect::<Vec<_>>(), [2, 5, 1]);
    /// });
    /// ```
    pub fn iter<'a, C: Collection<B>>(&'a self, c: C) -> impl Iterator<Item = (&'a C::K, &'a C::V)> where C::K: Ord + Clone + 'a, C::V: 'a {
        let f = c.fam_in(self);
        if C::PRODUCED { self.fetch(project::producer(f)); }
        self.read_whole(f);
        self.entries(f).map(|(_, k, v)| (k, v))
    }

    /// Collection family `f`'s entries, each with its slot, in the order they
    /// came in.
    #[inline]
    fn entries<'a, K: 'a, V: 'a>(&'a self, f: u32) -> impl Iterator<Item = (u32, &'a K, &'a V)> {
        let col = self.keyed_ref::<K, V>(f);
        // (These two, not `col`: a loop that asks for a missing key writes to
        // the rest of it.)
        let (keys, vals) = (&col.keys, &col.vals);
        // SAFETY: an entry's slot holds a value, and `&Cx` takes none away.
        self.slots_in_order(f, col).map(move |s| (s, &keys[s as usize], unsafe { vals[s as usize].assume_init_ref() }))
    }

    /// The slots of its entries, in that order.
    #[inline]
    fn slots_in_order<'a, K, V>(&self, f: u32, col: &'a KeyedData<K, V>) -> impl Iterator<Item = u32> + use<'a, M, B, K, V> {
        match col.came.linked() {
            None => {
                let present = self.gr().fams[f as usize].marks.plane(PRESENT);
                InOrder::Slots((0..col.keys.len() as u32).filter(move |&s| present.contains(s)))
            }
            Some(slots) => InOrder::Linked(slots),
        }
    }
}

// ---------------------------------------------------------------- maps

impl<M: Mode, B: Brand> Cx<M, B> {
    /// A value per item of `source` (FAMILIES.md step C): `f` of its key
    /// and value and the cells it reads.
    /// - Over a collection (or a projection): a map. Member `k` is computed
    ///   when read and kept: a write to entry `k` raises it alone (an edge
    ///   per entry, kept by the collection's writes: no reader lists), and
    ///   it runs again when a cell it read changes. Over a projection a
    ///   member reads the producer first.
    /// - Over a map: a map over the same collection, member `k` reading the
    ///   source's member `k`.
    /// - Over a family: a family, member `k` reading the source's.
    ///
    /// Shared by the members, which `settle` may run on several threads:
    /// `Sync` too in a shared context.
    pub fn map<S: MapSource<M, B>, W: PartialEq + Shares<M> + Outlives<B>, F: Fn(&Cx<M, B>, &S::K, &S::V) -> W + Shares<M> + Outlives<B>>(&mut self, source: S, f: F) -> S::Out<W> { source.map_in(self, f) }

    /// A map over collection family `src` with task `task`.
    fn map_over<K, V, W, T, const P: bool>(&mut self, src: u32, task: T) -> Id where DerivedCol<Over<K, V, P>, W, T>: Ops<M, B> {
        self.before_write();
        let col = Box::new(DerivedCol::<Over<K, V, P>, W, T> { space: Over { src, fam: 0, _kv: PhantomData }, vals: Chunks::new(), task });
        let m = self.new_fam(Kind::Member, col);
        let g = self.g.get_mut();
        // SAFETY: just made, a `DerivedCol<Over<K, V, P>, W, T>`.
        unsafe { (*(g.fams[m as usize].ops as *mut DerivedCol<Over<K, V, P>, W, T>)).space.fam = m };
        g.fams[src as usize].notify.push(id(m, WHOLE));
        self.fam_over(m, &[src]);
        id(m, WHOLE)
    }

    /// Map `m`'s member for entry slot `s`, made if need be (with those
    /// before it: a map's slots are its source's).
    #[inline]
    fn map_member<W>(&self, m: u32, s: u32) -> Id {
        if s as usize >= self.gr().fams[m as usize].readers.len() { self.map_grow::<W>(m, s) }
        id(m, s)
    }

    /// Map member `x`'s value, just fetched, its entry there.
    #[inline(always)]
    fn mapped_value<T>(&self, x: Id) -> &T {
        if !self.gr().fams[fam_of(x) as usize].marks.get(PRESENT, slot_of(x)) { self.map_again(x) }
        self.derived_value(x)
    }

    /// The member last ran while its entry was away. In a map that ended,
    /// nothing tells it that the entry is back.
    #[cold]
    fn map_again(&self, x: Id) {
        #[cfg(feature = "std")]
        if self.gr().running == PAR { par::conflict() }
        self.g().fams[fam_of(x) as usize].marks.dirty(slot_of(x));
        self.fetch(x);
        assert!(self.gr().fams[fam_of(x) as usize].marks.get(PRESENT, slot_of(x)), "a map used after its scope was disposed");
    }

    #[cold]
    fn map_grow<W>(&self, m: u32, s: u32) {
        #[cfg(feature = "std")]
        if self.gr().running == PAR { par::conflict() }
        let fam = &mut self.g().fams[m as usize];
        // SAFETY: a map's column begins with its space then its values
        // (`repr(C)`); `Over`'s size does not depend on `K, V`.
        let vals = unsafe { &(*(fam.ops as *const dyn Ops<M, B> as *const DerivedCol<Over<(), (), false>, W, ()>)).vals };
        while fam.readers.len() <= s as usize {
            let n = vals.push(MaybeUninit::uninit());
            fam.slot();
            fam.marks.set(DIRTY, n);
        }
    }

    /// Map `m`'s value for `key`, if the collection has the key (a rule
    /// reading a missing key reads the whole collection, as `get`).
    pub fn map_get<'a, Mp: MapOf<B>>(&'a self, m: Mp, key: &Mp::K) -> Option<&'a Mp::W> where Mp::K: Ord + Clone + 'a, Mp::W: 'a {
        let mf = m.fam_in(self);
        let src = self.map_src(mf);
        // Over a projection: its producer first (the entries it writes).
        if Mp::PRODUCED { self.fetch(project::producer(src)) }
        let d = self.keyed_ref::<Mp::K, ()>(src);
        match d.index.get(key) {
            Some(s) if self.gr().fams[src as usize].marks.get(PRESENT, s) => {
                let x = self.map_member::<Mp::W>(mf, s);
                self.fetch(x);
                Some(self.mapped_value::<Mp::W>(x))
            }
            _ => { self.read_whole(src); None }
        }
    }

    /// Map `m`'s entries, `(key, value)`, in the collection's order (`iter`'s):
    /// a group read (the rule runs again when an entry comes or goes, or a
    /// value read changes).
    #[inline(always)]
    pub fn map_iter<'a, Mp: MapOf<B>>(&'a self, m: Mp) -> impl Iterator<Item = (&'a Mp::K, &'a Mp::W)> where Mp::K: Ord + Clone + 'a, Mp::W: 'a {
        let mf = m.fam_in(self);
        let src = self.map_src(mf);
        if Mp::PRODUCED { self.fetch(project::producer(src)) }
        self.read_whole(src);
        let d = self.keyed_ref::<Mp::K, ()>(src);
        let n = d.keys.len() as u32;
        if n > 0 { self.map_member::<Mp::W>(mf, n - 1); }
        let slots = match d.came.linked() { None => InOrder::Slots(0..n), Some(slots) => InOrder::Linked(slots) };
        MapIter { cx: self, mf, src, keys: &d.keys, slots, _w: PhantomData }
    }

    /// The collection map family `m` is over.
    fn map_src(&self, m: u32) -> u32 {
        // SAFETY: a map's column begins with its `Over` (`repr(C)`), whose
        // layout does not depend on `K, V, P`.
        unsafe { (*(self.gr().fams[m as usize].ops as *const dyn Ops<M, B> as *const Over<(), (), false>)).src }
    }
}

/// What `cx.map` maps: a collection or projection (a map), a map (a map
/// over the same collection), a family (a family).
pub trait MapSource<M: Mode, B: Brand>: Copy {
    /// Its keys.
    type K;
    /// Its values.
    type V;
    /// What the map is.
    type Out<W>;
    #[doc(hidden)]
    fn map_in<W: PartialEq + Shares<M> + Outlives<B>, F: Fn(&Cx<M, B>, &Self::K, &Self::V) -> W + Shares<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, f: F) -> Self::Out<W>;
}

impl<M: Mode, B: Brand, H: Under<B>, K: Ord + Clone + Shares<M> + Outlives<B>, V: Shares<M> + Outlives<B>> MapSource<M, B> for Keyed<K, V, H> {
    type K = K;
    type V = V;
    type Out<W> = Map<K, W, B>;
    fn map_in<W: PartialEq + Shares<M> + Outlives<B>, F: Fn(&Cx<M, B>, &K, &V) -> W + Shares<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, f: F) -> Map<K, W, B> {
        let src = fam_of(self.of(cx));
        let m = cx.map_over::<K, V, W, PerEntry<F, B::Around>, false>(src, PerEntry(f, Around::here()));
        Map::at(m, cx)
    }
}

impl<M: Mode, B: Brand, H: Under<B>, K: Ord + Clone + Shares<M> + Outlives<B>, V: Shares<M> + Outlives<B>> MapSource<M, B> for Projection<K, V, H> {
    type K = K;
    type V = V;
    type Out<W> = ProjectedMap<K, W, B>;
    fn map_in<W: PartialEq + Shares<M> + Outlives<B>, F: Fn(&Cx<M, B>, &K, &V) -> W + Shares<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, f: F) -> ProjectedMap<K, W, B> {
        let src = <Self as project::Collection<B>>::fam_in(self, cx);
        let m = cx.map_over::<K, V, W, PerEntry<F, B::Around>, true>(src, PerEntry(f, Around::here()));
        ProjectedMap::at(m, cx)
    }
}

impl<M: Mode, B: Brand, H: Under<B>, K: Ord + Clone + Shares<M> + Outlives<B>, W0: Shares<M> + Outlives<B>> MapSource<M, B> for Map<K, W0, H> {
    type K = K;
    type V = W0;
    type Out<W> = Map<K, W, B>;
    fn map_in<W: PartialEq + Shares<M> + Outlives<B>, F: Fn(&Cx<M, B>, &K, &W0) -> W + Shares<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, f: F) -> Map<K, W, B> {
        let from = fam_of(self.of(cx));
        let src = cx.map_src(from);
        let m = cx.map_over::<K, (), W, _, false>(src, PerMapped { f, around: B::Around::here(), from, _w: PhantomData::<fn() -> W0> });
        cx.fam_over(fam_of(m), &[from]);
        Map::at(m, cx)
    }
}

impl<M: Mode, B: Brand, H: Under<B>, K: Ord + Clone + Shares<M> + Outlives<B>, W0: Shares<M> + Outlives<B>> MapSource<M, B> for ProjectedMap<K, W0, H> {
    type K = K;
    type V = W0;
    type Out<W> = ProjectedMap<K, W, B>;
    fn map_in<W: PartialEq + Shares<M> + Outlives<B>, F: Fn(&Cx<M, B>, &K, &W0) -> W + Shares<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, f: F) -> ProjectedMap<K, W, B> {
        let from = fam_of(self.of(cx));
        let src = cx.map_src(from);
        let m = cx.map_over::<K, (), W, _, true>(src, PerMapped { f, around: B::Around::here(), from, _w: PhantomData::<fn() -> W0> });
        cx.fam_over(fam_of(m), &[from]);
        ProjectedMap::at(m, cx)
    }
}

impl<M: Mode, B: Brand, H: Under<B>, K: Ord + Clone + Shares<M> + Outlives<B>, V: PartialEq + Shares<M> + Outlives<B>> MapSource<M, B> for Family<K, V, H> {
    type K = K;
    type V = V;
    type Out<W> = Family<K, W, B>;
    fn map_in<W: PartialEq + Shares<M> + Outlives<B>, F: Fn(&Cx<M, B>, &K, &V) -> W + Shares<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, f: F) -> Family<K, W, B> {
        let source = self;
        // The handle captured is `Copy` data (ids): it shares and outlives
        // as the key and value types do.
        cx.family_in(move |cx: &Cx<M, B>, k: &K| f(cx, k, cx.at(source, k)))
    }
}

/// `map_iter`'s iterator: the present entries' keys and members, each
/// member brought up to date and read. (A named type, its `next` inlined:
/// as closures, they stopped being inlined into the caller's loop once
/// `map_iter` took any map handle, 6.6% on `map`.)
struct MapIter<'a, M: Mode, B: Brand, K, W> { cx: &'a Cx<M, B>, mf: u32, src: u32, keys: &'a Held<K>, slots: InOrder<core::ops::Range<u32>, Linked<'a>>, _w: PhantomData<fn() -> W> }

impl<'a, M: Mode, B: Brand, K, W: 'a> Iterator for MapIter<'a, M, B, K, W> {
    type Item = (&'a K, &'a W);
    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        let (cx, src) = (self.cx, self.src);
        let s = match &mut self.slots {
            InOrder::Slots(slots) => slots.find(|&s| cx.gr().fams[src as usize].marks.get(PRESENT, s)),
            InOrder::Linked(slots) => slots.next(),
        }?;
        let x = id(self.mf, s);
        cx.fetch(x);
        Some((&self.keys[s as usize], cx.mapped_value::<W>(x)))
    }
    /// The whole pass in one loop (as `Filter`'s and `Map`'s `fold`).
    #[inline(always)]
    fn fold<Acc, G: FnMut(Acc, Self::Item) -> Acc>(self, init: Acc, mut g: G) -> Acc {
        let MapIter { cx, mf, src, keys, slots, .. } = self;
        let slots = match slots { InOrder::Slots(slots) => slots, InOrder::Linked(slots) => return fold_linked(cx, mf, keys, slots, init, g) };
        slots.fold(init, move |acc, s| {
            if !cx.gr().fams[src as usize].marks.get(PRESENT, s) { return acc; }
            let x = id(mf, s);
            cx.fetch(x);
            g(acc, (&keys[s as usize], cx.mapped_value::<W>(x)))
        })
    }
}

/// `MapIter`'s `fold`, by the links: apart, so that the other's loop stays
/// inlined.
#[inline(never)]
fn fold_linked<'a, M: Mode, B: Brand, K, W: 'a, Acc>(cx: &'a Cx<M, B>, mf: u32, keys: &'a Held<K>, slots: Linked<'a>, init: Acc, mut g: impl FnMut(Acc, (&'a K, &'a W)) -> Acc) -> Acc {
    slots.fold(init, move |acc, s| {
        let x = id(mf, s);
        cx.fetch(x);
        g(acc, (&keys[s as usize], cx.mapped_value::<W>(x)))
    })
}

/// A map, as a group: as `map_iter` without the values.
impl<B: Brand, H: Under<B>, K: Ord + Clone, W> Depend<B> for Map<K, W, H> {
    fn depend_in<M: Mode>(self, cx: &Cx<M, B>) { cx.map_iter(self).for_each(drop) }
}
impl<B: Brand, H: Under<B>, K: Ord + Clone, W> Depend<B> for ProjectedMap<K, W, H> {
    fn depend_in<M: Mode>(self, cx: &Cx<M, B>) { cx.map_iter(self).for_each(drop) }
}

/// For tests: bytes of a graph's own tables (not the columns).
#[doc(hidden)]
pub fn __sizes() -> (usize, usize) { (core::mem::size_of::<Fam<Local, Dynamic>>(), core::mem::size_of::<Set>()) }

/// A handle by reference reads as the handle: `cx[&h]` is `cx[h]`, for
/// code that keeps handles behind references.
macro_rules! index_by_ref {
    ($($ty:ident),*) => {$(
        impl<'e, M: Mode, B: Brand, H: Under<B>, T> Index<&'e $ty<T, H>> for Cx<M, B> where Self: Index<$ty<T, H>> {
            type Output = <Self as Index<$ty<T, H>>>::Output;
            #[inline(always)]
            fn index(&self, h: &'e $ty<T, H>) -> &Self::Output { &self[*h] }
        }
    )*};
}
index_by_ref!(Input, State, Derived, Writable);

crate::__lens_place!(write [T, H: Brand] Input<T, H>);
crate::__lens_place!(write ['e, T, H: Brand] &'e Input<T, H>);
crate::__lens_place!(write [T, H: Brand] State<T, H>);
crate::__lens_place!(write ['e, T, H: Brand] &'e State<T, H>);
crate::__lens_place!(write [T, H: Brand] Derived<T, H>);
crate::__lens_place!(write ['e, T, H: Brand] &'e Derived<T, H>);
crate::__lens_place!(write [T, H: Brand] Writable<T, H>);
crate::__lens_place!(write ['e, T, H: Brand] &'e Writable<T, H>);
crate::__lens_place!(write [T, H: Brand] Async<T, H>);
crate::__lens_place!(write ['e, K, V, H: Brand] &'e crate::Entry<K, V, H>);
crate::__lens_place!(write [R, F, H: Brand] crate::Field<R, F, H>);

impl<'e, M: Mode, B: Brand, H: Under<B>, T> IndexMut<&'e Input<T, H>> for Cx<M, B> {
    #[inline(always)]
    fn index_mut(&mut self, h: &'e Input<T, H>) -> &mut T { &mut self[*h] }
}

impl<'e, M: Mode, B: Brand, H: Under<B>, T> IndexMut<&'e Writable<T, H>> for Cx<M, B> {
    #[inline(always)]
    fn index_mut(&mut self, h: &'e Writable<T, H>) -> &mut T { &mut self[*h] }
}
