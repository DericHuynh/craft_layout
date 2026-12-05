//! The static visit sequence of ordered frames: its certification, its
//! sweep and its full walk.
//!
//! An ordered frame (`layout_tree/batch/ordered.rs`) stores no dependency
//! graph. Each row keeps its depth, a visit number per axis and a shape word,
//! and every live slot's rank in the static visit sequence follows from them
//! (`Plan::rank`): pass (visit, axis, up or down), level, scan, row and the
//! slot's place among the row's slots. A slot's readers are found among the
//! slots of its own node, its parent and its children (`Plan::readers`).
//!
//! Verified with Verus (`proofs/view.rs`):
//!
//! * `settle` (certification) succeeds only when the plan is `certified`:
//!   every input that the request dispatcher (`sizing_requests::inputs`)
//!   gives a live slot of an enabled node is live and `precedes` it (an
//!   earlier pass, level or scan, or earlier on the same row), and the reader
//!   search finds the slot from that input (`reads` and `may_read`).
//!   `hidden_certified`: a plan certified with every row shown stays
//!   certified when rows are hidden.
//! * `readers` returns every live slot of an enabled node that the search
//!   considers, and only such slots.
//! * `Pending::sweep` evaluates the queued slots in rising rank. If the plan
//!   is certified and every live slot of an enabled node that is not queued
//!   is `consistent` (its value is its finish of its inputs' values), then
//!   after the sweep every such slot is consistent.
//! * `Plan::walk` evaluates every live slot of the enabled rows once, rows
//!   bucketed by depth with a counting sort (`Plan::bucket`); scans that no
//!   row needs are skipped (`flags_ok`). Every input precedes its reader in
//!   the walk, so afterwards every live slot of an enabled row is consistent.
//! * Consistent values on a set of slots closed under inputs are unique
//!   (`consistent_values_agree`), so a sweep or a walk ends with the values
//!   of any full evaluation.
//!
//! The tree is reached through the contracts of `CaptureSource`, the slot
//! values and the finish of a slot through `OrderedStep`, and the queue
//! through `RankQueue`. Their implementations are in the glue.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
#[cfg(verus_keep_ghost)]
use vstd::multiset::Multiset;
#[cfg(not(verus_keep_ghost))]
use super::cycle_rules;
#[cfg(verus_keep_ghost)]
use crate::cycles::kernel as cycle_rules;
use super::capture_graph::CaptureSource;
use super::sizing_requests::{self, Request, RequestAccess, RequestModel, RequestSource};
use crate::vec_memory::{FallibleVecMemory, VecMemory};
use cycle_rules::{Kind, slot_index};

/// The static visit sequence's scans of one level of a down pass. The first
/// computes each row's parent-relative declarations and then its Final, if
/// that reads no share. The second computes the shares of the level's
/// parents. The third computes each row's declarations that read a share and
/// then its Final.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const FIRST_SCAN: u64 = 0;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SHARE_SCAN: u64 = 1;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SHARED_SCAN: u64 = 2;

/// Levels fit 18 bits of a rank.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const LEVEL_LIMIT: u32 = 0x3fffe;
/// Visits per axis: each node's X and Y slots take part in up to sixteen
/// visits of their axis (four bits each).
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const VISIT_LIMIT: u8 = 15;

/// A row's shape: three bits for each slot index (`slot_index`) saying how
/// the slot is computed, which fixes its inputs and its rank.
///
/// Declarations:
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const ABSENT: u32 = 0;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const CONSTANT: u32 = 1;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const RATIO: u32 = 2;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const INTRINSIC: u32 = 3;
/// Intrinsic content that also reads the node's other Final (wrapped text,
/// content measured under the other axis's size).
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const INTRINSIC_OTHER: u32 = 4;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const FRACTION: u32 = 5;
/// A Fill that reads its parent's Final (outside a stack's main axis).
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const PARENT_FILL: u32 = 6;
/// A Fill on a stack's main axis, which reads the stack's share.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SHARE_FILL: u32 = 7;
/// Finals: one whose declarations read no share, or one that reads them.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SOLE: u32 = 1;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SHARED: u32 = 2;
/// The share slot's code is `LIVE` when a child reads it.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const LIVE: u32 = 1;
/// Flags above the ten slots' thirty bits.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const FREE_PLACED: u32 = 0x4000_0000;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SHARE_VERTICAL: u32 = 0x8000_0000;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SHARE_INDEX: usize = 8;

/// Classes of slots, for the reader search.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const FINAL: u8 = 1;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const DECLARATION: u8 = 2;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SHARE_SLOT: u8 = 4;

/// The code of slot `index` in `shape`.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(c =>
    requires index < 10,
    ensures c < 8,
    returns code(shape, index),
    no_unwind
))]
pub(crate) fn code(shape: u32, index: usize) -> u32 {
    #[cfg(verus_keep_ghost)]
    proof! { assert((shape >> ((3 * index) as u32)) & 7 < 8) by (bit_vector); }
    (shape >> (3 * index) as u32) & 7
}

/// A slot's index among its node's slots.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(index =>
    ensures index < 10,
    returns index_of(slot),
    no_unwind
))]
pub(crate) fn index_of(slot: Request<usize>) -> usize {
    slot_index(if slot.vertical { 1 } else { 0 }, slot.kind)
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns is_declaration(kind), no_unwind))]
pub(crate) fn is_declaration(kind: Kind) -> bool {
    match kind {
        Kind::Regular | Kind::Min | Kind::Max => true,
        _ => false,
    }
}

/// The class of a slot of `kind`.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns class(kind), no_unwind))]
pub(crate) fn class(kind: Kind) -> u8 {
    match kind {
        Kind::Final => FINAL,
        Kind::EvenShare => SHARE_SLOT,
        Kind::Flow => 0,
        _ => DECLARATION,
    }
}

/// Which classes of slots can read a slot of `kind`: on its own node, on its
/// parent, and on its children. A Final feeds its own node's ratio and
/// intrinsic declarations and its share, its parent's share (a stack reads
/// a child's main Final), and its children's parent-relative declarations.
/// A declaration feeds its own Final and its parent's intrinsic
/// declarations and share. A share feeds its children's Fill declarations.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns reader_classes(kind), no_unwind))]
pub(crate) fn reader_classes(kind: Kind) -> (u8, u8, u8) {
    match kind {
        Kind::Final => (DECLARATION | SHARE_SLOT, SHARE_SLOT, DECLARATION),
        Kind::EvenShare => (0, 0, DECLARATION),
        Kind::Flow => (0, 0, 0),
        _ => (FINAL, DECLARATION | SHARE_SLOT, 0),
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns same(a, b), no_unwind))]
pub(crate) fn same(a: Request<usize>, b: Request<usize>) -> bool {
    a.node == b.node && a.vertical == b.vertical && same_kind(a.kind, b.kind)
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(found => ensures found == (a == b), returns same_kind(a, b), no_unwind))]
pub(crate) fn same_kind(a: Kind, b: Kind) -> bool {
    match (a, b) {
        (Kind::Regular, Kind::Regular) | (Kind::Final, Kind::Final) | (Kind::Min, Kind::Min)
        | (Kind::Max, Kind::Max) | (Kind::EvenShare, Kind::EvenShare) | (Kind::Flow, Kind::Flow) => true,
        _ => false,
    }
}

/// Pack a rank: pass, level, phase, row and slot index, most significant
/// first.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns encode(pass, level, phase, row, index), no_unwind))]
pub(crate) fn encode(pass: u64, level: u64, phase: u64, row: u64, index: u64) -> u64 {
    pass << 58 | level << 40 | phase << 36 | row << 4 | index
}

/// The row of a packed rank.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns rank_row(rank), no_unwind))]
pub(crate) fn rank_row(rank: u64) -> u64 {
    rank >> 4 & 0xffff_ffff
}

/// A slot's place among its row's slots in a scan: its index, except that
/// a Final follows its declarations.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns sub_of(index), no_unwind))]
pub(crate) fn sub_of(index: usize) -> u64 {
    if index == 2 || index == 3 { index as u64 + 8 } else { index as u64 }
}

/// The slot index of a packed rank.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns rank_index(rank), no_unwind))]
pub(crate) fn rank_index(rank: u64) -> u64 {
    let sub = rank & 15;
    if sub == 10 || sub == 11 { sub - 8 } else { sub }
}

/// The pass, level and scan of a packed rank.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns rank_group(rank), no_unwind))]
pub(crate) fn rank_group(rank: u64) -> u64 {
    rank >> 36
}

/// The input at `input` rank may feed the reader at `reader`: it is in an
/// earlier group, or earlier on the same row of the same group.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns precedes(input, reader), no_unwind))]
pub(crate) fn precedes(input: u64, reader: u64) -> bool {
    rank_group(input) < rank_group(reader)
        || (rank_group(input) == rank_group(reader) && rank_row(input) == rank_row(reader)
            && (input & 15) < (reader & 15))
}

#[cfg(verus_keep_ghost)]
verus! {
/// Unpacking a rank recovers its row and slot index.
pub(crate) proof fn encode_parts(pass: u64, level: u64, phase: u64, row: u64, index: u64)
    requires pass < 64, level < 0x40000, phase < 16, row <= 0xffff_ffff, index < 16,
    ensures
        rank_row(encode(pass, level, phase, row, index)) == row,
        encode(pass, level, phase, row, index) & 15 == index,
        rank_group(encode(pass, level, phase, row, index)) == pass * 0x40_0000 + level * 16 + phase,
{
    assert(((pass << 58 | level << 40 | phase << 36 | row << 4 | index) >> 4) & 0xffff_ffff == row) by (bit_vector)
        requires pass < 64, level < 0x40000, phase < 16, row <= 0xffff_ffff, index < 16;
    assert((pass << 58 | level << 40 | phase << 36 | row << 4 | index) & 15 == index) by (bit_vector)
        requires pass < 64, level < 0x40000, phase < 16, row <= 0xffff_ffff, index < 16;
    assert((pass << 58 | level << 40 | phase << 36 | row << 4 | index) >> 36
        == add(mul(pass, 0x40_0000), add(mul(level, 16), phase))) by (bit_vector)
        requires pass < 64, level < 0x40000, phase < 16, row <= 0xffff_ffff, index < 16;
}

/// The slot index survives its place in a scan.
pub(crate) proof fn sub_parts(index: usize)
    requires index < 10,
    ensures sub_of(index) < 16, rank_index_of_sub(sub_of(index)) == index as u64,
{
}

pub(crate) open spec fn rank_index_of_sub(sub: u64) -> u64 {
    if sub == 10 || sub == 11 { (sub - 8) as u64 } else { sub }
}

/// The slot index of a rank is recovered from its last four bits.
pub(crate) proof fn rank_index_sub(rank: u64)
    ensures rank_index(rank) == rank_index_of_sub(rank & 15),
{
}

/// A rank that precedes another is smaller.
pub(crate) proof fn precedes_less(input: u64, reader: u64)
    requires precedes(input, reader),
    ensures input < reader,
{
    if rank_group(input) < rank_group(reader) {
        assert((input >> 36) < (reader >> 36) ==> input < reader) by (bit_vector);
    } else {
        assert(((input >> 36) == (reader >> 36) && ((input >> 4) & 0xffff_ffff) == ((reader >> 4) & 0xffff_ffff)
            && (input & 15) < (reader & 15)) ==> input < reader) by (bit_vector);
    }
}

/// The slot of `node` at `index`, given the node's share axis.
pub(crate) open spec fn slot_at(node: usize, index: usize, share: Option<bool>) -> Option<Request<usize>> {
    if index == SHARE_INDEX {
        match share {
            Some(vertical) => Some(sizing_requests::target(node, vertical, Kind::EvenShare)),
            None => None,
        }
    } else if index < 8 {
        let kind = if index / 2 == 0 { Kind::Regular } else if index / 2 == 1 { Kind::Final }
            else if index / 2 == 2 { Kind::Min } else { Kind::Max };
        Some(sizing_requests::target(node, index % 2 == 1, kind))
    } else {
        None
    }
}

/// A slot that is not a Flow is the slot at its own index.
pub(crate) proof fn index_round_trip(slot: Request<usize>, share: Option<bool>)
    requires
        !(slot.kind is Flow),
        slot.kind is EvenShare ==> share == Some(slot.vertical),
    ensures slot_at(slot.node, index_of(slot), share) == Some(slot),
{
}

/// The indices of a node's slots.
pub(crate) proof fn index_values(slot: Request<usize>)
    ensures
        slot.kind is Final ==> index_of(slot) == if slot.vertical { 3usize } else { 2usize },
        slot.kind is EvenShare ==> index_of(slot) == SHARE_INDEX,
        slot.kind is Regular ==> index_of(slot) == if slot.vertical { 1usize } else { 0usize },
        slot.kind is Min ==> index_of(slot) == if slot.vertical { 5usize } else { 4usize },
        slot.kind is Max ==> index_of(slot) == if slot.vertical { 7usize } else { 6usize },
{
}

/// The slot at an index has that index.
pub(crate) proof fn slot_at_index(node: usize, index: usize, share: Option<bool>)
    requires slot_at(node, index, share) is Some,
    ensures
        index_of(slot_at(node, index, share).unwrap()) == index,
        slot_at(node, index, share).unwrap().node == node,
{
    let q = slot_at(node, index, share).unwrap();
    if index == 0 { assert(q.kind is Regular && !q.vertical); }
    else if index == 1 { assert(q.kind is Regular && q.vertical); }
    else if index == 2 { assert(q.kind is Final && !q.vertical); }
    else if index == 3 { assert(q.kind is Final && q.vertical); }
    else if index == 4 { assert(q.kind is Min && !q.vertical); }
    else if index == 5 { assert(q.kind is Min && q.vertical); }
    else if index == 6 { assert(q.kind is Max && !q.vertical); }
    else if index == 7 { assert(q.kind is Max && q.vertical); }
}

/// The parent link of a topology names a child of the parent's list.
pub(crate) open spec fn tree_links(topology: sizing_requests::Topology<usize>) -> bool {
    forall|child: usize, parent: usize| #![trigger (topology.parent)(child), (topology.children)(parent)]
        (topology.parent)(child) == Some(parent)
        ==> exists|i: nat| #[trigger] sizing_requests::child_at((topology.children)(parent), i) == Some(child)
}
}

/// The ordered frame's per-row data: each row's depth below the root, its
/// visit of the X axis (bits 0-3) and the Y axis (bits 4-7), and its shape.
/// The passes run X↑ X↓ Y↑ Y↓ for visit 0, then again for visit 1, and so
/// on. A slot that reads its node's other axis takes a later visit
/// (`settle`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug, Default))]
pub(crate) struct Plan {
    pub(crate) depth: Vec<u32>,
    pub(crate) visit: Vec<u8>,
    pub(crate) shape: Vec<u32>,
    pub(crate) max_depth: u32,
}

#[cfg(verus_keep_ghost)]
verus! {
impl Plan {
    pub(crate) open spec fn rows(&self) -> nat { self.shape@.len() }

    pub(crate) open spec fn wf(&self) -> bool {
        &&& self.depth@.len() == self.shape@.len()
        &&& self.visit@.len() == self.shape@.len()
        &&& self.shape@.len() <= usize::MAX
        &&& self.shape@.len() <= 0x1_0000_0000
        &&& self.max_depth <= LEVEL_LIMIT
        &&& forall|n: int| 0 <= n < self.depth@.len() ==> #[trigger] self.depth@[n] <= self.max_depth
    }

    /// Two plans that differ at most in their visits.
    pub(crate) open spec fn same_frame(&self, other: &Plan) -> bool {
        &&& self.depth@ == other.depth@
        &&& self.shape@ == other.shape@
        &&& self.max_depth == other.max_depth
        &&& self.visit@.len() == other.visit@.len()
    }

    pub(crate) open spec fn spec_code(&self, slot: Request<usize>) -> u32 {
        code(self.shape@[slot.node as int], index_of(slot))
    }

    pub(crate) open spec fn spec_share_axis(&self, node: usize) -> Option<bool> {
        if node < self.shape@.len() && code(self.shape@[node as int], SHARE_INDEX) == LIVE {
            Some(self.shape@[node as int] & SHARE_VERTICAL != 0)
        } else {
            None
        }
    }

    pub(crate) open spec fn spec_visit(&self, slot: Request<usize>) -> u64 {
        ((self.visit@[slot.node as int] >> (if slot.vertical { 4u8 } else { 0u8 })) & 15u8) as u64
    }

    /// The slot's place in the static visit sequence, or `None` if it is not
    /// a live slot of the sequence.
    /// The pass, level and scan of `slot` in the static visit sequence.
    pub(crate) open spec fn spec_place(&self, slot: Request<usize>) -> Option<(u64, u64, u64)> {
        let node = slot.node;
        let up = (4 * self.spec_visit(slot) + if slot.vertical { 2u64 } else { 0u64 }) as u64;
        let down = (up + 1) as u64;
        let depth = self.depth@[node as int] as u64;
        let c = code(self.shape@[node as int], index_of(slot));
        match slot.kind {
            Kind::Flow => None,
            Kind::Final => Some((down, depth, if c == SHARED { SHARED_SCAN } else { FIRST_SCAN })),
            Kind::EvenShare => if self.spec_share_axis(node) == Some(slot.vertical) {
                Some((down, (depth + 1) as u64, SHARE_SCAN))
            } else { None },
            _ => if c == CONSTANT || c == RATIO || c == INTRINSIC || c == INTRINSIC_OTHER {
                Some((up, (self.max_depth - depth) as u64, FIRST_SCAN))
            } else if c == FRACTION || c == PARENT_FILL {
                Some((down, depth, FIRST_SCAN))
            } else if c == SHARE_FILL {
                Some((down, depth, SHARED_SCAN))
            } else { None },
        }
    }

    /// The slot's place in the static visit sequence, or `None` if it is not
    /// a live slot of the sequence.
    pub(crate) open spec fn spec_rank(&self, slot: Request<usize>) -> Option<u64> {
        if slot.node >= self.shape@.len() || slot.node > 0xffff_ffff {
            None
        } else {
            match self.spec_place(slot) {
                Some((pass, level, scan)) => Some(encode(pass, level, scan, slot.node as u64, sub_of(index_of(slot)))),
                None => None,
            }
        }
    }

    pub(crate) open spec fn live(&self, slot: Request<usize>) -> bool { self.spec_rank(slot) is Some }

    pub(crate) open spec fn rank_of(&self, slot: Request<usize>) -> u64 { self.spec_rank(slot).unwrap() }

    pub(crate) open spec fn spec_in_flow<S: CaptureSource>(&self, source: &S, node: usize) -> bool {
        self.shape@[node as int] & FREE_PLACED == 0 && !source.disabled(node)
    }

    pub(crate) open spec fn spec_has_fill(&self, node: usize, vertical: bool) -> bool {
        let shape = self.shape@[node as int];
        let axis: usize = if vertical { 1 } else { 0 };
        ||| code(shape, slot_index(axis, Kind::Regular)) == PARENT_FILL || code(shape, slot_index(axis, Kind::Regular)) == SHARE_FILL
        ||| code(shape, slot_index(axis, Kind::Min)) == PARENT_FILL || code(shape, slot_index(axis, Kind::Min)) == SHARE_FILL
        ||| code(shape, slot_index(axis, Kind::Max)) == PARENT_FILL || code(shape, slot_index(axis, Kind::Max)) == SHARE_FILL
    }

    /// Whether `reader` reads the live slot `input`: `sizing_requests::inputs`
    /// restated over shapes. `settle` checks it against the requests the
    /// dispatcher emits for every live slot.
    pub(crate) open spec fn spec_reads<S: CaptureSource>(&self, source: &S, r: Request<usize>, s: Request<usize>) -> bool {
        let parent = source.topology().parent;
        if r.node >= self.shape@.len() || s.node >= self.shape@.len() {
            false
        } else {
            match r.kind {
                Kind::Final => s.node == r.node && s.vertical == r.vertical && is_declaration(s.kind),
                Kind::EvenShare =>
                    if same(s, sizing_requests::target(r.node, r.vertical, Kind::Final)) {
                        true
                    } else if parent(s.node) != Some(r.node) || s.vertical != r.vertical || !self.spec_in_flow(source, s.node) {
                        false
                    } else if self.spec_has_fill(s.node, r.vertical) {
                        is_declaration(s.kind) && self.spec_code(s) != PARENT_FILL && self.spec_code(s) != SHARE_FILL
                    } else {
                        s.kind is Final
                    },
                Kind::Flow => false,
                _ => {
                    let c = self.spec_code(r);
                    if c == RATIO {
                        same(s, sizing_requests::target(r.node, !r.vertical, Kind::Final))
                    } else if c == INTRINSIC || c == INTRINSIC_OTHER {
                        (c == INTRINSIC_OTHER && same(s, sizing_requests::target(r.node, !r.vertical, Kind::Final)))
                            || (parent(s.node) == Some(r.node)
                                && s.vertical == r.vertical
                                && is_declaration(s.kind)
                                && self.spec_in_flow(source, s.node)
                                && self.spec_code(s) != FRACTION && self.spec_code(s) != PARENT_FILL
                                && self.spec_code(s) != SHARE_FILL)
                    } else if c == FRACTION || c == PARENT_FILL {
                        match parent(r.node) {
                            Some(p) => same(s, sizing_requests::target(p, r.vertical, Kind::Final)),
                            None => false,
                        }
                    } else if c == SHARE_FILL {
                        match parent(r.node) {
                            Some(p) => same(s, sizing_requests::target(p, r.vertical, Kind::EvenShare)),
                            None => false,
                        }
                    } else {
                        false
                    }
                }
            }
        }
    }

    /// Every input of `slot` is a live slot of an enabled node that ranks
    /// below it and that the reader search finds `slot` from.
    pub(crate) open spec fn checked<S: CaptureSource>(&self, source: &S, slot: Request<usize>) -> bool {
        let inputs = sizing_requests::inputs(source.topology(), slot);
        forall|k: int| 0 <= k < inputs.len() ==> {
            let input = #[trigger] inputs[k];
            &&& self.live(input)
            &&& self.rank_of(input) < self.rank_of(slot)
            &&& precedes(self.rank_of(input), self.rank_of(slot))
            &&& self.spec_reads(source, slot, input)
            &&& may_read(source.topology(), slot, input)
        }
    }

    /// Every live slot of an enabled node is checked.
    pub(crate) open spec fn certified<S: CaptureSource>(&self, source: &S) -> bool {
        forall|slot: Request<usize>| self.live(slot) && !source.disabled(slot.node)
            ==> #[trigger] self.checked(source, slot)
    }
}

/// Whether the reader search for `input` considers `reader`.
pub(crate) open spec fn may_read(topology: sizing_requests::Topology<usize>, reader: Request<usize>, input: Request<usize>) -> bool {
    let (own, parent, child) = reader_classes(input.kind);
    let classes = if reader.node == input.node {
        own
    } else if (topology.parent)(input.node) == Some(reader.node) {
        parent
    } else if (topology.parent)(reader.node) == Some(input.node) {
        child
    } else {
        0u8
    };
    classes & class(reader.kind) != 0
}

/// Plans that differ only in their visits have the same live slots.
pub(crate) proof fn same_frame_live(a: &Plan, b: &Plan, slot: Request<usize>)
    requires a.same_frame(b),
    ensures a.live(slot) == b.live(slot), a.spec_share_axis(slot.node) == b.spec_share_axis(slot.node),
{
}

/// Plans that differ only in their visits read alike.
pub(crate) proof fn same_frame_reads<S: CaptureSource>(a: &Plan, b: &Plan, source: &S, r: Request<usize>, s: Request<usize>)
    requires a.same_frame(b),
    ensures a.spec_reads(source, r, s) == b.spec_reads(source, r, s),
{
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Plan {
    /// The code of `slot` in its row's shape.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(c =>
        requires slot.node < self.shape@.len(),
        ensures c == self.spec_code(slot),
        no_unwind
    ))]
    pub(crate) fn code(&self, slot: Request<usize>) -> u32 {
        code(self.shape[slot.node], index_of(slot))
    }

    /// The axis of `node`'s live share, as a request's `vertical`.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(axis =>
        ensures axis == self.spec_share_axis(node),
        no_unwind
    ))]
    pub(crate) fn share_axis(&self, node: usize) -> Option<bool> {
        if node >= self.shape.len() {
            return None;
        }
        let shape = self.shape[node];
        if code(shape, SHARE_INDEX) == LIVE { Some(shape & SHARE_VERTICAL != 0) } else { None }
    }

    /// The slot's place in the static visit sequence, or `None` if it is not
    /// a live slot of the sequence.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(rank =>
        requires self.wf(),
        ensures
            rank == self.spec_rank(slot),
            rank matches Some(r) ==> rank_row(r) == slot.node as u64 && rank_index(r) == index_of(slot) as u64,
        no_unwind
    ))]
    pub(crate) fn rank(&self, slot: Request<usize>) -> Option<u64> {
        let node = slot.node;
        if node >= self.shape.len() || node > 0xffff_ffff {
            return None;
        }
        let shift: u8 = if slot.vertical { 4 } else { 0 };
        let byte = self.visit[node];
        let visit = ((byte >> shift) & 15) as u64;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert((byte >> shift) & 15u8 <= 15u8) by (bit_vector);
        }
        let up = 4 * visit + if slot.vertical { 2 } else { 0 };
        let down = up + 1;
        let depth = self.depth[node] as u64;
        let index = index_of(slot);
        let c = code(self.shape[node], index);
        let (pass, level, scan) = match slot.kind {
            Kind::Flow => return None,
            Kind::Final => (down, depth, if c == SHARED { SHARED_SCAN } else { FIRST_SCAN }),
            Kind::EvenShare => {
                match self.share_axis(node) {
                    Some(vertical) if vertical == slot.vertical => {}
                    _ => return None,
                }
                (down, depth + 1, SHARE_SCAN)
            }
            _ => {
                if c == CONSTANT || c == RATIO || c == INTRINSIC || c == INTRINSIC_OTHER {
                    (up, self.max_depth as u64 - depth, FIRST_SCAN)
                } else if c == FRACTION || c == PARENT_FILL {
                    (down, depth, FIRST_SCAN)
                } else if c == SHARE_FILL {
                    (down, depth, SHARED_SCAN)
                } else {
                    return None;
                }
            }
        };
        let sub = sub_of(index);
        #[cfg(verus_keep_ghost)]
        proof! {
            encode_parts(pass, level, scan, node as u64, sub);
            sub_parts(index);
            rank_index_sub(encode(pass, level, scan, node as u64, sub));
        }
        Some(encode(pass, level, scan, node as u64, sub))
    }

    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(flow =>
        requires node < self.shape@.len(),
        ensures flow == self.spec_in_flow(source, node),
        no_unwind
    ))]
    fn in_flow<S: CaptureSource>(&self, source: &S, node: usize) -> bool {
        self.shape[node] & FREE_PLACED == 0 && !source.is_disabled(node)
    }

    /// Whether `node` has a Fill declaration on this axis (`wrap_has_fill`).
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(fill =>
        requires node < self.shape@.len(),
        ensures fill == self.spec_has_fill(node, vertical),
        no_unwind
    ))]
    fn has_fill(&self, node: usize, vertical: bool) -> bool {
        let shape = self.shape[node];
        let axis = if vertical { 1 } else { 0 };
        let regular = code(shape, slot_index(axis, Kind::Regular));
        let minimum = code(shape, slot_index(axis, Kind::Min));
        let maximum = code(shape, slot_index(axis, Kind::Max));
        regular == PARENT_FILL || regular == SHARE_FILL
            || minimum == PARENT_FILL || minimum == SHARE_FILL
            || maximum == PARENT_FILL || maximum == SHARE_FILL
    }

    /// Whether `r` reads the live slot `s` (`spec_reads`).
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(found =>
        ensures found == self.spec_reads(source, r, s),
        no_unwind
    ))]
    pub(crate) fn reads<S: CaptureSource>(&self, source: &S, r: Request<usize>, s: Request<usize>) -> bool {
        if r.node >= self.shape.len() || s.node >= self.shape.len() {
            return false;
        }
        match r.kind {
            Kind::Final => s.node == r.node && s.vertical == r.vertical && is_declaration(s.kind),
            Kind::EvenShare => {
                if same(s, sizing_requests::target(r.node, r.vertical, Kind::Final)) {
                    return true;
                }
                let child_of = match RequestSource::parent(source, s.node) {
                    Some(parent) => parent == r.node,
                    None => false,
                };
                if !child_of || s.vertical != r.vertical || !self.in_flow(source, s.node) {
                    return false;
                }
                if self.has_fill(s.node, r.vertical) {
                    let c = self.code(s);
                    is_declaration(s.kind) && c != PARENT_FILL && c != SHARE_FILL
                } else {
                    match s.kind {
                        Kind::Final => true,
                        _ => false,
                    }
                }
            }
            Kind::Flow => false,
            _ => {
                let c = self.code(r);
                if c == RATIO {
                    same(s, sizing_requests::target(r.node, !r.vertical, Kind::Final))
                } else if c == INTRINSIC || c == INTRINSIC_OTHER {
                    if c == INTRINSIC_OTHER && same(s, sizing_requests::target(r.node, !r.vertical, Kind::Final)) {
                        return true;
                    }
                    let child_of = match RequestSource::parent(source, s.node) {
                        Some(parent) => parent == r.node,
                        None => false,
                    };
                    if !child_of || s.vertical != r.vertical || !is_declaration(s.kind) || !self.in_flow(source, s.node) {
                        return false;
                    }
                    let d = self.code(s);
                    d != FRACTION && d != PARENT_FILL && d != SHARE_FILL
                } else if c == FRACTION || c == PARENT_FILL {
                    match RequestSource::parent(source, r.node) {
                        Some(parent) => same(s, sizing_requests::target(parent, r.vertical, Kind::Final)),
                        None => false,
                    }
                } else if c == SHARE_FILL {
                    match RequestSource::parent(source, r.node) {
                        Some(parent) => same(s, sizing_requests::target(parent, r.vertical, Kind::EvenShare)),
                        None => false,
                    }
                } else {
                    false
                }
            }
        }
    }

    /// The live slot of `node` at `index`, if there is one.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(slot =>
        requires self.wf(),
        ensures
            slot == (if node < self.shape@.len() { slot_at(node, index, self.spec_share_axis(node)) } else { None }),
        no_unwind
    ))]
    pub(crate) fn slot(&self, node: usize, index: usize) -> Option<Request<usize>> {
        if node >= self.shape.len() {
            return None;
        }
        if index == SHARE_INDEX {
            return match self.share_axis(node) {
                Some(vertical) => Some(sizing_requests::target(node, vertical, Kind::EvenShare)),
                None => None,
            };
        }
        if index >= 8 {
            return None;
        }
        let kind = if index / 2 == 0 {
            Kind::Regular
        } else if index / 2 == 1 {
            Kind::Final
        } else if index / 2 == 2 {
            Kind::Min
        } else {
            Kind::Max
        };
        Some(sizing_requests::target(node, index % 2 == 1, kind))
    }
}

