//! The batch frame's row of each node, by the node key's slot index: a dense
//! column of 4-byte rows (`NO_ROW` where a slot has none).
//!
//! Verified with Verus (`proofs/robust_order.rs`): a lookup finds the row last
//! inserted for exactly that slot, inserting or removing a slot changes only
//! that slot's entry, and the count is the number of live entries.
//!
//! Keys carry no generation, and the tree reuses a freed slot only after the
//! next solve, by which time the frame has dropped the removed node's row
//! (a structural edit recaptures, or a tail removal removes its keys), so a
//! slot names at most one live node of the frame.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use alloc::vec::Vec;
#[cfg(not(verus_keep_ghost))]
use alloc::collections::TryReserveError;
#[cfg(not(verus_keep_ghost))]
use crate::layout_tree::arena::ArenaKey;
#[cfg(not(verus_keep_ghost))]
use super::NodeKey;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What a slot without a row holds.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const NO_ROW: u32 = u32::MAX;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug, Default))]
pub struct KeyIndex {
    pub rows: Vec<u32>,
    pub len: usize,
}

#[cfg(verus_keep_ghost)]
verus! {
/// The number of live entries.
pub open spec fn live(rows: Seq<u32>) -> nat
    decreases rows.len(),
{
    if rows.len() == 0 { 0 } else { live(rows.drop_last()) + if rows.last() == NO_ROW { 0nat } else { 1nat } }
}

impl KeyIndex {
    /// The count is the number of live entries.
    pub open spec fn inv(&self) -> bool {
        self.len == live(self.rows@)
    }

    /// The row of `slot`, if it has one.
    pub open spec fn row_of(&self, slot: int) -> Option<usize> {
        if 0 <= slot < self.rows@.len() && self.rows@[slot] != NO_ROW {
            Some(self.rows@[slot] as usize)
        } else {
            None
        }
    }
}

proof fn live_update(rows: Seq<u32>, i: int, row: u32)
    requires 0 <= i < rows.len(),
    ensures live(rows.update(i, row)) + (if rows[i] == NO_ROW { 0nat } else { 1nat })
        == live(rows) + (if row == NO_ROW { 0nat } else { 1nat }),
    decreases rows.len(),
{
    let updated = rows.update(i, row);
    if i == rows.len() - 1 {
        assert(updated.drop_last() =~= rows.drop_last());
    } else {
        live_update(rows.drop_last(), i, row);
        assert(updated.drop_last() =~= rows.drop_last().update(i, row));
    }
}

proof fn live_extend(rows: Seq<u32>, grown: Seq<u32>)
    requires grown.len() >= rows.len(), grown.subrange(0, rows.len() as int) == rows,
        forall|i: int| rows.len() <= i < grown.len() ==> (#[trigger] grown[i]) == NO_ROW,
    ensures live(grown) == live(rows),
    decreases grown.len(),
{
    if grown.len() > rows.len() {
        let init = grown.drop_last();
        assert(init.subrange(0, rows.len() as int) =~= rows) by {
            assert(grown.subrange(0, rows.len() as int) == rows);
        }
        live_extend(rows, init);
        assert(grown.last() == grown[grown.len() - 1]);
    } else {
        assert(grown =~= rows);
    }
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl KeyIndex {
    /// The row of `slot`.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(row => ensures row == self.row_of(slot as int), no_unwind))]
    pub fn row(&self, slot: usize) -> Option<usize> {
        if slot < self.rows.len() {
            let row = self.rows[slot];
            if row != NO_ROW {
                return Some(row as usize);
            }
        }
        None
    }

    /// Give `slot` row `row`, returning its previous row. Only `slot`'s
    /// entry changes.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(previous =>
        requires old(self).inv(), row != NO_ROW, old(self).len < usize::MAX, slot < usize::MAX,
        ensures
            final(self).inv(),
            previous == old(self).row_of(slot as int),
            final(self).row_of(slot as int) == Some(row as usize),
            forall|other: int| other != slot ==> #[trigger] final(self).row_of(other) == old(self).row_of(other),
    ))]
    pub fn insert_slot(&mut self, slot: usize, row: u32) -> Option<usize> {
        if slot >= self.rows.len() {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = self.rows@; }
            self.rows.resize(slot + 1, NO_ROW);
            #[cfg(verus_keep_ghost)]
            proof! {
                let grown = self.rows@;
                assert forall|i: int| before.len() <= i < grown.len() implies (#[trigger] grown[i]) == NO_ROW by {
                    assert(vstd::pervasive::cloned(NO_ROW, grown[i]));
                }
                assert(grown.subrange(0, before.len() as int) =~= before);
                live_extend(before, grown);
            }
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost rows = self.rows@; }
        let current = self.rows[slot];
        let previous = if current != NO_ROW { Some(current as usize) } else { None };
        if current == NO_ROW {
            self.len += 1;
        }
        self.rows[slot] = row;
        #[cfg(verus_keep_ghost)]
        proof! {
            live_update(rows, slot as int, row);
            assert forall|other: int| other != slot implies #[trigger] self.row_of(other) == old(self).row_of(other) by {
                if 0 <= other < self.rows@.len() { assert(self.rows@[other] == rows[other]); }
                if 0 <= other < rows.len() && other >= old(self).rows@.len() { assert(rows[other] == NO_ROW); }
                if 0 <= other < old(self).rows@.len() { assert(rows[other] == old(self).rows@[other]); }
            }
        }
        previous
    }

    /// Take `slot`'s row away, returning it. Only `slot`'s entry changes.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(removed =>
        requires old(self).inv(),
        ensures
            final(self).inv(),
            removed == old(self).row_of(slot as int),
            final(self).row_of(slot as int) is None,
            forall|other: int| other != slot ==> #[trigger] final(self).row_of(other) == old(self).row_of(other),
        no_unwind
    ))]
    pub fn remove_slot(&mut self, slot: usize) -> Option<usize> {
        if slot >= self.rows.len() {
            return None;
        }
        let current = self.rows[slot];
        if current == NO_ROW {
            return None;
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost rows = self.rows@; }
        #[cfg(verus_keep_ghost)]
        proof! { live_update(rows, slot as int, NO_ROW); }
        self.rows[slot] = NO_ROW;
        self.len -= 1;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|other: int| other != slot implies #[trigger] self.row_of(other) == old(self).row_of(other) by {
                if 0 <= other < self.rows@.len() { assert(self.rows@[other] == rows[other]); }
            }
        }
        Some(current as usize)
    }

    /// How many slots have rows.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(len => ensures len == self.len, no_unwind))]
    pub fn count(&self) -> usize {
        self.len
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures final(self).inv(), forall|slot: int| #[trigger] final(self).row_of(slot) is None,
    ))]
    pub fn clear(&mut self) {
        self.rows.clear();
        self.len = 0;
    }
}

#[cfg(not(verus_keep_ghost))]
impl KeyIndex {
    /// `key`'s row, if it has one.
    #[inline(always)]
    pub(in crate::layout_tree) fn get(&self, key: &NodeKey) -> Option<usize> {
        self.row(key.index())
    }

    /// Give `key` row `row`; the row it had, if any. Rows are frame rows,
    /// fewer than `u32::MAX`.
    #[inline]
    pub(in crate::layout_tree) fn insert(&mut self, key: NodeKey, row: usize) -> Option<usize> {
        self.insert_slot(key.index(), row as u32)
    }

    #[inline]
    pub(in crate::layout_tree) fn remove(&mut self, key: &NodeKey) -> Option<usize> {
        self.remove_slot(key.index())
    }

    #[inline]
    pub(in crate::layout_tree) fn len(&self) -> usize {
        self.count()
    }

    /// Reserve rows for slot indices below `slots`.
    pub(in crate::layout_tree) fn try_reserve(&mut self, slots: usize) -> Result<(), TryReserveError> {
        self.rows.try_reserve(slots.saturating_sub(self.rows.len()))
    }
}
