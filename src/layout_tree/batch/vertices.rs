//! The schedule's vertices: one for each live slot, not one for each of a
//! node's `N_SLOTS` slots.
//!
//! The capture names a slot by its logical vertex, `row * N_SLOTS + slot`.
//! After it, each row's live slots take a block of consecutive vertices: the
//! row keeps its base and a mask of its live slots, and each vertex keeps its
//! row and slot. Vectors indexed by vertex (the order, the dependency rows,
//! the execution ranks, the ready flags) then hold only live slots.
//!
//! Numbering is append-only, as rows are: a row whose live slots are
//! unchanged keeps its vertices across captures, and one whose slots change
//! takes a new block at the end. The old block stays in the order, isolated,
//! as a removed row's does, so the order is repaired for appended vertices
//! only. A capture that finds more dead vertices than live ones numbers
//! afresh.
//!
//! Verified with Verus (`proofs/vertices.rs` mounts this file). Blocks are
//! disjoint and inside the vertex vector; a live vertex names a live slot of
//! its row at that slot's rank in the row's block; and after `assign` or
//! `assign_tail` every assigned row's slots are live, so `of` and `row` /
//! `slot` are inverse. `assign` keeps every block that starts below the old
//! vertex count (append-only numbering), and no vertex changes from one live
//! slot to another.
#![allow(unexpected_cfgs)]

use super::{BatchLayoutError, N_SLOTS};
#[cfg(not(verus_keep_ghost))]
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What a vertex that belongs to no live slot records.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(super) const DEAD: u32 = u32::MAX;
/// What a row without live slots records as its base.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(super) const NO_BLOCK: u32 = u32::MAX;
/// Rows stay below this, so a vertex packs its row above four slot bits,
/// never as `DEAD`, and a logical vertex fits 32 bits.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(super) const ROW_LIMIT: usize = 0x0fff_ffff;
/// Vertex counts stay below this, so block bases fit `u32` below `NO_BLOCK`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(super) const VERTEX_LIMIT: usize = 0xffff_ff00;
/// A row's mask has one bit for each of its slots.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(super) const MASK_LIMIT: u32 = 0x400;

#[cfg_attr(not(verus_keep_ghost), derive(Debug, Default, Clone))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(super) struct Vertices {
    /// Each row's first vertex, or `NO_BLOCK`.
    pub(super) base: Vec<u32>,
    /// Each row's live slots, one bit per slot.
    pub(super) mask: Vec<u16>,
    /// Each vertex's `row * 16 + slot`, or `DEAD`.
    pub(super) live: Vec<u32>,
    pub(super) dead: usize,
    /// The rows and vertices of the last full numbering (`assign`): a tail
    /// numbers rows from `base_rows` on, at vertices from `base_len` on.
    pub(super) base_rows: usize,
    pub(super) base_len: usize,
}

#[cfg(verus_keep_ghost)]
verus! {
pub(super) open spec fn bit(m: u32, i: u32) -> u32 { (m >> i) & 1u32 }

/// How many of `m`'s bits below `s` are set: a slot's rank in its block.
pub(super) open spec fn rank(m: u32, s: nat) -> nat
    decreases s,
{
    if s == 0 { 0 } else { rank(m, (s - 1) as nat) + bit(m, (s - 1) as u32) as nat }
}

pub(super) open spec fn ones(m: u32) -> nat { rank(m, 16) }

pub(super) open spec fn has(m: u32, s: int) -> bool { 0 <= s < 16 && bit(m, s as u32) == 1 }

pub(super) open spec fn pack(r: int, s: int) -> int { r * 16 + s }

pub(super) open spec fn dead_count(live: Seq<u32>) -> nat
    decreases live.len(),
{
    if live.len() == 0 { 0 } else { dead_count(live.drop_last()) + if live.last() == DEAD { 1nat } else { 0nat } }
}

proof fn rank_step(m: u32, s: nat)
    ensures rank(m, s + 1) == rank(m, s) + bit(m, s as u32) as nat,
{}

proof fn bit_bound(m: u32, i: u32)
    ensures bit(m, i) <= 1,
{
    assert(((m >> i) & 1u32) <= 1u32) by(bit_vector);
}

proof fn rank_mono(m: u32, a: nat, b: nat)
    requires a <= b,
    ensures rank(m, a) <= rank(m, b),
    decreases b,
{
    if a < b { rank_mono(m, a, (b - 1) as nat); }
}

/// A set bit's rank is below every later rank.
proof fn rank_strict(m: u32, a: nat, b: nat)
    requires a < b, has(m, a as int),
    ensures rank(m, a) < rank(m, b),
{
    rank_step(m, a);
    rank_mono(m, a + 1, b);
}

proof fn rank_below(m: u32, s: int)
    requires has(m, s),
    ensures rank(m, s as nat) < ones(m),
{
    rank_strict(m, s as nat, 16);
}

proof fn rank_injective(m: u32, a: int, b: int)
    requires has(m, a), has(m, b), rank(m, a as nat) == rank(m, b as nat),
    ensures a == b,
{
    if a < b { rank_strict(m, a as nat, b as nat); }
    if b < a { rank_strict(m, b as nat, a as nat); }
}

/// Bits from `s` on are clear, so they add nothing to the rank.
proof fn rank_high_clear(m: u32, s: nat, k: nat)
    requires s <= k <= 16, m < (1u32 << (s as u32)),
    ensures rank(m, k) == rank(m, s),
    decreases k,
{
    if k > s {
        rank_high_clear(m, s, (k - 1) as nat);
        let i = (k - 1) as u32;
        let t = s as u32;
        assert(((m >> i) & 1u32) == 0u32) by(bit_vector)
            requires m < (1u32 << t), t <= i, i < 16u32, t <= 16u32;
    }
}

/// A row's slots are its mask's low `N_SLOTS` bits.
proof fn rank_slots(m: u32)
    requires m < MASK_LIMIT,
    ensures ones(m) == rank(m, 10),
{
    assert(m < (1u32 << 10u32)) by(bit_vector) requires m < 0x400u32;
    rank_high_clear(m, 10, 16);
}

proof fn masked_bits(m: u32, s: u32, i: u32)
    requires s <= 16, i < 16,
    ensures bit(m & (((1u32 << s) - 1u32) as u32), i) == if i < s { bit(m, i) } else { 0u32 },
{
    assert(((m & (((1u32 << s) - 1u32) as u32)) >> i) & 1u32 == if i < s { (m >> i) & 1u32 } else { 0u32 }) by(bit_vector)
        requires s <= 16u32, i < 16u32;
}

/// The rank `of` computes: the count of the bits below `s`.
proof fn rank_masked(m: u32, s: nat, k: nat)
    requires s <= 16, k <= 16,
    ensures rank(m & (((1u32 << (s as u32)) - 1u32) as u32), k) == rank(m, if k <= s { k } else { s }),
    decreases k,
{
    if k > 0 {
        rank_masked(m, s, (k - 1) as nat);
        masked_bits(m, s as u32, (k - 1) as u32);
    }
}

proof fn ones_bound(m: u32)
    ensures ones(m) <= 16,
{
    assert forall|k: nat| k <= 16 implies #[trigger] rank(m, k) <= k by {
        rank_le(m, k);
    }
}

proof fn rank_le(m: u32, k: nat)
    ensures rank(m, k) <= k,
    decreases k,
{
    if k > 0 { rank_le(m, (k - 1) as nat); bit_bound(m, (k - 1) as u32); }
}

proof fn packing(r: u32, s: u32)
    requires r < 0x0fff_ffff, s < 16,
    ensures (r << 4u32 | s) as int == pack(r as int, s as int),
        (r << 4u32 | s) >> 4u32 == r, (r << 4u32 | s) & 15u32 == s,
        (r << 4u32 | s) != DEAD,
{
    let p = r << 4u32 | s;
    assert(p >> 4u32 == r && p & 15u32 == s && p != 0xffff_ffffu32) by(bit_vector)
        requires r < 0x0fff_ffffu32, s < 16u32, p == r << 4u32 | s;
    unpacking(p);
}

