//! The owned node record and its exact sizing and placement projections.
#![allow(unexpected_cfgs)]

use crate::params_table::ParamsId;
#[cfg(not(verus_keep_ghost))]
use super::structural_guard::{HandleLookup, is_disabled, with_disabled};
#[cfg(verus_keep_ghost)]
use crate::{owned_guard::{HandleLookup, is_disabled, with_disabled}, prepare_frame::Order};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(not(verus_keep_ghost), derive(Debug, Clone))]
#[repr(C, align(32))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct Node<I, C> {
    // Two records fill a 64-byte cache line (`LayoutNode`'s size check).
    // The links come first: traversal reads them most. Sizing words live in
    // the batch scheduler's own records, rectangles in the tree's `rects`
    // column, and user payloads in the context arena, so none of them can
    // change this record's stride.

    // Links, as arena keys (`None` costs nothing: keys are never zero).
    pub(crate) parent: Option<I>,
    pub(crate) first_child: Option<I>,
    pub(crate) next_sibling: Option<I>,
    /// The previous sibling; for a first child, its parent's last child
    /// (Blink's encoding: a first child has no previous sibling, and the
    /// parent then needs no last-child link). `LinkStore::read_links`
    /// reports the logical links.
    pub(crate) prev_sibling: Option<I>,

    // What the node is.
    /// Its params, interned in the tree's table.
    pub(crate) params: ParamsId,
    /// Its context's key in the context arena.
    pub(crate) context: Option<C>,
    /// Its incarnation (low 62 bits), whether it is disabled (the interned
    /// params' `disabled`, kept here for rectangle lookups), and whether its
    /// rectangle in the `rects` column is published
    /// (`structural_guard::{DISABLED, RECT_PUBLISHED}`).
    pub(crate) identity: u64,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(super) struct Fields<'a, I> {
    pub parent: Option<I>,
    pub first: Option<I>,
    pub next: Option<I>,
    pub params: ParamsId,
    pub _record: core::marker::PhantomData<&'a ()>,
}

#[cfg(verus_keep_ghost)]
verus! {
pub(super) open spec fn matches_fields<I,C>(fields: Fields<'_, I>, record: &Node<I,C>) -> bool {
    &&& fields.parent == record.parent
    &&& fields.first == record.first_child
    &&& fields.next == record.next_sibling
    &&& fields.params == record.params
}

/// The arena determines liveness and link values. A preorder witness supplies
/// only the interval and depth ranks used to bound iteration.
pub(super) open spec fn order<I,C>(
    records: Map<I, Node<I,C>>, interval: spec_fn(I) -> (nat, nat), depth: spec_fn(I) -> nat,
) -> Order<I> {
    Order {
        live: |key: I| records.contains_key(key),
        interval, depth,
        parent: |key: I| if records.contains_key(key) { records[key].parent } else { None },
        first: |key: I| if records.contains_key(key) { records[key].first_child } else { None },
        sibling: |key: I| if records.contains_key(key) { records[key].next_sibling } else { None },
    }
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<I: Copy, C> Node<I, C> {
    /// Whether the node is disabled (its identity word's bit).
    #[inline(always)]
    pub(crate) fn disabled(&self) -> bool {
        is_disabled(self.identity)
    }

    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(node =>
        ensures node == (Node {
            next_sibling: None, first_child: None, parent: None,
            params,
            prev_sibling: None, context: None,
            identity: with_disabled(identity, disabled),
        }),
        no_unwind
    ))]
    pub(super) fn initialized(params: ParamsId, disabled: bool, identity: u64) -> Self {
        let identity = with_disabled(identity, disabled);
        Self {
            next_sibling: None, first_child: None, parent: None,
            params,
            prev_sibling: None, context: None, identity,
        }
    }

    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(fields => ensures matches_fields(fields, self), no_unwind))]
    fn fields(&self) -> Fields<'_, I> {
        Fields { parent: self.parent, first: self.first_child, next: self.next_sibling,
            params: self.params, _record: core::marker::PhantomData }
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result.is_some() == arena.records().contains_key(key),
        result.is_some() ==> matches_fields(result.unwrap(), &arena.records()[key]),
    no_unwind
))]
pub(super) fn lookup<'a, S, I: Copy + 'a, C: 'a>(arena: &'a S, key: I) -> Option<Fields<'a, I>>
    where S: HandleLookup<Key = I, Record = Node<I, C>>,
{
    match arena.read_record(key) {
        Some(record) => Some(record.fields()),
        None => None,
    }
}