/// Whether the reader search for `input` considers `reader` (`may_read`).
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(found =>
    ensures found == may_read(source.topology(), reader, input),
    no_unwind
))]
pub(crate) fn considers<S: RequestSource<Id = usize>>(source: &S, reader: Request<usize>, input: Request<usize>) -> bool {
    let (own, parent, child) = reader_classes(input.kind);
    let classes = if reader.node == input.node {
        own
    } else if match RequestSource::parent(source, input.node) { Some(p) => p == reader.node, None => false } {
        parent
    } else if match RequestSource::parent(source, reader.node) { Some(p) => p == input.node, None => false } {
        child
    } else {
        0
    };
    classes & class(reader.kind) != 0
}

#[cfg(verus_keep_ghost)]
verus! {
impl Plan {
    /// `reader` is a slot that the reader search for `slot` returns when it
    /// visits `reader`'s node with `classes`.
    pub(crate) open spec fn qualifies<S: CaptureSource>(&self, source: &S, slot: Request<usize>, reader: Request<usize>, classes: u8) -> bool {
        &&& self.live(reader)
        &&& !source.disabled(reader.node)
        &&& !same(reader, slot)
        &&& self.spec_reads(source, reader, slot)
        &&& classes & class(reader.kind) != 0
    }

    /// The readers the search returns: the live slots of enabled nodes that
    /// read `slot`.
    pub(crate) open spec fn found<S: CaptureSource>(&self, source: &S, slot: Request<usize>, reader: Request<usize>) -> bool {
        &&& self.live(reader)
        &&& !source.disabled(reader.node)
        &&& self.spec_reads(source, reader, slot)
    }
}

proof fn no_class(classes: u8, kind: Kind)
    requires classes == 0,
    ensures classes & class(kind) == 0,
{
    let c = class(kind);
    assert(0u8 & c == 0u8) by (bit_vector);
}

/// Every slot that the reader search visits and that reads `slot` is live.
proof fn reader_is_live<S: CaptureSource>(plan: &Plan, source: &S, slot: Request<usize>, reader: Request<usize>)
    requires
        plan.wf(), reader.node < plan.shape@.len(), reader.node <= 0xffff_ffff,
        slot_at(reader.node, index_of(reader), plan.spec_share_axis(reader.node)) == Some(reader),
        plan.spec_reads(source, reader, slot),
    ensures plan.live(reader),
{
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Plan {
    /// Append the slot of `node` at `index` if it is live and reads `slot`.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires self.wf(), node < self.shape@.len(), node <= 0xffff_ffff, !source.disabled(node),
        ensures
            final(out)@.len() >= old(out)@.len(),
            final(out)@.subrange(0, old(out)@.len() as int) == old(out)@,
            forall|x: Request<usize>| #[trigger] old(out)@.contains(x) ==> final(out)@.contains(x),
            forall|k: int| 0 <= k < old(out)@.len() ==> #[trigger] final(out)@[k] == old(out)@[k],
            forall|k: int| old(out)@.len() <= k < final(out)@.len()
                ==> self.found(source, slot, #[trigger] final(out)@[k]),
            forall|reader: Request<usize>| reader.node == node && index_of(reader) == index
                && #[trigger] self.found(source, slot, reader) && !same(reader, slot) ==> final(out)@.contains(reader),
        no_unwind
    ))]
    fn consider<S: CaptureSource, M: VecMemory>(&self, source: &S, node: usize, index: usize, slot: Request<usize>,
        out: &mut Vec<Request<usize>>)
    {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost start = out@; }
        if let Some(reader) = self.slot(node, index) {
            if !same(reader, slot) && self.reads(source, reader, slot) {
                M::append(out, reader);
                #[cfg(verus_keep_ghost)]
                proof! {
                    reader_is_live(self, source, slot, reader);
                    assert(out@[start.len() as int] == reader);
                    assert(out@.subrange(0, start.len() as int) =~= start);
                    assert forall|x: Request<usize>| #[trigger] start.contains(x) implies out@.contains(x) by {
                        let k = choose|k: int| 0 <= k < start.len() && start[k] == x;
                        assert(out@[k] == x);
                    }
                    assert forall|r: Request<usize>| r.node == node && index_of(r) == index
                        && #[trigger] self.found(source, slot, r) && !same(r, slot) implies out@.contains(r) by {
                        index_round_trip(r, self.spec_share_axis(node));
                    }
                }
                return;
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(out@.subrange(0, start.len() as int) =~= start);
            assert forall|r: Request<usize>| r.node == node && index_of(r) == index
                && #[trigger] self.found(source, slot, r) && !same(r, slot) implies out@.contains(r) by {
                index_round_trip(r, self.spec_share_axis(node));
            }
        }
    }

    /// Append the declaration of `node` at `index` if it is present and
    /// reads `slot`.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires self.wf(), node < self.shape@.len(), node <= 0xffff_ffff, !source.disabled(node), shape == self.shape@[node as int],
            index < 8, index != 2, index != 3,
        ensures
            final(out)@.len() >= old(out)@.len(),
            final(out)@.subrange(0, old(out)@.len() as int) == old(out)@,
            forall|x: Request<usize>| #[trigger] old(out)@.contains(x) ==> final(out)@.contains(x),
            forall|k: int| 0 <= k < old(out)@.len() ==> #[trigger] final(out)@[k] == old(out)@[k],
            forall|k: int| old(out)@.len() <= k < final(out)@.len()
                ==> self.found(source, slot, #[trigger] final(out)@[k]),
            forall|reader: Request<usize>| reader.node == node && index_of(reader) == index
                && #[trigger] self.found(source, slot, reader) && !same(reader, slot) ==> final(out)@.contains(reader),
        no_unwind
    ))]
    fn consider_declaration<S: CaptureSource, M: VecMemory>(&self, source: &S, node: usize, shape: u32, index: usize,
        slot: Request<usize>, out: &mut Vec<Request<usize>>)
    {
        if code(shape, index) != ABSENT {
            self.consider::<S, M>(source, node, index, slot, out);
        } else {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(out@.subrange(0, out@.len() as int) =~= out@);
                assert forall|r: Request<usize>| r.node == node && index_of(r) == index
                    && #[trigger] self.found(source, slot, r) && !same(r, slot) implies out@.contains(r) by {
                    // An absent declaration is not live.
                    assert(self.spec_code(r) == ABSENT);
                }
            }
        }
    }

    /// Append the slots of `node` in `classes` that read `slot`.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires self.wf(),
        ensures
            final(out)@.len() >= old(out)@.len(),
            final(out)@.subrange(0, old(out)@.len() as int) == old(out)@,
            forall|x: Request<usize>| #[trigger] old(out)@.contains(x) ==> final(out)@.contains(x),
            forall|k: int| old(out)@.len() <= k < final(out)@.len()
                ==> self.found(source, slot, #[trigger] final(out)@[k]),
            forall|reader: Request<usize>| reader.node == node && #[trigger] self.qualifies(source, slot, reader, classes)
                ==> final(out)@.contains(reader),
        no_unwind
    ))]
    fn gather<S: CaptureSource, M: VecMemory>(&self, source: &S, node: usize, classes: u8, slot: Request<usize>,
        out: &mut Vec<Request<usize>>)
    {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost start = out@; }
        if classes == 0 || node >= self.shape.len() || node > 0xffff_ffff || source.is_disabled(node) {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(out@.subrange(0, out@.len() as int) =~= out@);
                assert forall|reader: Request<usize>| reader.node == node && #[trigger] self.qualifies(source, slot, reader, classes)
                    implies out@.contains(reader) by {
                    if classes == 0 { no_class(classes, reader.kind); }
                }
            }
            return;
        }
        let shape = self.shape[node];
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost o0 = out@; }
        if classes & FINAL != 0 {
            self.consider::<S, M>(source, node, 2, slot, out);
            self.consider::<S, M>(source, node, 3, slot, out);
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost o1 = out@; }
        if classes & DECLARATION != 0 {
            self.consider_declaration::<S, M>(source, node, shape, 0, slot, out);
            self.consider_declaration::<S, M>(source, node, shape, 1, slot, out);
            self.consider_declaration::<S, M>(source, node, shape, 4, slot, out);
            self.consider_declaration::<S, M>(source, node, shape, 5, slot, out);
            self.consider_declaration::<S, M>(source, node, shape, 6, slot, out);
            self.consider_declaration::<S, M>(source, node, shape, 7, slot, out);
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost o2 = out@; }
        if classes & SHARE_SLOT != 0 {
            self.consider::<S, M>(source, node, SHARE_INDEX, slot, out);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(out@.subrange(0, start.len() as int) =~= start);
            assert forall|reader: Request<usize>| reader.node == node && #[trigger] self.qualifies(source, slot, reader, classes)
                implies out@.contains(reader) by {
                index_values(reader);
                assert(self.found(source, slot, reader));
                if reader.kind is Final {
                    assert(classes & FINAL != 0);
                    assert(o1.contains(reader));
                } else if reader.kind is EvenShare {
                    assert(classes & SHARE_SLOT != 0);
                } else {
                    assert(classes & DECLARATION != 0);
                    assert(o2.contains(reader));
                }
            }
        }
    }

    /// Append every slot that reads `slot`: the candidates among the live
    /// slots of its node, its parent and its children that `reads` it.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires self.wf(),
        ensures
            final(out)@.len() >= old(out)@.len(),
            final(out)@.subrange(0, old(out)@.len() as int) == old(out)@,
            forall|k: int| old(out)@.len() <= k < final(out)@.len()
                ==> self.found(source, slot, #[trigger] final(out)@[k]),
            tree_links(source.topology()) ==> forall|reader: Request<usize>|
                #[trigger] self.found(source, slot, reader) && !same(reader, slot)
                && may_read(source.topology(), reader, slot) ==> final(out)@.contains(reader),
        no_unwind
    ))]
    pub(crate) fn readers<S: CaptureSource, M: VecMemory>(&self, source: &S, slot: Request<usize>, out: &mut Vec<Request<usize>>) {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost start = out@; }
        let (own, parent, child) = reader_classes(slot.kind);
        self.gather::<S, M>(source, slot.node, own, slot, out);
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost after_own = out@; }
        let up = RequestSource::parent(source, slot.node);
        if parent != 0 {
            if let Some(node) = up {
                self.gather::<S, M>(source, node, parent, slot, out);
            }
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost after_parent = out@;
            let ghost children = (source.topology().children)(slot.node);
            let ghost mut i: nat = 0;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|k: int| 0 <= k < start.len() implies after_parent.subrange(0, start.len() as int)[k] == start[k] by {
                assert(after_parent.subrange(0, after_own.len() as int)[k] == after_own[k]);
                assert(after_own.subrange(0, start.len() as int)[k] == start[k]);
            }
            assert(after_parent.subrange(0, start.len() as int) =~= start);
            assert forall|k: int| start.len() <= k < after_parent.len() implies self.found(source, slot, #[trigger] after_parent[k]) by {
                if k < after_own.len() {
                    assert(after_parent.subrange(0, after_own.len() as int)[k] == after_own[k]);
                }
            }
        }
        if child != 0 {
            let mut next = RequestSource::first_child(source, slot.node);
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant
                    self.wf(), child != 0,
                    children == (source.topology().children)(slot.node),
                    next == sizing_requests::child_at(children, i),
                    i <= children.len(),
                    out@.len() >= after_parent.len(),
                    out@.subrange(0, after_parent.len() as int) == after_parent,
                    forall|k: int| start.len() <= k < out@.len() ==> self.found(source, slot, #[trigger] out@[k]),
                    forall|reader: Request<usize>, j: nat| j < i
                        && #[trigger] sizing_requests::child_at(children, j) == Some(reader.node)
                        && #[trigger] self.qualifies(source, slot, reader, child) ==> out@.contains(reader),
                decreases children.len() - i,
            ))]
            while next.is_some() {
                let node = match next { Some(node) => node, None => 0 };
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost before = out@; }
                self.gather::<S, M>(source, node, child, slot, out);
                let following = RequestSource::next_child(source, slot.node, node);
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(sizing_requests::child_at(children, i) == Some(node));
                    assert forall|k: int| 0 <= k < after_parent.len() implies out@.subrange(0, after_parent.len() as int)[k] == after_parent[k] by {
                        assert(out@.subrange(0, before.len() as int)[k] == before[k]);
                        assert(before.subrange(0, after_parent.len() as int)[k] == after_parent[k]);
                    }
                    assert(out@.subrange(0, after_parent.len() as int) =~= after_parent);
                    assert forall|k: int| start.len() <= k < out@.len() implies self.found(source, slot, #[trigger] out@[k]) by {
                        if k < before.len() { assert(out@.subrange(0, before.len() as int)[k] == before[k]); }
                    }
                    assert forall|reader: Request<usize>, j: nat| j < i + 1
                        && #[trigger] sizing_requests::child_at(children, j) == Some(reader.node)
                        && #[trigger] self.qualifies(source, slot, reader, child) implies out@.contains(reader) by {
                        if j < i {
                            let k = choose|k: int| 0 <= k < before.len() && before[k] == reader;
                            assert(out@.subrange(0, before.len() as int)[k] == before[k]);
                        }
                    }
                    i = i + 1;
                }
                next = following;
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|reader: Request<usize>, j: nat|
                    #[trigger] sizing_requests::child_at(children, j) == Some(reader.node)
                    && #[trigger] self.qualifies(source, slot, reader, child) implies out@.contains(reader) by {
                    assert(i >= children.len());
                    assert(j < children.len());
                }
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            let finish = out@;
            assert(finish.subrange(0, start.len() as int) =~= start) by {
                assert forall|k: int| 0 <= k < start.len() implies finish.subrange(0, start.len() as int)[k] == start[k] by {
                    if child != 0 {
                        assert(finish.subrange(0, after_parent.len() as int)[k] == after_parent[k]);
                    }
                    assert(after_parent.subrange(0, start.len() as int)[k] == start[k]);
                }
            }
            if tree_links(source.topology()) {
                assert forall|reader: Request<usize>|
                    #[trigger] self.found(source, slot, reader) && !same(reader, slot)
                    && may_read(source.topology(), reader, slot) implies finish.contains(reader) by {
                    let parent_of = source.topology().parent;
                    // Earlier contents stay.
                    let keep = |x: Request<usize>, s: Seq<Request<usize>>| s.contains(x) ==> finish.contains(x);
                    let classes = reader_classes(slot.kind);
                    assert(classes.0 == own && classes.1 == parent && classes.2 == child);
                    if reader.node == slot.node {
                        assert(classes.0 & class(reader.kind) != 0);
                        assert(self.qualifies(source, slot, reader, own));
                        assert(after_own.contains(reader));
                        let k = choose|k: int| 0 <= k < after_own.len() && after_own[k] == reader;
                        assert(after_parent.subrange(0, after_own.len() as int)[k] == after_own[k]);
                        if child != 0 { assert(finish.subrange(0, after_parent.len() as int)[k] == after_parent[k]); }
                    } else if parent_of(slot.node) == Some(reader.node) {
                        assert(classes.1 & class(reader.kind) != 0);
                        assert(self.qualifies(source, slot, reader, parent));
                        if parent == 0 { no_class(parent, reader.kind); }
                        assert(after_parent.contains(reader));
                        let k = choose|k: int| 0 <= k < after_parent.len() && after_parent[k] == reader;
                        if child != 0 { assert(finish.subrange(0, after_parent.len() as int)[k] == after_parent[k]); }
                    } else {
                        assert(parent_of(reader.node) == Some(slot.node));
                        assert(self.qualifies(source, slot, reader, child));
                        if child == 0 { no_class(child, reader.kind); }
                        let j = choose|j: nat| #[trigger] sizing_requests::child_at(children, j) == Some(reader.node);
                        assert(j < children.len());
                    }
                }
            }
        }
    }
}

#[cfg(verus_keep_ghost)]
verus! {
/// Visits a row can still take.
pub(crate) open spec fn slack(b: u8) -> nat {
    ((15 - (b & 15u8)) + (15 - ((b >> 4u8) & 15u8))) as nat
}

/// Visits the frame can still take, which bounds certification.
pub(crate) open spec fn budget(visits: Seq<u8>) -> nat
    decreases visits.len(),
{
    if visits.len() == 0 { 0 } else { budget(visits.drop_last()) + slack(visits.last()) }
}

proof fn budget_update(visits: Seq<u8>, n: int, b: u8)
    requires 0 <= n < visits.len(),
    ensures budget(visits.update(n, b)) + slack(visits[n]) == budget(visits) + slack(b),
    decreases visits.len(),
{
    let updated = visits.update(n, b);
    if n == visits.len() - 1 {
        assert(updated.drop_last() =~= visits.drop_last());
    } else {
        budget_update(visits.drop_last(), n, b);
        assert(updated.drop_last() =~= visits.drop_last().update(n, b));
    }
}

proof fn nibbles(b: u8)
    ensures b & 15u8 <= 15u8, (b >> 4u8) & 15u8 <= 15u8,
{
    assert(b & 15u8 <= 15u8 && (b >> 4u8) & 15u8 <= 15u8) by (bit_vector);
}

/// Taking the next visit of one axis leaves the other axis's visit.
proof fn bump_visit(b: u8, vertical: bool)
    requires ((b >> (if vertical { 4u8 } else { 0u8 })) & 15u8) < 15u8,
    ensures ({
        let shift: u8 = if vertical { 4u8 } else { 0u8 };
        let other: u8 = if vertical { 0u8 } else { 4u8 };
        let next = (b + (1u8 << shift)) as u8;
        &&& b + (1u8 << shift) <= 255
        &&& (next >> shift) & 15u8 == ((b >> shift) & 15u8) + 1
        &&& (next >> other) & 15u8 == (b >> other) & 15u8
        &&& slack(next) + 1 == slack(b)
    }),
{
    assert(1u8 << 4u8 == 16u8) by (bit_vector);
    assert(1u8 << 0u8 == 1u8) by (bit_vector);
    assert(b >> 0u8 == b) by (bit_vector);
    nibbles(b);
    if vertical {
        assert(b < 240u8) by (bit_vector) requires ((b >> 4u8) & 15u8) < 15u8;
        let next = (b + 16) as u8;
        assert(next == add(b, 16u8));
        assert((add(b, 16u8) >> 4u8) & 15u8 == ((b >> 4u8) & 15u8) + 1
            && add(b, 16u8) & 15u8 == b & 15u8
            && add(b, 16u8) >> 0u8 == add(b, 16u8)) by (bit_vector)
            requires b < 240u8;
        assert(b + (1u8 << 4u8) <= 255);
        assert((next >> 4u8) & 15u8 == ((b >> 4u8) & 15u8) + 1);
        assert((next >> 0u8) & 15u8 == (b >> 0u8) & 15u8);
        nibbles(next);
        assert(slack(next) + 1 == slack(b));
    } else {
        assert(b < 255u8) by (bit_vector) requires (b & 15u8) < 15u8;
        let next = (b + 1) as u8;
        assert(next == add(b, 1u8));
        assert((add(b, 1u8) >> 4u8) & 15u8 == (b >> 4u8) & 15u8
            && add(b, 1u8) & 15u8 == (b & 15u8) + 1
            && add(b, 1u8) >> 0u8 == add(b, 1u8)) by (bit_vector)
            requires (b & 15u8) < 15u8;
        assert(b + (1u8 << 0u8) <= 255);
        assert((next >> 0u8) & 15u8 == ((b >> 0u8) & 15u8) + 1);
        assert((next >> 4u8) & 15u8 == (b >> 4u8) & 15u8);
        nibbles(next);
        assert(slack(next) + 1 == slack(b));
    }
}

/// A visit bump moves only the slots of its node and axis.
proof fn bump_ranks(before: &Plan, after: &Plan, node: usize, vertical: bool, slot: Request<usize>)
    requires
        before.wf(), after.same_frame(before), node < before.shape@.len(),
        after.visit@ == before.visit@.update(node as int, after.visit@[node as int]),
        ({
            let other: u8 = if vertical { 0u8 } else { 4u8 };
            (after.visit@[node as int] >> other) & 15u8 == (before.visit@[node as int] >> other) & 15u8
        }),
        !(slot.node == node && slot.vertical == vertical),
    ensures after.spec_rank(slot) == before.spec_rank(slot),
{
    if slot.node < before.shape@.len() {
        assert(after.spec_visit(slot) == before.spec_visit(slot));
    }
}
}

/// Collects the inputs the request dispatcher gives a slot.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct Collect<'a, S, M> {
    pub(crate) source: &'a S,
    pub(crate) inputs: Vec<Request<usize>>,
    pub(crate) memory: core::marker::PhantomData<M>,
}

#[cfg(verus_keep_ghost)]
verus! {
impl<'a, S: CaptureSource, M: VecMemory> RequestModel for Collect<'a, S, M> {
    type Id = usize;
    type Source = S;
    type Event = Request<usize>;
    type Context = ();

    #[verifier::prophetic]
    closed spec fn context(&self) -> () { () }

    closed spec fn topology(&self) -> sizing_requests::Topology<usize> { self.source.topology() }

    closed spec fn projection(&self) -> spec_fn(Request<usize>) -> Request<usize> { |q: Request<usize>| q }

    closed spec fn requests(&self) -> Seq<Request<usize>> { self.inputs@ }
}

impl<'a, S: CaptureSource, M: VecMemory> Collect<'a, S, M> {
    pub(crate) closed spec fn collected(&self) -> Seq<Request<usize>> { self.inputs@ }

    pub(crate) proof fn reveal(&self)
        ensures
            self.collected() == self.requests(),
            self.collected() == self.inputs@,
            self.topology() == self.source.topology(),
            self.projection() == (|q: Request<usize>| q),
    {
    }
}
}

#[cfg(not(verus_keep_ghost))]
impl<S: CaptureSource, M: VecMemory> RequestModel for Collect<'_, S, M> {
    type Id = usize;
    type Source = S;
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<'a, S: CaptureSource, M: VecMemory> RequestAccess for Collect<'a, S, M> {
    #[inline(always)]
    fn source(&self) -> &S {
        self.source
    }

    #[inline(always)]
    fn emit(&mut self, slot: Request<usize>) {
        M::append(&mut self.inputs, slot);
    }
}