proof fn unpacking(p: u32)
    ensures (p >> 4u32) as int == p as int / 16, (p & 15u32) as int == p as int % 16,
{
    assert((p >> 4u32) == p / 16u32 && (p & 15u32) == p % 16u32) by(bit_vector);
}

proof fn bit_test(m: u32, s: u32)
    requires s < 16,
    ensures (m & (1u32 << s) != 0) == (bit(m, s) == 1),
{
    assert((m & (1u32 << s) != 0u32) == (((m >> s) & 1u32) == 1u32)) by(bit_vector) requires s < 16u32;
}

proof fn dead_update(live: Seq<u32>, i: int, value: u32)
    requires 0 <= i < live.len(),
    ensures dead_count(live.update(i, value)) + (if live[i] == DEAD { 1nat } else { 0nat })
        == dead_count(live) + (if value == DEAD { 1nat } else { 0nat }),
    decreases live.len(),
{
    let updated = live.update(i, value);
    if i == live.len() - 1 {
        assert(updated.drop_last() =~= live.drop_last());
    } else {
        dead_update(live.drop_last(), i, value);
        assert(updated.drop_last() =~= live.drop_last().update(i, value));
    }
}

proof fn dead_push(live: Seq<u32>, value: u32)
    ensures dead_count(live.push(value)) == dead_count(live) + if value == DEAD { 1nat } else { 0nat },
{
    assert(live.push(value).drop_last() =~= live);
}

proof fn dead_bound(live: Seq<u32>)
    ensures dead_count(live) <= live.len(),
    decreases live.len(),
{
    if live.len() > 0 { dead_bound(live.drop_last()); }
}

impl Vertices {
    pub(super) open spec fn rows_spec(&self) -> int { self.mask@.len() as int }

    pub(super) open spec fn m(&self, r: int) -> u32 { self.mask@[r] as u32 }

    pub(super) open spec fn b(&self, r: int) -> int { self.base@[r] as int }

    pub(super) open spec fn has_block(&self, r: int) -> bool { 0 <= r < self.rows_spec() && self.mask@[r] != 0 }

    pub(super) open spec fn end(&self, r: int) -> int { self.b(r) + ones(self.m(r)) }

    /// Vertex `v` lies in row `r`'s block.
    pub(super) open spec fn in_block(&self, r: int, v: int) -> bool {
        self.has_block(r) && self.b(r) <= v < self.end(r)
    }

    /// The vertex a live slot names.
    pub(super) open spec fn slot_vertex(&self, r: int, s: int) -> int { self.b(r) + rank(self.m(r), s as nat) }

    /// Every vertex of the row's block is live.
    pub(super) open spec fn active(&self, r: int) -> bool {
        forall|v: int| self.in_block(r, v) ==> #[trigger] self.live@[v] != DEAD
    }

