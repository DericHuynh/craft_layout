//! Remember custom content measurements per node.
//!
//! A content callback must give the same result bits for the same node, input
//! and content, so a remembered result can stand in for a call. Each live node
//! keeps its most recent results by exact input bits. Content edits forget the
//! node's results, and `LayoutTree::invalidate` forgets every result.
//!
//! Verified with Verus (`proofs/robust_order.rs`): the key is the verified
//! bit-exact [`Request`], and a lookup returns a remembered result for exactly
//! the requested bits. If every remembered result is the node's measurement of
//! its request, a lookup returns the node's measurement, and remembering a
//! measurement keeps that true.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::Lu;
use crate::measurement::{Request, SizeBits};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
#[cfg(not(verus_keep_ghost))]
use crate::{ContentMeasureInput, Xy};

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const ENTRIES: usize = 4;

/// A remembered result.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub request: Request,
    pub size: SizeBits,
}

/// A node's remembered results, most recent first.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug)]
pub struct Entries {
    pub entries: [Option<Entry>; ENTRIES],
}

#[cfg(verus_keep_ghost)]
verus! {
impl Entries {
    /// Every remembered result is `measure` of its request.
    pub open spec fn holds(&self, measure: spec_fn(Request) -> SizeBits) -> bool {
        forall|i: int| 0 <= i < ENTRIES && (#[trigger] self.entries@[i]) is Some
            ==> self.entries@[i]->Some_0.size == measure(self.entries@[i]->Some_0.request)
    }

    /// Whether a result for exactly `request` is remembered.
    pub open spec fn remembers(&self, request: Request) -> bool {
        exists|i: int| 0 <= i < ENTRIES && (#[trigger] self.entries@[i]) is Some
            && self.entries@[i]->Some_0.request == request
    }
}

/// A lookup under `holds` returns the measurement.
pub proof fn found_is_measured(entries: Entries, measure: spec_fn(Request) -> SizeBits, request: Request, size: SizeBits)
    requires
        entries.holds(measure),
        exists|i: int| 0 <= i < ENTRIES && #[trigger] entries.entries@[i] == Some(Entry { request, size }),
    ensures size == measure(request),
{
    let i = choose|i: int| 0 <= i < ENTRIES && #[trigger] entries.entries@[i] == Some(Entry { request, size });
    assert(entries.entries@[i] is Some);
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Entries {
    /// No remembered results.
    #[cfg_attr(verus_keep_ghost, verus_spec(entries =>
        ensures forall|measure: spec_fn(Request) -> SizeBits| entries.holds(measure),
            forall|request: Request| !entries.remembers(request),
    ))]
    pub(crate) fn new() -> Self {
        Self { entries: [None; ENTRIES] }
    }

    /// The remembered result for exactly `request`, if any.
    #[cfg_attr(verus_keep_ghost, verus_spec(found =>
        ensures
            match found {
                Some(size) => exists|i: int| 0 <= i < ENTRIES && #[trigger] self.entries@[i] == Some(Entry { request, size }),
                None => !self.remembers(request),
            },
    ))]
    pub(crate) fn lookup(&self, request: Request) -> Option<SizeBits> {
        let mut index = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                index <= ENTRIES,
                forall|i: int| 0 <= i < index ==> !((#[trigger] self.entries@[i]) is Some
                    && self.entries@[i]->Some_0.request == request),
            decreases ENTRIES - index,
        ))]
        while index < ENTRIES {
            if let Some(entry) = self.entries[index] {
                if entry.request.same_input(&request) {
                    #[cfg(verus_keep_ghost)]
                    proof! { assert(self.entries@[index as int] == Some(Entry { request, size: entry.size })); }
                    return Some(entry.size);
                }
            }
            index += 1;
        }
        None
    }

    /// Remember `size` for `request` as the most recent result, forgetting the
    /// oldest.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures
            final(self).entries@[0] == Some(Entry { request, size }),
            forall|i: int| 1 <= i < ENTRIES ==> #[trigger] final(self).entries@[i] == old(self).entries@[i - 1],
            forall|measure: spec_fn(Request) -> SizeBits|
                old(self).holds(measure) && size == measure(request) ==> #[trigger] final(self).holds(measure),
            final(self).remembers(request),
    ))]
    pub(crate) fn insert(&mut self, request: Request, size: SizeBits) {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = self.entries@; }
        let mut index = ENTRIES - 1;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                index < ENTRIES,
                forall|i: int| index < i < ENTRIES ==> #[trigger] self.entries@[i] == before[i - 1],
                forall|i: int| 0 <= i <= index ==> #[trigger] self.entries@[i] == before[i],
            decreases index,
        ))]
        while index > 0 {
            let previous = self.entries[index - 1];
            self.entries[index] = previous;
            index -= 1;
        }
        self.entries[0] = Some(Entry { request, size });
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(self.entries@[0] is Some && self.entries@[0]->Some_0.request == request);
            assert forall|measure: spec_fn(Request) -> SizeBits|
                old(self).holds(measure) && size == measure(request) implies #[trigger] self.holds(measure) by {
                assert forall|i: int| 0 <= i < ENTRIES && (#[trigger] self.entries@[i]) is Some implies
                    self.entries@[i]->Some_0.size == measure(self.entries@[i]->Some_0.request) by {
                    if i > 0 { assert(self.entries@[i] == old(self).entries@[i - 1]); }
                }
            }
        }
    }
}

#[cfg(not(verus_keep_ghost))]
impl Default for Entries {
    fn default() -> Self {
        Self::new()
    }
}

/// The exact bits of a measurement input.
#[cfg(not(verus_keep_ghost))]
pub(super) fn key(input: &ContentMeasureInput) -> Request {
    Request::from(*input)
}

#[cfg(not(verus_keep_ghost))]
impl Entries {
    pub(super) fn find(&self, request: Request) -> Option<Xy<Lu>> {
        self.lookup(request).map(|size| Xy::new(Lu::from_bits(size.x), Lu::from_bits(size.y)))
    }

    pub(super) fn remember(&mut self, request: Request, size: Xy<Lu>) {
        self.insert(request, SizeBits { x: size.x.to_bits(), y: size.y.to_bits() });
    }
}
