//! The tree's node storage: records in a vector, named by 4-byte keys.
//!
//! A key is a slot's index (stored plus one, so `Option<Key>` costs no more
//! than the key). Keys carry no generation: public handles check a node's
//! incarnation (`NodeId`), and a freed slot is reused only after the next
//! solve (`release`), so no key the scheduler holds from one frame names a
//! different node in the same frame.
//!
//! Verified with Verus (`proofs/arena.rs` mounts this file): every slot index
//! stays below `u32::MAX`, so the key encoding is injective; the live count
//! is the number of occupied slots; an insertion takes an empty slot, and
//! never one freed since the last `release`; and an operation changes only
//! the slot it names.
#![allow(unexpected_cfgs)]

#[cfg(not(verus_keep_ghost))]
use alloc::vec::Vec;
use core::marker::PhantomData;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Slot indices stay below this, so `index + 1` fits a nonzero `u32`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SLOT_LIMIT: usize = u32::MAX as usize;

/// The stored word of slot `index`.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(word =>
    requires index < SLOT_LIMIT,
    ensures word as int == index + 1, word >= 1,
    no_unwind
))]
pub(crate) fn encode(index: usize) -> u32 {
    index as u32 + 1
}

/// The slot index of a stored word.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(index =>
    requires word >= 1,
    ensures index as int == word - 1, index < SLOT_LIMIT,
    no_unwind
))]
pub(crate) fn decode(word: u32) -> usize {
    (word - 1) as usize
}

/// A 4-byte key into an [`Arena`].
#[cfg(not(verus_keep_ghost))]
pub(crate) trait ArenaKey: Copy + Eq {
    fn from_index(index: usize) -> Self;
    fn index(self) -> usize;
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) trait ArenaKey: Copy + Sized {
    spec fn spec_index(self) -> int;

    fn from_index(index: usize) -> (key: Self)
        requires index < SLOT_LIMIT,
        ensures key.spec_index() == index,
        no_unwind;

    fn index(self) -> (index: usize)
        ensures index == self.spec_index(), index < SLOT_LIMIT,
        no_unwind;
}
}

#[allow(unused_macros)]
macro_rules! arena_key {
    ($(#[$meta:meta])* $vis:vis struct $name:ident;) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        $vis struct $name(core::num::NonZeroU32);

        impl $crate::layout_tree::arena::ArenaKey for $name {
            #[inline(always)]
            fn from_index(index: usize) -> Self {
                // Arenas keep indices below `SLOT_LIMIT` (`Arena::try_reserve`),
                // where `encode` is nonzero.
                match core::num::NonZeroU32::new($crate::layout_tree::arena::encode(index)) {
                    Some(key) => Self(key),
                    None => Self(core::num::NonZeroU32::MAX),
                }
            }

            #[inline(always)]
            fn index(self) -> usize {
                $crate::layout_tree::arena::decode(self.0.get())
            }
        }

        impl $name {
            /// The key as a word: its index.
            #[inline(always)]
            #[allow(dead_code)]
            pub(crate) fn word(self) -> u64 {
                <Self as $crate::layout_tree::arena::ArenaKey>::index(self) as u64
            }

            #[inline(always)]
            #[allow(dead_code)]
            pub(crate) fn from_word(word: u64) -> Self {
                <Self as $crate::layout_tree::arena::ArenaKey>::from_index(word as usize)
            }
        }

        impl core::fmt::Debug for $name {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "{}({})", stringify!($name), <Self as $crate::layout_tree::arena::ArenaKey>::index(*self))
            }
        }
    };
}
#[cfg(not(verus_keep_ghost))]
pub(crate) use arena_key;

/// A reservation the arena declined: allocation failed, or the slots would
/// outgrow the key range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct Full;

#[cfg_attr(not(verus_keep_ghost), derive(Clone, Debug))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct Arena<K, V> {
    pub(crate) slots: Vec<Option<V>>,
    /// Slots free to reuse.
    pub(crate) free: Vec<u32>,
    /// Slots freed since the last `release`.
    pub(crate) retired: Vec<u32>,
    pub(crate) len: usize,
    pub(crate) _key: PhantomData<K>,
}

