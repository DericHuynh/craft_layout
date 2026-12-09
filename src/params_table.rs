//! Interned layout parameters: elements built alike share one
//! [`LayoutParams`] (over a kilobyte), and each node holds a 4-byte id.
//!
//! Entries are reference counted and compared bit for bit
//! (`SameInput`). A lookup checks the entry last found, then the entries
//! whose fingerprint (a hash of a few fields `SameInput` compares) is the
//! same; a miss adds an entry (reusing freed ones). A list whose rows hold
//! a dozen kinds of element keeps a dozen entries, however long it is. A
//! tree whose nodes all differ costs four bytes more per node than storing
//! the params inline.
#![allow(unexpected_cfgs)]

#[cfg(not(verus_keep_ghost))]
use crate::LayoutParams;
#[cfg(not(verus_keep_ghost))]
use crate::incremental::SameInput;
#[cfg(not(verus_keep_ghost))]
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// An interned entry ([`ParamsTable`]): its index plus one, so it is never zero and an
/// `Option` around a record holding one needs no tag.
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParamsId(core::num::NonZeroU32);

/// The proofs see the id's word; only native builds need its niche.
#[cfg(verus_keep_ghost)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ParamsId(pub u32);

#[cfg(not(verus_keep_ghost))]
impl ParamsId {
    #[inline(always)]
    fn new(index: u32) -> Self {
        match core::num::NonZeroU32::new(index.wrapping_add(1)) {
            Some(id) => Self(id),
            None => Self(core::num::NonZeroU32::MAX),
        }
    }

    #[inline(always)]
    fn index(self) -> usize {
        self.0.get() as usize - 1
    }
}

/// A hash of fields `SameInput` compares by their bits (sizes' and
/// arrangements' variants, paddings, flags): params alike have the same
/// one. It only narrows the entries a lookup compares.
#[cfg(not(verus_keep_ghost))]
fn fingerprint(p: &LayoutParams) -> u64 {
    use core::hash::{Hash, Hasher};
    struct Fx(u64);
    impl Hasher for Fx {
        fn finish(&self) -> u64 { self.0 }
        fn write(&mut self, bytes: &[u8]) { for &b in bytes { self.write_u64(u64::from(b)); } }
        fn write_u64(&mut self, x: u64) { self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x517c_c1b7_2722_0a95); }
        fn write_u32(&mut self, x: u32) { self.write_u64(u64::from(x)); }
        fn write_usize(&mut self, x: usize) { self.write_u64(x as u64); }
        fn write_isize(&mut self, x: isize) { self.write_u64(x as u64); }
    }
    use core::mem::discriminant;
    let mut h = Fx(0);
    let r = &p.rules;
    discriminant(&r.size.x).hash(&mut h);
    discriminant(&r.size.y).hash(&mut h);
    h.write_u64(u64::from(r.min.x.is_some()) | u64::from(r.min.y.is_some()) << 1 | u64::from(r.max.x.is_some()) << 2 | u64::from(r.max.y.is_some()) << 3);
    for v in r.padding.x.iter().chain(&r.padding.y) { h.write_u64(v.to_bits() as u64); }
    discriminant(&p.layout.arrangement).hash(&mut h);
    discriminant(&p.measure.text).hash(&mut h);
    h.write_u64(u64::from(p.item.free_placement) | u64::from(p.node.disabled) << 1);
    h.finish()
}

#[cfg(not(verus_keep_ghost))]
/// Interned [`LayoutParams`]: what a tree keeps for each node is a 4-byte
/// [`ParamsId`], and nodes built alike share one entry.
#[derive(Debug, Clone, Default)]
pub struct ParamsTable {
    entries: Vec<LayoutParams>,
    /// Each entry's rare parameters (`LayoutParams::extensions`), computed
    /// once when it is interned: what the batch fast paths check per node.
    extensions: Vec<crate::declarations::Extensions>,
    counts: Vec<u32>,
    free: Vec<u32>,
    /// The entry last found or added.
    last: u32,
    /// Entries by fingerprint (`fingerprint`); a freed one stays listed
    /// until it is reused.
    index: alloc::collections::BTreeMap<u64, Vec<u32>>,
}

#[cfg(not(verus_keep_ghost))]
impl ParamsTable {
    /// An empty table.
    pub fn new() -> Self {
        Self::default()
    }

    /// The params `id` names.
    #[inline]
    pub fn get(&self, id: ParamsId) -> &LayoutParams {
        &self.entries[id.index()]
    }