#[cfg(verus_keep_ghost)]
verus! {
/// The input checks of `settle` for the inputs before `k`.
pub(crate) open spec fn inputs_ok<S: CaptureSource>(plan: &Plan, source: &S, reader: Request<usize>,
    inputs: Seq<Request<usize>>, k: int) -> bool
{
    forall|j: int| 0 <= j < k ==> {
        let input = #[trigger] inputs[j];
        &&& plan.live(input)
        &&& plan.rank_of(input) < plan.rank_of(reader)
        &&& precedes(plan.rank_of(input), plan.rank_of(reader))
        &&& plan.spec_reads(source, reader, input)
        &&& may_read(source.topology(), reader, input)
    }
}

/// The slots `settle` still has to check, and every other live slot of an
/// enabled node checked.
pub(crate) open spec fn settling<S: CaptureSource>(plan: &Plan, source: &S, work: Seq<Request<usize>>) -> bool {
    &&& forall|k: int| 0 <= k < work.len() ==> plan.live(#[trigger] work[k]) && !source.disabled(work[k].node)
    &&& forall|slot: Request<usize>| plan.live(slot) && !source.disabled(slot.node) && !work.contains(slot)
        ==> #[trigger] plan.checked(source, slot)
}

proof fn grown_contains(before: Seq<Request<usize>>, after: Seq<Request<usize>>, x: Request<usize>)
    requires after.len() >= before.len(), after.subrange(0, before.len() as int) == before, before.contains(x),
    ensures after.contains(x),
{
    let k = choose|k: int| 0 <= k < before.len() && before[k] == x;
    assert(after.subrange(0, before.len() as int)[k] == before[k]);
}

proof fn grown_trans(a: Seq<Request<usize>>, b: Seq<Request<usize>>, c: Seq<Request<usize>>)
    requires
        b.len() >= a.len(), b.subrange(0, a.len() as int) == a,
        c.len() >= b.len(), c.subrange(0, b.len() as int) == b,
    ensures c.len() >= a.len(), c.subrange(0, a.len() as int) == a,
{
    assert forall|k: int| 0 <= k < a.len() implies c.subrange(0, a.len() as int)[k] == a[k] by {
        assert(c.subrange(0, b.len() as int)[k] == b[k]);
        assert(b.subrange(0, a.len() as int)[k] == a[k]);
    }
    assert(c.subrange(0, a.len() as int) =~= a);
}
}

/// Certify the static visit sequence: relax the visits until every input
/// ranks below its reader. `work` lists the live slots that may not be
/// checked yet. A reader whose input does not precede it takes its axis's
/// next visit, which moves every slot of that node and axis later, so they
/// and their readers are checked again. Visits only grow, so this ends, and
/// an acyclic instance settles unless its axes alternate too often.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(certified =>
    requires
        old(plan).wf(),
        forall|slot: Request<usize>| sizing_requests::ordered_children(source.topology(), slot),
        tree_links(source.topology()),
        settling(old(plan), source, old(work)@),
    ensures
        final(plan).wf(), final(plan).same_frame(old(plan)),
        certified ==> final(plan).certified(source),
))]
pub(crate) fn settle<S: CaptureSource, M: VecMemory>(plan: &mut Plan, source: &S, work: &mut Vec<Request<usize>>) -> bool {
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost start: Plan = *old(plan); }
    let mut inputs: Vec<Request<usize>> = M::empty();
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            plan.wf(), plan.same_frame(&start), start.wf(), start == *old(plan),
            forall|slot: Request<usize>| sizing_requests::ordered_children(source.topology(), slot),
            tree_links(source.topology()),
            settling(plan, source, work@),
        decreases budget(plan.visit@), work@.len(),
    ))]
    while work.len() > 0 {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost pre = work@; }
        let reader = match work.pop() {
            Some(reader) => reader,
            None => return false,
        };
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost rest = work@;
            let ghost before: Plan = *plan;
        }
        #[cfg(verus_keep_ghost)]
        proof! { assert(pre =~= rest.push(reader)); }
        M::clear(&mut inputs);
        let collect = sizing_requests::request_inputs(
            Collect { source, inputs, memory: core::marker::PhantomData::<M> },
            reader,
        );
        #[cfg(verus_keep_ghost)]
        proof! {
            collect.reveal();
            let expected = sizing_requests::inputs(source.topology(), reader);
            assert(expected.map_values(|q: Request<usize>| q) =~= expected);
            assert(Seq::<Request<usize>>::empty() + expected =~= expected);
        }
        inputs = collect.inputs;
        let rank = match plan.rank(reader) {
            Some(rank) => rank,
            None => return false,
        };
        let mut k = 0;
        let mut late = false;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                plan.wf(), *plan == before, plan.same_frame(&start), start == *old(plan),
                inputs@ == sizing_requests::inputs(source.topology(), reader),
                k <= inputs@.len(),
                plan.live(reader), plan.spec_rank(reader) == Some(rank),
                !late ==> inputs_ok(plan, source, reader, inputs@, k as int),
            decreases inputs@.len() - k,
        ))]
        while k < inputs.len() {
            let input = inputs[k];
            if !plan.reads(source, reader, input) || !considers(source, reader, input) {
                return false;
            }
            let input_rank = match plan.rank(input) {
                Some(rank) => rank,
                None => return false,
            };
            if precedes(input_rank, rank) {
                #[cfg(verus_keep_ghost)]
                proof! { precedes_less(input_rank, rank); }
                k += 1;
            } else {
                late = true;
                k = inputs.len();
            }
        }
        if late {
            let shift: u8 = if reader.vertical { 4 } else { 0 };
            let byte = plan.visit[reader.node];
            if (byte >> shift) & 15 >= VISIT_LIMIT {
                return false;
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                bump_visit(byte, reader.vertical);
                budget_update(plan.visit@, reader.node as int, (byte + (1u8 << shift)) as u8);
            }
            plan.visit[reader.node] = byte + (1 << shift);
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost bumped: Plan = *plan; let ghost pushed = rest.push(reader); }
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(plan.visit@ == before.visit@.update(reader.node as int, plan.visit@[reader.node as int]));
                assert(budget(plan.visit@) < budget(before.visit@));
                assert forall|slot: Request<usize>| #[trigger] plan.live(slot) == before.live(slot) by {
                    same_frame_live(plan, &before, slot);
                }
            }
            M::append(work, reader);
            #[cfg(verus_keep_ghost)]
            proof! { assert(work@ == pushed); }
            let mut index = 0;
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant
                    *plan == bumped, plan.wf(), plan.same_frame(&start), plan.same_frame(&before), start == *old(plan),
                    budget(plan.visit@) < budget(before.visit@),
                    index <= 10, reader.node < plan.shape@.len(), tree_links(source.topology()),
                    work@.len() >= pushed.len(), work@.subrange(0, pushed.len() as int) == pushed,
                    forall|k: int| 0 <= k < work@.len() ==> plan.live(#[trigger] work@[k]) && !source.disabled(work@[k].node),
                    !source.disabled(reader.node),
                    forall|moved: Request<usize>| moved.node == reader.node && moved.vertical == reader.vertical
                        && index_of(moved) < index && #[trigger] plan.live(moved) ==> work@.contains(moved),
                    tree_links(source.topology()) ==> forall|moved: Request<usize>, next: Request<usize>|
                        moved.node == reader.node && moved.vertical == reader.vertical && index_of(moved) < index
                        && #[trigger] plan.live(moved) && #[trigger] plan.found(source, moved, next) && !same(next, moved)
                        && may_read(source.topology(), next, moved) ==> work@.contains(next),
                decreases 10 - index,
            ))]
            while index < 10 {
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost before_moved = work@; }
                if let Some(moved) = plan.slot(reader.node, index) {
                    if moved.vertical == reader.vertical && plan.rank(moved).is_some() {
                        M::append(work, moved);
                        #[cfg(verus_keep_ghost)]
                        proof_decl! { let ghost with_moved = work@; }
                        plan.readers::<S, M>(source, moved, work);
                        #[cfg(verus_keep_ghost)]
                        proof! {
                            assert(with_moved.subrange(0, before_moved.len() as int) =~= before_moved);
                            grown_trans(before_moved, with_moved, work@);
                            grown_trans(pushed, before_moved, work@);
                            assert forall|k: int| 0 <= k < work@.len() implies plan.live(#[trigger] work@[k]) && !source.disabled(work@[k].node) by {
                                if k < with_moved.len() {
                                    assert(work@.subrange(0, with_moved.len() as int)[k] == with_moved[k]);
                                    if k < before_moved.len() {
                                        assert(with_moved[k] == before_moved[k]);
                                    }
                                }
                            }
                            assert(with_moved.contains(moved)) by { assert(with_moved[before_moved.len() as int] == moved); }
                            grown_contains(with_moved, work@, moved);
                            assert forall|m: Request<usize>| m.node == reader.node && m.vertical == reader.vertical
                                && index_of(m) < index + 1 && #[trigger] plan.live(m) implies work@.contains(m) by {
                                if index_of(m) < index {
                                    grown_contains(before_moved, work@, m);
                                } else {
                                    index_round_trip(m, plan.spec_share_axis(reader.node));
                                }
                            }
                            if tree_links(source.topology()) {
                                assert forall|m: Request<usize>, next: Request<usize>|
                                    m.node == reader.node && m.vertical == reader.vertical && index_of(m) < index + 1
                                    && #[trigger] plan.live(m) && #[trigger] plan.found(source, m, next) && !same(next, m)
                                    && may_read(source.topology(), next, m) implies work@.contains(next) by {
                                    if index_of(m) < index {
                                        grown_contains(before_moved, work@, next);
                                    } else {
                                        index_round_trip(m, plan.spec_share_axis(reader.node));
                                        assert(m == moved);
                                    }
                                }
                            }
                        }
                    } else {
                        #[cfg(verus_keep_ghost)]
                        proof! {
                            assert forall|m: Request<usize>| m.node == reader.node && m.vertical == reader.vertical
                                && index_of(m) < index + 1 && #[trigger] plan.live(m) implies work@.contains(m) by {
                                if index_of(m) == index {
                                    index_round_trip(m, plan.spec_share_axis(reader.node));
                                    assert(m == moved);
                                }
                            }
                            assert forall|m: Request<usize>, next: Request<usize>|
                                m.node == reader.node && m.vertical == reader.vertical && index_of(m) < index + 1
                                && #[trigger] plan.live(m) && #[trigger] plan.found(source, m, next) && !same(next, m)
                                && may_read(source.topology(), next, m) implies work@.contains(next) by {
                                if index_of(m) == index {
                                    index_round_trip(m, plan.spec_share_axis(reader.node));
                                    assert(m == moved);
                                }
                            }
                        }
                    }
                } else {
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        assert forall|m: Request<usize>| m.node == reader.node && m.vertical == reader.vertical
                            && index_of(m) < index + 1 && #[trigger] plan.live(m) implies work@.contains(m) by {
                            if index_of(m) == index {
                                index_round_trip(m, plan.spec_share_axis(reader.node));
                            }
                        }
                        assert forall|m: Request<usize>, next: Request<usize>|
                            m.node == reader.node && m.vertical == reader.vertical && index_of(m) < index + 1
                            && #[trigger] plan.live(m) && #[trigger] plan.found(source, m, next) && !same(next, m)
                            && may_read(source.topology(), next, m) implies work@.contains(next) by {
                            if index_of(m) == index {
                                index_round_trip(m, plan.spec_share_axis(reader.node));
                            }
                        }
                    }
                }
                index += 1;
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                // Every slot left out of the work was checked before the bump
                // and still is: neither it nor any of its inputs moved.
                assert forall|slot: Request<usize>| plan.live(slot) && !source.disabled(slot.node) && !work@.contains(slot)
                    implies #[trigger] plan.checked(source, slot) by {
                    assert(slot != reader) by { assert(work@.subrange(0, pushed.len() as int)[rest.len() as int] == reader); }
                    assert(!rest.contains(slot)) by {
                        if rest.contains(slot) {
                            let j = choose|j: int| 0 <= j < rest.len() && rest[j] == slot;
                            assert(work@.subrange(0, pushed.len() as int)[j] == pushed[j]);
                        }
                    }
                    same_frame_live(plan, &before, slot);
                    assert(!old(work)@.contains(slot) || true);
                    assert(!(rest.push(reader)).contains(slot)) by {
                        if rest.push(reader).contains(slot) {
                            let j = choose|j: int| 0 <= j < rest.push(reader).len() && rest.push(reader)[j] == slot;
                            if j < rest.len() { assert(rest[j] == slot); }
                        }
                    }
                    assert(before.checked(source, slot));
                    let ins = sizing_requests::inputs(source.topology(), slot);
                    if !(slot.node == reader.node && slot.vertical == reader.vertical) {
                        bump_ranks(&before, plan, reader.node, reader.vertical, slot);
                    }
                    assert(!(slot.node == reader.node && slot.vertical == reader.vertical));
                    assert forall|j: int| 0 <= j < ins.len() implies {
                        let input = #[trigger] ins[j];
                        &&& plan.live(input) 
                        &&& plan.rank_of(input) < plan.rank_of(slot)
                        &&& precedes(plan.rank_of(input), plan.rank_of(slot))
                        &&& plan.spec_reads(source, slot, input)
                        &&& may_read(source.topology(), slot, input)
                    } by {
                        let input = ins[j];
                        same_frame_live(plan, &before, input);
                        same_frame_reads(plan, &before, source, slot, input);
                        if input.node == reader.node && input.vertical == reader.vertical {
                            // The slot reads a moved slot, so the search for
                            // that slot's readers queued it.
                            assert(plan.found(source, input, slot));
                            assert(!same(slot, input));
                            assert(work@.contains(slot));
                        } else {
                            bump_ranks(&before, plan, reader.node, reader.vertical, input);
                        }
                    }
                }
            }
        } else {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(inputs_ok(plan, source, reader, inputs@, inputs@.len() as int));
                assert(plan.checked(source, reader));
                assert forall|slot: Request<usize>| plan.live(slot) && !source.disabled(slot.node) && !work@.contains(slot)
                    implies #[trigger] plan.checked(source, slot) by {
                    if slot != reader {
                        assert(!(rest.push(reader)).contains(slot)) by {
                            if rest.push(reader).contains(slot) {
                                let j = choose|j: int| 0 <= j < rest.push(reader).len() && rest.push(reader)[j] == slot;
                                if j < rest.len() { assert(rest[j] == slot); }
                            }
                        }
                    }
                }
            }
        }
    }
    true
}

/// The sweep's pending ranks, smallest first.
#[cfg(not(verus_keep_ghost))]
pub(crate) trait RankQueue {
    fn is_empty(&self) -> bool;
    fn push(&mut self, rank: u64);
    fn pop(&mut self) -> Option<u64>;
    fn clear(&mut self);
}

/// A slot's value and its finish.
#[cfg(not(verus_keep_ghost))]
pub(crate) trait OrderedStep: CaptureSource {
    /// Compute `slot` from its inputs. Returns whether its value changed.
    fn run(&mut self, slot: Request<usize>) -> bool;
    /// Compute `slot` from its inputs.
    fn evaluate(&mut self, slot: Request<usize>);
}

#[cfg(verus_keep_ghost)]
verus! {
/// The sweep's pending ranks, smallest first.
pub(crate) trait RankQueue {
    spec fn items(&self) -> Multiset<u64>;

    fn is_empty(&self) -> (empty: bool)
        ensures empty == (self.items().len() == 0);

    fn push(&mut self, rank: u64)
        ensures final(self).items() == old(self).items().insert(rank);

    fn pop(&mut self) -> (rank: Option<u64>)
        ensures
            old(self).items().len() == 0 ==> rank is None && final(self).items() == old(self).items(),
            old(self).items().len() > 0 ==> rank is Some && old(self).items().count(rank.unwrap()) > 0
                && (forall|y: u64| old(self).items().count(y) > 0 ==> rank.unwrap() <= y)
                && final(self).items() == old(self).items().remove(rank.unwrap());

    fn clear(&mut self)
        ensures final(self).items().len() == 0;
}

/// A slot's value and its finish: the computation of a slot from the values
/// of the inputs the dispatcher gives it.
pub(crate) trait OrderedStep: CaptureSource + Sized {
    spec fn value(&self, slot: Request<usize>) -> u32;
    spec fn finish(&self) -> spec_fn(Request<usize>, Seq<u32>) -> u32;

    /// Compute `slot` from its inputs. Returns whether its value changed.
    fn run(&mut self, slot: Request<usize>) -> (changed: bool)
        ensures
            final(self).topology() == old(self).topology(),
            forall|n: usize| #[trigger] final(self).disabled(n) == old(self).disabled(n),
            final(self).finish() == old(self).finish(),
            final(self).value(slot) == (old(self).finish())(slot, sizing_requests::inputs(old(self).topology(), slot)
                .map_values(|input: Request<usize>| old(self).value(input))),
            forall|q: Request<usize>| !same(q, slot) ==> #[trigger] final(self).value(q) == old(self).value(q),
            forall|q: Request<usize>| !same(q, slot) ==> #[trigger] final(self).solved(q) == old(self).solved(q),
            changed == (final(self).value(slot) != old(self).value(slot));

    /// Compute `slot` from its inputs.
    fn evaluate(&mut self, slot: Request<usize>)
        ensures
            final(self).topology() == old(self).topology(),
            forall|n: usize| #[trigger] final(self).disabled(n) == old(self).disabled(n),
            final(self).finish() == old(self).finish(),
            final(self).value(slot) == (old(self).finish())(slot, sizing_requests::inputs(old(self).topology(), slot)
                .map_values(|input: Request<usize>| old(self).value(input))),
            forall|q: Request<usize>| !same(q, slot) ==> #[trigger] final(self).value(q) == old(self).value(q),
            forall|q: Request<usize>| !same(q, slot) ==> #[trigger] final(self).solved(q) == old(self).solved(q);
}

/// The values of `slot`'s inputs.
pub(crate) open spec fn input_values<H: OrderedStep>(host: &H, slot: Request<usize>) -> Seq<u32> {
    sizing_requests::inputs(host.topology(), slot).map_values(|input: Request<usize>| host.value(input))
}

/// A slot whose value is its finish of its inputs.
pub(crate) open spec fn consistent<H: OrderedStep>(host: &H, slot: Request<usize>) -> bool {
    host.value(slot) == (host.finish())(slot, input_values(host, slot))
}

/// The slot of `row` at `index` is live.
pub(crate) open spec fn live_at(plan: &Plan, row: usize, index: usize) -> bool {
    slot_at(row, index, plan.spec_share_axis(row)) is Some && plan.live(slot_at(row, index, plan.spec_share_axis(row)).unwrap())
}

pub(crate) open spec fn bit16(word: u16, index: u64) -> bool { (word >> index) & 1u16 == 1u16 }

proof fn bit16_set(w: u16, i: u64, j: u64)
    requires i < 16, j < 16,
    ensures
        bit16(w | (1u16 << i), j) == (j == i || bit16(w, j)),
        (w & (1u16 << i) == 0u16) == !bit16(w, i),
{
    assert(((w | (1u16 << i)) >> j) & 1u16 == 1u16 <==> (j == i || (w >> j) & 1u16 == 1u16)) by (bit_vector)
        requires i < 16, j < 16;
    assert((w & (1u16 << i) == 0u16) <==> !((w >> i) & 1u16 == 1u16)) by (bit_vector) requires i < 16;
}

proof fn bit16_clear(w: u16, i: u64, j: u64)
    requires i < 16, j < 16,
    ensures bit16(w & !(1u16 << i), j) == (j != i && bit16(w, j)),
{
    assert(((w & !(1u16 << i)) >> j) & 1u16 == 1u16 <==> (j != i && (w >> j) & 1u16 == 1u16)) by (bit_vector)
        requires i < 16, j < 16;
}
}

/// The queued ranks and, per row, a bit for each queued slot.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug, Default))]
pub(crate) struct Pending<Q> {
    pub(crate) queue: Q,
    pub(crate) queued: Vec<u16>,
}

#[cfg(verus_keep_ghost)]
verus! {
impl<Q: RankQueue> Pending<Q> {
    pub(crate) open spec fn has(&self, rank: u64) -> bool { self.queue.items().count(rank) > 0 }

    /// The live slot a queued rank names.
    pub(crate) open spec fn named(plan: &Plan, rank: u64) -> Option<Request<usize>> {
        let row = rank_row(rank) as usize;
        if row < plan.shape@.len() { slot_at(row, rank_index(rank) as usize, plan.spec_share_axis(row)) } else { None }
    }

    /// `rank` is the rank of the live slot it names.
    pub(crate) open spec fn names_rank(plan: &Plan, rank: u64) -> bool {
        Self::named(plan, rank) is Some && plan.spec_rank(Self::named(plan, rank).unwrap()) == Some(rank)
    }

    /// Every queued rank is the rank of a live slot, once, and a row's bit
    /// for a slot is set exactly when the slot is queued.
    pub(crate) open spec fn ok(&self, plan: &Plan) -> bool {
        &&& self.queued@.len() == plan.shape@.len()
        &&& forall|x: u64| #[trigger] self.has(x) ==> self.queue.items().count(x) == 1 && Self::names_rank(plan, x)
        &&& forall|q: Request<usize>| #[trigger] plan.live(q)
            ==> (self.has(plan.rank_of(q)) <==> bit16(self.queued@[q.node as int], index_of(q) as u64))
        &&& forall|row: int, index: u64| 0 <= row < plan.shape@.len() && index < 16
            && #[trigger] bit16(self.queued@[row], index) ==> live_at(plan, row as usize, index as usize)
    }

    /// Nothing is queued.
    pub(crate) open spec fn idle(&self, plan: &Plan) -> bool {
        &&& self.queued@.len() == plan.shape@.len()
        &&& self.queue.items().len() == 0
        &&& forall|row: int, index: u64| 0 <= row < plan.shape@.len() && index < 16
            ==> !#[trigger] bit16(self.queued@[row], index)
    }
}

/// An idle queue is consistent with any plan of its rows.
pub(crate) proof fn idle_ok<Q: RankQueue>(pending: &Pending<Q>, plan: &Plan)
    requires pending.idle(plan), plan.wf(),
    ensures pending.ok(plan),
{
    broadcast use vstd::multiset::group_multiset_axioms, vstd::multiset::lemma_multiset_empty_len;
    assert(pending.queue.items() =~= Multiset::empty());
    assert forall|q: Request<usize>| #[trigger] plan.live(q)
        implies (pending.has(plan.rank_of(q)) <==> bit16(pending.queued@[q.node as int], index_of(q) as u64)) by {
        assert(!pending.has(plan.rank_of(q)));
    }
}

/// Distinct live slots have distinct ranks.
pub(crate) proof fn rank_names<Q: RankQueue>(plan: &Plan, q: Request<usize>)
    requires plan.wf(), plan.live(q),
    ensures
        Pending::<Q>::named(plan, plan.rank_of(q)) == Some(q),
        rank_row(plan.rank_of(q)) == q.node as u64,
        rank_index(plan.rank_of(q)) == index_of(q) as u64,
{
    rank_parts(plan, q);
    index_round_trip(q, plan.spec_share_axis(q.node));
}

/// The fields of a live slot's rank.
pub(crate) proof fn rank_parts(plan: &Plan, q: Request<usize>)
    requires plan.wf(), plan.live(q),
    ensures ({
        let (pass, level, scan) = plan.spec_place(q).unwrap();
        let r = plan.rank_of(q);
        &&& pass < 64 && level < 0x40000 && scan <= 2
        &&& rank_row(r) == q.node as u64
        &&& rank_index(r) == index_of(q) as u64
        &&& r & 15 == sub_of(index_of(q))
        &&& rank_group(r) == pass * 0x40_0000 + level * 16 + scan
    }),
{
    let node = q.node;
    assert(plan.spec_visit(q) <= 15) by {
        let b = plan.visit@[node as int];
        assert((b >> 4u8) & 15u8 <= 15u8 && (b >> 0u8) & 15u8 <= 15u8) by (bit_vector);
    }
    assert(plan.depth@[node as int] <= plan.max_depth);
    let (pass, level, scan) = plan.spec_place(q).unwrap();
    sub_parts(index_of(q));
    encode_parts(pass, level, scan, node as u64, sub_of(index_of(q)));
    rank_index_sub(plan.rank_of(q));
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<Q: RankQueue> Pending<Q> {
    /// Queue `slot` at `rank` unless it is queued.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires plan.wf(), old(self).ok(plan), plan.spec_rank(slot) == Some(rank),
        ensures
            final(self).ok(plan),
            forall|x: u64| #[trigger] final(self).has(x) == (old(self).has(x) || x == rank),
    ))]
    #[cfg_attr(not(verus_keep_ghost), allow(unused_variables))]
    fn push(&mut self, plan: &Plan, slot: Request<usize>, rank: u64) {
        #[cfg(verus_keep_ghost)]
        proof! { rank_names::<Q>(plan, slot); }
        let row = rank_row(rank) as usize;
        let index = rank_index(rank);
        let bit = 1u16 << index;
        let word = self.queued[row];
        if word & bit == 0 {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = *self; }
            self.queued[row] = word | bit;
            self.queue.push(rank);
            #[cfg(verus_keep_ghost)]
            proof! {
                bit16_set(word, index, index);
                assert(plan.live(slot));
                assert(before.queued@[slot.node as int] == word);
                assert(!bit16(word, index));
                assert(index_of(slot) as u64 == index);
                assert(!before.has(rank));
                assert forall|x: u64| #[trigger] self.has(x) implies self.queue.items().count(x) == 1 && Self::names_rank(plan, x) by {
                    if x != rank { assert(before.has(x)); }
                }
                assert forall|q: Request<usize>| #[trigger] plan.live(q)
                    implies (self.has(plan.rank_of(q)) <==> bit16(self.queued@[q.node as int], index_of(q) as u64)) by {
                    rank_names::<Q>(plan, q);
                    bit16_set(word, index, index_of(q) as u64);
                    if q.node == row && index_of(q) as u64 == index {
                        assert(plan.rank_of(q) == rank) by {
                            index_round_trip(q, plan.spec_share_axis(row));
                            index_round_trip(slot, plan.spec_share_axis(row));
                        }
                    } else if plan.rank_of(q) == rank {
                        assert(Self::named(plan, rank) == Some(q));
                    }
                }
                assert forall|r: int, i: u64| 0 <= r < plan.shape@.len() && i < 16 && #[trigger] bit16(self.queued@[r], i)
                    implies live_at(plan, r as usize, i as usize) by {
                    if r == row {
                        bit16_set(word, index, i);
                        if i == index {
                            index_round_trip(slot, plan.spec_share_axis(row));
                        }
                    }
                }
            }
        } else {
            #[cfg(verus_keep_ghost)]
            proof! {
                bit16_set(word, index, index);
                index_round_trip(slot, plan.spec_share_axis(row));
                assert(self.has(rank));
            }
        }
    }

    /// Queue `slot` if it is live and not queued.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires plan.wf(), old(self).ok(plan),
        ensures
            final(self).ok(plan),
            forall|x: u64| #[trigger] final(self).has(x)
                == (old(self).has(x) || (plan.live(slot) && x == plan.rank_of(slot))),
    ))]
    pub(crate) fn enqueue(&mut self, plan: &Plan, slot: Request<usize>) {
        if let Some(rank) = plan.rank(slot) {
            self.push(plan, slot, rank);
        }
    }

    /// Forget every queued slot.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires plan.wf(), old(self).queued@.len() == plan.shape@.len(),
        ensures final(self).idle(plan), final(self).ok(plan),
    ))]
    #[cfg_attr(not(verus_keep_ghost), allow(unused_variables))]
    pub(crate) fn clear(&mut self, plan: &Plan) {
        self.queue.clear();
        let mut row = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                row <= self.queued@.len(), self.queued@.len() == plan.shape@.len(),
                self.queue.items().len() == 0,
                forall|r: int, i: u64| 0 <= r < row && i < 16 ==> !#[trigger] bit16(self.queued@[r], i),
            decreases self.queued@.len() - row,
        ))]
        while row < self.queued.len() {
            self.queued[row] = 0;
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|i: u64| i < 16 implies !#[trigger] bit16(0u16, i) by {
                    assert((0u16 >> i) & 1u16 == 0u16) by (bit_vector);
                }
            }
            row += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! { idle_ok(self, plan); }
    }
}

#[cfg(verus_keep_ghost)]
verus! {
/// Every live slot of an enabled node is queued or consistent.
pub(crate) open spec fn settled<H: OrderedStep, Q: RankQueue>(plan: &Plan, pending: &Pending<Q>, host: &H) -> bool {
    forall|slot: Request<usize>| plan.live(slot) && !host.disabled(slot.node) && !pending.has(plan.rank_of(slot))
        ==> #[trigger] consistent(host, slot)
}

/// Every queued rank is above `last`.
pub(crate) open spec fn above<Q: RankQueue>(pending: &Pending<Q>, last: int) -> bool {
    forall|x: u64| #[trigger] pending.has(x) ==> x > last
}

/// The certification facts depend only on the topology and the disabled
/// nodes.
proof fn certified_transfer<A: CaptureSource, B: CaptureSource>(plan: &Plan, a: &A, b: &B)
    requires
        plan.certified(a),
        b.topology() == a.topology(),
        forall|n: usize| #[trigger] b.disabled(n) == a.disabled(n),
    ensures
        plan.certified(b),
        forall|r: Request<usize>, s: Request<usize>| #[trigger] plan.spec_reads(b, r, s) == plan.spec_reads(a, r, s),
{
    assert forall|r: Request<usize>, s: Request<usize>| #[trigger] plan.spec_reads(b, r, s) == plan.spec_reads(a, r, s) by {
        if r.node < plan.shape@.len() && s.node < plan.shape@.len() {
            assert(plan.spec_in_flow(b, s.node) == plan.spec_in_flow(a, s.node));
        }
    }
    assert forall|slot: Request<usize>| plan.live(slot) && !b.disabled(slot.node) implies #[trigger] plan.checked(b, slot) by {
        assert(plan.checked(a, slot));
        let inputs = sizing_requests::inputs(a.topology(), slot);
        assert forall|k: int| 0 <= k < inputs.len() implies {
            let input = #[trigger] inputs[k];
            &&& plan.live(input) 
            &&& plan.rank_of(input) < plan.rank_of(slot)
            &&& precedes(plan.rank_of(input), plan.rank_of(slot))
            &&& plan.spec_reads(b, slot, input)
            &&& may_read(b.topology(), slot, input)
        } by {
            assert(plan.spec_reads(b, slot, inputs[k]) == plan.spec_reads(a, slot, inputs[k]));
        }
    }
}

/// A slot none of whose inputs changed keeps its input values.
proof fn same_inputs<H: OrderedStep>(a: &H, b: &H, slot: Request<usize>, changed: Request<usize>)
    requires
        b.topology() == a.topology(),
        forall|q: Request<usize>| !same(q, changed) ==> #[trigger] b.value(q) == a.value(q),
        b.value(changed) == a.value(changed) || !sizing_requests::inputs(a.topology(), slot).contains(changed),
    ensures input_values(b, slot) == input_values(a, slot),
{
    let inputs = sizing_requests::inputs(a.topology(), slot);
    assert forall|k: int| 0 <= k < inputs.len() implies b.value(#[trigger] inputs[k]) == a.value(inputs[k]) by {
        if same(inputs[k], changed) {
            assert(inputs[k] == changed);
            if b.value(changed) != a.value(changed) { assert(inputs.contains(changed)); }
        }
    }
    assert(input_values(b, slot) =~= input_values(a, slot));
}

/// After running `slot`, the sweep's invariant holds again once the readers
/// of a changed slot are queued.
proof fn after_run<H: OrderedStep, Q: RankQueue>(plan: &Plan, popped: &Pending<Q>, pending: &Pending<Q>,
    h0: &H, h1: &H, slot: Request<usize>, changed: bool)
    requires
        plan.wf(), plan.certified(h0), plan.live(slot), !h0.disabled(slot.node),
        h1.topology() == h0.topology(),
        forall|n: usize| #[trigger] h1.disabled(n) == h0.disabled(n),
        h1.finish() == h0.finish(),
        h1.value(slot) == (h0.finish())(slot, input_values(h0, slot)),
        forall|q: Request<usize>| !same(q, slot) ==> #[trigger] h1.value(q) == h0.value(q),
        changed == (h1.value(slot) != h0.value(slot)),
        forall|s: Request<usize>| plan.live(s) && !h0.disabled(s.node) && !same(s, slot) && !popped.has(plan.rank_of(s))
            ==> #[trigger] consistent(h0, s),
        forall|x: u64| #[trigger] popped.has(x) ==> pending.has(x),
        changed ==> forall|s: Request<usize>| plan.live(s) && !h0.disabled(s.node)
            && #[trigger] sizing_requests::inputs(h0.topology(), s).contains(slot) ==> pending.has(plan.rank_of(s)),
    ensures settled(plan, pending, h1),
{
    assert forall|s: Request<usize>| plan.live(s) && !h1.disabled(s.node) && !pending.has(plan.rank_of(s))
        implies #[trigger] consistent(h1, s) by {
        assert(plan.checked(h0, s));
        if same(s, slot) {
            assert(s == slot);
            // Its inputs rank below it, so none is the slot itself.
            let inputs = sizing_requests::inputs(h0.topology(), slot);
            assert(!inputs.contains(slot)) by {
                if inputs.contains(slot) {
                    let k = choose|k: int| 0 <= k < inputs.len() && inputs[k] == slot;
                    assert(plan.rank_of(inputs[k]) < plan.rank_of(slot));
                }
            }
            same_inputs(h0, h1, slot, slot);
        } else {
            assert(!popped.has(plan.rank_of(s)));
            assert(consistent(h0, s));
            if changed {
                assert(!sizing_requests::inputs(h0.topology(), s).contains(slot));
            }
            same_inputs(h0, h1, s, slot);
        }
    }
}