#[cfg(verus_keep_ghost)]
verus! {
/// How many slots hold values.
pub(crate) open spec fn occupied<V>(slots: Seq<Option<V>>) -> nat
    decreases slots.len(),
{
    if slots.len() == 0 { 0 } else { occupied(slots.drop_last()) + if slots.last() is Some { 1nat } else { 0nat } }
}

proof fn occupied_update<V>(slots: Seq<Option<V>>, i: int, value: Option<V>)
    requires 0 <= i < slots.len(),
    ensures occupied(slots.update(i, value)) + (if slots[i] is Some { 1nat } else { 0nat })
        == occupied(slots) + (if value is Some { 1nat } else { 0nat }),
    decreases slots.len(),
{
    let updated = slots.update(i, value);
    if i == slots.len() - 1 {
        assert(updated.drop_last() =~= slots.drop_last());
    } else {
        occupied_update(slots.drop_last(), i, value);
        assert(updated.drop_last() =~= slots.drop_last().update(i, value));
    }
}

proof fn occupied_push<V>(slots: Seq<Option<V>>, value: Option<V>)
    ensures occupied(slots.push(value)) == occupied(slots) + (if value is Some { 1nat } else { 0nat }),
{
    assert(slots.push(value).drop_last() =~= slots);
}

proof fn occupied_bound<V>(slots: Seq<Option<V>>)
    ensures occupied(slots) <= slots.len(),
    decreases slots.len(),
{
    if slots.len() > 0 { occupied_bound(slots.drop_last()); }
}

/// Every index a list holds names an empty slot, and no index appears twice.
pub(crate) open spec fn vacant_list<V>(slots: Seq<Option<V>>, list: Seq<u32>) -> bool {
    &&& forall|i: int| 0 <= i < list.len() ==> (#[trigger] list[i]) < slots.len() && slots[list[i] as int] is None
    &&& forall|i: int, j: int| 0 <= i < j < list.len() ==> #[trigger] list[i] != #[trigger] list[j]
}

impl<K: ArenaKey, V> Arena<K, V> {
    pub(crate) open spec fn inv(&self) -> bool {
        &&& self.slots@.len() <= SLOT_LIMIT
        &&& self.len == occupied(self.slots@)
        &&& vacant_list(self.slots@, self.free@)
        &&& vacant_list(self.slots@, self.retired@)
        &&& forall|i: int, j: int| 0 <= i < self.free@.len() && 0 <= j < self.retired@.len()
            ==> #[trigger] self.free@[i] != #[trigger] self.retired@[j]
    }

    /// How many more values fit without leaving the key range: the free
    /// slots, plus the slots below `SLOT_LIMIT` not yet made.
    pub(crate) open spec fn room(&self) -> int {
        self.free@.len() + (SLOT_LIMIT - self.slots@.len())
    }

    /// The slot `key` names, if it holds a value.
    pub(crate) open spec fn value(&self, key: K) -> Option<V> {
        let i = key.spec_index();
        if 0 <= i < self.slots@.len() { self.slots@[i] } else { None }
    }

    /// Slot `index` was freed since the last `release`.
    pub(crate) open spec fn retired_slot(&self, index: int) -> bool {
        exists|j: int| 0 <= j < self.retired@.len() && self.retired@[j] as int == index
    }
}

proof fn list_holds<V>(slots: Seq<Option<V>>, list: Seq<u32>, index: int)
    requires vacant_list(slots, list), 0 <= index < slots.len(), slots[index] is Some,
    ensures forall|j: int| 0 <= j < list.len() ==> list[j] as int != index,
{
    assert forall|j: int| 0 <= j < list.len() implies list[j] as int != index by {
        assert(slots[list[j] as int] is None);
    }
}
}

#[cfg(not(verus_keep_ghost))]
impl<K: ArenaKey, V> Default for Arena<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(verus_keep_ghost))]
impl<K: ArenaKey, V> core::ops::Index<K> for Arena<K, V> {
    type Output = V;