    /// An id for `params`, holding one more reference.
    pub fn intern(&mut self, params: &LayoutParams) -> ParamsId {
        let live = |table: &Self, slot: u32| {
            let index = slot as usize;
            index < table.entries.len() && table.counts[index] > 0 && table.entries[index].same_input(params)
        };
        if live(self, self.last) {
            self.counts[self.last as usize] += 1;
            return ParamsId::new(self.last);
        }
        let print = fingerprint(params);
        if let Some(&slot) = self.index.get(&print).and_then(|slots| slots.iter().find(|&&slot| live(self, slot))) {
            self.counts[slot as usize] += 1;
            self.last = slot;
            return ParamsId::new(slot);
        }
        let slot = match self.free.pop() {
            Some(slot) => {
                // Listed under its old params' fingerprint until now.
                let old = fingerprint(&self.entries[slot as usize]);
                if let Some(slots) = self.index.get_mut(&old) {
                    slots.retain(|&s| s != slot);
                    if slots.is_empty() { self.index.remove(&old); }
                }
                self.entries[slot as usize] = *params;
                self.extensions[slot as usize] = params.extensions();
                self.counts[slot as usize] = 1;
                slot
            }
            None => {
                self.entries.push(*params);
                self.extensions.push(params.extensions());
                self.counts.push(1);
                (self.entries.len() - 1) as u32
            }
        };
        self.index.entry(print).or_default().push(slot);
        self.last = slot;
        ParamsId::new(slot)
    }

    /// Drop a reference.
    pub fn release(&mut self, id: ParamsId) {
        let index = id.index();
        if let Some(count) = self.counts.get_mut(index)
            && *count > 0
        {
            *count -= 1;
            if *count == 0 {
                self.free.push(index as u32);
            }
        }
    }

    /// Replace `id`'s params with `params`: the new id.
    pub fn replace(&mut self, id: ParamsId, params: &LayoutParams) -> ParamsId {
        if self.get(id).same_input(params) {
            return id;
        }
        let new = self.intern(params);
        self.release(id);
        new
    }
}

#[cfg(not(verus_keep_ghost))]
/// A column of interned params by row: what the batch frame keeps for its
/// nodes. Reads index like a slice.
#[derive(Debug, Clone, Default)]
pub(crate) struct ParamsColumn {
    ids: Vec<ParamsId>,
    table: ParamsTable,
}

#[cfg(not(verus_keep_ghost))]
impl ParamsColumn {
    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.ids.len()
    }

    #[inline]
    pub(crate) fn get(&self, row: usize) -> Option<&LayoutParams> {
        self.ids.get(row).map(|&id| self.table.get(id))
    }

    /// Row `row`'s rare parameters (`LayoutParams::extensions`), kept with
    /// its interned entry.
    #[inline]
    pub(crate) fn extensions(&self, row: usize) -> crate::declarations::Extensions {
        self.table.extensions[self.ids[row].index()]
    }

    pub(crate) fn push(&mut self, params: &LayoutParams) {
        let id = self.table.intern(params);
        self.ids.push(id);
    }

    pub(crate) fn set(&mut self, row: usize, params: &LayoutParams) {
        let id = self.ids[row];
        self.ids[row] = self.table.replace(id, params);
    }

    /// Edit row `row`'s params.
    pub(crate) fn update(&mut self, row: usize, f: impl FnOnce(&mut LayoutParams)) {
        let mut params = self[row];
        f(&mut params);
        self.set(row, &params);
    }

    pub(crate) fn truncate(&mut self, len: usize) {
        while self.ids.len() > len {
            if let Some(id) = self.ids.pop() {
                self.table.release(id);
            }
        }
    }

    pub(crate) fn clear(&mut self) {
        self.truncate(0);
    }

    pub(crate) fn try_reserve(&mut self, additional: usize) -> Result<(), alloc::collections::TryReserveError> {
        self.ids.try_reserve(additional)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &LayoutParams> + '_ {
        self.ids.iter().map(|&id| self.table.get(id))
    }

    /// Rows `range`, in order.
    pub(crate) fn range(&self, range: core::ops::Range<usize>) -> impl Iterator<Item = &LayoutParams> + '_ {
        self.ids[range].iter().map(|&id| self.table.get(id))
    }

    /// Grow with `fill` or shrink to `len` rows.
    pub(crate) fn resize(&mut self, len: usize, fill: &LayoutParams) {
        self.truncate(len);
        while self.ids.len() < len {
            self.push(fill);
        }
    }
}

#[cfg(not(verus_keep_ghost))]
impl core::ops::Index<usize> for ParamsColumn {
    type Output = LayoutParams;

    #[inline]
    fn index(&self, row: usize) -> &LayoutParams {
        self.table.get(self.ids[row])
    }
}