    /// The shape of the numbering, whichever rows a tail may renumber.
    pub(super) open spec fn wf(&self) -> bool {
        &&& self.base@.len() == self.mask@.len() <= ROW_LIMIT
        &&& self.live@.len() <= VERTEX_LIMIT
        &&& forall|r: int| 0 <= r < self.rows_spec() ==> {
            &&& (self.mask@[r] as u32) < MASK_LIMIT
            &&& (#[trigger] self.mask@[r] == 0) == (self.base@[r] == NO_BLOCK)
            &&& self.mask@[r] != 0 ==> self.end(r) <= self.live@.len()
        }
        &&& forall|r1: int, r2: int| 0 <= r1 < self.rows_spec() && 0 <= r2 < self.rows_spec() && (#[trigger] self.mask@[r1]) != 0 && (#[trigger] self.mask@[r2]) != 0 && r1 != r2
            ==> self.end(r1) <= self.b(r2) || self.end(r2) <= self.b(r1)
        &&& forall|v: int| 0 <= v < self.live@.len() && #[trigger] self.live@[v] != DEAD ==> {
            let r = self.live@[v] as int / 16;
            let s = self.live@[v] as int % 16;
            &&& 0 <= r < self.rows_spec()
            &&& has(self.m(r), s)
            &&& self.slot_vertex(r, s) == v
        }
        &&& self.dead == dead_count(self.live@)
    }

    pub(super) open spec fn inv(&self) -> bool {
        &&& self.wf()
        &&& self.base_rows <= self.rows_spec()
        &&& self.base_len <= self.live@.len()
        &&& forall|r: int| 0 <= r < self.rows_spec() && (#[trigger] self.mask@[r]) != 0 ==>
            if r < self.base_rows { self.end(r) <= self.base_len } else { self.base_len <= self.b(r) }
    }

    /// A live vertex lies in the block of the row it names.
    proof fn live_in_block(&self, v: int)
        requires self.wf(), 0 <= v < self.live@.len(), self.live@[v] != DEAD,
        ensures self.in_block(self.live@[v] as int / 16, v),
    {
        let r = self.live@[v] as int / 16;
        let s = self.live@[v] as int % 16;
        rank_below(self.m(r), s);
        assert(self.mask@[r] != 0) by {
            if self.mask@[r] == 0 {
                assert(self.m(r) == 0u32);
                let t = s as u32;
                assert(((0u32 >> t) & 1u32) == 0u32) by(bit_vector);
            }
        }
    }

    /// A live vertex in row `r`'s block names `r`.
    proof fn block_owner(&self, r: int, v: int)
        requires self.wf(), self.in_block(r, v), self.live@[v] != DEAD,
        ensures self.live@[v] as int / 16 == r,
    {
        let owner = self.live@[v] as int / 16;
        self.live_in_block(v);
        if owner != r {
            assert(self.has_block(owner) && self.has_block(r));
        }
    }

    /// An active row's slots and their vertices are inverse.
    pub(super) proof fn active_slot(&self, r: int, s: int)
        requires self.wf(), 0 <= r < self.rows_spec(), self.active(r), has(self.m(r), s),
        ensures self.live@[self.slot_vertex(r, s)] as int == pack(r, s),
            0 <= self.slot_vertex(r, s) < self.live@.len(),
    {
        let v = self.slot_vertex(r, s);
        rank_below(self.m(r), s);
        assert(self.mask@[r] != 0) by {
            if self.mask@[r] == 0 {
                assert(self.m(r) == 0u32);
                let t = s as u32;
                assert(((0u32 >> t) & 1u32) == 0u32) by(bit_vector);
            }
        }
        assert(self.in_block(r, v));
        self.block_owner(r, v);
        let p = self.live@[v] as int;
        rank_injective(self.m(r), s, p % 16);
    }
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Vertices {
    /// How many vertices, live or dead.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(n => ensures n == self.live@.len(), no_unwind))]
    pub(super) fn len(&self) -> usize {
        self.live.len()
    }

    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(n => ensures n == self.rows_spec(), no_unwind))]
    pub(super) fn rows(&self) -> usize {
        self.mask.len()
    }

    /// The vertex of `row`'s slot `slot`, if it is live.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(vertex =>
        requires self.wf(), slot < N_SLOTS,
        ensures vertex == if 0 <= row < self.rows_spec() && has(self.m(row as int), slot as int) {
            Some(self.slot_vertex(row as int, slot as int) as usize)
        } else { None },
        no_unwind
    ))]
    pub(super) fn of(&self, row: usize, slot: usize) -> Option<usize> {
        if row >= self.mask.len() {
            return None;
        }
        let mask = self.mask[row] as u32;
        let flag = 1u32 << slot as u32;
        #[cfg(verus_keep_ghost)]
        proof! { bit_test(mask, slot as u32); }
        if mask & flag == 0 {
            return None;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            let t = slot as u32;
            assert(flag >= 1u32 && (((1u32 << t) - 1u32) as u32) == ((flag - 1u32) as u32)
                && (mask & ((flag - 1u32) as u32)) < 0x1_0000u32 && mask != 0u32) by(bit_vector)
                requires t < 16u32, flag == 1u32 << t, mask < 0x1_0000u32, mask & flag != 0u32;
            rank_masked(mask, slot as nat, 16);
            rank_below(mask, slot as int);
        }
        Some(self.base[row] as usize + count(mask & (flag - 1)) as usize)
    }

    /// The vertex of a logical vertex, if it is live.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(vertex =>
        requires self.wf(),
        ensures ({
            let row = logical as int / N_SLOTS as int;
            let slot = logical as int % N_SLOTS as int;
            vertex == if row < self.rows_spec() && has(self.m(row), slot) {
                Some(self.slot_vertex(row, slot) as usize)
            } else { None }
        }),
        no_unwind
    ))]
    pub(super) fn compact(&self, logical: usize) -> Option<usize> {
        self.of(logical / N_SLOTS, logical % N_SLOTS)
    }

    /// `vertex`'s row (`usize::MAX` for a dead vertex).
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(row =>
        requires self.wf(),
        ensures row == if vertex < self.live@.len() && self.live@[vertex as int] != DEAD {
            (self.live@[vertex as int] / 16) as usize
        } else { usize::MAX },
        no_unwind
    ))]
    pub(super) fn row(&self, vertex: usize) -> usize {
        if vertex < self.live.len() {
            let packed = self.live[vertex];
            if packed != DEAD {
                #[cfg(verus_keep_ghost)]
                proof! { unpacking(packed); }
                return (packed >> 4) as usize;
            }
        }
        usize::MAX
    }

    /// `vertex`'s slot within its row.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(slot =>
        ensures slot == if vertex < self.live@.len() { (self.live@[vertex as int] % 16) as usize } else { 0 },
        no_unwind
    ))]
    pub(super) fn slot(&self, vertex: usize) -> usize {
        if vertex < self.live.len() {
            let packed = self.live[vertex];
            #[cfg(verus_keep_ghost)]
            proof! { unpacking(packed); }
            (packed & 15) as usize
        } else {
            0
        }
    }

    /// `vertex`'s logical vertex (`usize::MAX` for a dead vertex).
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(logical =>
        requires self.wf(),
        ensures logical == if vertex < self.live@.len() && self.live@[vertex as int] != DEAD {
            ((self.live@[vertex as int] / 16) * N_SLOTS as u32 + self.live@[vertex as int] % 16) as usize
        } else { usize::MAX },
        no_unwind
    ))]
    pub(super) fn logical(&self, vertex: usize) -> usize {
        if vertex < self.live.len() {
            let packed = self.live[vertex];
            if packed != DEAD {
                #[cfg(verus_keep_ghost)]
                proof! { unpacking(packed); }
                return (packed >> 4) as usize * N_SLOTS + (packed & 15) as usize;
            }
        }
        usize::MAX
    }

    /// The vertices of `row`.
    #[cfg_attr(verus_keep_ghost, verus_spec(range =>
        requires self.wf(),
        ensures if self.has_block(row as int) {
            range.start == self.b(row as int) && range.end == self.end(row as int)
        } else { range.start == 0 && range.end == 0 },
        no_unwind
    ))]
    pub(super) fn of_row(&self, row: usize) -> core::ops::Range<usize> {
        if row < self.mask.len() && self.mask[row] != 0 {
            let base = self.base[row] as usize;
            base..base + count(self.mask[row] as u32) as usize
        } else {
            0..0
        }
    }

    /// Whether the next capture should number afresh.
    #[cfg_attr(verus_keep_ghost, verus_spec(wasteful =>
        requires self.wf(),
        ensures wasteful == (self.dead > self.live@.len() - self.dead),
        no_unwind
    ))]
    pub(super) fn wasteful(&self) -> bool {
        #[cfg(verus_keep_ghost)]
        proof! { dead_bound(self.live@); }
        self.dead > self.live.len() - self.dead
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures final(self).inv(), final(self).rows_spec() == 0, final(self).live@.len() == 0,
    ))]
    pub(super) fn clear(&mut self) {
        self.base.clear();
        self.mask.clear();
        self.live.clear();
        self.dead = 0;
        self.base_rows = 0;
        self.base_len = 0;
    }

    /// Give `rows` rows the live slots `live(row)` returns: rows whose slots
    /// are unchanged keep their vertices, the others take new blocks.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires old(self).inv(), forall|r: usize| live.requires((r,)),
        ensures final(self).inv(),
            result.is_ok() ==> {
                &&& final(self).rows_spec() == rows
                &&& final(self).base_rows == rows && final(self).base_len == final(self).live@.len()
                &&& forall|r: int| 0 <= r < rows ==> #[trigger] final(self).active(r)
                    && live.ensures((r as usize,), final(self).mask@[r])
                // Append-only: a block below the old vertex count is an old,
                // unchanged block.
                &&& forall|r: int| 0 <= r < final(self).rows_spec() && (#[trigger] final(self).mask@[r]) != 0 && final(self).b(r) < old(self).live@.len() ==>
                    r < old(self).rows_spec() && old(self).base@[r] == final(self).base@[r]
                        && old(self).mask@[r] == final(self).mask@[r]
            },
            final(self).live@.len() >= old(self).live@.len(),
            forall|v: int| 0 <= v < old(self).live@.len() && #[trigger] final(self).live@[v] != DEAD
                && old(self).live@[v] != DEAD ==> final(self).live@[v] == old(self).live@[v],
    ))]
    pub(super) fn assign<F: Fn(usize) -> u16>(&mut self, rows: usize, live: F) -> Result<(), BatchLayoutError> {
        if rows > ROW_LIMIT {
            return Err(BatchLayoutError::Capacity);
        }
        self.base_rows = 0;
        self.base_len = 0;
        if let Err(error) = self.drop_rows(rows) {
            return Err(error);
        }
        let mut row = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant self.inv(), old(self).wf(), self.base_rows == 0, self.base_len == 0, self.rows_spec() == rows, row <= rows,
                self.live@.len() >= old(self).live@.len(),
                forall|r: int| 0 <= r < row ==> #[trigger] self.active(r) && live.ensures((r as usize,), self.mask@[r]),
                forall|r: int| 0 <= r < self.rows_spec() && (#[trigger] self.mask@[r]) != 0 && self.b(r) < old(self).live@.len() ==>
                    r < old(self).rows_spec() && old(self).base@[r] == self.base@[r] && old(self).mask@[r] == self.mask@[r],
                forall|v: int| 0 <= v < old(self).live@.len() && #[trigger] self.live@[v] != DEAD
                    && old(self).live@[v] != DEAD ==> self.live@[v] == old(self).live@[v],
                forall|r: usize| live.requires((r,)),
            decreases rows - row,
        ))]
        while row < rows {
            let mask = live(row);
            if mask as u32 >= MASK_LIMIT {
                return Err(BatchLayoutError::InvalidGraph);
            }
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = *self; }
            let assigned = self.assign_row(row, mask);
            #[cfg(verus_keep_ghost)]
            proof! {
                let n = old(self).live@.len() as int;
                assert forall|r: int| 0 <= r < self.rows_spec() && (#[trigger] self.mask@[r]) != 0 && self.b(r) < n implies
                    r < old(self).rows_spec() && old(self).base@[r] == self.base@[r] && old(self).mask@[r] == self.mask@[r] by {
                    assert(before.has_block(r) && before.base@[r] == self.base@[r] && before.mask@[r] == self.mask@[r]);
                }
                assert forall|v: int| 0 <= v < n && #[trigger] self.live@[v] != DEAD && old(self).live@[v] != DEAD
                    implies self.live@[v] == old(self).live@[v] by {
                    if before.live@[v] == DEAD {
                        // Only a kept block comes back to life, and it is an
                        // old block: its vertex names the same slot as before.
                        let r = row as int;
                        assert(before.in_block(r, v));
                        assert(before.has_block(r) && before.b(r) < n);
                        assert(old(self).has_block(r) && old(self).in_block(r, v));
                        old(self).block_owner(r, v);
                        old(self).live_in_block(v);
                        self.live_in_block(v);
                        self.block_owner(r, v);
                        let so = old(self).live@[v] as int % 16;
                        let sf = self.live@[v] as int % 16;
                        rank_injective(self.m(r), so, sf);
                    }
                }
            }
            if let Err(error) = assigned {
                return Err(error);
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|r: int| 0 <= r < row + 1 implies #[trigger] self.active(r)
                    && live.ensures((r as usize,), self.mask@[r]) by {
                    if r < row { assert(before.active(r)); }
                }
            }
            row += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost numbered = *self; }
        self.base_rows = rows;
        self.base_len = self.live.len();
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|r: int| 0 <= r < rows implies #[trigger] self.active(r)
                && live.ensures((r as usize,), self.mask@[r]) by {
                assert(numbered.active(r));
                assert forall|v: int| self.in_block(r, v) implies #[trigger] self.live@[v] != DEAD by {
                    assert(numbered.in_block(r, v));
                }
            }
        }
        Ok(())
    }

    /// Leave exactly `rows` rows: rows past the end leave with their
    /// vertices, and new rows come without blocks.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires old(self).inv(), old(self).base_rows == 0, old(self).base_len == 0, rows <= ROW_LIMIT,
        ensures final(self).inv(), final(self).base_rows == 0, final(self).base_len == 0,
            final(self).live@.len() == old(self).live@.len(),
            forall|v: int| 0 <= v < old(self).live@.len() ==>
                #[trigger] final(self).live@[v] == old(self).live@[v] || final(self).live@[v] == DEAD,
            forall|r: int| 0 <= r < final(self).rows_spec() && (#[trigger] final(self).mask@[r]) != 0 ==>
                r < old(self).rows_spec() && old(self).base@[r] == final(self).base@[r] && old(self).mask@[r] == final(self).mask@[r],
            result.is_ok() ==> final(self).rows_spec() == rows,
    ))]
    fn drop_rows(&mut self, rows: usize) -> Result<(), BatchLayoutError> {
        self.retire_from(rows);
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost retired = *self; }
        let fitted = self.fit_rows(rows);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|r: int| 0 <= r < self.rows_spec() && (#[trigger] self.mask@[r]) != 0 implies
                r < old(self).rows_spec() && old(self).base@[r] == self.base@[r] && old(self).mask@[r] == self.mask@[r] by {
                assert(retired.has_block(r));
            }
        }
        fitted
    }

    /// Retire rows from `rows` on.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires old(self).inv(), old(self).base_rows == 0, old(self).base_len == 0,
        ensures final(self).inv(), final(self).base_rows == 0, final(self).base_len == 0,
            final(self).live@.len() == old(self).live@.len(), final(self).rows_spec() == old(self).rows_spec(),
            forall|r: int| rows <= r < final(self).rows_spec() ==> (#[trigger] final(self).mask@[r]) == 0,
            forall|r: int| 0 <= r < final(self).rows_spec() && (#[trigger] final(self).mask@[r]) != 0 ==>
                old(self).base@[r] == final(self).base@[r] && old(self).mask@[r] == final(self).mask@[r],
            forall|v: int| 0 <= v < old(self).live@.len() ==>
                #[trigger] final(self).live@[v] == old(self).live@[v] || final(self).live@[v] == DEAD,
    ))]
    fn retire_from(&mut self, rows: usize) {
        let mut row = rows;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant self.inv(), self.base_rows == 0, self.base_len == 0, rows <= row || row == rows,
                self.live@.len() == old(self).live@.len(), self.rows_spec() == old(self).rows_spec(),
                forall|r: int| rows <= r < row && r < self.rows_spec() ==> (#[trigger] self.mask@[r]) == 0,
                forall|r: int| 0 <= r < self.rows_spec() && (#[trigger] self.mask@[r]) != 0 ==>
                    old(self).base@[r] == self.base@[r] && old(self).mask@[r] == self.mask@[r],
                forall|v: int| 0 <= v < old(self).live@.len() ==>
                    #[trigger] self.live@[v] == old(self).live@[v] || self.live@[v] == DEAD,
            decreases self.mask@.len() - row,
        ))]
        while row < self.mask.len() {
            self.retire(row);
            row += 1;
        }
    }

    /// Truncate or extend the rows to `rows`, with no block past `rows`.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires old(self).inv(), old(self).base_rows == 0, old(self).base_len == 0, rows <= ROW_LIMIT,
            forall|r: int| rows <= r < old(self).rows_spec() ==> (#[trigger] old(self).mask@[r]) == 0,
        ensures final(self).inv(), final(self).base_rows == 0, final(self).base_len == 0,
            final(self).live@ == old(self).live@,
            forall|r: int| 0 <= r < final(self).rows_spec() && (#[trigger] final(self).mask@[r]) != 0 ==>
                r < old(self).rows_spec() && old(self).base@[r] == final(self).base@[r] && old(self).mask@[r] == final(self).mask@[r],
            result.is_ok() ==> final(self).rows_spec() == rows,
    ))]
    fn fit_rows(&mut self, rows: usize) -> Result<(), BatchLayoutError> {
        let grow = rows.saturating_sub(self.mask.len());
        if self.base.try_reserve(grow).is_err() || self.mask.try_reserve(grow).is_err() {
            return Err(BatchLayoutError::Capacity);
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost retired = *self; }
        self.base.truncate(rows);
        self.mask.truncate(rows);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|v: int| 0 <= v < self.live@.len() && #[trigger] self.live@[v] != DEAD implies
                self.live@[v] as int / 16 < self.rows_spec() by {
                retired.live_in_block(v);
            }
        }
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant self.wf(), self.base_rows == 0, self.base_len == 0, rows <= ROW_LIMIT,
                self.live@ == retired.live@, self.dead == retired.dead, self.rows_spec() <= rows,
                self.rows_spec() >= retired.rows_spec() || self.rows_spec() == rows,
                forall|r: int| 0 <= r < self.rows_spec() ==>
                    (#[trigger] self.mask@[r]) == if r < retired.rows_spec() { retired.mask@[r] } else { 0u16 },
                forall|r: int| 0 <= r < self.rows_spec() ==>
                    (#[trigger] self.base@[r]) == if r < retired.rows_spec() { retired.base@[r] } else { NO_BLOCK },
            decreases rows - self.mask@.len(),
        ))]
        while self.mask.len() < rows {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = *self; }
            self.base.push(NO_BLOCK);
            self.mask.push(0);
            #[cfg(verus_keep_ghost)]
            proof! {
                let n = before.rows_spec();
                assert(self.base@ == before.base@.push(NO_BLOCK) && self.mask@ == before.mask@.push(0u16));
                assert forall|v: int| 0 <= v < self.live@.len() && #[trigger] self.live@[v] != DEAD implies {
                    let r = self.live@[v] as int / 16;
                    let s = self.live@[v] as int % 16;
                    &&& 0 <= r < self.rows_spec()
                    &&& has(self.m(r), s)
                    &&& self.slot_vertex(r, s) == v
                } by {
                    before.live_in_block(v);
                }
                assert forall|r1: int, r2: int| 0 <= r1 < self.rows_spec() && 0 <= r2 < self.rows_spec()
                    && (#[trigger] self.mask@[r1]) != 0 && (#[trigger] self.mask@[r2]) != 0 && r1 != r2
                    implies self.end(r1) <= self.b(r2) || self.end(r2) <= self.b(r1) by {
                    assert(before.has_block(r1) && before.has_block(r2));
                }
                assert forall|q: int| 0 <= q < self.rows_spec() implies {
                    &&& (self.mask@[q] as u32) < MASK_LIMIT
                    &&& (#[trigger] self.mask@[q] == 0) == (self.base@[q] == NO_BLOCK)
                    &&& self.mask@[q] != 0 ==> self.end(q) <= self.live@.len()
                } by {
                    if q < n { assert(self.mask@[q] == before.mask@[q] && self.base@[q] == before.base@[q]); }
                }
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|r: int| 0 <= r < self.rows_spec() && (#[trigger] self.mask@[r]) != 0 implies
                r < old(self).rows_spec() && old(self).base@[r] == self.base@[r] && old(self).mask@[r] == self.mask@[r] by {
                assert(r < retired.rows_spec());
            }
        }
        Ok(())
    }

    /// Give `row` the live slots `mask`: keep its block if they are its
    /// slots, else a new block at the end.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires old(self).inv(), old(self).base_rows == 0, row < old(self).rows_spec(), (mask as u32) < MASK_LIMIT,
        ensures final(self).inv(), final(self).base_rows == 0, final(self).base_len == old(self).base_len,
            final(self).rows_spec() == old(self).rows_spec(),
            final(self).live@.len() >= old(self).live@.len(),
            result.is_ok() ==> final(self).mask@[row as int] == mask && final(self).active(row as int),
            forall|r: int| r != row && #[trigger] old(self).active(r) ==> final(self).active(r),
            forall|r: int| 0 <= r < final(self).rows_spec() && r != row ==> #[trigger] final(self).mask@[r] == old(self).mask@[r]
                && final(self).base@[r] == old(self).base@[r],
            // Blocks that start below the old vertex count are kept blocks.
            forall|r: int| 0 <= r < final(self).rows_spec() && (#[trigger] final(self).mask@[r]) != 0
                && final(self).b(r) < old(self).live@.len() ==>
                old(self).has_block(r) && old(self).base@[r] == final(self).base@[r] && old(self).mask@[r] == final(self).mask@[r],
            // A live vertex keeps its slot; a dead one revives only in `row`'s kept block.
            forall|v: int| 0 <= v < old(self).live@.len() && #[trigger] final(self).live@[v] != DEAD
                && old(self).live@[v] != DEAD ==> final(self).live@[v] == old(self).live@[v],
            forall|v: int| 0 <= v < old(self).live@.len() && #[trigger] final(self).live@[v] != DEAD
                && old(self).live@[v] == DEAD ==> old(self).in_block(row as int, v),
    ))]
    fn assign_row(&mut self, row: usize, mask: u16) -> Result<(), BatchLayoutError> {
        if mask == self.mask[row] {
            // Same slots: keep the block, live again if a removed tail
            // parked it.
            self.revive(row);
            Ok(())
        } else {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = *self; }
            self.retire(row);
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost retired = *self; }
            let placed = self.place(row, mask);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|v: int| 0 <= v < before.live@.len() && #[trigger] self.live@[v] != DEAD
                    && before.live@[v] == DEAD implies false by {
                    assert(retired.live@[v] == DEAD);
                }
                assert forall|r: int| 0 <= r < self.rows_spec() && (#[trigger] self.mask@[r]) != 0
                    && self.b(r) < before.live@.len() implies
                    before.has_block(r) && before.base@[r] == self.base@[r] && before.mask@[r] == self.mask@[r] by {
                    if r != row as int { assert(retired.base@[r] == before.base@[r]); }
                }
            }
            placed
        }
    }

    /// Number rows `from..rows` from vertex `first`, after a removed tail
    /// whose vertices from `first` on are isolated: their vertices are
    /// reused, and any left over stay dead. `first` and `from` must be the
    /// vertex and row counts of the last `assign`.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires old(self).inv(), forall|r: usize| live.requires((r,)),
        ensures final(self).inv(),
            final(self).base_rows == old(self).base_rows, final(self).base_len == old(self).base_len,
            result.is_ok() ==> {
                &&& final(self).rows_spec() == rows
                &&& forall|r: int| from <= r < rows ==> #[trigger] final(self).active(r)
                    && live.ensures((r as usize,), final(self).mask@[r])
                &&& forall|r: int| 0 <= r < from ==> #[trigger] final(self).base@[r] == old(self).base@[r]
                    && final(self).mask@[r] == old(self).mask@[r]
                &&& forall|v: int| 0 <= v < first ==> #[trigger] final(self).live@[v] == old(self).live@[v]
            },
    ))]
    pub(super) fn assign_tail<F: Fn(usize) -> u16>(&mut self, first: usize, from: usize, rows: usize, live: F) -> Result<(), BatchLayoutError> {
        if first != self.base_len || from != self.base_rows || rows < from {
            return Err(BatchLayoutError::InvalidGraph);
        }
        if rows > ROW_LIMIT {
            return Err(BatchLayoutError::Capacity);
        }
        if self.base.try_reserve(rows - from).is_err() || self.mask.try_reserve(rows - from).is_err() {
            return Err(BatchLayoutError::Capacity);
        }
        // Rows from `from` on lie at vertices from `first` on: the tail's.
        self.kill_from(first);
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost killed = *self; }
        self.base.truncate(from);
        self.mask.truncate(from);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|r: int| 0 <= r < self.rows_spec() && (#[trigger] self.mask@[r]) != 0 implies self.end(r) <= first as int by {
                assert(killed.has_block(r));
            }
            assert forall|v: int| 0 <= v < self.live@.len() && #[trigger] self.live@[v] != DEAD implies {
                let r = self.live@[v] as int / 16;
                let s = self.live@[v] as int % 16;
                &&& 0 <= r < self.rows_spec()
                &&& has(self.m(r), s)
                &&& self.slot_vertex(r, s) == v
            } by {
                killed.live_in_block(v);
            }
            assert forall|r1: int, r2: int| 0 <= r1 < self.rows_spec() && 0 <= r2 < self.rows_spec() && (#[trigger] self.mask@[r1]) != 0 && (#[trigger] self.mask@[r2]) != 0 && r1 != r2
                implies self.end(r1) <= self.b(r2) || self.end(r2) <= self.b(r1) by {
                assert(killed.has_block(r1) && killed.has_block(r2));
            }
        }
        let mut next = first;
        let mut row = from;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant self.inv(), self.base_rows == from, self.base_len == first, first <= next <= self.live@.len(),
                self.rows_spec() == row, from <= row <= rows, rows <= ROW_LIMIT,
                forall|r: int| 0 <= r < self.rows_spec() && (#[trigger] self.mask@[r]) != 0 ==> self.end(r) <= next,
                forall|v: int| next <= v < self.live@.len() ==> #[trigger] self.live@[v] == DEAD,
                forall|r: int| from <= r < row ==> #[trigger] self.active(r) && live.ensures((r as usize,), self.mask@[r]),
                forall|r: int| 0 <= r < from ==> #[trigger] self.base@[r] == old(self).base@[r]
                    && self.mask@[r] == old(self).mask@[r],
                forall|v: int| 0 <= v < first ==> #[trigger] self.live@[v] == old(self).live@[v],
                forall|r: usize| live.requires((r,)),
                old(self).base_rows == from, old(self).base_len == first,
            decreases rows - row,
        ))]
        while row < rows {
            let mask = live(row);
            if mask as u32 >= MASK_LIMIT {
                return Err(BatchLayoutError::InvalidGraph);
            }
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = *self; }
            match self.push_row(row, mask, next) {
                Ok(size) => next += size,
                Err(error) => return Err(error),
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|r: int| from <= r < row + 1 implies #[trigger] self.active(r)
                    && live.ensures((r as usize,), self.mask@[r]) by {
                    if r < row { assert(before.active(r)); }
                }
            }
            row += 1;
        }
        Ok(())
    }

    /// Append row `row` (the next row) with the live slots `mask`, its block
    /// at `next`, where every vertex is dead and past every block. The size
    /// of the block.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires old(self).inv(), row == old(self).rows_spec(), row < ROW_LIMIT, (mask as u32) < MASK_LIMIT,
            old(self).base_rows <= row, old(self).base_len <= next <= old(self).live@.len(),
            forall|r: int| 0 <= r < old(self).rows_spec() && (#[trigger] old(self).mask@[r]) != 0 ==> old(self).end(r) <= next,
            forall|v: int| next <= v < old(self).live@.len() ==> #[trigger] old(self).live@[v] == DEAD,
        ensures final(self).inv(),
            final(self).base_rows == old(self).base_rows, final(self).base_len == old(self).base_len,
            forall|v: int| 0 <= v < next ==> #[trigger] final(self).live@[v] == old(self).live@[v],
            forall|r: int| 0 <= r < row ==> #[trigger] final(self).base@[r] == old(self).base@[r]
                && final(self).mask@[r] == old(self).mask@[r],
            forall|r: int| 0 <= r < row && #[trigger] old(self).active(r) ==> final(self).active(r),
            match result {
                Ok(size) => {
                    &&& final(self).rows_spec() == row + 1 && final(self).mask@[row as int] == mask
                    &&& final(self).active(row as int)
                    &&& size == ones(mask as u32) && next + size <= final(self).live@.len()
                    &&& forall|r: int| 0 <= r < final(self).rows_spec() && (#[trigger] final(self).mask@[r]) != 0
                        ==> final(self).end(r) <= next + size
                    &&& forall|v: int| next + size <= v < final(self).live@.len() ==> #[trigger] final(self).live@[v] == DEAD
                },
                Err(_) => final(self).rows_spec() == row,
            },
    ))]
    fn push_row(&mut self, row: usize, mask: u16, next: usize) -> Result<usize, BatchLayoutError> {
        let size = count(mask as u32) as usize;
        #[cfg(verus_keep_ghost)]
        proof! { ones_bound(mask as u32); }
        if next > VERTEX_LIMIT - 16 {
            return Err(BatchLayoutError::Capacity);
        }
        if let Err(error) = self.extend_dead(next + size) {
            return Err(error);
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost extended = *self; }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|r: int| 0 <= r < row && #[trigger] old(self).active(r) implies extended.active(r) by {
                assert forall|v: int| extended.in_block(r, v) implies #[trigger] extended.live@[v] != DEAD by {
                    assert(old(self).in_block(r, v));
                }
            }
        }
        self.base.push(if mask == 0 { NO_BLOCK } else { next as u32 });
        self.mask.push(mask);
        #[cfg(verus_keep_ghost)]
        proof! {
            let r = row as int;
            assert(self.base@ == extended.base@.push(if mask == 0 { NO_BLOCK } else { next as u32 }));
            assert(self.mask@ == extended.mask@.push(mask));
            assert forall|v: int| 0 <= v < self.live@.len() && #[trigger] self.live@[v] != DEAD implies {
                let r = self.live@[v] as int / 16;
                let s = self.live@[v] as int % 16;
                &&& 0 <= r < self.rows_spec()
                &&& has(self.m(r), s)
                &&& self.slot_vertex(r, s) == v
            } by {
                extended.live_in_block(v);
            }
            assert forall|q: int| 0 <= q < self.rows_spec() implies {
                &&& (self.mask@[q] as u32) < MASK_LIMIT
                &&& (#[trigger] self.mask@[q] == 0) == (self.base@[q] == NO_BLOCK)
                &&& self.mask@[q] != 0 ==> self.end(q) <= self.live@.len()
            } by {}
            assert forall|r1: int, r2: int| 0 <= r1 < self.rows_spec() && 0 <= r2 < self.rows_spec()
                && (#[trigger] self.mask@[r1]) != 0 && (#[trigger] self.mask@[r2]) != 0 && r1 != r2
                implies self.end(r1) <= self.b(r2) || self.end(r2) <= self.b(r1) by {
                if r1 < r && r2 < r { assert(extended.has_block(r1) && extended.has_block(r2)); }
                else if r1 < r { assert(extended.has_block(r1)); }
                else if r2 < r { assert(extended.has_block(r2)); }
            }
            assert forall|q: int| 0 <= q < self.rows_spec() && (#[trigger] self.mask@[q]) != 0 implies
                (if q < self.base_rows { self.end(q) <= self.base_len } else { self.base_len <= self.b(q) }) by {
                if q < r { assert(extended.has_block(q)); }
            }
            assert(self.wf());
            assert forall|q: int| 0 <= q < row && #[trigger] old(self).active(q) implies self.active(q) by {
                assert(extended.active(q));
                assert forall|v: int| self.in_block(q, v) implies #[trigger] self.live@[v] != DEAD by {
                    assert(extended.in_block(q, v));
                }
            }
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost pushed = *self; }
        self.revive(row);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|v: int| 0 <= v < next implies #[trigger] self.live@[v] == old(self).live@[v] by {
                assert(!pushed.in_block(row as int, v));
            }
            assert forall|v: int| next + size <= v < self.live@.len() implies #[trigger] self.live@[v] == DEAD by {
                assert(!pushed.in_block(row as int, v));
            }
            assert forall|q: int| 0 <= q < self.rows_spec() && (#[trigger] self.mask@[q]) != 0 implies
                self.end(q) <= next + size by {
                if q < row as int { assert(extended.has_block(q)); }
            }
        }
        Ok(size)
    }

    /// Mark rows `from..` dead, keeping their slots for a matching append.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires old(self).inv(),
        ensures final(self).inv(),
            final(self).base@ == old(self).base@, final(self).mask@ == old(self).mask@,
            final(self).base_rows == old(self).base_rows, final(self).base_len == old(self).base_len,
            final(self).live@.len() == old(self).live@.len(),
            forall|v: int| 0 <= v < old(self).live@.len() ==>
                #[trigger] final(self).live@[v] == old(self).live@[v] || final(self).live@[v] == DEAD,
            forall|r: int| 0 <= r < from && #[trigger] old(self).active(r) ==> final(self).active(r),
    ))]
    pub(super) fn park_tail(&mut self, from: usize) {
        let mut row = from;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant self.inv(), from <= row,
                self.base@ == old(self).base@, self.mask@ == old(self).mask@,
                self.base_rows == old(self).base_rows, self.base_len == old(self).base_len,
                self.live@.len() == old(self).live@.len(),
                forall|v: int| 0 <= v < old(self).live@.len() ==>
                    #[trigger] self.live@[v] == old(self).live@[v] || self.live@[v] == DEAD,
                forall|v: int| 0 <= v < old(self).live@.len() && (forall|r: int| from <= r < row ==> !old(self).in_block(r, v))
                    ==> #[trigger] self.live@[v] == old(self).live@[v],
            decreases self.mask@.len() - row,
        ))]
        while row < self.mask.len() {
            let range = self.of_row(row);
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = self.live@; }
            self.kill(range.start, range.end);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|v: int| 0 <= v < old(self).live@.len()
                    && (forall|r: int| from <= r < row + 1 ==> !old(self).in_block(r, v))
                    implies #[trigger] self.live@[v] == old(self).live@[v] by {
                    assert(!old(self).in_block(row as int, v));
                    assert(forall|r: int| from <= r < row ==> !old(self).in_block(r, v));
                    assert(self.live@[v] == before[v]);
                }
            }
            row += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|r: int| 0 <= r < from && #[trigger] old(self).active(r) implies self.active(r) by {
                assert forall|v: int| self.in_block(r, v) implies #[trigger] self.live@[v] != DEAD by {
                    assert(old(self).live@[v] != DEAD);
                    assert forall|r2: int| from <= r2 < self.mask@.len() implies !old(self).in_block(r2, v) by {
                        assert(old(self).has_block(r) && r != r2);
                    }
                }
            }
        }
    }

    /// Mark vertices `start..end` dead.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires old(self).inv(), start <= end <= old(self).live@.len(),
        ensures final(self).inv(),
            final(self).base@ == old(self).base@, final(self).mask@ == old(self).mask@,
            final(self).base_rows == old(self).base_rows, final(self).base_len == old(self).base_len,
            final(self).live@.len() == old(self).live@.len(),
            forall|v: int| 0 <= v < old(self).live@.len() ==> #[trigger] final(self).live@[v]
                == if start <= v < end { DEAD } else { old(self).live@[v] },
    ))]
    fn kill(&mut self, start: usize, end: usize) {
        let mut vertex = start;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant self.inv(), start <= vertex <= end, end <= self.live@.len(),
                self.base@ == old(self).base@, self.mask@ == old(self).mask@,
                self.base_rows == old(self).base_rows, self.base_len == old(self).base_len,
                self.live@.len() == old(self).live@.len(),
                forall|v: int| 0 <= v < old(self).live@.len() ==> #[trigger] self.live@[v]
                    == if start <= v < vertex { DEAD } else { old(self).live@[v] },
            decreases end - vertex,
        ))]
        while vertex < end {
            if self.live[vertex] != DEAD {
                #[cfg(verus_keep_ghost)]
                proof! { dead_update(self.live@, vertex as int, DEAD); dead_bound(self.live@); }
                self.live[vertex] = DEAD;
                self.dead += 1;
            }
            vertex += 1;
        }
    }

    /// Mark every vertex from `first` on dead.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires old(self).inv(), first <= old(self).live@.len(),
        ensures final(self).inv(),
            final(self).base@ == old(self).base@, final(self).mask@ == old(self).mask@,
            final(self).base_rows == old(self).base_rows, final(self).base_len == old(self).base_len,
            final(self).live@.len() == old(self).live@.len(),
            forall|v: int| 0 <= v < old(self).live@.len() ==> #[trigger] final(self).live@[v]
                == if first <= v { DEAD } else { old(self).live@[v] },
    ))]
    fn kill_from(&mut self, first: usize) {
        let end = self.live.len();
        self.kill(first, end);
    }

    /// Grow the vertex vector with dead vertices to at least `end`.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires old(self).inv(), end <= VERTEX_LIMIT,
        ensures final(self).inv(),
            final(self).base@ == old(self).base@, final(self).mask@ == old(self).mask@,
            final(self).base_rows == old(self).base_rows, final(self).base_len == old(self).base_len,
            final(self).live@.len() >= old(self).live@.len(),
            forall|v: int| 0 <= v < old(self).live@.len() ==> #[trigger] final(self).live@[v] == old(self).live@[v],
            forall|v: int| old(self).live@.len() <= v < final(self).live@.len() ==> #[trigger] final(self).live@[v] == DEAD,
            result.is_ok() ==> final(self).live@.len() >= end,
    ))]
    fn extend_dead(&mut self, end: usize) -> Result<(), BatchLayoutError> {
        if self.live.len() >= end {
            return Ok(());
        }
        let reserved = self.live.try_reserve(end - self.live.len());
        #[cfg(verus_keep_ghost)]
        proof! { assert(self.live@ == old(self).live@); }
        if reserved.is_err() {
            return Err(BatchLayoutError::Capacity);
        }
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant self.inv(), end <= VERTEX_LIMIT, self.live@.len() <= end,
                self.base@ == old(self).base@, self.mask@ == old(self).mask@,
                self.base_rows == old(self).base_rows, self.base_len == old(self).base_len,
                self.live@.len() >= old(self).live@.len(),
                forall|v: int| 0 <= v < old(self).live@.len() ==> #[trigger] self.live@[v] == old(self).live@[v],
                forall|v: int| old(self).live@.len() <= v < self.live@.len() ==> #[trigger] self.live@[v] == DEAD,
            decreases end - self.live@.len(),
        ))]
        while self.live.len() < end {
            #[cfg(verus_keep_ghost)]
            proof! { dead_push(self.live@, DEAD); dead_bound(self.live@); }
            self.live.push(DEAD);
            self.dead += 1;
        }
        Ok(())
    }

    /// Make every vertex of `row`'s block live, naming its slot.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires old(self).inv(), row < old(self).rows_spec(),
        ensures final(self).inv(), final(self).active(row as int),
            final(self).base@ == old(self).base@, final(self).mask@ == old(self).mask@,
            final(self).base_rows == old(self).base_rows, final(self).base_len == old(self).base_len,
            final(self).live@.len() == old(self).live@.len(),
            forall|v: int| 0 <= v < old(self).live@.len() && !old(self).in_block(row as int, v)
                ==> #[trigger] final(self).live@[v] == old(self).live@[v],
            forall|v: int| 0 <= v < old(self).live@.len() && #[trigger] old(self).live@[v] != DEAD
                ==> final(self).live@[v] == old(self).live@[v],
            forall|r: int| #[trigger] old(self).active(r) ==> final(self).active(r),
    ))]
    fn revive(&mut self, row: usize) {
        let mask = self.mask[row] as u32;
        if mask == 0 {
            return;
        }
        let base = self.base[row] as usize;
        let mut vertex = base;
        let mut slot: u32 = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant self.inv(), row < self.rows_spec(), mask == self.m(row as int), mask != 0,
                base == self.b(row as int), slot <= N_SLOTS, vertex == base + rank(mask, slot as nat),
                self.base@ == old(self).base@, self.mask@ == old(self).mask@,
                self.base_rows == old(self).base_rows, self.base_len == old(self).base_len,
                self.live@.len() == old(self).live@.len(),
                forall|v: int| 0 <= v < old(self).live@.len() && !(base <= v < vertex)
                    ==> #[trigger] self.live@[v] == old(self).live@[v],
                forall|v: int| base <= v < vertex ==> #[trigger] self.live@[v] != DEAD,
                forall|v: int| 0 <= v < old(self).live@.len() && #[trigger] old(self).live@[v] != DEAD
                    ==> self.live@[v] == old(self).live@[v],
            decreases N_SLOTS - slot,
        ))]
        while slot < N_SLOTS as u32 {
            #[cfg(verus_keep_ghost)]
            proof! { bit_test(mask, slot); rank_step(mask, slot as nat); bit_bound(mask, slot); }
            if mask & (1u32 << slot) != 0 {
                #[cfg(verus_keep_ghost)]
                proof! {
                    rank_below(mask, slot as int);
                    packing(row as u32, slot);
                    let v = vertex as int;
                    assert(self.in_block(row as int, v));
                    if self.live@[v] != DEAD {
                        self.block_owner(row as int, v);
                        let p = self.live@[v] as int;
                        rank_injective(mask, slot as int, p % 16);
                    }
                    dead_update(self.live@, v, (row as u32) << 4u32 | slot);
                }
                if self.live[vertex] == DEAD {
                    self.dead -= 1;
                }
                self.live[vertex] = (row as u32) << 4 | slot;
                vertex += 1;
            }
            slot += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            rank_slots(mask);
            assert forall|v: int| self.in_block(row as int, v) implies #[trigger] self.live@[v] != DEAD by {}
            assert forall|r: int| #[trigger] old(self).active(r) implies self.active(r) by {
                assert forall|v: int| self.in_block(r, v) implies #[trigger] self.live@[v] != DEAD by {
                    assert(old(self).live@[v] != DEAD);
                }
            }
        }
    }

    /// Take away `row`'s block, killing its vertices.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires old(self).inv(), row < old(self).rows_spec(),
        ensures final(self).inv(), final(self).mask@[row as int] == 0,
            final(self).mask@ == old(self).mask@.update(row as int, 0),
            final(self).base@ == old(self).base@.update(row as int, NO_BLOCK),
            final(self).base_rows == old(self).base_rows, final(self).base_len == old(self).base_len,
            final(self).live@.len() == old(self).live@.len(),
            forall|v: int| 0 <= v < old(self).live@.len() ==>
                #[trigger] final(self).live@[v] == old(self).live@[v] || final(self).live@[v] == DEAD,
            forall|v: int| 0 <= v < old(self).live@.len() && !old(self).in_block(row as int, v)
                ==> #[trigger] final(self).live@[v] == old(self).live@[v],
            forall|r: int| r != row && #[trigger] old(self).active(r) ==> final(self).active(r),
    ))]
    fn retire(&mut self, row: usize) {
        let range = self.of_row(row);
        self.kill(range.start, range.end);
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost killed = *self; }
        self.base[row] = NO_BLOCK;
        self.mask[row] = 0;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|v: int| 0 <= v < self.live@.len() && #[trigger] self.live@[v] != DEAD implies
                self.live@[v] as int / 16 != row as int by {
                killed.live_in_block(v);
            }
            assert forall|r: int| r != row && #[trigger] old(self).active(r) implies self.active(r) by {
                assert forall|v: int| self.in_block(r, v) implies #[trigger] self.live@[v] != DEAD by {
                    assert(old(self).in_block(r, v));
                    if old(self).has_block(row as int) { assert(old(self).has_block(r)); }
                }
            }
        }
    }

    /// Give a retired `row` a new block for `mask` at the end.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires old(self).inv(), row < old(self).rows_spec(), old(self).mask@[row as int] == 0,
            old(self).base_rows == 0, (mask as u32) < MASK_LIMIT,
        ensures final(self).inv(), final(self).base_rows == 0, final(self).base_len == old(self).base_len,
            final(self).live@.len() >= old(self).live@.len(),
            forall|v: int| 0 <= v < old(self).live@.len() ==> #[trigger] final(self).live@[v] == old(self).live@[v],
            forall|r: int| r != row ==> #[trigger] final(self).base@[r] == old(self).base@[r]
                && final(self).mask@[r] == old(self).mask@[r],
            final(self).rows_spec() == old(self).rows_spec(),
            forall|r: int| r != row && #[trigger] old(self).active(r) ==> final(self).active(r),
            result.is_ok() ==> final(self).mask@[row as int] == mask && final(self).active(row as int)
                && (final(self).has_block(row as int) ==> final(self).b(row as int) >= old(self).live@.len()),
            result.is_err() ==> final(self).mask@[row as int] == 0,
    ))]
    fn place(&mut self, row: usize, mask: u16) -> Result<(), BatchLayoutError> {
        if mask == 0 {
            return Ok(());
        }
        let base = self.live.len();
        if base > VERTEX_LIMIT - 16 {
            return Err(BatchLayoutError::Capacity);
        }
        let size = count(mask as u32) as usize;
        #[cfg(verus_keep_ghost)]
        proof! { ones_bound(mask as u32); }
        if let Err(error) = self.extend_dead(base + size) {
            return Err(error);
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost extended = *self; }
        self.base[row] = base as u32;
        self.mask[row] = mask;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|v: int| 0 <= v < self.live@.len() && #[trigger] self.live@[v] != DEAD implies
                self.live@[v] as int / 16 != row as int by {
                extended.live_in_block(v);
            }
            assert forall|r1: int, r2: int| 0 <= r1 < self.rows_spec() && 0 <= r2 < self.rows_spec() && (#[trigger] self.mask@[r1]) != 0 && (#[trigger] self.mask@[r2]) != 0 && r1 != r2
                implies self.end(r1) <= self.b(r2) || self.end(r2) <= self.b(r1) by {
                if r1 != row as int { assert(extended.has_block(r1)); }
                if r2 != row as int { assert(extended.has_block(r2)); }
            }
            assert forall|r: int| r != row && #[trigger] old(self).active(r) implies self.active(r) by {
                assert forall|v: int| self.in_block(r, v) implies #[trigger] self.live@[v] != DEAD by {
                    assert(old(self).in_block(r, v));
                }
            }
        }
        self.revive(row);
        Ok(())
    }
}