/// A consistent sweep ends with nothing queued.
proof fn ok_empty_idle<Q: RankQueue>(pending: &Pending<Q>, plan: &Plan)
    requires plan.wf(), pending.ok(plan), pending.queue.items().len() == 0,
    ensures pending.idle(plan),
{
    broadcast use vstd::multiset::group_multiset_axioms, vstd::multiset::lemma_multiset_empty_len;
    assert(pending.queue.items() =~= Multiset::empty());
    assert forall|row: int, index: u64| 0 <= row < plan.shape@.len() && index < 16
        implies !#[trigger] bit16(pending.queued@[row], index) by {
        if bit16(pending.queued@[row], index) {
            assert(live_at(plan, row as usize, index as usize));
            let q = slot_at(row as usize, index as usize, plan.spec_share_axis(row as usize)).unwrap();
            assert(plan.live(q));
            rank_names::<Q>(plan, q);
            slot_at_index(row as usize, index as usize, plan.spec_share_axis(row as usize));
            assert(q.node == row as usize);
            assert(index_of(q) == index as usize);
            assert(q.node as int == row);
            assert(index_of(q) as u64 == index);
            assert(bit16(pending.queued@[q.node as int], index_of(q) as u64));
            assert(pending.has(plan.rank_of(q)));
            assert(pending.queue.items().count(plan.rank_of(q)) == 0);
        }
    }
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<Q: RankQueue> Pending<Q> {
    /// Evaluate the queued slots in rising rank. A slot whose value changed
    /// queues its readers. Returns the number of slots computed.
    #[cfg_attr(verus_keep_ghost, verus_spec(computed =>
        requires
            plan.wf(), old(self).ok(plan), plan.certified(old(host)), tree_links(old(host).topology()),
            settled(plan, old(self), old(host)),
        ensures
            final(self).idle(plan), final(self).ok(plan),
            final(host).topology() == old(host).topology(),
            forall|n: usize| #[trigger] final(host).disabled(n) == old(host).disabled(n),
            final(host).finish() == old(host).finish(),
            forall|slot: Request<usize>| plan.live(slot) && !final(host).disabled(slot.node)
                ==> #[trigger] consistent(final(host), slot),
    ))]
    pub(crate) fn sweep<H: OrderedStep, M: VecMemory>(&mut self, plan: &Plan, host: &mut H,
        wake: &mut Vec<Request<usize>>) -> usize
    {
        let mut computed: usize = 0;
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost mut last: int = -1; }
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                plan.wf(), self.ok(plan), plan.certified(host), tree_links(host.topology()),
                host.topology() == old(host).topology(),
                forall|n: usize| #[trigger] host.disabled(n) == old(host).disabled(n),
                host.finish() == old(host).finish(),
                settled(plan, self, host), above(self, last), -1 <= last <= u64::MAX,
            decreases u64::MAX - last,
        ))]
        while !self.queue.is_empty() {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost queued = *self; }
            let rank = match self.queue.pop() {
                Some(rank) => rank,
                None => 0,
            };
            let row = rank_row(rank) as usize;
            let index = rank_index(rank) as usize;
            #[cfg(verus_keep_ghost)]
            proof_decl! {
                let ghost q = Pending::<Q>::named(plan, rank).unwrap();
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                broadcast use vstd::multiset::group_multiset_axioms, vstd::multiset::lemma_multiset_empty_len;
                assert(queued.has(rank));
                assert(Pending::<Q>::names_rank(plan, rank));
                assert(plan.live(q));
                rank_names::<Q>(plan, q);
                assert(row == q.node && index == index_of(q));
            }
            let word = self.queued[row];
            self.queued[row] = word & !(1u16 << index as u64);
            #[cfg(verus_keep_ghost)]
            proof! {
                broadcast use vstd::multiset::group_multiset_axioms;
                // The popped rank was queued once, so it is gone.
                assert(!self.has(rank));
                assert forall|x: u64| #[trigger] self.has(x) implies x > rank && queued.has(x) by {}
                assert forall|x: u64| #[trigger] self.has(x) implies self.queue.items().count(x) == 1
                    && Pending::<Q>::names_rank(plan, x) by { assert(queued.has(x)); }
                assert forall|p: Request<usize>| #[trigger] plan.live(p)
                    implies (self.has(plan.rank_of(p)) <==> bit16(self.queued@[p.node as int], index_of(p) as u64)) by {
                    rank_names::<Q>(plan, p);
                    assert(queued.ok(plan));
                    if p.node == row {
                        bit16_clear(word, index as u64, index_of(p) as u64);
                        if index_of(p) == index {
                            index_round_trip(p, plan.spec_share_axis(row));
                            index_round_trip(q, plan.spec_share_axis(row));
                            assert(p == q);
                        }
                    }
                    if plan.rank_of(p) == rank { assert(p == q); }
                }
                assert forall|r: int, i: u64| 0 <= r < plan.shape@.len() && i < 16 && #[trigger] bit16(self.queued@[r], i)
                    implies live_at(plan, r as usize, i as usize) by {
                    if r == row { bit16_clear(word, index as u64, i); }
                    assert(bit16(queued.queued@[r], i));
                }
                last = rank as int;
            }
            if let Some(slot) = plan.slot(row, index) {
                #[cfg(verus_keep_ghost)]
                proof! {
                    index_round_trip(q, plan.spec_share_axis(row));
                    assert(slot == q);
                }
                if !host.is_disabled(row) {
                    #[cfg(verus_keep_ghost)]
                    proof_decl! { let ghost h0 = *host; let ghost popped = *self; }
                    let changed = host.run(slot);
                    if computed < usize::MAX {
                        computed += 1;
                    }
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        certified_transfer(plan, &h0, host);
                        assert(input_values(&h0, slot) =~= sizing_requests::inputs(h0.topology(), slot)
                            .map_values(|input: Request<usize>| h0.value(input)));
                    }
                    if changed {
                        M::clear(wake);
                        plan.readers::<H, M>(host, slot, wake);
                        let mut k = 0;
                        #[cfg_attr(verus_keep_ghost, verus_spec(
                            invariant
                                plan.wf(), self.ok(plan), above(self, last), last == rank as int,
                                k <= wake@.len(),
                                forall|x: u64| #[trigger] popped.has(x) ==> self.has(x),
                                forall|j: int| 0 <= j < k && plan.live(#[trigger] wake@[j]) && plan.rank_of(wake@[j]) > rank
                                    ==> self.has(plan.rank_of(wake@[j])),
                            decreases wake@.len() - k,
                        ))]
                        while k < wake.len() {
                            let reader = wake[k];
                            if let Some(reader_rank) = plan.rank(reader) {
                                if reader_rank > rank {
                                    self.push(plan, reader, reader_rank);
                                }
                            }
                            k += 1;
                        }
                        #[cfg(verus_keep_ghost)]
                        proof! {
                            assert forall|s: Request<usize>| plan.live(s) && !h0.disabled(s.node)
                                && #[trigger] sizing_requests::inputs(h0.topology(), s).contains(slot)
                                implies self.has(plan.rank_of(s)) by {
                                let inputs = sizing_requests::inputs(h0.topology(), s);
                                let j = choose|j: int| 0 <= j < inputs.len() && inputs[j] == slot;
                                assert(plan.checked(&h0, s));
                                assert(plan.spec_reads(&h0, s, inputs[j]));
                                assert(plan.spec_reads(host, s, slot));
                                assert(plan.found(host, slot, s));
                                assert(!same(s, slot));
                                assert(wake@.contains(s));
                                let w = choose|w: int| 0 <= w < wake@.len() && wake@[w] == s;
                                assert(plan.live(wake@[w]));
                            }
                        }
                    }
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        assert forall|s: Request<usize>| plan.live(s) && !h0.disabled(s.node) && !same(s, slot)
                            && !popped.has(plan.rank_of(s)) implies #[trigger] consistent(&h0, s) by {
                            if queued.has(plan.rank_of(s)) {
                                assert(plan.rank_of(s) == rank);
                                rank_names::<Q>(plan, s);
                                assert(s == q);
                            }
                        }
                        after_run(plan, &popped, self, &h0, host, slot, changed);
                    }
                } else {
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        assert forall|s: Request<usize>| plan.live(s) && !host.disabled(s.node) && !self.has(plan.rank_of(s))
                            implies #[trigger] consistent(host, s) by {
                            if queued.has(plan.rank_of(s)) {
                                rank_names::<Q>(plan, s);
                                assert(s == q);
                            }
                        }
                    }
                }
            } else {
                #[cfg(verus_keep_ghost)]
                proof! { index_round_trip(q, plan.spec_share_axis(row)); }
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            ok_empty_idle(self, plan);
            assert forall|slot: Request<usize>| plan.live(slot) && !host.disabled(slot.node)
                implies #[trigger] consistent(host, slot) by {
                broadcast use vstd::multiset::group_multiset_axioms, vstd::multiset::lemma_multiset_empty_len;
                assert(self.queue.items() =~= Multiset::empty());
                assert(!self.has(plan.rank_of(slot)));
            }
        }
        computed
    }
}

#[cfg(verus_keep_ghost)]
verus! {
/// Values that are consistent on a set of live slots closed under inputs
/// agree there: a certified frame has one consistent assignment on its
/// visible slots, so a sweep ends with the values of any full evaluation.
pub(crate) proof fn consistent_values_agree<S: CaptureSource>(plan: &Plan, source: &S,
    domain: spec_fn(Request<usize>) -> bool, finish: spec_fn(Request<usize>, Seq<u32>) -> u32,
    a: spec_fn(Request<usize>) -> u32, b: spec_fn(Request<usize>) -> u32, slot: Request<usize>)
    requires
        plan.wf(), plan.certified(source), domain(slot),
        forall|s: Request<usize>| #[trigger] domain(s) ==> plan.live(s) && !source.disabled(s.node),
        forall|s: Request<usize>, k: int| domain(s) && 0 <= k < sizing_requests::inputs(source.topology(), s).len()
            ==> domain(#[trigger] sizing_requests::inputs(source.topology(), s)[k]),
        forall|s: Request<usize>| #[trigger] domain(s) ==> a(s)
            == finish(s, sizing_requests::inputs(source.topology(), s).map_values(|i: Request<usize>| a(i))),
        forall|s: Request<usize>| #[trigger] domain(s) ==> b(s)
            == finish(s, sizing_requests::inputs(source.topology(), s).map_values(|i: Request<usize>| b(i))),
    ensures a(slot) == b(slot),
    decreases plan.rank_of(slot),
{
    let inputs = sizing_requests::inputs(source.topology(), slot);
    assert(plan.checked(source, slot));
    assert forall|k: int| 0 <= k < inputs.len() implies a(#[trigger] inputs[k]) == b(inputs[k]) by {
        assert(domain(inputs[k]));
        consistent_values_agree(plan, source, domain, finish, a, b, inputs[k]);
    }
    assert(inputs.map_values(|i: Request<usize>| a(i)) =~= inputs.map_values(|i: Request<usize>| b(i)));
}
}

/// Mark axis `axis`'s Final as reading a share if one of its declarations
/// does.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(next =>
    requires axis < 2,
    ensures
        forall|i: usize| i < 10 && i != (2 + axis) as usize ==> #[trigger] code(next, i) == code(shape, i),
        (code(shape, axis) == SHARE_FILL || code(shape, (4 + axis) as usize) == SHARE_FILL || code(shape, (6 + axis) as usize) == SHARE_FILL)
            ==> code(next, (2 + axis) as usize) == SHARED,
        !(code(shape, axis) == SHARE_FILL || code(shape, (4 + axis) as usize) == SHARE_FILL || code(shape, (6 + axis) as usize) == SHARE_FILL)
            ==> next == shape,
        next & 0xc000_0000u32 == shape & 0xc000_0000u32,
        (next >> 24u32) & 7u32 == (shape >> 24u32) & 7u32,
    no_unwind
))]
fn mark_shared(shape: u32, axis: usize) -> u32 {
    if code(shape, axis) == SHARE_FILL || code(shape, 4 + axis) == SHARE_FILL || code(shape, 6 + axis) == SHARE_FILL {
        let index = 2 + axis;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|i: usize| i < 10 implies
                #[trigger] code((shape & !(7u32 << (3 * index) as u32)) | (SHARED << (3 * index) as u32), i)
                    == if i == index { SHARED } else { code(shape, i) } by {
                set_code(shape, index, SHARED, i);
            }
            let a = (3 * index) as u32;
            assert(a == 6 || a == 9);
            assert(((shape & !(7u32 << a)) | (2u32 << a)) & 0xc000_0000u32 == shape & 0xc000_0000u32
                && ((((shape & !(7u32 << a)) | (2u32 << a)) >> 24u32) & 7u32) == ((shape >> 24u32) & 7u32)) by (bit_vector)
                requires a == 6 || a == 9;
        }
        (shape & !(7u32 << (3 * index) as u32)) | (SHARED << (3 * index) as u32)
    } else {
        shape
    }
}

#[cfg(verus_keep_ghost)]
verus! {
/// A shape whose Finals read a share whenever one of their declarations does.
pub(crate) open spec fn shape_normalized(shape: u32) -> bool {
    &&& (code(shape, 0) == SHARE_FILL || code(shape, 4) == SHARE_FILL || code(shape, 6) == SHARE_FILL)
        ==> code(shape, 2) == SHARED
    &&& (code(shape, 1) == SHARE_FILL || code(shape, 5) == SHARE_FILL || code(shape, 7) == SHARE_FILL)
        ==> code(shape, 3) == SHARED
}

impl Plan {
    pub(crate) open spec fn normalized(&self) -> bool {
        forall|n: int| 0 <= n < self.shape@.len() ==> shape_normalized(#[trigger] self.shape@[n])
    }
}

/// Setting a code changes only that code.
proof fn set_code(shape: u32, index: usize, value: u32, other: usize)
    requires index < 10, other < 10, value < 8,
    ensures
        code((shape & !(7u32 << (3 * index) as u32)) | (value << (3 * index) as u32), other)
            == if other == index { value } else { code(shape, other) },
{
    let a = (3 * index) as u32;
    let b = (3 * other) as u32;
    let next = (shape & !(7u32 << a)) | (value << a);
    if other == index {
        assert(((next >> a) & 7u32) == value) by (bit_vector)
            requires a < 30, value < 8, next == (shape & !(7u32 << a)) | (value << a);
    } else {
        assert(a != b);
        assert(a % 3 == 0 && b % 3 == 0);
        assert(((next >> b) & 7u32) == ((shape >> b) & 7u32)) by (bit_vector)
            requires a < 30, b < 30, a != b, (a % 3 == 0), (b % 3 == 0), value < 8,
                next == (shape & !(7u32 << a)) | (value << a);
    }
}

/// Marking a share leaves every slot code.
proof fn share_bits(shape: u32, bits: u32, index: usize)
    requires index < 8, bits & 0xff_ffffu32 == 0,
    ensures code(shape | bits, index) == code(shape, index),
{
    let a = (3 * index) as u32;
    assert(((shape | bits) >> a) & 7u32 == (shape >> a) & 7u32) by (bit_vector)
        requires a <= 21, bits & 0xff_ffffu32 == 0;
}
}

/// Extend `items` with `fill` up to `rows` items. A failed reservation
/// leaves them unchanged.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(grown =>
    ensures
        grown ==> final(items)@.len() == vstd::math::max(old(items)@.len() as int, rows as int),
        grown ==> forall|i: int| 0 <= i < old(items)@.len() ==> #[trigger] final(items)@[i] == old(items)@[i],
        grown ==> forall|i: int| old(items)@.len() <= i < final(items)@.len() ==> #[trigger] final(items)@[i] == fill,
        !grown ==> final(items)@ == old(items)@,
    no_unwind
))]
pub(crate) fn grow_to<T: Copy, M: FallibleVecMemory>(items: &mut Vec<T>, rows: usize, fill: T) -> bool {
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost start = items@; }
    let filled = M::try_fill(items, rows, fill);
    #[cfg(verus_keep_ghost)]
    proof! {
        if filled {
            assert forall|i: int| 0 <= i < start.len() implies #[trigger] items@[i] == start[i] by {}
            assert forall|i: int| start.len() <= i < items@.len() implies #[trigger] items@[i] == fill by {}
        }
    }
    filled
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Plan {
    /// Grow to `rows` rows; each new row is at depth zero with no visits and
    /// an empty shape. A failed reservation may grow only some columns, and
    /// then the plan must be dropped.
    #[cfg_attr(verus_keep_ghost, verus_spec(grown =>
        requires old(self).wf(),
        ensures
            grown ==> final(self).wf(),
            grown ==> final(self).shape@.len() == vstd::math::max(old(self).shape@.len() as int, rows as int),
            grown ==> final(self).max_depth == old(self).max_depth,
            grown && old(self).normalized() ==> final(self).normalized(),
        no_unwind
    ))]
    pub(crate) fn grow<M: FallibleVecMemory>(&mut self, rows: usize) -> bool {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost start: Plan = *self; }
        if rows as u64 > 0x1_0000_0000 {
            return false;
        }
        if !grow_to::<u32, M>(&mut self.depth, rows, 0) {
            return false;
        }
        if !grow_to::<u8, M>(&mut self.visit, rows, 0) {
            return false;
        }
        if !grow_to::<u32, M>(&mut self.shape, rows, 0) {
            return false;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|n: int| 0 <= n < self.depth@.len() implies #[trigger] self.depth@[n] <= self.max_depth by {
                if n < start.depth@.len() { assert(self.depth@[n] == start.depth@[n]); }
            }
            if start.normalized() {
                assert forall|n: int| 0 <= n < self.shape@.len() implies shape_normalized(#[trigger] self.shape@[n]) by {
                    if n < start.shape@.len() { assert(self.shape@[n] == start.shape@[n]); }
                    else { assert(self.shape@[n] == 0u32); assert((0u32 >> 0u32) & 7u32 == 0u32) by (bit_vector);
                        assert(forall|i: usize| i < 10 ==> #[trigger] code(0u32, i) == 0u32) by {
                            assert forall|i: usize| i < 10 implies #[trigger] code(0u32, i) == 0u32 by {
                                let a = (3 * i) as u32;
                                assert((0u32 >> a) & 7u32 == 0u32) by (bit_vector);
                            }
                        }
                    }
                }
            }
        }
        true
    }

    /// Record `node`'s shape, marking each Final whose declarations read a
    /// share as reading it.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires old(self).wf(), node < old(self).shape@.len(),
        ensures
            final(self).wf(), final(self).depth@ == old(self).depth@, final(self).visit@ == old(self).visit@,
            final(self).max_depth == old(self).max_depth, final(self).shape@.len() == old(self).shape@.len(),
            old(self).normalized() ==> final(self).normalized(),
        no_unwind
    ))]
    pub(crate) fn set_shape(&mut self, node: usize, shape: u32) {
        let x = mark_shared(shape, 0);
        let shape = mark_shared(x, 1);
        #[cfg(verus_keep_ghost)]
        proof! { assert(shape_normalized(shape)); }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = self.shape@; }
        self.shape[node] = shape;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|n: int| 0 <= n < self.shape@.len() && before.len() == self.shape@.len()
                && (forall|m: int| 0 <= m < before.len() ==> shape_normalized(#[trigger] before[m]))
                implies shape_normalized(#[trigger] self.shape@[n]) by {
                if n != node as int { assert(self.shape@[n] == before[n]); }
            }
        }
    }

    /// Mark `node`'s share on an axis as live.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires old(self).wf(), node < old(self).shape@.len(),
        ensures
            final(self).wf(), final(self).depth@ == old(self).depth@, final(self).visit@ == old(self).visit@,
            final(self).max_depth == old(self).max_depth, final(self).shape@.len() == old(self).shape@.len(),
            old(self).normalized() ==> final(self).normalized(),
        no_unwind
    ))]
    pub(crate) fn set_share(&mut self, node: usize, vertical: bool) {
        let bits = LIVE << (3 * SHARE_INDEX) as u32 | if vertical { SHARE_VERTICAL } else { 0 };
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = self.shape@; let ghost word = self.shape@[node as int]; }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert((1u32 << 24u32 | 0x8000_0000u32) & 0xff_ffffu32 == 0) by (bit_vector);
            assert((1u32 << 24u32 | 0u32) & 0xff_ffffu32 == 0) by (bit_vector);
            assert(bits & 0xff_ffffu32 == 0);
            assert forall|index: usize| index < 8 implies code(word | bits, index) == code(word, index) by {
                share_bits(word, bits, index);
            }
        }
        self.shape[node] = self.shape[node] | bits;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|n: int| 0 <= n < self.shape@.len() && before.len() == self.shape@.len()
                && (forall|m: int| 0 <= m < before.len() ==> shape_normalized(#[trigger] before[m]))
                implies shape_normalized(#[trigger] self.shape@[n]) by {
                if n != node as int { assert(self.shape@[n] == before[n]); }
                else { assert(shape_normalized(word)); }
            }
        }
    }

    /// Place `node` at `depth`, if that fits the rank's level field.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(placed =>
        requires old(self).wf(), node < old(self).shape@.len(),
        ensures
            placed == (depth <= LEVEL_LIMIT),
            placed ==> final(self).wf() && final(self).depth@[node as int] == depth
                && final(self).shape@ == old(self).shape@ && final(self).visit@ == old(self).visit@,
            !placed ==> *final(self) == *old(self),
        no_unwind
    ))]
    pub(crate) fn place(&mut self, node: usize, depth: u32) -> bool {
        if depth > LEVEL_LIMIT {
            return false;
        }
        self.depth[node] = depth;
        if depth > self.max_depth {
            self.max_depth = depth;
        }
        true
    }

    /// The depth of `node`.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(depth =>
        requires node < self.depth@.len(),
        ensures depth == self.depth@[node as int],
        no_unwind
    ))]
    pub(crate) fn depth_of(&self, node: usize) -> u32 {
        self.depth[node]
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<Q: RankQueue> Pending<Q> {
    /// Grow an idle queue to `rows` rows, each with no queued slot.
    #[cfg_attr(verus_keep_ghost, verus_spec(grown =>
        requires
            old(self).queue.items().len() == 0,
            forall|row: int, index: u64| 0 <= row < old(self).queued@.len() && index < 16
                ==> !#[trigger] bit16(old(self).queued@[row], index),
        ensures
            final(self).queue.items() == old(self).queue.items(),
            grown ==> final(self).queued@.len() == vstd::math::max(old(self).queued@.len() as int, rows as int),
            forall|row: int, index: u64| 0 <= row < final(self).queued@.len() && index < 16
                ==> !#[trigger] bit16(final(self).queued@[row], index),
        no_unwind
    ))]
    pub(crate) fn grow<M: FallibleVecMemory>(&mut self, rows: usize) -> bool {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost start = self.queued@; }
        let grown = grow_to::<u16, M>(&mut self.queued, rows, 0);
        #[cfg(verus_keep_ghost)]
        proof! {
            if grown {
                assert forall|row: int, index: u64| 0 <= row < self.queued@.len() && index < 16
                    implies !#[trigger] bit16(self.queued@[row], index) by {
                    if row >= start.len() {
                        assert(self.queued@[row] == 0u16);
                        assert((0u16 >> index) & 1u16 == 0u16) by (bit_vector);
                    } else {
                        assert(self.queued@[row] == start[row]);
                    }
                }
            }
        }
        grown
    }
}