    #[inline]
    fn index(&self, key: K) -> &V {
        match self.get(key) {
            Some(value) => value,
            None => panic!("no value for this key"),
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<K: ArenaKey, V> Arena<K, V> {
    #[cfg_attr(verus_keep_ghost, verus_spec(arena =>
        ensures arena.inv(), arena.slots@.len() == 0, arena.free@.len() == 0, arena.retired@.len() == 0,
    ))]
    pub(crate) fn new() -> Self {
        Self { slots: Vec::new(), free: Vec::new(), retired: Vec::new(), len: 0, _key: PhantomData }
    }

    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(len => ensures len == self.len, no_unwind))]
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    /// One more than the largest index in use: the size of a column indexed
    /// by these keys.
    #[inline]
    #[allow(dead_code)]
    #[cfg_attr(verus_keep_ghost, verus_spec(bound => ensures bound == self.slots@.len(), no_unwind))]
    pub(crate) fn bound(&self) -> usize {
        self.slots.len()
    }

    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(value =>
        ensures match value {
            Some(found) => self.value(key) == Some(*found),
            None => self.value(key) is None,
        },
        no_unwind
    ))]
    pub(crate) fn get(&self, key: K) -> Option<&V> {
        let index = key.index();
        if index < self.slots.len() { self.slots[index].as_ref() } else { None }
    }

    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(found => ensures found == self.value(key) is Some, no_unwind))]
    pub(crate) fn contains_key(&self, key: K) -> bool {
        self.get(key).is_some()
    }

    /// Room for `additional` more values without allocating or leaving the
    /// key range. Changes no slot.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires old(self).inv(),
        ensures final(self).inv(),
            final(self).slots@ == old(self).slots@, final(self).free@ == old(self).free@,
            final(self).retired@ == old(self).retired@, final(self).len == old(self).len,
            result.is_ok() ==> final(self).room() >= additional,
    ))]
    pub(crate) fn try_reserve(&mut self, additional: usize) -> Result<(), Full> {
        let reusable = self.free.len();
        let fresh = additional.saturating_sub(reusable);
        if fresh > SLOT_LIMIT - self.slots.len() {
            return Err(Full);
        }
        if self.slots.try_reserve(fresh).is_err() {
            return Err(Full);
        }
        // A removal must be able to retire its slot without allocating.
        if self.retired.try_reserve(additional).is_err() {
            return Err(Full);
        }
        Ok(())
    }

    /// Insert `value` into an empty slot that `try_reserve` made room for,
    /// never one freed since the last `release`.
    #[cfg_attr(verus_keep_ghost, verus_spec(key =>
        requires old(self).inv(), old(self).room() >= 1, old(self).len < usize::MAX,
        ensures final(self).inv(),
            final(self).room() == old(self).room() - 1,
            final(self).len == old(self).len + 1,
            old(self).value(key) is None,
            !old(self).retired_slot(key.spec_index()),
            final(self).value(key) == Some(value),
            forall|other: K| other.spec_index() != key.spec_index()
                ==> #[trigger] final(self).value(other) == old(self).value(other),
            final(self).retired@ == old(self).retired@,
    ))]
    pub(crate) fn insert(&mut self, value: V) -> K {
        self.len += 1;
        match self.free.pop() {
            Some(slot) => {
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost slots = self.slots@; }
                #[cfg(verus_keep_ghost)]
                proof! {
                    let last = old(self).free@.len() - 1;
                    assert(old(self).free@[last] == slot);
                    occupied_update(slots, slot as int, Some(value));
                }
                self.slots[slot as usize] = Some(value);
                #[cfg(verus_keep_ghost)]
                proof! {
                    let last = old(self).free@.len() - 1;
                    assert forall|i: int| 0 <= i < self.free@.len() implies
                        (#[trigger] self.free@[i]) < self.slots@.len() && self.slots@[self.free@[i] as int] is None by {
                        assert(self.free@[i] == old(self).free@[i]);
                        assert(old(self).free@[i] != old(self).free@[last]);
                    }
                    assert forall|i: int| 0 <= i < self.retired@.len() implies
                        (#[trigger] self.retired@[i]) < self.slots@.len() && self.slots@[self.retired@[i] as int] is None by {
                        assert(old(self).retired@[i] != old(self).free@[last]);
                    }
                    assert forall|i: int, j: int| 0 <= i < j < self.free@.len() implies
                        #[trigger] self.free@[i] != #[trigger] self.free@[j] by {
                        assert(self.free@[i] == old(self).free@[i] && self.free@[j] == old(self).free@[j]);
                    }
                    assert forall|i: int, j: int| 0 <= i < self.free@.len() && 0 <= j < self.retired@.len() implies
                        #[trigger] self.free@[i] != #[trigger] self.retired@[j] by {
                        assert(self.free@[i] == old(self).free@[i]);
                    }
                    assert(!old(self).retired_slot(slot as int)) by {
                        assert forall|j: int| 0 <= j < old(self).retired@.len() implies
                            old(self).retired@[j] as int != slot as int by {
                            assert(old(self).free@[last] != old(self).retired@[j]);
                        }
                    }
                }
                K::from_index(slot as usize)
            }
            None => {
                let index = self.slots.len();
                #[cfg(verus_keep_ghost)]
                proof! { occupied_push(self.slots@, Some(value)); }
                self.slots.push(Some(value));
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert forall|i: int| 0 <= i < self.retired@.len() implies
                        (#[trigger] self.retired@[i]) < self.slots@.len() && self.slots@[self.retired@[i] as int] is None by {
                        assert(self.slots@[self.retired@[i] as int] == old(self).slots@[self.retired@[i] as int]);
                    }
                    assert(!old(self).retired_slot(index as int)) by {
                        assert forall|j: int| 0 <= j < old(self).retired@.len() implies
                            old(self).retired@[j] as int != index as int by {
                            assert(old(self).retired@[j] < old(self).slots@.len());
                        }
                    }
                }
                K::from_index(index)
            }
        }
    }

    /// Take `key`'s value out. Its slot is reused only after the next
    /// `release` (or never, if the retired list cannot grow).
    #[cfg_attr(verus_keep_ghost, verus_spec(removed =>
        requires old(self).inv(),
        ensures final(self).inv(),
            removed == old(self).value(key),
            final(self).value(key) is None,
            forall|other: K| other.spec_index() != key.spec_index()
                ==> #[trigger] final(self).value(other) == old(self).value(other),
            final(self).free@ == old(self).free@,
            final(self).room() >= old(self).room(),
            removed is Some ==> final(self).len == old(self).len - 1,
            removed is None ==> final(self).slots@ == old(self).slots@ && final(self).len == old(self).len,
    ))]
    pub(crate) fn remove(&mut self, key: K) -> Option<V> {
        let index = key.index();
        if index >= self.slots.len() || self.slots[index].is_none() {
            return None;
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost slots = self.slots@; }
        #[cfg(verus_keep_ghost)]
        proof! {
            occupied_update(slots, index as int, None);
            list_holds(slots, self.free@, index as int);
            list_holds(slots, self.retired@, index as int);
            occupied_bound(slots);
        }
        let mut value = None;
        self.slots.set_and_swap(index, &mut value);
        self.len -= 1;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|i: int| 0 <= i < self.free@.len() implies
                (#[trigger] self.free@[i]) < self.slots@.len() && self.slots@[self.free@[i] as int] is None by {}
            assert forall|i: int| 0 <= i < self.retired@.len() implies
                (#[trigger] self.retired@[i]) < self.slots@.len() && self.slots@[self.retired@[i] as int] is None by {}
        }
        if self.retired.try_reserve(1).is_ok() {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = self.retired@; }
            self.retired.push(index as u32);
            #[cfg(verus_keep_ghost)]
            proof! {
                let last = before.len() as int;
                assert(self.retired@[last] == index as u32);
                assert forall|i: int| 0 <= i < self.retired@.len() implies
                    (#[trigger] self.retired@[i]) < self.slots@.len() && self.slots@[self.retired@[i] as int] is None by {
                    if i < last { assert(self.retired@[i] == before[i]); }
                }
                assert forall|i: int, j: int| 0 <= i < j < self.retired@.len() implies
                    #[trigger] self.retired@[i] != #[trigger] self.retired@[j] by {
                    if j < last { assert(self.retired@[i] == before[i] && self.retired@[j] == before[j]); }
                    else { assert(self.retired@[i] == before[i]); }
                }
                assert forall|i: int, j: int| 0 <= i < self.free@.len() && 0 <= j < self.retired@.len() implies
                    #[trigger] self.free@[i] != #[trigger] self.retired@[j] by {
                    if j < last { assert(self.retired@[j] == before[j]); }
                }
            }
        }
        value
    }

    /// Make the slots freed since the last call reusable.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires old(self).inv(),
        ensures final(self).inv(),
            final(self).slots@ == old(self).slots@, final(self).len == old(self).len,
            final(self).room() >= old(self).room(),
    ))]
    pub(crate) fn release(&mut self) {
        if self.free.try_reserve(self.retired.len()).is_err() {
            return;
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost free = self.free@; let ghost retired = self.retired@; }
        self.free.append(&mut self.retired);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(self.free@ =~= free + retired);
            let n = free.len() as int;
            assert forall|i: int| 0 <= i < self.free@.len() implies
                (#[trigger] self.free@[i]) < self.slots@.len() && self.slots@[self.free@[i] as int] is None by {
                if i < n { assert(self.free@[i] == free[i]); } else { assert(self.free@[i] == retired[i - n]); }
            }
            assert forall|i: int, j: int| 0 <= i < j < self.free@.len() implies
                #[trigger] self.free@[i] != #[trigger] self.free@[j] by {
                if j < n { assert(self.free@[i] == free[i] && self.free@[j] == free[j]); }
                else if i < n { assert(self.free@[i] == free[i] && self.free@[j] == retired[j - n]); }
                else { assert(self.free@[i] == retired[i - n] && self.free@[j] == retired[j - n]); }
            }
        }
    }
}