/// The number of set bits among `mask`'s low 16 (`popcount`, which LLVM
/// recognizes in this form).
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(n =>
    requires mask < 0x1_0000,
    ensures n as nat == ones(mask), n <= 16,
    no_unwind
))]
fn count(mask: u32) -> u32 {
    let m = mask;
    #[cfg(verus_keep_ghost)]
    proof! { assert(((m >> 1u32) & 0x5555_5555u32) <= m) by(bit_vector); }
    let a = m - ((m >> 1) & 0x5555_5555);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert((a & 0x3333_3333u32) <= 0x3333_3333u32 && ((a >> 2u32) & 0x3333_3333u32) <= 0x3333_3333u32) by(bit_vector);
    }
    let b = (a & 0x3333_3333) + ((a >> 2) & 0x3333_3333);
    #[cfg(verus_keep_ghost)]
    proof! { assert(b + (b >> 4u32) <= 0xffff_ffffu32) by(bit_vector) requires b <= 0x6666_6666u32; }
    let c = (b + (b >> 4)) & 0x0f0f_0f0f;
    let w = c.wrapping_mul(0x0101_0101);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert((c as u64) < 0x1_0000u64) by(bit_vector)
            requires m < 0x1_0000u32, a == (m - ((m >> 1u32) & 0x5555_5555u32)) as u32,
                b == ((a & 0x3333_3333u32) + ((a >> 2u32) & 0x3333_3333u32)) as u32,
                c == ((b + (b >> 4u32)) as u32) & 0x0f0f_0f0fu32;
        let p = (c as u64 * 0x0101_0101u64) as u64;
        assert((p & 0xffff_ffffu64) == p % 0x1_0000_0000u64) by(bit_vector);
        assert(w as u64 == (p & 0xffff_ffffu64));
        assert(((p & 0xffff_ffffu64) >> 24u64) as u32 == ((c * 0x0101_0101u32) as u32) >> 24u32) by(bit_vector)
            requires p == (c as u64) * 0x0101_0101u64, (c as u64) < 0x1_0000u64;
        assert(((c * 0x0101_0101u32) as u32) >> 24u32 == ((m >> 0u32) & 1u32) + ((m >> 1u32) & 1u32)
            + ((m >> 2u32) & 1u32) + ((m >> 3u32) & 1u32) + ((m >> 4u32) & 1u32) + ((m >> 5u32) & 1u32)
            + ((m >> 6u32) & 1u32) + ((m >> 7u32) & 1u32) + ((m >> 8u32) & 1u32) + ((m >> 9u32) & 1u32)
            + ((m >> 10u32) & 1u32) + ((m >> 11u32) & 1u32) + ((m >> 12u32) & 1u32) + ((m >> 13u32) & 1u32)
            + ((m >> 14u32) & 1u32) + ((m >> 15u32) & 1u32)) by(bit_vector)
            requires m < 0x1_0000u32, a == (m - ((m >> 1u32) & 0x5555_5555u32)) as u32,
                b == ((a & 0x3333_3333u32) + ((a >> 2u32) & 0x3333_3333u32)) as u32,
                c == ((b + (b >> 4u32)) as u32) & 0x0f0f_0f0fu32;
        reveal_with_fuel(rank, 17);
        ones_bound(mask);
    }
    w >> 24
}