#[cfg(verus_keep_ghost)]
verus! {
use sizing_requests::Topology;

/// `b` is `a` with some nodes hidden: the same topology, except that a
/// hidden child is out of flow, and every node hidden in `a` is hidden in `b`.
pub(crate) open spec fn hides<A: CaptureSource, B: CaptureSource>(a: &A, b: &B) -> bool {
    let t = a.topology();
    let u = b.topology();
    &&& u.form == t.form && u.stack_parent == t.stack_parent && u.parent == t.parent
    &&& u.parent_flow == t.parent_flow && u.parent_other == t.parent_other
    &&& u.intrinsic_flow == t.intrinsic_flow && u.intrinsic_other == t.intrinsic_other
    &&& u.flow_mode == t.flow_mode && u.content_tracks == t.content_tracks && u.turned == t.turned
    &&& u.transformed == t.transformed && u.chain == t.chain && u.measure_basis == t.measure_basis
    &&& u.flex_parent == t.flex_parent && u.flexes == t.flexes
    // A static sequence has no place for a slot that follows a sibling:
    // such trees are scheduled (`batch::ordered::shape_of`).
    &&& forall|slot: Request<usize>| (#[trigger] (t.chain)(slot)) is None
    // Nor for a flex item, whose Final reads its line's share: such trees
    // are scheduled too.
    &&& forall|slot: Request<usize>| (#[trigger] (t.flex_parent)(slot)) is None
    &&& forall|slot: Request<usize>| !#[trigger] (t.flexes)(slot)
    &&& forall|p: usize| #[trigger] (u.children)(p).len() == (t.children)(p).len()
    &&& forall|p: usize, j: int| 0 <= j < (t.children)(p).len() ==> {
        &&& (#[trigger] (u.children)(p)[j]).node == (t.children)(p)[j].node
        &&& (u.children)(p)[j].in_flow == ((t.children)(p)[j].in_flow && !b.disabled((t.children)(p)[j].node))
    }
    &&& forall|n: usize| #[trigger] a.disabled(n) ==> b.disabled(n)
}

/// The parent links have no loop of length one or two, and a stack parent is
/// the parent.
pub(crate) open spec fn tree_shape(t: Topology<usize>) -> bool {
    &&& forall|n: usize| #[trigger] (t.parent)(n) != Some(n)
    &&& forall|x: usize, y: usize| #![trigger (t.parent)(x), (t.parent)(y)]
        (t.parent)(x) == Some(y) ==> (t.parent)(y) != Some(x)
    &&& forall|slot: Request<usize>| #[trigger] (t.stack_parent)(slot) is Some
        ==> (t.stack_parent)(slot) == (t.parent)(slot.node)
}

/// `node` is an in-flow child of `parent`.
pub(crate) open spec fn flow_child(t: Topology<usize>, parent: usize, node: usize) -> bool {
    exists|j: int| 0 <= j < (t.children)(parent).len() && #[trigger] (t.children)(parent)[j].node == node
        && (t.children)(parent)[j].in_flow
}

/// Where an input of `slot` lives: on its node, its parent or stack parent,
/// or an in-flow child.
pub(crate) open spec fn placed(t: Topology<usize>, slot: Request<usize>, input: Request<usize>) -> bool {
    ||| input.node == slot.node
    ||| (t.parent)(slot.node) == Some(input.node)
    ||| (t.stack_parent)(slot) == Some(input.node)
    ||| flow_child(t, slot.node, input.node)
}

proof fn declaration_prefix_placed(t: Topology<usize>, slot: Request<usize>, intrinsic: bool, count: nat, input: Request<usize>)
    requires sizing_requests::declaration_prefix(t, slot, intrinsic, count).contains(input),
    ensures input.node == slot.node,
    decreases count,
{
    if count > 0 {
        let kind = cycle_rules::declaration_order(Kind::Regular, Kind::Min, Kind::Max)@[count - 1];
        let declaration = sizing_requests::target(slot.node, slot.vertical, kind);
        let prefix = sizing_requests::declaration_prefix(t, slot, intrinsic, (count - 1) as nat);
        if sizing_requests::selected((t.form)(declaration), intrinsic) {
            if input != declaration {
                assert(prefix.contains(input)) by {
                    let k = choose|k: int| 0 <= k < prefix.push(declaration).len() && prefix.push(declaration)[k] == input;
                    assert(prefix[k] == input);
                }
                declaration_prefix_placed(t, slot, intrinsic, (count - 1) as nat, input);
            }
        } else {
            declaration_prefix_placed(t, slot, intrinsic, (count - 1) as nat, input);
        }
    }
}

proof fn declaration_prefix_same(t: Topology<usize>, u: Topology<usize>, slot: Request<usize>, intrinsic: bool, count: nat)
    requires u.form == t.form,
    ensures sizing_requests::declaration_prefix(u, slot, intrinsic, count)
        == sizing_requests::declaration_prefix(t, slot, intrinsic, count),
    decreases count,
{
    if count > 0 { declaration_prefix_same(t, u, slot, intrinsic, (count - 1) as nat); }
}

proof fn concat_contains(a: Seq<Request<usize>>, b: Seq<Request<usize>>, x: Request<usize>)
    ensures (a + b).contains(x) <==> (a.contains(x) || b.contains(x)),
{
    if (a + b).contains(x) {
        let k = choose|k: int| 0 <= k < (a + b).len() && (a + b)[k] == x;
        if k < a.len() { assert(a[k] == x); } else { assert(b[k - a.len()] == x); }
    }
    if a.contains(x) {
        let k = choose|k: int| 0 <= k < a.len() && a[k] == x;
        assert((a + b)[k] == x);
    }
    if b.contains(x) {
        let k = choose|k: int| 0 <= k < b.len() && b[k] == x;
        assert((a + b)[a.len() + k] == x);
    }
}

/// The children's inputs of an intrinsic slot under hidden nodes are some of
/// those with every node shown, and each is on an in-flow child.
proof fn child_prefix_hidden<A: CaptureSource, B: CaptureSource>(a: &A, b: &B, slot: Request<usize>, count: nat,
    input: Request<usize>)
    requires
        hides(a, b), count <= (a.topology().children)(slot.node).len(),
        sizing_requests::child_prefix(b.topology(), slot, count).contains(input),
    ensures
        sizing_requests::child_prefix(a.topology(), slot, count).contains(input),
        flow_child(b.topology(), slot.node, input.node),
    decreases count,
{
    let t = a.topology();
    let u = b.topology();
    if count > 0 {
        let j = count - 1;
        let tc = (t.children)(slot.node)[j as int];
        let uc = (u.children)(slot.node)[j as int];
        assert(uc.node == tc.node);
        // On the child's own axis (`across`), the same under hiding.
        let target = sizing_requests::target(uc.node, sizing_requests::across(slot.vertical, (t.turned)(uc.node)), slot.kind);
        assert((u.turned)(uc.node) == (t.turned)(uc.node));
        assert((u.transformed)(uc.node) == (t.transformed)(uc.node));
        declaration_prefix_same(t, u, target, true, 3);
        // A transformed child's reads: its two Finals, under the same forms.
        assert(sizing_requests::local_reads_parent(u, uc.node) == sizing_requests::local_reads_parent(t, uc.node));
        let up = sizing_requests::child_prefix(u, slot, j as nat);
        let tp = sizing_requests::child_prefix(t, slot, j as nat);
        let ur = sizing_requests::child_reads(u, slot, uc);
        let tr = sizing_requests::child_reads(t, slot, tc);
        assert(sizing_requests::child_prefix(u, slot, count) == up + ur);
        assert(sizing_requests::child_prefix(t, slot, count) == tp + tr);
        concat_contains(up, ur, input);
        concat_contains(tp, tr, input);
        if up.contains(input) {
            child_prefix_hidden(a, b, slot, j as nat, input);
        } else {
            assert(ur.contains(input));
            assert(uc.in_flow && tc.in_flow);
            if (u.transformed)(uc.node) {
                let reads = sizing_requests::transformed_reads(u, uc.node);
                assert(ur == reads && tr == reads);
                let k = choose|k: int| 0 <= k < reads.len() && reads[k] == input;
                assert(reads[k].node == uc.node);
            } else {
                assert(ur == sizing_requests::declaration_prefix(u, target, true, 3));
                declaration_prefix_placed(u, target, true, 3, input);
            }
            assert((u.children)(slot.node)[j as int].node == input.node);
        }
    }
}

/// The share's inputs from the children under hidden nodes are some of
/// those with every node shown, and each is on an in-flow child.
proof fn share_rows_hidden<A: CaptureSource, B: CaptureSource>(a: &A, b: &B, node: usize, main: bool, count: nat,
    input: Request<usize>)
    requires
        hides(a, b), count <= (a.topology().children)(node).len(),
        ({
            let rows = sizing_requests::wrap_rows(b.topology(), node, main);
            wrap_spec_requests(b.topology(), rows, count, node, main).contains(input)
        }),
    ensures
        wrap_spec_requests(a.topology(), sizing_requests::wrap_rows(a.topology(), node, main), count, node, main).contains(input),
        flow_child(b.topology(), node, input.node),
    decreases count,
{
    let t = a.topology();
    let u = b.topology();
    if count > 0 {
        let j = count - 1;
        let urows = sizing_requests::wrap_rows(u, node, main);
        let trows = sizing_requests::wrap_rows(t, node, main);
        let uc = urows[j as int];
        let tc = trows[j as int];
        assert(uc.id == tc.id);
        assert(uc.share == tc.share && uc.has_fill == tc.has_fill);
        let up = wrap_spec_requests(u, urows, j as nat, node, main);
        let tp = wrap_spec_requests(t, trows, j as nat, node, main);
        let ur = wrap_row(u, uc, node, main);
        let tr = wrap_row(t, tc, node, main);
        assert(wrap_spec_requests(u, urows, count, node, main) =~= up + ur);
        assert(wrap_spec_requests(t, trows, count, node, main) =~= tp + tr);
        concat_contains(up, ur, input);
        concat_contains(tp, tr, input);
        if up.contains(input) {
            share_rows_hidden(a, b, node, main, j as nat, input);
        } else {
            assert(ur.contains(input));
            assert(uc.in_flow);
            assert(tc.in_flow);
            assert(ur == tr);
            let k = choose|k: int| 0 <= k < ur.len() && ur[k] == input;
            assert(input.node == uc.id) by {
                if uc.has_fill {
                    share_declarations_node(uc.id, &uc.share, 3, k);
                }
            }
            assert((u.children)(node)[j as int].node == input.node);
        }
    }
}

/// A child's share requests, as slots of the share's node.
pub(crate) open spec fn wrap_row(t: Topology<usize>, c: crate::wrap_schedule::Child<usize>, node: usize, main: bool) -> Seq<Request<usize>> {
    crate::wrap_schedule::row_requests(c, crate::wrap_schedule::kernel::Producer::Share)
        .map_values(|request: crate::wrap_schedule::kernel::Request<usize>|
            sizing_requests::wrap_slot(node, main, request, sizing_requests::request_turned(t, request), sizing_requests::request_transformed(t, request)))
}

/// The first `count` children's share requests, as slots of the share's node.
pub(crate) open spec fn wrap_spec_requests(t: Topology<usize>, rows: Seq<crate::wrap_schedule::Child<usize>>, count: nat, node: usize, main: bool)
    -> Seq<Request<usize>>
{
    crate::wrap_schedule::child_requests(rows, crate::wrap_schedule::kernel::Producer::Share, count)
        .map_values(|request: crate::wrap_schedule::kernel::Request<usize>|
            sizing_requests::wrap_slot(node, main, request, sizing_requests::request_turned(t, request), sizing_requests::request_transformed(t, request)))
}

proof fn share_declarations_node(id: usize, flags: &[bool; 3], count: nat, k: int)
    requires count <= 3, 0 <= k < crate::wrap_schedule::declarations(id, crate::wrap_schedule::kernel::Producer::Share, flags, count).len(),
    ensures match crate::wrap_schedule::declarations(id, crate::wrap_schedule::kernel::Producer::Share, flags, count)[k] {
        crate::wrap_schedule::kernel::Request::MainDeclaration(child, _) => child == id,
        _ => false,
    },
    decreases count,
{
    if count > 0 {
        let prefix = crate::wrap_schedule::declarations(id, crate::wrap_schedule::kernel::Producer::Share, flags, (count - 1) as nat);
        if k < prefix.len() { share_declarations_node(id, flags, (count - 1) as nat, k); }
    }
}
}

#[cfg(verus_keep_ghost)]
verus! {
/// Under hidden nodes a slot's inputs are some of its inputs with every node
/// shown, each placed on its node, its parent, its stack parent or an in-flow
/// child.
pub(crate) proof fn inputs_hidden<A: CaptureSource, B: CaptureSource>(a: &A, b: &B, slot: Request<usize>, input: Request<usize>)
    requires
        hides(a, b), !(slot.kind is Flow),
        sizing_requests::inputs(b.topology(), slot).contains(input),
    ensures
        sizing_requests::inputs(a.topology(), slot).contains(input),
        placed(b.topology(), slot, input),
{
    let t = a.topology();
    let u = b.topology();
    let ins = sizing_requests::inputs(u, slot);
    match slot.kind {
        Kind::Final => {
            declaration_prefix_same(t, u, slot, false, 3);
            let declared = sizing_requests::declaration_prefix(u, slot, false, 3);
            let content = sizing_requests::content_inputs(u, slot);
            assert((t.chain)(slot) is None);
            assert(ins == declared + content);
            assert(sizing_requests::inputs(t, slot) == declared + sizing_requests::content_inputs(t, slot));
            concat_contains(declared, content, input);
            concat_contains(declared, sizing_requests::content_inputs(t, slot), input);
            if declared.contains(input) {
                declaration_prefix_placed(u, slot, false, 3, input);
            } else {
                assert((u.content_tracks)(slot));
                let count = (u.children)(slot.node).len();
                let uc = sizing_requests::child_prefix(u, slot, count);
                let tc = sizing_requests::child_prefix(t, slot, count);
                let other = sizing_requests::target(slot.node, !slot.vertical, Kind::Final);
                if (u.intrinsic_other)(slot) {
                    // Its own other Final, or a child's declaration.
                    assert(content == uc.push(other));
                    if input != other {
                        assert(uc.contains(input)) by {
                            let k = choose|k: int| 0 <= k < uc.push(other).len() && uc.push(other)[k] == input;
                            assert(uc[k] == input);
                        }
                        child_prefix_hidden(a, b, slot, count, input);
                        let k = choose|k: int| 0 <= k < tc.len() && tc[k] == input;
                        assert(tc.push(other)[k] == input);
                    } else {
                        assert(tc.push(other)[tc.len() as int] == input);
                    }
                } else {
                    child_prefix_hidden(a, b, slot, count, input);
                }
            }
        }
        Kind::EvenShare => {
            let main = slot.vertical;
            let node = slot.node;
            let own_request = crate::wrap_schedule::own(crate::wrap_schedule::kernel::Producer::Share);
            let own = seq![sizing_requests::wrap_slot(node, main, own_request, sizing_requests::request_turned(u, own_request), sizing_requests::request_transformed(u, own_request))];
            let urows = sizing_requests::wrap_rows(u, node, main);
            let trows = sizing_requests::wrap_rows(t, node, main);
            assert(urows.len() == trows.len());
            let uchildren = wrap_spec_requests(u, urows, urows.len(), node, main);
            let tchildren = wrap_spec_requests(t, trows, trows.len(), node, main);
            assert(ins =~= own + uchildren);
            assert(sizing_requests::inputs(t, slot) =~= own + tchildren);
            concat_contains(own, uchildren, input);
            concat_contains(own, tchildren, input);
            if uchildren.contains(input) {
                share_rows_hidden(a, b, node, main, urows.len(), input);
            } else {
                assert(own[0] == input);
            }
        }
        Kind::Flow => {}
        _ => {
            let form = (u.form)(slot);
            assert((t.form)(slot) == form);
            if let Some(form) = form {
                let stack = if form is Fill { (u.stack_parent)(slot) } else { None };
                if (u.transformed)(slot.node) && (form is Fill || form is Fraction) {
                    // Its budget: both of its parent's Finals.
                    assert((t.transformed)(slot.node));
                    assert(sizing_requests::parent_inputs(u, slot) == sizing_requests::parent_inputs(t, slot));
                } else {
                match form.input_for(stack) {
                    super::rules::Input::None => {}
                    super::rules::Input::OppositeFinal => {}
                    super::rules::Input::ParentFinal => {
                        assert(sizing_requests::parent_inputs(u, slot) == sizing_requests::parent_inputs(t, slot));
                    }
                    super::rules::Input::ParentShare(parent) => {
                        assert(form is Fill);
                    }
                    super::rules::Input::IntrinsicChildren => {
                        let count = (u.children)(slot.node).len();
                        let uc = sizing_requests::child_prefix(u, slot, count);
                        let tc = sizing_requests::child_prefix(t, slot, count);
                        if (u.intrinsic_flow)(slot) {
                        } else {
                            let other = sizing_requests::constraint_source(u, slot);
                            assert(sizing_requests::constraint_source(t, slot) == other);
                            if (u.intrinsic_other)(slot) {
                                assert(ins == uc.push(other));
                                if input != other {
                                    assert(uc.contains(input)) by {
                                        let k = choose|k: int| 0 <= k < uc.push(other).len() && uc.push(other)[k] == input;
                                        assert(uc[k] == input);
                                    }
                                    child_prefix_hidden(a, b, slot, count, input);
                                    let k = choose|k: int| 0 <= k < tc.len() && tc[k] == input;
                                    assert(tc.push(other)[k] == input);
                                } else {
                                    assert(tc.push(other)[tc.len() as int] == input);
                                }
                            } else {
                                child_prefix_hidden(a, b, slot, count, input);
                            }
                        }
                    }
                }
                }
            }
        }
    }
}

/// `reads` sees hidden nodes only through the flow of a child input.
proof fn reads_hidden<A: CaptureSource, B: CaptureSource>(plan: &Plan, a: &A, b: &B, r: Request<usize>, s: Request<usize>)
    requires
        hides(a, b),
        (a.topology().parent)(s.node) == Some(r.node) ==> !b.disabled(s.node),
    ensures plan.spec_reads(b, r, s) == plan.spec_reads(a, r, s),
{
    if r.node < plan.shape@.len() && s.node < plan.shape@.len() && (a.topology().parent)(s.node) == Some(r.node) {
        assert(plan.spec_in_flow(b, s.node) == plan.spec_in_flow(a, s.node));
    }
}

/// A frame certified with every node shown stays certified when nodes are
/// hidden: hiding only removes inputs, and `reads` sees a hidden node only
/// as a child that is no longer an input.
pub(crate) proof fn hidden_certified<A: CaptureSource, B: CaptureSource>(plan: &Plan, a: &A, b: &B)
    requires plan.wf(), plan.certified(a), hides(a, b), tree_shape(a.topology()),
    ensures plan.certified(b),
{
    let t = a.topology();
    let u = b.topology();
    assert forall|slot: Request<usize>| plan.live(slot) && !b.disabled(slot.node) implies #[trigger] plan.checked(b, slot) by {
        assert(!a.disabled(slot.node));
        assert(plan.checked(a, slot));
        let ins = sizing_requests::inputs(u, slot);
        let all = sizing_requests::inputs(t, slot);
        assert forall|k: int| 0 <= k < ins.len() implies {
            let input = #[trigger] ins[k];
            &&& plan.live(input) 
            &&& plan.rank_of(input) < plan.rank_of(slot)
            &&& precedes(plan.rank_of(input), plan.rank_of(slot))
            &&& plan.spec_reads(b, slot, input)
            &&& may_read(b.topology(), slot, input)
        } by {
            let input = ins[k];
            assert(ins.contains(input));
            assert(!(slot.kind is Flow));
            inputs_hidden(a, b, slot, input);
            let j = choose|j: int| 0 <= j < all.len() && all[j] == input;
            assert(all[j] == input);
            if (t.parent)(input.node) == Some(slot.node) {
                // Not the node, its parent or its stack parent: an in-flow child.
                assert((t.parent)(slot.node) != Some(slot.node));
                if (u.parent)(slot.node) == Some(input.node) {
                    assert((t.parent)(input.node) != Some(slot.node));
                }
                if (u.stack_parent)(slot) == Some(input.node) {
                    assert((t.stack_parent)(slot) is Some);
                }
                assert(flow_child(u, slot.node, input.node));
                let c = choose|c: int| 0 <= c < (u.children)(slot.node).len() && #[trigger] (u.children)(slot.node)[c].node == input.node
                    && (u.children)(slot.node)[c].in_flow;
                assert((u.children)(slot.node)[c].in_flow
                    == ((t.children)(slot.node)[c].in_flow && !b.disabled((t.children)(slot.node)[c].node)));
            }
            reads_hidden(plan, a, b, slot, input);
        }
    }
}
}

#[cfg(verus_keep_ghost)]
verus! {
/// `node` is a row of the plan that is not disabled.
pub(crate) open spec fn enabled_row<S: CaptureSource>(plan: &Plan, source: &S, node: int) -> bool {
    0 <= node < plan.shape@.len() && !source.disabled(node as usize)
}

/// The enabled rows below `upto` at depth `d`.
pub(crate) open spec fn count_at<S: CaptureSource>(plan: &Plan, source: &S, d: int, upto: int) -> nat
    decreases upto,
{
    if upto <= 0 { 0 } else {
        count_at(plan, source, d, upto - 1)
            + if enabled_row(plan, source, upto - 1) && plan.depth@[upto - 1] as int == d { 1nat } else { 0nat }
    }
}

/// The enabled rows below `upto` at depths below `d`.
pub(crate) open spec fn count_below<S: CaptureSource>(plan: &Plan, source: &S, d: int, upto: int) -> nat
    decreases d,
{
    if d <= 0 { 0 } else { count_below(plan, source, d - 1, upto) + count_at(plan, source, d - 1, upto) }
}

proof fn count_below_step<S: CaptureSource>(plan: &Plan, source: &S, d: int, upto: int)
    requires 0 <= d, 0 < upto,
    ensures count_below(plan, source, d, upto) == count_below(plan, source, d, upto - 1)
        + if enabled_row(plan, source, upto - 1) && (plan.depth@[upto - 1] as int) < d { 1nat } else { 0nat },
    decreases d,
{
    if d > 0 { count_below_step(plan, source, d - 1, upto); }
}

proof fn count_below_bound<S: CaptureSource>(plan: &Plan, source: &S, d: int, upto: int)
    requires 0 <= d, 0 <= upto,
    ensures count_below(plan, source, d, upto) <= upto,
    decreases upto,
{
    if upto > 0 {
        count_below_step(plan, source, d, upto);
        count_below_bound(plan, source, d, upto - 1);
    } else {
        count_below_zero(plan, source, d);
    }
}

proof fn count_below_zero<S: CaptureSource>(plan: &Plan, source: &S, d: int)
    requires 0 <= d,
    ensures count_below(plan, source, d, 0) == 0,
    decreases d,
{
    if d > 0 { count_below_zero(plan, source, d - 1); }
}

proof fn count_below_mono<S: CaptureSource>(plan: &Plan, source: &S, d: int, e: int, upto: int)
    requires 0 <= d <= e,
    ensures count_below(plan, source, d, upto) <= count_below(plan, source, e, upto),
    decreases e - d,
{
    if d < e { count_below_mono(plan, source, d, e - 1, upto); }
}

/// The rows are bucketed by depth: `rows[starts[d]..starts[d + 1]]` are the
/// enabled rows at depth `d`, each once, in increasing order.
#[verifier::opaque]
pub(crate) open spec fn bucketed<S: CaptureSource>(plan: &Plan, source: &S, starts: Seq<usize>, rows: Seq<usize>) -> bool {
    &&& starts.len() == plan.max_depth + 2
    &&& starts[0] == 0
    &&& starts[starts.len() - 1] == rows.len()
    &&& forall|d: int| 0 <= d < starts.len() - 1 ==> #[trigger] starts[d] <= starts[d + 1]
    &&& forall|d: int, k: int| #![trigger starts[d], rows[k]] 0 <= d < starts.len() - 1 && starts[d] <= k < starts[d + 1] ==> {
        &&& enabled_row(plan, source, rows[k] as int)
        &&& plan.depth@[rows[k] as int] as int == d
        &&& (k + 1 < starts[d + 1] ==> rows[k] < rows[k + 1])
    }
    &&& forall|node: int| #[trigger] enabled_row(plan, source, node)
        ==> exists|k: int| 0 <= k < rows.len() && rows[k] as int == node
}
}

#[cfg(verus_keep_ghost)]
verus! {
/// The scatter's state: each bucket filled up to its cursor with the enabled
/// rows below `node` at its depth, in increasing order.
#[verifier::opaque]
pub(crate) open spec fn scattered<S: CaptureSource>(plan: &Plan, source: &S, starts: Seq<usize>, cursor: Seq<usize>,
    rows: Seq<usize>, node: int) -> bool
{
    let levels = plan.max_depth + 1;
    &&& forall|d: int| 0 <= d < levels ==> #[trigger] cursor[d] == starts[d] + count_at(plan, source, d, node)
    &&& forall|d: int, k: int| #![trigger cursor[d], rows[k]] 0 <= d < levels && starts[d] <= k < cursor[d] ==> {
        &&& enabled_row(plan, source, rows[k] as int)
        &&& rows[k] < node
        &&& plan.depth@[rows[k] as int] as int == d
        &&& (k + 1 < cursor[d] ==> rows[k] < rows[k + 1])
    }
    &&& forall|m: int| 0 <= m < node && #[trigger] enabled_row(plan, source, m)
        ==> exists|k: int| starts[plan.depth@[m] as int] <= k < cursor[plan.depth@[m] as int] && rows[k] as int == m
}

/// The bucket starts: each is the count of the enabled rows above its depth.
pub(crate) open spec fn starts_ok<S: CaptureSource>(plan: &Plan, source: &S, starts: Seq<usize>, total: int) -> bool {
    let levels = plan.max_depth + 1;
    let n = plan.shape@.len() as int;
    &&& starts.len() == levels + 1
    &&& starts[0] == 0 && starts[levels as int] == total
    &&& forall|d: int| 0 <= d <= levels ==> #[trigger] starts[d] == count_below(plan, source, d, n)
    &&& forall|d: int| 0 <= d < levels ==> starts[d] <= #[trigger] starts[d + 1]
}

/// The scatter's premises for placing enabled row `node` at its bucket's
/// cursor.
pub(crate) open spec fn scatter_move<S: CaptureSource>(plan: &Plan, source: &S, starts: Seq<usize>, cursor0: Seq<usize>,
    rows0: Seq<usize>, cursor1: Seq<usize>, rows1: Seq<usize>, node: int, total: int) -> bool
{
    let d = plan.depth@[node] as int;
    let at = cursor0[d] as int;
    &&& plan.wf() && 0 <= node < plan.shape@.len() && starts_ok(plan, source, starts, total)
    &&& cursor0.len() == plan.max_depth + 1 && rows0.len() == total
    &&& enabled_row(plan, source, node)
    &&& at < starts[d + 1]
    &&& rows1 == rows0.update(at, node as usize)
    &&& cursor1 == cursor0.update(d, (at + 1) as usize)
}

/// A position below another bucket's cursor is outside this bucket.
proof fn outside_bucket<S: CaptureSource>(plan: &Plan, source: &S, starts: Seq<usize>, cursor: Seq<usize>,
    d: int, e: int, k: int, at: int, node: int, total: int)
    requires
        plan.wf(), starts_ok(plan, source, starts, total), 0 <= node <= plan.shape@.len(),
        0 <= d < plan.max_depth + 1, 0 <= e < plan.max_depth + 1, d != e,
        cursor[d] == starts[d] + count_at(plan, source, d, node),
        starts[d] <= k < cursor[d], starts[e] <= at < starts[e + 1],
    ensures k != at,
{
    count_at_mono(plan, source, d, node, plan.shape@.len() as int);
    assert(starts[d + 1] == count_below(plan, source, d + 1, plan.shape@.len() as int));
    disjoint_buckets(starts, plan.max_depth + 1, d, e, k, at);
}

/// Placing an enabled row at its bucket's cursor keeps each bucket filled in
/// increasing order.
proof fn scatter_order<S: CaptureSource>(plan: &Plan, source: &S, starts: Seq<usize>, cursor0: Seq<usize>,
    rows0: Seq<usize>, cursor1: Seq<usize>, rows1: Seq<usize>, node: int, total: int, d: int, k: int)
    requires
        scatter_move(plan, source, starts, cursor0, rows0, cursor1, rows1, node, total),
        scattered(plan, source, starts, cursor0, rows0, node),
        0 <= d < plan.max_depth + 1, starts[d] <= k < cursor1[d],
    ensures
        enabled_row(plan, source, rows1[k] as int),
        rows1[k] < node + 1,
        plan.depth@[rows1[k] as int] as int == d,
        k + 1 < cursor1[d] ==> rows1[k] < rows1[k + 1],
{
    reveal(scattered);
    let depth = plan.depth@[node] as int;
    let at = cursor0[depth] as int;
    starts_mono(starts, plan.max_depth + 1, depth + 1, plan.max_depth + 1);
    if d != depth {
        outside_bucket(plan, source, starts, cursor0, d, depth, k, at, node, total);
        if k + 1 < cursor1[d] { outside_bucket(plan, source, starts, cursor0, d, depth, k + 1, at, node, total); }
        assert(rows1[k] == rows0[k]);
        assert(cursor0[d] == cursor1[d]);
        assert(enabled_row(plan, source, rows0[k] as int));
    } else if k < at {
        assert(rows1[k] == rows0[k]);
        assert(cursor0[d] == at);
        assert(enabled_row(plan, source, rows0[k] as int) && rows0[k] < node && plan.depth@[rows0[k] as int] as int == d);
        if k + 1 < at { assert(rows1[k + 1] == rows0[k + 1]); } else { assert(rows1[k + 1] == node as usize); }
    } else {
        assert(rows1[k] == node as usize);
    }
}

/// Placing an enabled row at its bucket's cursor keeps every row below it
/// placed.
proof fn scatter_cover<S: CaptureSource>(plan: &Plan, source: &S, starts: Seq<usize>, cursor0: Seq<usize>,
    rows0: Seq<usize>, cursor1: Seq<usize>, rows1: Seq<usize>, node: int, total: int, m: int)
    requires
        scatter_move(plan, source, starts, cursor0, rows0, cursor1, rows1, node, total),
        scattered(plan, source, starts, cursor0, rows0, node),
        0 <= m < node + 1, enabled_row(plan, source, m),
    ensures exists|k: int| starts[plan.depth@[m] as int] <= k < cursor1[plan.depth@[m] as int] && rows1[k] as int == m,
{
    reveal(scattered);
    let depth = plan.depth@[node] as int;
    let at = cursor0[depth] as int;
    starts_mono(starts, plan.max_depth + 1, depth + 1, plan.max_depth + 1);
    if m < node {
        let dm = plan.depth@[m] as int;
        let k = choose|k: int| starts[dm] <= k < cursor0[dm] && rows0[k] as int == m;
        if dm != depth { outside_bucket(plan, source, starts, cursor0, dm, depth, k, at, node, total); }
        assert(rows1[k] as int == m);
    } else {
        assert(rows1[at] as int == m);
    }
}

/// Placing enabled row `node` at its bucket's cursor keeps the scatter.
proof fn scatter_step<S: CaptureSource>(plan: &Plan, source: &S, starts: Seq<usize>, cursor0: Seq<usize>,
    rows0: Seq<usize>, cursor1: Seq<usize>, rows1: Seq<usize>, node: int, total: int)
    requires
        scatter_move(plan, source, starts, cursor0, rows0, cursor1, rows1, node, total),
        scattered(plan, source, starts, cursor0, rows0, node),
    ensures scattered(plan, source, starts, cursor1, rows1, node + 1),
{
    let levels = plan.max_depth + 1;
    assert forall|d: int, k: int| #![trigger cursor1[d], rows1[k]] 0 <= d < levels && starts[d] <= k < cursor1[d] implies {
        &&& enabled_row(plan, source, rows1[k] as int)
        &&& rows1[k] < node + 1
        &&& plan.depth@[rows1[k] as int] as int == d
        &&& (k + 1 < cursor1[d] ==> rows1[k] < rows1[k + 1])
    } by {
        scatter_order(plan, source, starts, cursor0, rows0, cursor1, rows1, node, total, d, k);
    }
    assert forall|m: int| 0 <= m < node + 1 && #[trigger] enabled_row(plan, source, m)
        implies exists|k: int| starts[plan.depth@[m] as int] <= k < cursor1[plan.depth@[m] as int] && rows1[k] as int == m by {
        scatter_cover(plan, source, starts, cursor0, rows0, cursor1, rows1, node, total, m);
    }
    assert forall|d: int| 0 <= d < levels implies #[trigger] cursor1[d] == starts[d] + count_at(plan, source, d, node + 1) by {
        reveal(scattered);
    }
    reveal(scattered);
}

/// An enabled row still has room in its bucket.
proof fn scatter_room<S: CaptureSource>(plan: &Plan, source: &S, starts: Seq<usize>, cursor: Seq<usize>, rows: Seq<usize>,
    node: int, total: int)
    requires
        plan.wf(), starts_ok(plan, source, starts, total), 0 <= node < plan.shape@.len(), enabled_row(plan, source, node),
        scattered(plan, source, starts, cursor, rows, node),
    ensures
        cursor[plan.depth@[node] as int] < starts[plan.depth@[node] + 1],
        starts[plan.depth@[node] + 1] <= total,
{
    reveal(scattered);
    let d = plan.depth@[node] as int;
    let n = plan.shape@.len() as int;
    count_at_room(plan, source, d, node, n);
    assert(starts[d + 1] == count_below(plan, source, d + 1, n));
    starts_mono(starts, plan.max_depth + 1, d + 1, plan.max_depth + 1);
}

/// Skipping a disabled row keeps the scatter.
proof fn scatter_skip<S: CaptureSource>(plan: &Plan, source: &S, starts: Seq<usize>, cursor: Seq<usize>, rows: Seq<usize>, node: int)
    requires scattered(plan, source, starts, cursor, rows, node), 0 <= node, !enabled_row(plan, source, node),
    ensures scattered(plan, source, starts, cursor, rows, node + 1),
{
    reveal(scattered);
}

/// The scatter starts empty.
proof fn scatter_start<S: CaptureSource>(plan: &Plan, source: &S, starts: Seq<usize>, cursor: Seq<usize>, rows: Seq<usize>)
    requires cursor.len() == plan.max_depth + 1,
        forall|d: int| 0 <= d < plan.max_depth + 1 ==> #[trigger] cursor[d] == starts[d],
    ensures scattered(plan, source, starts, cursor, rows, 0),
{
    reveal(scattered);
}