#[cfg(not(verus_keep_ghost))]
impl<K: ArenaKey, V> Arena<K, V> {
    #[inline]
    pub(crate) fn get_mut(&mut self, key: K) -> Option<&mut V> {
        self.slots.get_mut(key.index())?.as_mut()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (K, &V)> + '_ {
        self.slots.iter().enumerate().filter_map(|(index, slot)| Some((K::from_index(index), slot.as_ref()?)))
    }

    pub(crate) fn keys(&self) -> impl Iterator<Item = K> + '_ {
        self.iter().map(|(key, _)| key)
    }
}

/// The `Vec` method vstd specifies, for native builds.
#[cfg(not(verus_keep_ghost))]
trait SlotVec<T> {
    fn set_and_swap(&mut self, index: usize, value: &mut T);
}

#[cfg(not(verus_keep_ghost))]
impl<T> SlotVec<T> for Vec<T> {
    /// Swap `value` with the element at `index` (vstd's `set_and_swap`).
    #[inline(always)]
    fn set_and_swap(&mut self, index: usize, value: &mut T) {
        core::mem::swap(&mut self[index], value);
    }
}

/// A value for each key, stored only for keys that set one: a column of the
/// arena's index space.
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Debug)]
pub(crate) struct Column<K, V> {
    values: Vec<Option<V>>,
    _key: PhantomData<K>,
}

#[cfg(not(verus_keep_ghost))]
impl<K: ArenaKey, V> Default for Column<K, V> {
    fn default() -> Self {
        Self { values: Vec::new(), _key: PhantomData }
    }
}

#[cfg(not(verus_keep_ghost))]
impl<K: ArenaKey, V> Column<K, V> {
    #[inline]
    pub(crate) fn get(&self, key: K) -> Option<&V> {
        self.values.get(key.index())?.as_ref()
    }

    /// The value for `key`, made with `make` when it has none. `None` when
    /// the column cannot grow.
    pub(crate) fn entry(&mut self, key: K, make: impl FnOnce() -> V) -> Option<&mut V> {
        let index = key.index();
        if index >= self.values.len() {
            self.values.try_reserve(index + 1 - self.values.len()).ok()?;
            self.values.resize_with(index + 1, || None);
        }
        Some(self.values[index].get_or_insert_with(make))
    }

    pub(crate) fn remove(&mut self, key: K) -> Option<V> {
        self.values.get_mut(key.index())?.take()
    }

    pub(crate) fn clear(&mut self) {
        self.values.clear();
    }
}