#[cfg(test)]
mod tests {
    use super::{DEAD, Vertices};

    /// Every live slot's vertex maps back to it, and the dead count matches.
    fn consistent(v: &Vertices) {
        assert_eq!(v.live.iter().filter(|&&packed| packed == DEAD).count(), v.dead, "dead count");
        for row in 0..v.rows() {
            for slot in 0..super::N_SLOTS {
                if let Some(vertex) = v.of(row, slot) {
                    assert_eq!((v.row(vertex), v.slot(vertex)), (row, slot), "row {row} slot {slot} -> vertex {vertex}");
                }
            }
        }
    }

    #[test]
    fn shorter_tail_then_full_capture() {
        let mut v = Vertices::default();
        v.assign(2, |_| 1).unwrap();
        // A three-row tail, removed, then a one-row tail with two slots.
        v.assign_tail(2, 2, 5, |_| 1).unwrap();
        v.park_tail(2);
        v.assign_tail(2, 2, 3, |_| 0b11).unwrap();
        consistent(&v);
        // A full capture over five rows (rows 3 and 4 empty).
        v.assign(5, |row| [1, 1, 0b11, 0, 0][row]).unwrap();
        consistent(&v);
    }

    #[test]
    fn fewer_rows_drop_their_vertices() {
        let mut v = Vertices::default();
        v.assign(4, |_| 0b101).unwrap();
        v.assign(2, |_| 0b101).unwrap();
        consistent(&v);
        assert_eq!(v.dead, 4);
        assert!((0..v.len()).all(|vertex| v.row(vertex) == usize::MAX || v.row(vertex) < 2));
    }

    #[test]
    fn tail_must_follow_the_numbering() {
        let mut v = Vertices::default();
        v.assign(2, |_| 1).unwrap();
        assert!(v.assign_tail(1, 2, 3, |_| 1).is_err());
        assert!(v.assign_tail(2, 1, 3, |_| 1).is_err());
    }

    #[test]
    fn count_matches_count_ones() {
        for mask in 0..=u16::MAX as u32 {
            assert_eq!(super::count(mask), mask.count_ones());
        }
    }
}