/// A finished scatter buckets the rows.
proof fn scatter_done<S: CaptureSource>(plan: &Plan, source: &S, starts: Seq<usize>, cursor: Seq<usize>, rows: Seq<usize>, total: int)
    requires
        plan.wf(), starts_ok(plan, source, starts, total), rows.len() == total, cursor.len() == plan.max_depth + 1,
        scattered(plan, source, starts, cursor, rows, plan.shape@.len() as int),
    ensures bucketed(plan, source, starts, rows),
{
    reveal(scattered);
    reveal(bucketed);
    let levels = plan.max_depth + 1;
    let n = plan.shape@.len() as int;
    assert forall|d: int| 0 <= d < levels implies #[trigger] cursor[d] == starts[d + 1] by {
        assert(starts[d + 1] == count_below(plan, source, d + 1, n));
    }
    assert forall|node: int| #[trigger] enabled_row(plan, source, node)
        implies exists|k: int| 0 <= k < rows.len() && rows[k] as int == node by {
        let dn = plan.depth@[node] as int;
        let k = choose|k: int| starts[dn] <= k < cursor[dn] && rows[k] as int == node;
        starts_mono(starts, levels, dn + 1, levels);
    }
    assert forall|d: int, k: int| #![trigger starts[d], rows[k]]
        0 <= d < starts.len() - 1 && starts[d] <= k < starts[d + 1] implies {
        &&& enabled_row(plan, source, rows[k] as int)
        &&& plan.depth@[rows[k] as int] as int == d
        &&& (k + 1 < starts[d + 1] ==> rows[k] < rows[k + 1])
    } by {
        assert(cursor[d] == starts[d + 1]);
    }
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Plan {
    /// Bucket the enabled rows by depth (`bucketed`), with a counting sort.
    /// `cursor` is scratch.
    #[cfg_attr(verus_keep_ghost, verus_spec(sorted =>
        requires self.wf(), self.normalized(),
        ensures sorted ==> bucketed(self, source, final(starts)@, final(rows)@) && flags_ok(self, source, final(flags)@),
        no_unwind
    ))]
    pub(crate) fn bucket<S: CaptureSource, M: FallibleVecMemory + VecMemory>(&self, source: &S, starts: &mut Vec<usize>,
        cursor: &mut Vec<usize>, rows: &mut Vec<usize>, flags: &mut Vec<u8>) -> bool
    {
        if !self.count_rows::<S, M>(source, starts, flags) {
            return false;
        }
        let total = self.prefix(source, starts);
        self.scatter::<S, M>(source, starts, total, cursor, rows)
    }

    /// Count each depth's enabled rows one slot up, and record which depths
    /// have share readers and live shares (`flags_ok`).
    #[cfg_attr(verus_keep_ghost, verus_spec(counted =>
        requires self.wf(), self.normalized(),
        ensures counted ==> {
            let levels = self.max_depth + 1;
            &&& final(starts)@.len() == levels + 1 && final(starts)@[0] == 0
            &&& forall|d: int| 0 <= d < levels
                ==> #[trigger] final(starts)@[d + 1] == count_at(self, source, d, self.shape@.len() as int)
            &&& flags_ok(self, source, final(flags)@)
        },
        no_unwind
    ))]
    fn count_rows<S: CaptureSource, M: FallibleVecMemory + VecMemory>(&self, source: &S, starts: &mut Vec<usize>,
        flags: &mut Vec<u8>) -> bool
    {
        let levels = self.max_depth as usize + 1;
        let n = self.shape.len();
        M::clear(starts);
        M::clear(flags);
        if !grow_to::<usize, M>(starts, levels + 1, 0) || !grow_to::<u8, M>(flags, levels, 0) {
            return false;
        }
        let mut node = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                self.wf(), self.normalized(), node <= n, n == self.shape@.len(), levels == self.max_depth + 1,
                starts@.len() == levels + 1, starts@[0] == 0, flags@.len() == levels,
                forall|d: int| 0 <= d < levels ==> #[trigger] starts@[d + 1] == count_at(self, source, d, node as int),
                forall|m: int| 0 <= m < node && #[trigger] enabled_row(self, source, m)
                    ==> row_flags_ok(self, m as usize, flags@[self.depth@[m] as int]),
            decreases n - node,
        ))]
        while node < n {
            if !source.is_disabled(node) {
                let depth = self.depth[node] as usize;
                #[cfg(verus_keep_ghost)]
                proof! { count_at_bound(self, source, depth as int, node as int); }
                starts[depth + 1] = starts[depth + 1] + 1;
                let bits = self.row_flags(node);
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost old_flags = flags@; let ghost word = flags@[depth as int]; }
                flags[depth] = flags[depth] | bits;
                #[cfg(verus_keep_ghost)]
                proof! {
                    or_keeps(word, bits);
                    assert forall|m: int| 0 <= m < node + 1 && #[trigger] enabled_row(self, source, m)
                        implies row_flags_ok(self, m as usize, flags@[self.depth@[m] as int]) by {
                        let dm = self.depth@[m] as int;
                        if m < node && dm == depth as int { or_keeps(old_flags[dm], bits); }
                    }
                }
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|d: int| 0 <= d < levels implies #[trigger] starts@[d + 1] == count_at(self, source, d, node + 1) by {}
            }
            node += 1;
        }
        true
    }

    /// What row `node` contributes to its depth's flags (`row_flags_ok`).
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(bits =>
        requires self.wf(), self.normalized(), node < self.shape@.len(),
        ensures row_flags_ok(self, node, bits),
        no_unwind
    ))]
    fn row_flags(&self, node: usize) -> u8 {
        let shape = self.shape[node];
        // A normalized shape marks a Final whose declarations read a share.
        let r0 = code(shape, slot_index(0, Kind::Final)) == SHARED;
        let r1 = code(shape, slot_index(1, Kind::Final)) == SHARED;
        #[cfg(verus_keep_ghost)]
        proof! { assert(shape_normalized(shape)); }
        let share = self.share_axis(node);
        let s0 = match share { Some(vertical) => !vertical, None => false };
        let s1 = match share { Some(vertical) => vertical, None => false };
        #[cfg(verus_keep_ghost)]
        proof! { row_bits(r0, r1, s0, s1); }
        ((if r0 { 1u8 } else { 0u8 }) | (if r1 { 2u8 } else { 0u8 }))
            | ((if s0 { 4u8 } else { 0u8 }) | (if s1 { 8u8 } else { 0u8 }))
    }

    /// Prefix sums: each bucket starts after the shallower ones. Returns the
    /// number of enabled rows.
    #[cfg_attr(verus_keep_ghost, verus_spec(total =>
        requires
            self.wf(),
            old(starts)@.len() == self.max_depth + 2, old(starts)@[0] == 0,
            forall|d: int| 0 <= d < self.max_depth + 1
                ==> #[trigger] old(starts)@[d + 1] == count_at(self, source, d, self.shape@.len() as int),
        ensures starts_ok(self, source, final(starts)@, total as int),
        no_unwind
    ))]
    #[cfg_attr(not(verus_keep_ghost), allow(unused_variables))]
    fn prefix<S: CaptureSource>(&self, source: &S, starts: &mut Vec<usize>) -> usize {
        let levels = self.max_depth as usize + 1;
        let n = self.shape.len();
        let mut level = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                self.wf(), level <= levels, n == self.shape@.len(), levels == self.max_depth + 1,
                starts@.len() == levels + 1, starts@[0] == 0,
                forall|d: int| 0 <= d <= level ==> #[trigger] starts@[d] == count_below(self, source, d, n as int),
                forall|d: int| level <= d < levels ==> #[trigger] starts@[d + 1] == count_at(self, source, d, n as int),
            decreases levels - level,
        ))]
        while level < levels {
            #[cfg(verus_keep_ghost)]
            proof! {
                count_below_bound(self, source, level + 1, n as int);
                assert(count_below(self, source, level + 1, n as int)
                    == count_below(self, source, level as int, n as int) + count_at(self, source, level as int, n as int));
            }
            starts[level + 1] = starts[level + 1] + starts[level];
            level += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|d: int| 0 <= d < levels implies starts@[d] <= #[trigger] starts@[d + 1] by {
                count_below_mono(self, source, d, d + 1, n as int);
            }
        }
        starts[levels]
    }

    /// Scatter each enabled row to its bucket's cursor.
    #[cfg_attr(verus_keep_ghost, verus_spec(sorted =>
        requires self.wf(), starts_ok(self, source, starts@, total as int),
        ensures sorted ==> bucketed(self, source, starts@, final(rows)@),
        no_unwind
    ))]
    fn scatter<S: CaptureSource, M: FallibleVecMemory + VecMemory>(&self, source: &S, starts: &Vec<usize>, total: usize,
        cursor: &mut Vec<usize>, rows: &mut Vec<usize>) -> bool
    {
        let levels = self.max_depth as usize + 1;
        let n = self.shape.len();
        M::clear(cursor);
        if !grow_to::<usize, M>(cursor, levels, 0) {
            return false;
        }
        let mut level = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                level <= levels, cursor@.len() == levels, starts@.len() == levels + 1,
                forall|d: int| 0 <= d < level ==> #[trigger] cursor@[d] == starts@[d],
            decreases levels - level,
        ))]
        while level < levels {
            cursor[level] = starts[level];
            level += 1;
        }
        M::clear(rows);
        if !grow_to::<usize, M>(rows, total, 0) {
            return false;
        }
        #[cfg(verus_keep_ghost)]
        proof! { scatter_start(self, source, starts@, cursor@, rows@); }
        let mut node = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                self.wf(), node <= n, n == self.shape@.len(), levels == self.max_depth + 1,
                starts_ok(self, source, starts@, total as int),
                rows@.len() == total, cursor@.len() == levels,
                scattered(self, source, starts@, cursor@, rows@, node as int),
            decreases n - node,
        ))]
        while node < n {
            if !source.is_disabled(node) {
                let depth = self.depth[node] as usize;
                #[cfg(verus_keep_ghost)]
                proof! { scatter_room(self, source, starts@, cursor@, rows@, node as int, total as int); }
                let at = cursor[depth];
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost cursor0 = cursor@; let ghost rows0 = rows@; }
                rows[at] = node;
                cursor[depth] = at + 1;
                #[cfg(verus_keep_ghost)]
                proof! { scatter_step(self, source, starts@, cursor0, rows0, cursor@, rows@, node as int, total as int); }
            } else {
                #[cfg(verus_keep_ghost)]
                proof! { scatter_skip(self, source, starts@, cursor@, rows@, node as int); }
            }
            node += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! { scatter_done(self, source, starts@, cursor@, rows@, total as int); }
        true
    }
}

#[cfg(verus_keep_ghost)]
verus! {
proof fn count_at_mono<S: CaptureSource>(plan: &Plan, source: &S, d: int, a: int, b: int)
    requires 0 <= a <= b,
    ensures count_at(plan, source, d, a) <= count_at(plan, source, d, b),
    decreases b - a,
{
    if a < b { count_at_mono(plan, source, d, a, b - 1); }
}

proof fn count_at_bound<S: CaptureSource>(plan: &Plan, source: &S, d: int, upto: int)
    requires 0 <= upto,
    ensures count_at(plan, source, d, upto) <= upto,
    decreases upto,
{
    if upto > 0 { count_at_bound(plan, source, d, upto - 1); }
}

/// An enabled row below `upto` at depth `d` still has room in its bucket.
proof fn count_at_room<S: CaptureSource>(plan: &Plan, source: &S, d: int, node: int, upto: int)
    requires 0 <= node < upto, enabled_row(plan, source, node), plan.depth@[node] as int == d,
    ensures count_at(plan, source, d, node) < count_at(plan, source, d, upto),
    decreases upto - node,
{
    if node + 1 < upto {
        count_at_room(plan, source, d, node, upto - 1);
    }
}

proof fn starts_mono(starts: Seq<usize>, levels: int, a: int, b: int)
    requires
        starts.len() == levels + 1, 0 <= a <= b <= levels,
        forall|d: int| 0 <= d < levels ==> starts[d] <= #[trigger] starts[d + 1],
    ensures starts[a] <= starts[b],
    decreases b - a,
{
    if a < b {
        starts_mono(starts, levels, a, b - 1);
        assert(starts[b - 1] <= starts[(b - 1) + 1]);
    }
}

/// Positions in distinct buckets differ.
proof fn disjoint_buckets(starts: Seq<usize>, levels: int, d: int, e: int, k: int, at: int)
    requires
        starts.len() == levels + 1, 0 <= d < levels, 0 <= e < levels, d != e,
        forall|x: int| 0 <= x < levels ==> starts[x] <= #[trigger] starts[x + 1],
        starts[d] <= k < starts[d + 1], starts[e] <= at < starts[e + 1],
    ensures k != at,
{
    if d < e { starts_mono(starts, levels, d + 1, e); } else { starts_mono(starts, levels, e + 1, d); }
}
}

#[cfg(verus_keep_ghost)]
verus! {
/// A slot's place in the walk: its pass, level and scan, its row's position
/// in the depth buckets, and its place among the row's slots.
pub(crate) open spec fn key_lt(a: (int, int, int, int, int), b: (int, int, int, int, int)) -> bool {
    ||| a.0 < b.0
    ||| a.0 == b.0 && a.1 < b.1
    ||| a.0 == b.0 && a.1 == b.1 && a.2 < b.2
    ||| a.0 == b.0 && a.1 == b.1 && a.2 == b.2 && a.3 < b.3
    ||| a.0 == b.0 && a.1 == b.1 && a.2 == b.2 && a.3 == b.3 && a.4 < b.4
}

pub(crate) open spec fn key_le(a: (int, int, int, int, int), b: (int, int, int, int, int)) -> bool {
    key_lt(a, b) || a == b
}

pub(crate) open spec fn pos_of(rows: Seq<usize>, node: usize) -> int {
    choose|k: int| 0 <= k < rows.len() && rows[k] == node
}

pub(crate) open spec fn walk_key(plan: &Plan, rows: Seq<usize>, s: Request<usize>) -> (int, int, int, int, int) {
    let place = plan.spec_place(s).unwrap();
    (place.0 as int, place.1 as int, place.2 as int, pos_of(rows, s.node), sub_of(index_of(s)) as int)
}

/// A prepared slot that a rebuilt frame's walk keeps.
pub(crate) open spec fn kept<H: OrderedStep>(start: &H, skip: bool, s: Request<usize>) -> bool {
    skip && start.solved(s)
}

/// A slot the walk computes.
pub(crate) open spec fn work<H: OrderedStep>(plan: &Plan, start: &H, skip: bool, s: Request<usize>) -> bool {
    plan.live(s) && !start.disabled(s.node) && !kept(start, skip, s)
}

/// What the walk needs of the frame: it is certified, its rows are bucketed,
/// and the prepared slots it keeps are consistent and read no slot it
/// computes.
pub(crate) open spec fn walk_ready<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool) -> bool {
    &&& plan.wf() && plan.certified(start)
    &&& bucketed(plan, start, starts, rows)
    &&& forall|s: Request<usize>| plan.live(s) && !start.disabled(s.node) && #[trigger] kept(start, skip, s) ==> {
        &&& consistent(start, s)
        &&& forall|k: int| 0 <= k < sizing_requests::inputs(start.topology(), s).len()
            ==> !work(plan, start, skip, #[trigger] sizing_requests::inputs(start.topology(), s)[k])
    }
}

/// The walk's state before `cursor`: every slot it computes below the
/// cursor is consistent, every kept slot is consistent, and every other
/// slot's state is as it started.
#[verifier::opaque]
pub(crate) open spec fn walked<H: OrderedStep>(plan: &Plan, start: &H, host: &H, rows: Seq<usize>, skip: bool,
    cursor: (int, int, int, int, int)) -> bool
{
    &&& host.topology() == start.topology()
    &&& (forall|n: usize| #[trigger] host.disabled(n) == start.disabled(n))
    &&& host.finish() == start.finish()
    &&& forall|s: Request<usize>| work(plan, start, skip, s) && key_lt(walk_key(plan, rows, s), cursor)
        ==> #[trigger] consistent(host, s)
    &&& forall|s: Request<usize>| plan.live(s) && !start.disabled(s.node) && kept(start, skip, s)
        ==> #[trigger] consistent(host, s)
    &&& forall|s: Request<usize>| !(work(plan, start, skip, s) && key_lt(walk_key(plan, rows, s), cursor))
        ==> #[trigger] host.solved(s) == start.solved(s)
}

/// An enabled row's position lies in its depth's bucket.
pub(crate) proof fn pos_in_bucket<S: CaptureSource>(plan: &Plan, source: &S, starts: Seq<usize>, rows: Seq<usize>, node: usize)
    requires plan.wf(), bucketed(plan, source, starts, rows), enabled_row(plan, source, node as int),
    ensures ({
        let k = pos_of(rows, node);
        let d = plan.depth@[node as int] as int;
        &&& 0 <= k < rows.len() && rows[k] == node
        &&& 0 <= d <= plan.max_depth
        &&& starts[d] <= k < starts[d + 1]
    }),
{
    reveal(bucketed);
    let k = pos_of(rows, node);
    assert(exists|j: int| 0 <= j < rows.len() && rows[j] as int == node as int);
    assert(rows[k] == node);
    let levels = plan.max_depth + 1;
    bucket_of_range(starts, levels as int, k);
    let b = bucket_of(starts, levels as int, k);
    assert(starts[b] <= k < starts[b + 1]);
    assert(plan.depth@[rows[k] as int] as int == b);
}

/// Bucket positions are bounded by the starts.
pub(crate) proof fn bucket_bounds<S: CaptureSource>(plan: &Plan, source: &S, starts: Seq<usize>, rows: Seq<usize>, d: int)
    requires plan.wf(), bucketed(plan, source, starts, rows), 0 <= d <= plan.max_depth,
    ensures
        starts.len() == plan.max_depth + 2,
        starts[d] <= starts[d + 1] <= rows.len(),
        forall|k: int| starts[d] <= k < starts[d + 1] ==> enabled_row(plan, source, #[trigger] rows[k] as int)
            && plan.depth@[rows[k] as int] as int == d,
{
    reveal(bucketed);
    starts_mono(starts, plan.max_depth + 1, d + 1, plan.max_depth + 1);
    assert forall|k: int| starts[d] <= k < starts[d + 1] implies enabled_row(plan, source, #[trigger] rows[k] as int)
        && plan.depth@[rows[k] as int] as int == d by {
        assert(starts[d] <= k < starts[d + 1]);
    }
}

/// The bucket that holds position `k`.
pub(crate) open spec fn bucket_of(starts: Seq<usize>, levels: int, k: int) -> int
    decreases levels,
{
    if levels <= 0 { 0 } else if k >= starts[levels - 1] { levels - 1 } else { bucket_of(starts, levels - 1, k) }
}

proof fn bucket_of_range(starts: Seq<usize>, levels: int, k: int)
    requires
        levels >= 1, starts.len() >= levels + 1, starts[0] == 0, 0 <= k < starts[levels],
        forall|d: int| 0 <= d < levels ==> #[trigger] starts[d] <= starts[d + 1],
    ensures 0 <= bucket_of(starts, levels, k) < levels,
        starts[bucket_of(starts, levels, k)] <= k < starts[bucket_of(starts, levels, k) + 1],
    decreases levels,
{
    if k < starts[levels - 1] {
        assert(levels - 1 >= 1) by { if levels == 1 { assert(starts[0] == 0); } }
        bucket_of_range(starts, levels - 1, k);
    }
}

/// A live slot of an enabled row: where it sits in the walk.
pub(crate) proof fn slot_key_facts<S: CaptureSource>(plan: &Plan, source: &S, starts: Seq<usize>, rows: Seq<usize>, s: Request<usize>)
    requires plan.wf(), bucketed(plan, source, starts, rows), plan.live(s), !source.disabled(s.node),
    ensures ({
        let key = walk_key(plan, rows, s);
        let d = plan.depth@[s.node as int] as int;
        let nib = plan.spec_visit(s) as int;
        let ax: int = if s.vertical { 1 } else { 0 };
        &&& starts[d] <= key.3 < starts[d + 1]
        &&& 0 <= d <= plan.max_depth
        &&& 0 <= nib <= 15
        &&& 0 <= key.4 < 16
        &&& {
            ||| key.0 == 4 * nib + 2 * ax && key.1 == plan.max_depth - d && key.2 == 0
            ||| key.0 == 4 * nib + 2 * ax + 1 && key.1 == d && key.2 == 0
            ||| key.0 == 4 * nib + 2 * ax + 1 && key.1 == d + 1 && key.2 == 1
            ||| key.0 == 4 * nib + 2 * ax + 1 && key.1 == d && key.2 == 2
        }
    }),
{
    pos_in_bucket(plan, source, starts, rows, s.node);
    assert(plan.spec_visit(s) <= 15) by {
        let b = plan.visit@[s.node as int];
        assert((b >> 4u8) & 15u8 <= 15u8 && (b >> 0u8) & 15u8 <= 15u8) by (bit_vector);
    }
    sub_parts(index_of(s));
}

/// Two slots of enabled rows at one place in the walk are the same slot.
pub(crate) proof fn key_unique<S: CaptureSource>(plan: &Plan, source: &S, starts: Seq<usize>, rows: Seq<usize>,
    a: Request<usize>, b: Request<usize>)
    requires
        plan.wf(), bucketed(plan, source, starts, rows),
        plan.live(a), !source.disabled(a.node), plan.live(b), !source.disabled(b.node),
        walk_key(plan, rows, a) == walk_key(plan, rows, b),
    ensures a == b,
{
    pos_in_bucket(plan, source, starts, rows, a.node);
    pos_in_bucket(plan, source, starts, rows, b.node);
    assert(a.node == b.node);
    assert(index_of(a) == index_of(b)) by {
        sub_parts(index_of(a));
        sub_parts(index_of(b));
    }
    index_values(a);
    index_values(b);
    if a.kind is EvenShare {
        index_round_trip(a, plan.spec_share_axis(a.node));
        index_round_trip(b, plan.spec_share_axis(a.node));
    }
}

/// Packed groups compare as their pass, level and scan.
proof fn flat_order(p1: int, l1: int, c1: int, p2: int, l2: int, c2: int)
    requires 0 <= l1 < 0x40000, 0 <= l2 < 0x40000, 0 <= c1 < 16, 0 <= c2 < 16, 0 <= p1, 0 <= p2,
    ensures
        (p1 * 0x40_0000 + l1 * 16 + c1 < p2 * 0x40_0000 + l2 * 16 + c2)
            ==> (p1 < p2 || (p1 == p2 && l1 < l2) || (p1 == p2 && l1 == l2 && c1 < c2)),
        (p1 * 0x40_0000 + l1 * 16 + c1 == p2 * 0x40_0000 + l2 * 16 + c2) ==> (p1 == p2 && l1 == l2 && c1 == c2),
{
    if p1 < p2 {
    } else if p1 > p2 {
        assert(p1 * 0x40_0000 >= p2 * 0x40_0000 + 0x40_0000) by (nonlinear_arith) requires p1 > p2;
    } else if l1 < l2 {
    } else if l1 > l2 {
    }
}

/// An input precedes its reader in the walk.
pub(crate) proof fn precedes_key<S: CaptureSource>(plan: &Plan, source: &S, starts: Seq<usize>, rows: Seq<usize>,
    input: Request<usize>, reader: Request<usize>)
    requires
        plan.wf(), bucketed(plan, source, starts, rows),
        plan.live(input), !source.disabled(input.node), plan.live(reader), !source.disabled(reader.node),
        precedes(plan.rank_of(input), plan.rank_of(reader)),
    ensures key_lt(walk_key(plan, rows, input), walk_key(plan, rows, reader)),
{
    rank_parts(plan, input);
    rank_parts(plan, reader);
    let a = plan.spec_place(input).unwrap();
    let b = plan.spec_place(reader).unwrap();
    flat_order(a.0 as int, a.1 as int, a.2 as int, b.0 as int, b.1 as int, b.2 as int);
    if rank_row(plan.rank_of(input)) == rank_row(plan.rank_of(reader)) {
        assert(input.node == reader.node);
    }
}

/// Running the slot at the cursor moves the cursor past it.
pub(crate) proof fn walk_run<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool,
    h0: &H, h1: &H, x: Request<usize>, cursor: (int, int, int, int, int))
    requires
        walk_ready(plan, start, starts, rows, skip),
        walked(plan, start, h0, rows, skip, cursor),
        work(plan, start, skip, x), walk_key(plan, rows, x) == cursor,
        h1.topology() == h0.topology(),
        forall|n: usize| #[trigger] h1.disabled(n) == h0.disabled(n),
        h1.finish() == h0.finish(),
        h1.value(x) == (h0.finish())(x, input_values(h0, x)),
        forall|q: Request<usize>| !same(q, x) ==> #[trigger] h1.value(q) == h0.value(q),
        forall|q: Request<usize>| !same(q, x) ==> #[trigger] h1.solved(q) == h0.solved(q),
    ensures walked(plan, start, h1, rows, skip, (cursor.0, cursor.1, cursor.2, cursor.3, cursor.4 + 1)),
{
    reveal(walked);
    let next = (cursor.0, cursor.1, cursor.2, cursor.3, cursor.4 + 1);
    // An input of a slot computed earlier, or of a kept slot, is not `x`.
    assert forall|s: Request<usize>| work(plan, start, skip, s) && key_lt(walk_key(plan, rows, s), next)
        implies #[trigger] consistent(h1, s) by {
        if walk_key(plan, rows, s) == cursor {
            key_unique(plan, start, starts, rows, s, x);
            assert(s == x);
            let inputs = sizing_requests::inputs(h0.topology(), x);
            assert(!inputs.contains(x)) by {
                if inputs.contains(x) {
                    let k = choose|k: int| 0 <= k < inputs.len() && inputs[k] == x;
                    assert(plan.checked(start, x));
                    assert(plan.rank_of(inputs[k]) < plan.rank_of(x));
                }
            }
            same_inputs(h0, h1, x, x);
        } else {
            assert(consistent(h0, s));
            let inputs = sizing_requests::inputs(h0.topology(), s);
            assert(!inputs.contains(x)) by {
                if inputs.contains(x) {
                    let k = choose|k: int| 0 <= k < inputs.len() && inputs[k] == x;
                    assert(plan.checked(start, s));
                    assert(precedes(plan.rank_of(inputs[k]), plan.rank_of(s)));
                    precedes_key(plan, start, starts, rows, x, s);
                }
            }
            assert(!same(s, x)) by { if same(s, x) { assert(s == x); } }
            same_inputs(h0, h1, s, x);
        }
    }
    assert forall|s: Request<usize>| plan.live(s) && !start.disabled(s.node) && kept(start, skip, s)
        implies #[trigger] consistent(h1, s) by {
        assert(consistent(h0, s));
        let inputs = sizing_requests::inputs(h0.topology(), s);
        assert(!inputs.contains(x)) by {
            if inputs.contains(x) {
                let k = choose|k: int| 0 <= k < inputs.len() && inputs[k] == x;
                assert(!work(plan, start, skip, inputs[k]));
            }
        }
        assert(!same(s, x)) by { if same(s, x) { assert(s == x); } }
        same_inputs(h0, h1, s, x);
    }
    assert forall|s: Request<usize>| !(work(plan, start, skip, s) && key_lt(walk_key(plan, rows, s), next))
        implies #[trigger] h1.solved(s) == start.solved(s) by {
        assert(!same(s, x)) by { if same(s, x) { assert(s == x); } }
        assert(h0.solved(s) == start.solved(s));
    }
}

/// Skipping a slot at the cursor that the walk does not compute moves the
/// cursor past it.
pub(crate) proof fn walk_pass<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool,
    host: &H, x: Request<usize>, cursor: (int, int, int, int, int))
    requires
        walk_ready(plan, start, starts, rows, skip),
        walked(plan, start, host, rows, skip, cursor),
        plan.live(x), !start.disabled(x.node), !work(plan, start, skip, x), walk_key(plan, rows, x) == cursor,
    ensures walked(plan, start, host, rows, skip, (cursor.0, cursor.1, cursor.2, cursor.3, cursor.4 + 1)),
{
    reveal(walked);
    let next = (cursor.0, cursor.1, cursor.2, cursor.3, cursor.4 + 1);
    assert forall|s: Request<usize>| work(plan, start, skip, s) && key_lt(walk_key(plan, rows, s), next)
        implies #[trigger] consistent(host, s) by {
        if walk_key(plan, rows, s) == cursor { key_unique(plan, start, starts, rows, s, x); }
    }
    assert forall|s: Request<usize>| !(work(plan, start, skip, s) && key_lt(walk_key(plan, rows, s), next))
        implies #[trigger] host.solved(s) == start.solved(s) by {
        if work(plan, start, skip, s) && key_lt(walk_key(plan, rows, s), cursor) {}
    }
}

/// Move the cursor over places that hold no slot the walk computes.
pub(crate) proof fn walk_jump<H: OrderedStep>(plan: &Plan, start: &H, rows: Seq<usize>, skip: bool,
    host: &H, from: (int, int, int, int, int), to: (int, int, int, int, int))
    requires
        walked(plan, start, host, rows, skip, from), key_le(from, to),
        forall|s: Request<usize>| work(plan, start, skip, s) && #[trigger] key_lt(walk_key(plan, rows, s), to)
            ==> key_lt(walk_key(plan, rows, s), from),
    ensures walked(plan, start, host, rows, skip, to),
{
    reveal(walked);
    assert forall|s: Request<usize>| !(work(plan, start, skip, s) && key_lt(walk_key(plan, rows, s), to))
        implies #[trigger] host.solved(s) == start.solved(s) by {
        if work(plan, start, skip, s) && key_lt(walk_key(plan, rows, s), from) {
            assert(key_lt(walk_key(plan, rows, s), to));
        }
    }
}

/// The walk starts with nothing computed.
pub(crate) proof fn walk_begin<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool)
    requires walk_ready(plan, start, starts, rows, skip),
    ensures walked(plan, start, start, rows, skip, (0, 0, 0, 0, 0)),
{
    reveal(walked);
    assert forall|s: Request<usize>| work(plan, start, skip, s) && key_lt(walk_key(plan, rows, s), (0, 0, 0, 0, 0))
        implies #[trigger] consistent(start, s) by {
        slot_key_facts(plan, start, starts, rows, s);
    }
}

/// A walk past every pass leaves every live slot of an enabled row
/// consistent.
pub(crate) proof fn walk_end<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool,
    host: &H, cursor: (int, int, int, int, int))
    requires
        walk_ready(plan, start, starts, rows, skip),
        walked(plan, start, host, rows, skip, cursor),
        forall|s: Request<usize>| work(plan, start, skip, s) ==> #[trigger] key_lt(walk_key(plan, rows, s), cursor),
    ensures
        host.topology() == start.topology(),
        forall|n: usize| #[trigger] host.disabled(n) == start.disabled(n),
        host.finish() == start.finish(),
        forall|s: Request<usize>| plan.live(s) && !host.disabled(s.node) ==> #[trigger] consistent(host, s),
{
    reveal(walked);
    assert forall|s: Request<usize>| plan.live(s) && !host.disabled(s.node) implies #[trigger] consistent(host, s) by {
        if work(plan, start, skip, s) { assert(key_lt(walk_key(plan, rows, s), cursor)); }
    }
}
}

/// The walk's group kinds: content sizes on the way up, then on the way
/// down each level's first scan, its parents' shares, and its share readers.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const UP_GROUP: u8 = 0;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const FIRST_GROUP: u8 = 1;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SHARE_GROUP: u8 = 2;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SHARED_GROUP: u8 = 3;

#[cfg(verus_keep_ghost)]
verus! {
/// The pass, level and scan of a group of kind `kind` at `level` of visit
/// `v` on an axis.
pub(crate) open spec fn group_of(kind: u8, v: int, vertical: bool, level: int) -> (int, int, int) {
    let up = 4 * v + if vertical { 2int } else { 0int };
    if kind == UP_GROUP { (up, level, 0) }
    else if kind == FIRST_GROUP { (up + 1, level, 0) }
    else if kind == SHARE_GROUP { (up + 1, level, 1) }
    else { (up + 1, level, 2) }
}

/// The depth of the rows a group of kind `kind` at `level` scans.
pub(crate) open spec fn group_depth(plan: &Plan, kind: u8, level: int) -> int {
    if kind == UP_GROUP { plan.max_depth - level } else if kind == SHARE_GROUP { level - 1 } else { level }
}

/// No slot the walk computes sits on row `k` of group `g` with its place
/// among the row's slots in `lo..hi`.
pub(crate) open spec fn row_free<H: OrderedStep>(plan: &Plan, start: &H, rows: Seq<usize>, skip: bool,
    g: (int, int, int), k: int, lo: int, hi: int) -> bool
{
    forall|s: Request<usize>| #[trigger] work(plan, start, skip, s) ==> {
        let key = walk_key(plan, rows, s);
        !(key.0 == g.0 && key.1 == g.1 && key.2 == g.2 && key.3 == k && lo <= key.4 < hi)
    }
}

/// A slot the walk computes on row `k` of a group: its node, axis, visit,
/// and the codes that put it in the group.
pub(crate) proof fn row_members<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool,
    s: Request<usize>, node: usize, k: int, kind: u8, v: int, vertical: bool, level: int)
    requires
        plan.wf(), bucketed(plan, start, starts, rows), work(plan, start, skip, s),
        0 <= k < rows.len(), rows[k] == node, kind <= 3, 0 <= v <= 15,
        group_depth(plan, kind, level) == plan.depth@[node as int] as int,
        ({
            let key = walk_key(plan, rows, s);
            let g = group_of(kind, v, vertical, level);
            key.0 == g.0 && key.1 == g.1 && key.2 == g.2 && key.3 == k
        }),
    ensures ({
        let c = plan.spec_code(s);
        &&& s.node == node && s.vertical == vertical && plan.spec_visit(s) == v
        &&& plan.spec_place(s) == Some((group_of(kind, v, vertical, level).0 as u64,
            group_of(kind, v, vertical, level).1 as u64, group_of(kind, v, vertical, level).2 as u64))
        &&& kind == UP_GROUP ==> is_declaration(s.kind) && (c == CONSTANT || c == RATIO || c == INTRINSIC || c == INTRINSIC_OTHER)
        &&& kind == FIRST_GROUP ==> (is_declaration(s.kind) && (c == FRACTION || c == PARENT_FILL))
            || (s.kind is Final && c != SHARED)
        &&& kind == SHARE_GROUP ==> s.kind is EvenShare
        &&& kind == SHARED_GROUP ==> (is_declaration(s.kind) && c == SHARE_FILL) || (s.kind is Final && c == SHARED)
    }),
{
    slot_key_facts(plan, start, starts, rows, s);
    pos_in_bucket(plan, start, starts, rows, s.node);
    assert(s.node == node);
    index_values(s);
}

/// A slot at the cursor is the slot the walk computes there, or none is.
proof fn row_slot_free<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool,
    slot: Request<usize>, g: (int, int, int), k: int)
    requires
        plan.wf(), bucketed(plan, start, starts, rows), 0 <= k < rows.len(), rows[k] == slot.node,
        !(plan.live(slot) && !start.disabled(slot.node) && plan.spec_place(slot) == Some((g.0 as u64, g.1 as u64, g.2 as u64)))
            || !work(plan, start, skip, slot),
        index_of(slot) < 10,
        slot.kind is EvenShare ==> plan.spec_share_axis(slot.node) == Some(slot.vertical),
        !(slot.kind is Flow),
    ensures row_free(plan, start, rows, skip, g, k, sub_of(index_of(slot)) as int, sub_of(index_of(slot)) + 1),
{
    assert forall|s: Request<usize>| #[trigger] work(plan, start, skip, s) implies {
        let key = walk_key(plan, rows, s);
        !(key.0 == g.0 && key.1 == g.1 && key.2 == g.2 && key.3 == k
            && sub_of(index_of(slot)) <= key.4 < sub_of(index_of(slot)) + 1)
    } by {
        let key = walk_key(plan, rows, s);
        if key.0 == g.0 && key.1 == g.1 && key.2 == g.2 && key.3 == k && key.4 == sub_of(index_of(slot)) {
            pos_in_bucket(plan, start, starts, rows, s.node);
            assert(s.node == slot.node);
            sub_parts(index_of(s));
            sub_parts(index_of(slot));
            assert(index_of(s) == index_of(slot));
            index_values(s);
            index_values(slot);
            if s.kind is EvenShare {
                index_round_trip(s, plan.spec_share_axis(s.node));
                index_round_trip(slot, plan.spec_share_axis(s.node));
            }
            assert(s == slot);
        }
    }
}

proof fn walked_solved<H: OrderedStep>(plan: &Plan, start: &H, host: &H, rows: Seq<usize>, skip: bool,
    cursor: (int, int, int, int, int), s: Request<usize>)
    requires walked(plan, start, host, rows, skip, cursor), walk_key(plan, rows, s) == cursor,
    ensures host.solved(s) == start.solved(s), host.topology() == start.topology(),
        forall|n: usize| #[trigger] host.disabled(n) == start.disabled(n),
{
    reveal(walked);
}

/// Jump over the rest of a row, or of places none of whose slots the walk
/// computes.
proof fn row_jump<H: OrderedStep>(plan: &Plan, start: &H, rows: Seq<usize>, skip: bool, host: &H,
    g: (int, int, int), k: int, lo: int, hi: int)
    requires walked(plan, start, host, rows, skip, (g.0, g.1, g.2, k, lo)), lo <= hi,
        row_free(plan, start, rows, skip, g, k, lo, hi),
    ensures walked(plan, start, host, rows, skip, (g.0, g.1, g.2, k, hi)),
{
    assert forall|s: Request<usize>| work(plan, start, skip, s) && #[trigger] key_lt(walk_key(plan, rows, s), (g.0, g.1, g.2, k, hi))
        implies key_lt(walk_key(plan, rows, s), (g.0, g.1, g.2, k, lo)) by {}
    walk_jump(plan, start, rows, skip, host, (g.0, g.1, g.2, k, lo), (g.0, g.1, g.2, k, hi));
}

proof fn row_next<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool, host: &H,
    g: (int, int, int), k: int, lo: int)
    requires walked(plan, start, host, rows, skip, (g.0, g.1, g.2, k, lo)),
        plan.wf(), bucketed(plan, start, starts, rows),
        row_free(plan, start, rows, skip, g, k, lo, 16),
    ensures walked(plan, start, host, rows, skip, (g.0, g.1, g.2, k + 1, 0)),
{
    assert forall|s: Request<usize>| work(plan, start, skip, s) && #[trigger] key_lt(walk_key(plan, rows, s), (g.0, g.1, g.2, k + 1, 0))
        implies key_lt(walk_key(plan, rows, s), (g.0, g.1, g.2, k, lo)) by {
        slot_key_facts(plan, start, starts, rows, s);
    }
    walk_jump(plan, start, rows, skip, host, (g.0, g.1, g.2, k, lo), (g.0, g.1, g.2, k + 1, 0));
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Plan {
    /// Compute, or keep, the slot at the walk's cursor.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(computed =>
        requires
            walk_ready(self, &start@, starts@, rows@, skip),
            walked(self, &start@, old(host), rows@, skip, cursor@),
            self.live(slot), !start@.disabled(slot.node), walk_key(self, rows@, slot) == cursor@,
        ensures
            walked(self, &start@, final(host), rows@, skip, (cursor@.0, cursor@.1, cursor@.2, cursor@.3, cursor@.4 + 1)),
            computed <= 1,
    ))]
    fn walk_slot<H: OrderedStep>(&self, host: &mut H, slot: Request<usize>, skip: bool,
        #[cfg(verus_keep_ghost)] start: Ghost<H>, #[cfg(verus_keep_ghost)] starts: Ghost<Seq<usize>>,
        #[cfg(verus_keep_ghost)] rows: Ghost<Seq<usize>>, #[cfg(verus_keep_ghost)] cursor: Ghost<(int, int, int, int, int)>)
        -> usize
    {
        #[cfg(verus_keep_ghost)]
        proof! { walked_solved(self, &start@, host, rows@, skip, cursor@, slot); }
        if skip && host.is_solved(slot) {
            #[cfg(verus_keep_ghost)]
            proof! { walk_pass(self, &start@, starts@, rows@, skip, host, slot, cursor@); }
            0
        } else {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost h0 = *host; }
            host.evaluate(slot);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(input_values(&h0, slot) =~= sizing_requests::inputs(h0.topology(), slot)
                    .map_values(|input: Request<usize>| h0.value(input)));
                walk_run(self, &start@, starts@, rows@, skip, &h0, host, slot, cursor@);
            }
            1
        }
    }

    /// Consider one candidate slot of a row: compute it if `selected`.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(computed =>
        requires
            walk_ready(self, &start@, starts@, rows@, skip),
            walked(self, &start@, old(host), rows@, skip, (group@.0, group@.1, group@.2, k@, lo@)),
            0 <= k@ < rows@.len(), rows@[k@] == slot.node, !(slot.kind is Flow),
            0 <= group@.0 < 64, 0 <= group@.1 < 0x40000, 0 <= group@.2 <= 2,
            slot.kind is EvenShare ==> self.spec_share_axis(slot.node) == Some(slot.vertical),
            lo@ <= sub_of(index_of(slot)),
            row_free(self, &start@, rows@, skip, group@, k@, lo@, sub_of(index_of(slot)) as int),
            selected ==> self.live(slot) && !start@.disabled(slot.node)
                && self.spec_place(slot) == Some((group@.0 as u64, group@.1 as u64, group@.2 as u64)),
            !selected ==> !(self.live(slot) && self.spec_place(slot) == Some((group@.0 as u64, group@.1 as u64, group@.2 as u64))),
        ensures
            walked(self, &start@, final(host), rows@, skip, (group@.0, group@.1, group@.2, k@, sub_of(index_of(slot)) + 1)),
            computed <= 1,
    ))]
    fn walk_candidate<H: OrderedStep>(&self, host: &mut H, slot: Request<usize>, selected: bool, skip: bool,
        #[cfg(verus_keep_ghost)] start: Ghost<H>, #[cfg(verus_keep_ghost)] starts: Ghost<Seq<usize>>,
        #[cfg(verus_keep_ghost)] rows: Ghost<Seq<usize>>, #[cfg(verus_keep_ghost)] group: Ghost<(int, int, int)>,
        #[cfg(verus_keep_ghost)] k: Ghost<int>, #[cfg(verus_keep_ghost)] lo: Ghost<int>)
        -> usize
    {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost sub = sub_of(index_of(slot)) as int; }
        #[cfg(verus_keep_ghost)]
        proof! {
            row_jump(self, &start@, rows@, skip, host, group@, k@, lo@, sub);
            sub_parts(index_of(slot));
        }
        if selected {
            #[cfg(verus_keep_ghost)]
            proof! {
                pos_in_bucket(self, &start@, starts@, rows@, slot.node);
                // Rows are distinct within and across buckets.
                distinct_rows(self, &start@, starts@, rows@, pos_of(rows@, slot.node), k@);
                assert(walk_key(self, rows@, slot) == (group@.0, group@.1, group@.2, k@, sub));
            }
            self.walk_slot(host, slot, skip,
                #[cfg(verus_keep_ghost)] start, #[cfg(verus_keep_ghost)] starts, #[cfg(verus_keep_ghost)] rows,
                #[cfg(verus_keep_ghost)] ghost_cursor(group, k, slot))
        } else {
            #[cfg(verus_keep_ghost)]
            proof! {
                row_slot_free(self, &start@, starts@, rows@, skip, slot, group@, k@);
                row_jump(self, &start@, rows@, skip, host, group@, k@, sub, sub + 1);
            }
            0
        }
    }
}

#[cfg(verus_keep_ghost)]
verus! {
fn ghost_cursor(group: Ghost<(int, int, int)>, k: Ghost<int>, slot: Request<usize>) -> (cursor: Ghost<(int, int, int, int, int)>)
    ensures cursor@ == (group@.0, group@.1, group@.2, k@, sub_of(index_of(slot)) as int),
{
    Ghost((group@.0, group@.1, group@.2, k@, sub_of(index_of(slot)) as int))
}

/// Two positions holding the same row are one position.
pub(crate) proof fn distinct_rows<S: CaptureSource>(plan: &Plan, source: &S, starts: Seq<usize>, rows: Seq<usize>, i: int, j: int)
    requires plan.wf(), bucketed(plan, source, starts, rows), 0 <= i < rows.len(), 0 <= j < rows.len(), rows[i] == rows[j],
    ensures i == j,
{
    reveal(bucketed);
    let levels = plan.max_depth + 1;
    bucket_of_range(starts, levels as int, i);
    bucket_of_range(starts, levels as int, j);
    let bi = bucket_of(starts, levels as int, i);
    let bj = bucket_of(starts, levels as int, j);
    assert(starts[bi] <= i < starts[bi + 1]);
    assert(starts[bj] <= j < starts[bj + 1]);
    assert(plan.depth@[rows[i] as int] as int == bi);
    assert(plan.depth@[rows[j] as int] as int == bj);
    assert(bi == bj);
    if i < j { increasing_bucket(starts, rows, bi, i, j, plan, source); }
    if j < i { increasing_bucket(starts, rows, bi, j, i, plan, source); }
}

proof fn increasing_bucket<S: CaptureSource>(starts: Seq<usize>, rows: Seq<usize>, d: int, i: int, j: int, plan: &Plan, source: &S)
    requires
        plan.wf(), bucketed(plan, source, starts, rows), 0 <= d <= plan.max_depth,
        starts[d] <= i < j < starts[d + 1],
    ensures rows[i] < rows[j],
    decreases j - i,
{
    reveal(bucketed);
    assert(rows[i] < rows[i + 1]) by { assert(starts[d] <= i < starts[d + 1]); }
    if i + 1 < j { increasing_bucket(starts, rows, d, i + 1, j, plan, source); }
}
}

#[cfg(verus_keep_ghost)]
verus! {
/// The places among a row's slots that a group of kind `kind` can fill.
pub(crate) open spec fn allowed(kind: u8, vertical: bool, x: int) -> bool {
    let a: int = if vertical { 1 } else { 0 };
    if kind == SHARE_GROUP { x == 8 }
    else if kind == UP_GROUP { x == a || x == 4 + a || x == 6 + a }
    else { x == a || x == 4 + a || x == 6 + a || x == 10 + a }
}

/// A range of places that the group cannot fill holds nothing to compute.
proof fn free_range<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool,
    node: usize, k: int, kind: u8, v: int, vertical: bool, level: int, lo: int, hi: int)
    requires
        plan.wf(), bucketed(plan, start, starts, rows),
        0 <= k < rows.len(), rows[k] == node, kind <= 3, 0 <= v <= 15,
        group_depth(plan, kind, level) == plan.depth@[node as int] as int,
        forall|x: int| lo <= x < hi ==> !#[trigger] allowed(kind, vertical, x),
    ensures row_free(plan, start, rows, skip, group_of(kind, v, vertical, level), k, lo, hi),
{
    let g = group_of(kind, v, vertical, level);
    assert forall|s: Request<usize>| #[trigger] work(plan, start, skip, s) implies {
        let key = walk_key(plan, rows, s);
        !(key.0 == g.0 && key.1 == g.1 && key.2 == g.2 && key.3 == k && lo <= key.4 < hi)
    } by {
        let key = walk_key(plan, rows, s);
        if key.0 == g.0 && key.1 == g.1 && key.2 == g.2 && key.3 == k && lo <= key.4 < hi {
            row_members(plan, start, starts, rows, skip, s, node, k, kind, v, vertical, level);
            index_values(s);
            assert(allowed(kind, vertical, key.4));
        }
    }
}

/// A row whose visit of the axis is not `v` has nothing in the group.
proof fn other_visit<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool,
    node: usize, k: int, kind: u8, v: int, vertical: bool, level: int)
    requires
        plan.wf(), bucketed(plan, start, starts, rows),
        0 <= k < rows.len(), rows[k] == node, kind <= 3, 0 <= v <= 15,
        group_depth(plan, kind, level) == plan.depth@[node as int] as int,
        plan.spec_visit(sizing_requests::target(node, vertical, Kind::Final)) != v,
    ensures row_free(plan, start, rows, skip, group_of(kind, v, vertical, level), k, 0, 16),
{
    let g = group_of(kind, v, vertical, level);
    assert forall|s: Request<usize>| #[trigger] work(plan, start, skip, s) implies {
        let key = walk_key(plan, rows, s);
        !(key.0 == g.0 && key.1 == g.1 && key.2 == g.2 && key.3 == k && 0 <= key.4 < 16)
    } by {
        let key = walk_key(plan, rows, s);
        if key.0 == g.0 && key.1 == g.1 && key.2 == g.2 && key.3 == k {
            row_members(plan, start, starts, rows, skip, s, node, k, kind, v, vertical, level);
        }
    }
}

}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Plan {
    /// Walk one row of a group: compute its slots in the group, in order.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(computed =>
        requires
            walk_ready(self, &start@, starts@, rows@, skip),
            walked(self, &start@, old(host), rows@, skip, ({
                let g = group_of(KIND, v as int, vertical, level@);
                (g.0, g.1, g.2, k@, 0)
            })),
            0 <= k@ < rows@.len(), rows@[k@] == node, KIND <= 3, v <= 15, 0 <= level@ <= self.max_depth + 1,
            group_depth(self, KIND, level@) == self.depth@[node as int] as int,
            enabled_row(self, &start@, node as int),
        ensures
            walked(self, &start@, final(host), rows@, skip, ({
                let g = group_of(KIND, v as int, vertical, level@);
                (g.0, g.1, g.2, k@ + 1, 0)
            })),
            computed <= 4,
    ))]
    #[cfg_attr(verus_keep_ghost, verifier::rlimit(40))]
    fn walk_row<H: OrderedStep, const KIND: u8>(&self, host: &mut H, node: usize, v: u8, vertical: bool, skip: bool,
        #[cfg(verus_keep_ghost)] start: Ghost<H>, #[cfg(verus_keep_ghost)] starts: Ghost<Seq<usize>>,
        #[cfg(verus_keep_ghost)] rows: Ghost<Seq<usize>>, #[cfg(verus_keep_ghost)] k: Ghost<int>,
        #[cfg(verus_keep_ghost)] level: Ghost<int>)
        -> usize
    {
        #[cfg(verus_keep_ghost)]
        let group = ghost_group(KIND, v, vertical, level);
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost g = group@; }
        #[cfg(verus_keep_ghost)]
        proof! { assert(node < self.shape@.len()); }
        let shift: u8 = if vertical { 4 } else { 0 };
        let byte = self.visit[node];
        if (byte >> shift) & 15 != v {
            #[cfg(verus_keep_ghost)]
            proof! {
                other_visit(self, &start@, starts@, rows@, skip, node, k@, KIND, v as int, vertical, level@);
                row_next(self, &start@, starts@, rows@, skip, host, g, k@, 0);
            }
            return 0;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(self.depth@[node as int] <= self.max_depth);
            assert(g.0 < 64 && g.1 < 0x40000 && 0 <= g.1 && g.2 <= 2);
        }
        if KIND == SHARE_GROUP {
            let share = sizing_requests::target(node, vertical, Kind::EvenShare);
            let selected = match self.share_axis(node) {
                Some(axis) => axis == vertical,
                None => false,
            };
            #[cfg(verus_keep_ghost)]
            proof! {
                free_range(self, &start@, starts@, rows@, skip, node, k@, KIND, v as int, vertical, level@, 0, 8);
            }
            if selected {
                let computed = self.walk_candidate(host, share, true, skip,
                    #[cfg(verus_keep_ghost)] start, #[cfg(verus_keep_ghost)] starts, #[cfg(verus_keep_ghost)] rows,
                    #[cfg(verus_keep_ghost)] group, #[cfg(verus_keep_ghost)] k, #[cfg(verus_keep_ghost)] ghost_int(0));
                #[cfg(verus_keep_ghost)]
                proof! {
                    free_range(self, &start@, starts@, rows@, skip, node, k@, KIND, v as int, vertical, level@, 9, 16);
                    row_next(self, &start@, starts@, rows@, skip, host, g, k@, 9);
                }
                return computed;
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|s: Request<usize>| #[trigger] work(self, &start@, skip, s) implies {
                    let key = walk_key(self, rows@, s);
                    !(key.0 == g.0 && key.1 == g.1 && key.2 == g.2 && key.3 == k@ && 0 <= key.4 < 16)
                } by {
                    let key = walk_key(self, rows@, s);
                    if key.0 == g.0 && key.1 == g.1 && key.2 == g.2 && key.3 == k@ {
                        row_members(self, &start@, starts@, rows@, skip, s, node, k@, KIND, v as int, vertical, level@);
                    }
                }
                row_next(self, &start@, starts@, rows@, skip, host, g, k@, 0);
            }
            return 0;
        }
        let shape = self.shape[node];
        let a: usize = if vertical { 1 } else { 0 };
        let mut computed = 0;
        // The declarations, in index order.
        let regular = sizing_requests::target(node, vertical, Kind::Regular);
        let minimum = sizing_requests::target(node, vertical, Kind::Min);
        let maximum = sizing_requests::target(node, vertical, Kind::Max);
        let c0 = code(shape, slot_index(a, Kind::Regular));
        let c1 = code(shape, slot_index(a, Kind::Min));
        let c2 = code(shape, slot_index(a, Kind::Max));
        #[cfg(verus_keep_ghost)]
        proof! {
            index_values(regular);
            index_values(minimum);
            index_values(maximum);
            free_range(self, &start@, starts@, rows@, skip, node, k@, KIND, v as int, vertical, level@, 0, a as int);
        }
        computed += self.walk_candidate(host, regular, declared(KIND, c0), skip,
            #[cfg(verus_keep_ghost)] start, #[cfg(verus_keep_ghost)] starts, #[cfg(verus_keep_ghost)] rows,
            #[cfg(verus_keep_ghost)] group, #[cfg(verus_keep_ghost)] k, #[cfg(verus_keep_ghost)] ghost_int(0));
        #[cfg(verus_keep_ghost)]
        proof! {
            free_range(self, &start@, starts@, rows@, skip, node, k@, KIND, v as int, vertical, level@, a + 1, 4 + a);
        }
        computed += self.walk_candidate(host, minimum, declared(KIND, c1), skip,
            #[cfg(verus_keep_ghost)] start, #[cfg(verus_keep_ghost)] starts, #[cfg(verus_keep_ghost)] rows,
            #[cfg(verus_keep_ghost)] group, #[cfg(verus_keep_ghost)] k, #[cfg(verus_keep_ghost)] ghost_int(a + 1));
        #[cfg(verus_keep_ghost)]
        proof! {
            free_range(self, &start@, starts@, rows@, skip, node, k@, KIND, v as int, vertical, level@, 5 + a, 6 + a);
        }
        computed += self.walk_candidate(host, maximum, declared(KIND, c2), skip,
            #[cfg(verus_keep_ghost)] start, #[cfg(verus_keep_ghost)] starts, #[cfg(verus_keep_ghost)] rows,
            #[cfg(verus_keep_ghost)] group, #[cfg(verus_keep_ghost)] k, #[cfg(verus_keep_ghost)] ghost_int(5 + a));
        if KIND == UP_GROUP {
            #[cfg(verus_keep_ghost)]
            proof! {
                free_range(self, &start@, starts@, rows@, skip, node, k@, KIND, v as int, vertical, level@, 7 + a, 16);
                row_next(self, &start@, starts@, rows@, skip, host, g, k@, 7 + a);
            }
            return computed;
        }
        let finished = sizing_requests::target(node, vertical, Kind::Final);
        let fc = code(shape, slot_index(a, Kind::Final));
        let selected = if KIND == FIRST_GROUP { fc != SHARED } else { fc == SHARED };
        #[cfg(verus_keep_ghost)]
        proof! {
            index_values(finished);
            free_range(self, &start@, starts@, rows@, skip, node, k@, KIND, v as int, vertical, level@, 7 + a, 10 + a);
        }
        computed += self.walk_candidate(host, finished, selected, skip,
            #[cfg(verus_keep_ghost)] start, #[cfg(verus_keep_ghost)] starts, #[cfg(verus_keep_ghost)] rows,
            #[cfg(verus_keep_ghost)] group, #[cfg(verus_keep_ghost)] k, #[cfg(verus_keep_ghost)] ghost_int(7 + a));
        #[cfg(verus_keep_ghost)]
        proof! {
            free_range(self, &start@, starts@, rows@, skip, node, k@, KIND, v as int, vertical, level@, 11 + a, 16);
            row_next(self, &start@, starts@, rows@, skip, host, g, k@, 11 + a);
        }
        computed
    }
}

/// A count of computed slots, which only reports and may wrap.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) fn add_count(a: usize, b: usize) -> usize {
    a.wrapping_add(b)
}

/// Whether a declaration with code `c` belongs to a group of kind `kind`.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(found =>
    requires c < 8,
    ensures found == declared_spec(kind, c),
    no_unwind
))]
pub(crate) fn declared(kind: u8, c: u32) -> bool {
    let mask: u32 = if kind == UP_GROUP {
        1 << CONSTANT | 1 << RATIO | 1 << INTRINSIC | 1 << INTRINSIC_OTHER
    } else if kind == FIRST_GROUP {
        1 << FRACTION | 1 << PARENT_FILL
    } else {
        1 << SHARE_FILL
    };
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(c < 8 ==> ((((1u32 << c) & 30u32) != 0) == (c == 1 || c == 2 || c == 3 || c == 4))) by (bit_vector);
        assert(c < 8 ==> ((((1u32 << c) & 96u32) != 0) == (c == 5 || c == 6))) by (bit_vector);
        assert(c < 8 ==> ((((1u32 << c) & 128u32) != 0) == (c == 7))) by (bit_vector);
        assert((1u32 << 1u32 | 1u32 << 2u32 | 1u32 << 3u32 | 1u32 << 4u32) == 30u32) by (bit_vector);
        assert((1u32 << 5u32 | 1u32 << 6u32) == 96u32) by (bit_vector);
        assert(1u32 << 7u32 == 128u32) by (bit_vector);
    }
    (1u32 << c) & mask != 0
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) open spec fn declared_spec(kind: u8, c: u32) -> bool {
    if kind == UP_GROUP {
        c == CONSTANT || c == RATIO || c == INTRINSIC || c == INTRINSIC_OTHER
    } else if kind == FIRST_GROUP {
        c == FRACTION || c == PARENT_FILL
    } else {
        c == SHARE_FILL
    }
}
}

#[cfg(verus_keep_ghost)]
verus! {
fn ghost_int(value: usize) -> (out: Ghost<int>)
    ensures out@ == value as int,
{
    Ghost(value as int)
}

fn ghost_group(kind: u8, v: u8, vertical: bool, level: Ghost<int>) -> (out: Ghost<(int, int, int)>)
    ensures out@ == group_of(kind, v as int, vertical, level@),
{
    Ghost(group_of(kind, v as int, vertical, level@))
}
}

#[cfg(verus_keep_ghost)]
verus! {
/// No slot the walk computes sits between `from` and `to`, given where each
/// live slot sits (`slot_key_facts`).
proof fn walk_gap<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool,
    host: &H, from: (int, int, int, int, int), to: (int, int, int, int, int))
    requires
        walk_ready(plan, start, starts, rows, skip),
        walked(plan, start, host, rows, skip, from), key_le(from, to),
        forall|s: Request<usize>| #[trigger] work(plan, start, skip, s) ==> ({
            let key = walk_key(plan, rows, s);
            let d = plan.depth@[s.node as int] as int;
            let nib = plan.spec_visit(s) as int;
            let ax: int = if s.vertical { 1 } else { 0 };
            (starts[d] <= key.3 < starts[d + 1] && 0 <= d <= plan.max_depth && 0 <= nib <= 15 && 0 <= key.4 < 16
                && ((key.0 == 4 * nib + 2 * ax && key.1 == plan.max_depth - d && key.2 == 0)
                    || (key.0 == 4 * nib + 2 * ax + 1 && key.1 == d && key.2 == 0)
                    || (key.0 == 4 * nib + 2 * ax + 1 && key.1 == d + 1 && key.2 == 1)
                    || (key.0 == 4 * nib + 2 * ax + 1 && key.1 == d && key.2 == 2)))
                ==> (key_lt(key, to) ==> key_lt(key, from))
        }),
    ensures walked(plan, start, host, rows, skip, to),
{
    assert forall|s: Request<usize>| work(plan, start, skip, s) && #[trigger] key_lt(walk_key(plan, rows, s), to)
        implies key_lt(walk_key(plan, rows, s), from) by {
        slot_key_facts(plan, start, starts, rows, s);
    }
    walk_jump(plan, start, rows, skip, host, from, to);
}

pub(crate) open spec fn first_start(plan: &Plan, starts: Seq<usize>, d: int) -> int {
    if d <= plan.max_depth { starts[d] as int } else { 0 }
}

proof fn gap_first_share<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool,
    host: &H, up: int, d: int, v: int, a: int)
    requires
        walk_ready(plan, start, starts, rows, skip), 0 <= d <= plan.max_depth + 1,
        0 <= v <= 15, 0 <= a <= 1, up == 4 * v + 2 * a,
        walked(plan, start, host, rows, skip, (up + 1, d, 0, if d <= plan.max_depth { starts[d + 1] as int } else { 0 }, 0)),
    ensures walked(plan, start, host, rows, skip, (up + 1, d, 1, if d >= 1 { starts[d - 1] as int } else { 0 }, 0)),
{
    if d <= plan.max_depth { bucket_bounds(plan, start, starts, rows, d); }
    if d >= 1 { bucket_bounds(plan, start, starts, rows, d - 1); }
    walk_gap(plan, start, starts, rows, skip, host,
        (up + 1, d, 0, if d <= plan.max_depth { starts[d + 1] as int } else { 0 }, 0),
        (up + 1, d, 1, if d >= 1 { starts[d - 1] as int } else { 0 }, 0));
}

proof fn gap_share_shared<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool,
    host: &H, up: int, d: int, v: int, a: int)
    requires
        walk_ready(plan, start, starts, rows, skip), 0 <= d <= plan.max_depth + 1,
        0 <= v <= 15, 0 <= a <= 1, up == 4 * v + 2 * a,
        walked(plan, start, host, rows, skip, (up + 1, d, 1, if d >= 1 { starts[d] as int } else { 0 }, 0)),
    ensures walked(plan, start, host, rows, skip, (up + 1, d, 2, first_start(plan, starts, d), 0)),
{
    if d <= plan.max_depth { bucket_bounds(plan, start, starts, rows, d); }
    if d >= 1 { bucket_bounds(plan, start, starts, rows, d - 1); }
    walk_gap(plan, start, starts, rows, skip, host,
        (up + 1, d, 1, if d >= 1 { starts[d] as int } else { 0 }, 0),
        (up + 1, d, 2, first_start(plan, starts, d), 0));
}

proof fn gap_shared_next<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool,
    host: &H, up: int, d: int, v: int, a: int)
    requires
        walk_ready(plan, start, starts, rows, skip), 0 <= d <= plan.max_depth + 1,
        0 <= v <= 15, 0 <= a <= 1, up == 4 * v + 2 * a,
        walked(plan, start, host, rows, skip, (up + 1, d, 2, if d <= plan.max_depth { starts[d + 1] as int } else { 0 }, 0)),
    ensures walked(plan, start, host, rows, skip, (up + 1, d + 1, 0, first_start(plan, starts, d + 1), 0)),
{
    if d <= plan.max_depth { bucket_bounds(plan, start, starts, rows, d); }
    if d + 1 <= plan.max_depth { bucket_bounds(plan, start, starts, rows, d + 1); }
    walk_gap(plan, start, starts, rows, skip, host,
        (up + 1, d, 2, if d <= plan.max_depth { starts[d + 1] as int } else { 0 }, 0),
        (up + 1, d + 1, 0, first_start(plan, starts, d + 1), 0));
}

proof fn gap_up<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool,
    host: &H, up: int, level: int, v: int, a: int)
    requires
        walk_ready(plan, start, starts, rows, skip), 0 <= level <= plan.max_depth,
        0 <= v <= 15, 0 <= a <= 1, up == 4 * v + 2 * a,
        walked(plan, start, host, rows, skip, (up, level, 0, starts[plan.max_depth - level + 1] as int, 0)),
    ensures walked(plan, start, host, rows, skip,
        (up, level + 1, 0, if level + 1 <= plan.max_depth { starts[plan.max_depth - (level + 1)] as int } else { 0 }, 0)),
{
    bucket_bounds(plan, start, starts, rows, plan.max_depth - level);
    if level + 1 <= plan.max_depth { bucket_bounds(plan, start, starts, rows, plan.max_depth - (level + 1)); }
    walk_gap(plan, start, starts, rows, skip, host,
        (up, level, 0, starts[plan.max_depth - level + 1] as int, 0),
        (up, level + 1, 0, if level + 1 <= plan.max_depth { starts[plan.max_depth - (level + 1)] as int } else { 0 }, 0));
}

proof fn gap_up_down<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool,
    host: &H, up: int, v: int, a: int)
    requires
        walk_ready(plan, start, starts, rows, skip),
        0 <= v <= 15, 0 <= a <= 1, up == 4 * v + 2 * a,
        walked(plan, start, host, rows, skip, (up, plan.max_depth + 1, 0, 0, 0)),
    ensures walked(plan, start, host, rows, skip, (up + 1, 0, 0, first_start(plan, starts, 0), 0)),
{
    bucket_bounds(plan, start, starts, rows, 0);
    walk_gap(plan, start, starts, rows, skip, host, (up, plan.max_depth + 1, 0, 0, 0), (up + 1, 0, 0, first_start(plan, starts, 0), 0));
}

proof fn gap_axis<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool,
    host: &H, pass: int, v: int, a: int)
    requires
        walk_ready(plan, start, starts, rows, skip),
        0 <= v <= 15, 0 <= a <= 1, pass == 4 * v + 2 * a + 1,
        walked(plan, start, host, rows, skip, (pass, plan.max_depth + 2, 0, 0, 0)),
    ensures walked(plan, start, host, rows, skip, (pass + 1, 0, 0, starts[plan.max_depth as int] as int, 0)),
{
    bucket_bounds(plan, start, starts, rows, plan.max_depth as int);
    walk_gap(plan, start, starts, rows, skip, host, (pass, plan.max_depth + 2, 0, 0, 0),
        (pass + 1, 0, 0, starts[plan.max_depth as int] as int, 0));
}

/// A level whose share-reader flag is clear holds no share reader.
proof fn skip_shared<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool,
    host: &H, flags: Seq<u8>, up: int, d: int, v: int, a: int)
    requires
        walk_ready(plan, start, starts, rows, skip), flags_ok(plan, start, flags), 0 <= d <= plan.max_depth,
        0 <= v <= 15, 0 <= a <= 1, up == 4 * v + 2 * a,
        flags[d] & flag_mask(true, a == 1) == 0,
        walked(plan, start, host, rows, skip, (up + 1, d, 2, starts[d] as int, 0)),
    ensures walked(plan, start, host, rows, skip, (up + 1, d, 2, starts[d + 1] as int, 0)),
{
    bucket_bounds(plan, start, starts, rows, d);
    assert forall|s: Request<usize>| work(plan, start, skip, s)
        && #[trigger] key_lt(walk_key(plan, rows, s), (up + 1, d, 2, starts[d + 1] as int, 0))
        implies key_lt(walk_key(plan, rows, s), (up + 1, d, 2, starts[d] as int, 0)) by {
        slot_key_facts(plan, start, starts, rows, s);
        let key = walk_key(plan, rows, s);
        if key.0 == up + 1 && key.1 == d && key.2 == 2 {
            index_values(s);
            assert(enabled_row(plan, start, s.node as int));
            assert(row_flags_ok(plan, s.node, flags[plan.depth@[s.node as int] as int]));
            assert(s.vertical == (a == 1));
            assert(reads_share_on(plan, s.node, s.vertical));
        }
    }
    walk_jump(plan, start, rows, skip, host, (up + 1, d, 2, starts[d] as int, 0), (up + 1, d, 2, starts[d + 1] as int, 0));
}

/// A level whose parents' share flag is clear holds no share.
proof fn skip_share<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool,
    host: &H, flags: Seq<u8>, up: int, d: int, v: int, a: int)
    requires
        walk_ready(plan, start, starts, rows, skip), flags_ok(plan, start, flags), 1 <= d <= plan.max_depth + 1,
        0 <= v <= 15, 0 <= a <= 1, up == 4 * v + 2 * a,
        flags[d - 1] & flag_mask(false, a == 1) == 0,
        walked(plan, start, host, rows, skip, (up + 1, d, 1, starts[d - 1] as int, 0)),
    ensures walked(plan, start, host, rows, skip, (up + 1, d, 1, starts[d] as int, 0)),
{
    bucket_bounds(plan, start, starts, rows, d - 1);
    assert forall|s: Request<usize>| work(plan, start, skip, s)
        && #[trigger] key_lt(walk_key(plan, rows, s), (up + 1, d, 1, starts[d] as int, 0))
        implies key_lt(walk_key(plan, rows, s), (up + 1, d, 1, starts[d - 1] as int, 0)) by {
        slot_key_facts(plan, start, starts, rows, s);
        let key = walk_key(plan, rows, s);
        if key.0 == up + 1 && key.1 == d && key.2 == 1 {
            index_values(s);
            assert(enabled_row(plan, start, s.node as int));
            assert(row_flags_ok(plan, s.node, flags[plan.depth@[s.node as int] as int]));
            assert(s.vertical == (a == 1));
            assert(plan.spec_share_axis(s.node) == Some(s.vertical));
        }
    }
    walk_jump(plan, start, rows, skip, host, (up + 1, d, 1, starts[d - 1] as int, 0), (up + 1, d, 1, starts[d] as int, 0));
}

proof fn ready_wf<H: OrderedStep>(plan: &Plan, start: &H, starts: Seq<usize>, rows: Seq<usize>, skip: bool)
    requires walk_ready(plan, start, starts, rows, skip),
    ensures plan.wf(), bucketed(plan, start, starts, rows),
{
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Plan {
    /// Walk the rows of bucket `depth` through one group.
    #[cfg_attr(verus_keep_ghost, verus_spec(computed =>
        requires
            walk_ready(self, &start@, starts@, rows@, skip),
            depth <= self.max_depth, KIND <= 3, v <= 15, level <= self.max_depth + 1,
            group_depth(self, KIND, level as int) == depth as int,
            walked(self, &start@, old(host), rows@, skip, ({
                let g = group_of(KIND, v as int, vertical, level as int);
                (g.0, g.1, g.2, starts@[depth as int] as int, 0)
            })),
        ensures
            walked(self, &start@, final(host), rows@, skip, ({
                let g = group_of(KIND, v as int, vertical, level as int);
                (g.0, g.1, g.2, starts@[depth + 1] as int, 0)
            })),
    ))]
    #[inline]
    #[cfg_attr(not(verus_keep_ghost), allow(unused_variables))]
    fn walk_group<H: OrderedStep, const KIND: u8>(&self, host: &mut H, starts: &Vec<usize>, rows: &Vec<usize>, v: u8,
        vertical: bool, level: u32, depth: usize, skip: bool, #[cfg(verus_keep_ghost)] start: Ghost<H>) -> usize
    {
        #[cfg(verus_keep_ghost)]
        proof! { bucket_bounds(self, &start@, starts@, rows@, depth as int); }
        let mut k = starts[depth];
        let end = starts[depth + 1];
        let mut computed: usize = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                walk_ready(self, &start@, starts@, rows@, skip),
                depth <= self.max_depth, KIND <= 3, v <= 15, level <= self.max_depth + 1,
                group_depth(self, KIND, level as int) == depth as int,
                starts@[depth as int] <= k <= end, end == starts@[depth + 1], end <= rows@.len(),
                forall|j: int| starts@[depth as int] <= j < end ==> enabled_row(self, &start@, #[trigger] rows@[j] as int)
                    && self.depth@[rows@[j] as int] as int == depth,
                walked(self, &start@, host, rows@, skip, ({
                    let g = group_of(KIND, v as int, vertical, level as int);
                    (g.0, g.1, g.2, k as int, 0)
                })),
            decreases end - k,
        ))]
        while k < end {
            let node = rows[k];
            let ran = self.walk_row::<H, KIND>(host, node, v, vertical, skip,
                #[cfg(verus_keep_ghost)] start, #[cfg(verus_keep_ghost)] ghost_seq(starts),
                #[cfg(verus_keep_ghost)] ghost_seq(rows), #[cfg(verus_keep_ghost)] ghost_int(k),
                #[cfg(verus_keep_ghost)] ghost_int(level as usize));
            computed = add_count(computed, ran);
            k += 1;
        }
        computed
    }

    /// Walk visit `v` of one axis: its content sizes up, then down level by
    /// level.
    #[cfg_attr(verus_keep_ghost, verus_spec(computed =>
        requires
            walk_ready(self, &start@, starts@, rows@, skip), v <= 15, flags_ok(self, &start@, flags@),
            walked(self, &start@, old(host), rows@, skip, ({
                let up = 4 * v + if vertical { 2int } else { 0int };
                (up, 0, 0, starts@[self.max_depth as int] as int, 0)
            })),
        ensures
            walked(self, &start@, final(host), rows@, skip, ({
                let up = 4 * v + if vertical { 2int } else { 0int };
                (up + 1, self.max_depth + 2, 0, 0, 0)
            })),
    ))]
    fn walk_axis<H: OrderedStep>(&self, host: &mut H, starts: &Vec<usize>, rows: &Vec<usize>, flags: &Vec<u8>, v: u8,
        vertical: bool, skip: bool, #[cfg(verus_keep_ghost)] start: Ghost<H>) -> usize
    {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost up = 4 * v + if vertical { 2int } else { 0int }; }
        #[cfg(verus_keep_ghost)]
        proof! { ready_wf(self, &start@, starts@, rows@, skip); bucket_bounds(self, &start@, starts@, rows@, 0); }
        let max = self.max_depth;
        let mut computed: usize = 0;
        let mut level: u32 = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                walk_ready(self, &start@, starts@, rows@, skip), v <= 15, max == self.max_depth, level <= max + 1,
                up == 4 * v + if vertical { 2int } else { 0int },
                walked(self, &start@, host, rows@, skip,
                    (up, level as int, 0, if level <= max { starts@[max - level] as int } else { 0 }, 0)),
            decreases max + 1 - level,
        ))]
        while level <= max {
            let depth = (max - level) as usize;
            let ran = self.walk_group::<H, UP_GROUP>(host, starts, rows, v, vertical, level, depth, skip,
                #[cfg(verus_keep_ghost)] start);
            computed = add_count(computed, ran);
            #[cfg(verus_keep_ghost)]
            proof! { gap_up(self, &start@, starts@, rows@, skip, host, up, level as int, v as int, if vertical { 1 } else { 0 }); }
            level += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! { gap_up_down(self, &start@, starts@, rows@, skip, host, up, v as int, if vertical { 1 } else { 0 }); }
        let mut d: u32 = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                walk_ready(self, &start@, starts@, rows@, skip), v <= 15, max == self.max_depth, d <= max + 2,
                flags_ok(self, &start@, flags@),
                up == 4 * v + if vertical { 2int } else { 0int },
                walked(self, &start@, host, rows@, skip, (up + 1, d as int, 0, first_start(self, starts@, d as int), 0)),
            decreases max + 2 - d,
        ))]
        while d <= max + 1 {
            let ran = self.walk_level(host, starts, rows, flags, v, vertical, d, skip, #[cfg(verus_keep_ghost)] start);
            computed = add_count(computed, ran);
            d += 1;
        }
        computed
    }

    /// Walk level `d` of a down pass: its first scan, its parents' shares,
    /// and its share readers.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(computed =>
        requires
            walk_ready(self, &start@, starts@, rows@, skip), v <= 15, d <= self.max_depth + 1,
            flags_ok(self, &start@, flags@),
            walked(self, &start@, old(host), rows@, skip, ({
                let up = 4 * v + if vertical { 2int } else { 0int };
                (up + 1, d as int, 0, first_start(self, starts@, d as int), 0)
            })),
        ensures
            walked(self, &start@, final(host), rows@, skip, ({
                let up = 4 * v + if vertical { 2int } else { 0int };
                (up + 1, d + 1, 0, first_start(self, starts@, d + 1), 0)
            })),
    ))]
    fn walk_level<H: OrderedStep>(&self, host: &mut H, starts: &Vec<usize>, rows: &Vec<usize>, flags: &Vec<u8>, v: u8,
        vertical: bool, d: u32, skip: bool, #[cfg(verus_keep_ghost)] start: Ghost<H>) -> usize
    {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost up = 4 * v + if vertical { 2int } else { 0int }; }
        #[cfg(verus_keep_ghost)]
        proof! { ready_wf(self, &start@, starts@, rows@, skip); }
        let max = self.max_depth;
        let depth = d as usize;
        let mut computed: usize = 0;
        if d <= max {
            computed = self.walk_group::<H, FIRST_GROUP>(host, starts, rows, v, vertical, d, depth, skip,
                #[cfg(verus_keep_ghost)] start);
        }
        #[cfg(verus_keep_ghost)]
        proof! { gap_first_share(self, &start@, starts@, rows@, skip, host, up, d as int, v as int, if vertical { 1 } else { 0 }); }
        if d >= 1 {
            let share = if vertical { 8u8 } else { 4u8 };
            if flags[depth - 1] & share != 0 {
                let ran = self.walk_group::<H, SHARE_GROUP>(host, starts, rows, v, vertical, d, depth - 1, skip,
                    #[cfg(verus_keep_ghost)] start);
                computed = add_count(computed, ran);
            } else {
                #[cfg(verus_keep_ghost)]
                proof! {
                    skip_share(self, &start@, starts@, rows@, skip, host, flags@, up, d as int, v as int,
                        if vertical { 1 } else { 0 });
                }
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! { gap_share_shared(self, &start@, starts@, rows@, skip, host, up, d as int, v as int, if vertical { 1 } else { 0 }); }
        if d <= max {
            let reading = if vertical { 2u8 } else { 1u8 };
            if flags[depth] & reading != 0 {
                let ran = self.walk_group::<H, SHARED_GROUP>(host, starts, rows, v, vertical, d, depth, skip,
                    #[cfg(verus_keep_ghost)] start);
                computed = add_count(computed, ran);
            } else {
                #[cfg(verus_keep_ghost)]
                proof! {
                    skip_shared(self, &start@, starts@, rows@, skip, host, flags@, up, d as int, v as int,
                        if vertical { 1 } else { 0 });
                }
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! { gap_shared_next(self, &start@, starts@, rows@, skip, host, up, d as int, v as int, if vertical { 1 } else { 0 }); }
        computed
    }

    /// The largest visit of any enabled row.
    #[cfg_attr(verus_keep_ghost, verus_spec(top =>
        requires self.wf(),
        ensures top <= 15,
            forall|n: int| #[trigger] enabled_row(self, source, n)
                ==> (self.visit@[n] >> 0u8) & 15u8 <= top && (self.visit@[n] >> 4u8) & 15u8 <= top,
        no_unwind
    ))]
    fn max_visit<S: CaptureSource>(&self, source: &S) -> u8 {
        let mut top: u8 = 0;
        let mut node = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                self.wf(), node <= self.shape@.len(), top <= 15,
                forall|n: int| 0 <= n < node && #[trigger] enabled_row(self, source, n)
                    ==> (self.visit@[n] >> 0u8) & 15u8 <= top && (self.visit@[n] >> 4u8) & 15u8 <= top,
            decreases self.shape@.len() - node,
        ))]
        while node < self.shape.len() {
            if !source.is_disabled(node) {
                let byte = self.visit[node];
                let x = byte & 15;
                let y = (byte >> 4) & 15;
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(byte & 15u8 <= 15u8 && (byte >> 4u8) & 15u8 <= 15u8 && byte >> 0u8 == byte) by (bit_vector);
                }
                if x > top { top = x; }
                if y > top { top = y; }
            }
            node += 1;
        }
        top
    }

    /// Evaluate every live slot of the enabled rows once, in the static visit
    /// sequence, from rows bucketed by depth. A rebuilt frame keeps the
    /// prepared slots (`skip`). Returns the number of slots computed.
    #[cfg_attr(verus_keep_ghost, verus_spec(computed =>
        requires walk_ready(self, old(host), starts@, rows@, skip), flags_ok(self, old(host), flags@),
        ensures
            final(host).topology() == old(host).topology(),
            forall|n: usize| #[trigger] final(host).disabled(n) == old(host).disabled(n),
            final(host).finish() == old(host).finish(),
            forall|s: Request<usize>| self.live(s) && !final(host).disabled(s.node)
                ==> #[trigger] consistent(final(host), s),
    ))]
    pub(crate) fn walk<H: OrderedStep>(&self, host: &mut H, starts: &Vec<usize>, rows: &Vec<usize>, flags: &Vec<u8>,
        skip: bool) -> usize {
        #[cfg(verus_keep_ghost)]
        let start = ghost_host(host);
        #[cfg(verus_keep_ghost)]
        proof! {
            ready_wf(self, &start@, starts@, rows@, skip);
            bucket_bounds(self, &start@, starts@, rows@, self.max_depth as int);
            walk_begin(self, &start@, starts@, rows@, skip);
            walk_gap(self, &start@, starts@, rows@, skip, host, (0, 0, 0, 0, 0),
                (0, 0, 0, starts@[self.max_depth as int] as int, 0));
        }
        let top = self.max_visit(host);
        let mut computed: usize = 0;
        let mut v: u8 = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                walk_ready(self, &start@, starts@, rows@, skip), v <= top + 1, top <= 15,
                flags_ok(self, &start@, flags@),
                forall|n: int| #[trigger] enabled_row(self, &start@, n)
                    ==> (self.visit@[n] >> 0u8) & 15u8 <= top && (self.visit@[n] >> 4u8) & 15u8 <= top,
                walked(self, &start@, host, rows@, skip, (4 * v, 0, 0, starts@[self.max_depth as int] as int, 0)),
            decreases top + 1 - v,
        ))]
        while v <= top {
            let ran = self.walk_axis(host, starts, rows, flags, v, false, skip, #[cfg(verus_keep_ghost)] start);
            computed = add_count(computed, ran);
            #[cfg(verus_keep_ghost)]
            proof! { gap_axis(self, &start@, starts@, rows@, skip, host, 4 * v + 1, v as int, 0); }
            let ran = self.walk_axis(host, starts, rows, flags, v, true, skip, #[cfg(verus_keep_ghost)] start);
            computed = add_count(computed, ran);
            #[cfg(verus_keep_ghost)]
            proof! { gap_axis(self, &start@, starts@, rows@, skip, host, 4 * v + 3, v as int, 1); }
            v += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|s: Request<usize>| work(self, &start@, skip, s)
                implies #[trigger] key_lt(walk_key(self, rows@, s), (4 * v, 0, 0, starts@[self.max_depth as int] as int, 0)) by {
                slot_key_facts(self, &start@, starts@, rows@, s);
                assert(enabled_row(self, &start@, s.node as int));
            }
            walk_end(self, &start@, starts@, rows@, skip, host, (4 * v, 0, 0, starts@[self.max_depth as int] as int, 0));
        }
        computed
    }
}

#[cfg(verus_keep_ghost)]
verus! {
fn ghost_seq(items: &Vec<usize>) -> (out: Ghost<Seq<usize>>)
    ensures out@ == items@,
{
    Ghost(items@)
}

fn ghost_host<H: OrderedStep>(host: &H) -> (start: Ghost<H>)
    ensures start@ == *host,
{
    Ghost(*host)
}
}

#[cfg(verus_keep_ghost)]
verus! {
/// Row `node` has a slot that reads a share on this axis: a share Fill or
/// a Final that reads one.
pub(crate) open spec fn reads_share_on(plan: &Plan, node: usize, vertical: bool) -> bool {
    let shape = plan.shape@[node as int];
    let a: usize = if vertical { 1 } else { 0 };
    ||| code(shape, slot_index(a, Kind::Final)) == SHARED
    ||| code(shape, slot_index(a, Kind::Regular)) == SHARE_FILL
    ||| code(shape, slot_index(a, Kind::Min)) == SHARE_FILL
    ||| code(shape, slot_index(a, Kind::Max)) == SHARE_FILL
}

/// The flag mask for share readers (`reading`) or live shares on an axis.
pub(crate) open spec fn flag_mask(reading: bool, vertical: bool) -> u8 {
    if reading { if vertical { 2u8 } else { 1u8 } } else { if vertical { 8u8 } else { 4u8 } }
}

/// What a row contributes to its depth's flags.
pub(crate) open spec fn row_flags_ok(plan: &Plan, node: usize, word: u8) -> bool {
    &&& reads_share_on(plan, node, false) ==> word & 1u8 != 0
    &&& reads_share_on(plan, node, true) ==> word & 2u8 != 0
    &&& plan.spec_share_axis(node) == Some(false) ==> word & 4u8 != 0
    &&& plan.spec_share_axis(node) == Some(true) ==> word & 8u8 != 0
}

/// Per depth: a flag for share readers and one for live shares on each
/// axis, set if a row at that depth has them.
pub(crate) open spec fn flags_ok<S: CaptureSource>(plan: &Plan, source: &S, flags: Seq<u8>) -> bool {
    &&& flags.len() == plan.max_depth + 1
    &&& forall|n: int| #[trigger] enabled_row(plan, source, n) ==> row_flags_ok(plan, n as usize, flags[plan.depth@[n] as int])
}

proof fn or_keeps(w: u8, bits: u8)
    ensures
        w & 1u8 != 0 || bits & 1u8 != 0 ==> (w | bits) & 1u8 != 0,
        w & 2u8 != 0 || bits & 2u8 != 0 ==> (w | bits) & 2u8 != 0,
        w & 4u8 != 0 || bits & 4u8 != 0 ==> (w | bits) & 4u8 != 0,
        w & 8u8 != 0 || bits & 8u8 != 0 ==> (w | bits) & 8u8 != 0,
{
    assert(w & 1u8 != 0 || bits & 1u8 != 0 ==> (w | bits) & 1u8 != 0) by (bit_vector);
    assert(w & 2u8 != 0 || bits & 2u8 != 0 ==> (w | bits) & 2u8 != 0) by (bit_vector);
    assert(w & 4u8 != 0 || bits & 4u8 != 0 ==> (w | bits) & 4u8 != 0) by (bit_vector);
    assert(w & 8u8 != 0 || bits & 8u8 != 0 ==> (w | bits) & 8u8 != 0) by (bit_vector);
}

proof fn row_bits(r0: bool, r1: bool, s0: bool, s1: bool)
    ensures ({
        let bits = ((if r0 { 1u8 } else { 0u8 }) | (if r1 { 2u8 } else { 0u8 }))
            | ((if s0 { 4u8 } else { 0u8 }) | (if s1 { 8u8 } else { 0u8 }));
        &&& r0 ==> bits & 1u8 != 0
        &&& r1 ==> bits & 2u8 != 0
        &&& s0 ==> bits & 4u8 != 0
        &&& s1 ==> bits & 8u8 != 0
    }),
{
    let a = if r0 { 1u8 } else { 0u8 };
    let b = if r1 { 2u8 } else { 0u8 };
    let c = if s0 { 4u8 } else { 0u8 };
    let e = if s1 { 8u8 } else { 0u8 };
    assert((a == 1u8 || a == 0u8) && (b == 2u8 || b == 0u8) && (c == 4u8 || c == 0u8) && (e == 8u8 || e == 0u8) ==> {
        &&& a == 1u8 ==> ((a | b) | (c | e)) & 1u8 != 0
        &&& b == 2u8 ==> ((a | b) | (c | e)) & 2u8 != 0
        &&& c == 4u8 ==> ((a | b) | (c | e)) & 4u8 != 0
        &&& e == 8u8 ==> ((a | b) | (c | e)) & 8u8 != 0
    }) by (bit_vector);
}
}


#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Plan {
    /// Append the live slots of `node`: both Finals, each present
    /// declaration, and the live share.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires self.wf(), node < self.shape@.len(),
        ensures
            final(out)@.len() >= old(out)@.len(),
            final(out)@.subrange(0, old(out)@.len() as int) == old(out)@,
            forall|k: int| old(out)@.len() <= k < final(out)@.len()
                ==> self.live(#[trigger] final(out)@[k]) && final(out)@[k].node == node,
            forall|slot: Request<usize>| slot.node == node && #[trigger] self.live(slot) ==> final(out)@.contains(slot),
        no_unwind
    ))]
    pub(crate) fn push_live<M: VecMemory>(&self, node: usize, out: &mut Vec<Request<usize>>) {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost start = out@; }
        let shape = self.shape[node];
        let mut index = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                self.wf(), node < self.shape@.len(), shape == self.shape@[node as int], index <= 10,
                out@.len() >= start.len(), out@.subrange(0, start.len() as int) == start,
                forall|k: int| start.len() <= k < out@.len() ==> self.live(#[trigger] out@[k]) && out@[k].node == node,
                forall|slot: Request<usize>| slot.node == node && index_of(slot) < index && #[trigger] self.live(slot)
                    ==> out@.contains(slot),
            decreases 10 - index,
        ))]
        while index < 10 {
            // Finals are always live, a declaration when present, the share
            // when a child reads it.
            let live = if index == 2 || index == 3 {
                true
            } else if index < 8 {
                code(shape, index) != ABSENT
            } else {
                index == SHARE_INDEX && code(shape, SHARE_INDEX) == LIVE
            };
            if live {
                if let Some(slot) = self.slot(node, index) {
                    #[cfg(verus_keep_ghost)]
                    proof_decl! { let ghost before = out@; }
                    M::append(out, slot);
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        slot_at_index(node, index, self.spec_share_axis(node));
                        index_values(slot);
                        assert(self.live(slot));
                        assert(out@[before.len() as int] == slot);
                        assert(out@.subrange(0, start.len() as int) =~= start) by {
                            assert forall|k: int| 0 <= k < start.len() implies out@[k] == start[k] by {
                                assert(before.subrange(0, start.len() as int)[k] == start[k]);
                            }
                        }
                        assert forall|k: int| start.len() <= k < out@.len() implies self.live(#[trigger] out@[k]) && out@[k].node == node by {
                            if k < before.len() { assert(out@[k] == before[k]); }
                        }
                        assert forall|s: Request<usize>| s.node == node && index_of(s) < index + 1 && #[trigger] self.live(s)
                            implies out@.contains(s) by {
                            if index_of(s) < index {
                                let k = choose|k: int| 0 <= k < before.len() && before[k] == s;
                                assert(out@[k] == s);
                            } else {
                                index_values(s);
                                index_round_trip(s, self.spec_share_axis(node));
                            }
                        }
                    }
                }
            } else {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert forall|s: Request<usize>| s.node == node && index_of(s) < index + 1 && #[trigger] self.live(s)
                        implies out@.contains(s) by {
                        if index_of(s) == index { index_values(s); }
                    }
                }
            }
            index += 1;
        }
    }
}

/// Certify the whole frame: settle the visits of every live slot of every
/// enabled row. Returns the number of those slots and of those not yet
/// solved, or `None` if the frame has no static visit sequence.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(counts =>
    requires
        old(plan).wf(),
        forall|slot: Request<usize>| sizing_requests::ordered_children(source.topology(), slot),
        tree_links(source.topology()),
    ensures
        final(plan).wf(), final(plan).same_frame(old(plan)),
        counts is Some ==> final(plan).certified(source),
))]
pub(crate) fn settle_all<S: CaptureSource, M: VecMemory>(plan: &mut Plan, source: &S) -> Option<(usize, usize)> {
    let mut work: Vec<Request<usize>> = M::empty();
    let mut node = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            plan.wf(), node <= plan.shape@.len(), *plan == *old(plan),
            forall|k: int| 0 <= k < work@.len() ==> plan.live(#[trigger] work@[k]) && !source.disabled(work@[k].node),
            forall|slot: Request<usize>| (slot.node as int) < node && #[trigger] plan.live(slot) && !source.disabled(slot.node)
                ==> work@.contains(slot),
        decreases plan.shape@.len() - node,
    ))]
    while node < plan.shape.len() {
        if !source.is_disabled(node) {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = work@; }
            plan.push_live::<M>(node, &mut work);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|k: int| 0 <= k < work@.len() implies plan.live(#[trigger] work@[k]) && !source.disabled(work@[k].node) by {
                    if k < before.len() { assert(work@.subrange(0, before.len() as int)[k] == before[k]); }
                }
                assert forall|slot: Request<usize>| (slot.node as int) < node + 1 && #[trigger] plan.live(slot) && !source.disabled(slot.node)
                    implies work@.contains(slot) by {
                    if (slot.node as int) < node {
                        let k = choose|k: int| 0 <= k < before.len() && before[k] == slot;
                        assert(work@.subrange(0, before.len() as int)[k] == before[k]);
                    }
                }
            }
        }
        node += 1;
    }
    let slots = work.len();
    let mut fresh = 0;
    let mut k = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant k <= work@.len(), fresh <= k,
        decreases work@.len() - k,
    ))]
    while k < work.len() {
        if !source.is_solved(work[k]) {
            fresh += 1;
        }
        k += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|slot: Request<usize>| plan.live(slot) && !source.disabled(slot.node) && !work@.contains(slot)
            implies #[trigger] plan.checked(source, slot) by {
            assert(slot.node < plan.shape@.len());
        }
    }
    if settle::<S, M>(plan, source, &mut work) { Some((slots, fresh)) } else { None }
}
