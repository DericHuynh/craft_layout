//! Decisions at the two synchronization points of automatic reload.
//! The exact functions below are checked by verus/hot_epoch.rs.
#![allow(unexpected_cfgs)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Zero is the initial snapshot. Exhaustion requires a restart, since
/// wrapping around could make an old build look current again.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(ticket =>
    ensures
        ticket.is_none() <==> latest == u64::MAX,
        ticket matches Some(t) ==> t as int == latest as int + 1,
))]
pub(super) fn next_ticket(latest: u64) -> Option<u64> {
    if latest == u64::MAX {
        None
    } else {
        Some(latest + 1)
    }
}

/// Check under the same lock that replaces the immutable snapshot.
/// A build can be stale because its parent was replaced or because
/// a later save was seen while it was still being prepared.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        result == if compatible && parent == current && latest == ticket && current < ticket {
            Some(ticket)
        } else {
            None
        },
))]
pub(super) fn publish(
    current: u64,
    parent: u64,
    latest: u64,
    ticket: u64,
    compatible: bool,
) -> Option<u64> {
    if !compatible || parent != current || ticket != latest || ticket <= current {
        return None;
    }
    Some(ticket)
}

/// No generation switch inside a transaction, nested flush, builder or
/// running computation. A sleeping graph may skip intermediate versions.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result <==> seen < published && depth == 0 && flushing == 0 && !building && !running,
))]
pub(super) fn adopt(
    seen: u64,
    published: u64,
    depth: u32,
    flushing: u32,
    building: bool,
    running: bool,
) -> bool {
    seen < published && depth == 0 && flushing == 0 && !building && !running
}

/// The state protected by the loader lock. The generic payload lets Verus
/// check the actual move of the accepted table without requiring a model of
/// the allocator, a map comparison, or even a clone of the table.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(super) struct Store<T> {
    pub(super) latest: u64,
    pub(super) head: u64,
    pub(super) data: Option<T>,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<T> Store<T> {
    /// Issue a ticket against the exact snapshot that is current under lock.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures
            final(self).head == old(self).head,
            final(self).data == old(self).data,
            result.is_none() <==> old(self).latest == u64::MAX,
            result.is_none() ==> *final(self) == *old(self),
            result.is_some() ==> {
                &&& final(self).latest as int == old(self).latest as int + 1
                &&& result == Some((old(self).head, final(self).latest))
            },
    ))]
    pub(super) fn begin(&mut self) -> Option<(u64, u64)> {
        if let Some(id) = next_ticket(self.latest) {
            self.latest = id;
            Some((self.head, id))
        } else {
            None
        }
    }

    /// A missing candidate is a failed build. Resetting to the original
    /// program is a successful build with an empty table in `Some`.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures
            result.is_some() <==> candidate.is_some() && ticket.0 == old(self).head
                && ticket.1 == old(self).latest && ticket.1 > old(self).head,
            result.is_none() ==> *final(self) == *old(self),
            result.is_some() ==> {
                &&& result == Some(ticket.1)
                &&& final(self).latest == old(self).latest
                &&& final(self).head == ticket.1
                &&& final(self).data == candidate
            },
    ))]
    pub(super) fn finish(&mut self, ticket: (u64, u64), candidate: Option<T>) -> Option<u64> {
        if let Some(id) = publish(
            self.head,
            ticket.0,
            self.latest,
            ticket.1,
            candidate.is_some(),
        ) {
            self.head = id;
            self.data = candidate;
            Some(id)
        } else {
            None
        }
    }
}

/// Install the snapshot selected under the loader lock at a safe graph
/// boundary. A delayed or duplicate notification cannot roll a graph back.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(changed =>
    ensures
        changed <==> *old(seen) < head,
        *final(seen) == if changed { head } else { *old(seen) },
        *final(data) == if changed { next } else { *old(data) },
))]
pub(super) fn install<T>(seen: &mut u64, data: &mut Option<T>, head: u64, next: Option<T>) -> bool {
    if *seen >= head {
        return false;
    }
    *seen = head;
    *data = next;
    true
}

#[cfg(test)]
mod tests {
    use super::{Store, install};
    use std::sync::Arc;

    #[test]
    fn rejected_builds_keep_the_exact_table_and_reset_is_a_publication() {
        let original = Arc::new(Some(12));
        let mut store = Store {
            latest: 1,
            head: 1,
            data: Some(original.clone()),
        };
        let slow = store.begin().unwrap();
        let fast = store.begin().unwrap();
        assert_eq!((slow, fast), ((1, 2), (1, 3)));
        assert_eq!(store.finish(slow, Some(Arc::new(Some(18)))), None);
        assert_eq!(store.finish(fast, None), None);
        assert_eq!((store.latest, store.head), (3, 1));
        assert!(Arc::ptr_eq(store.data.as_ref().unwrap(), &original));

        let retry = store.begin().unwrap();
        let reset = Arc::new(None);
        assert_eq!(store.finish(retry, Some(reset.clone())), Some(4));
        assert_eq!(store.finish(retry, Some(original)), None);
        assert_eq!((store.latest, store.head), (4, 4));
        assert!(Arc::ptr_eq(store.data.as_ref().unwrap(), &reset));
    }

    #[test]
    fn final_ticket_is_never_reissued() {
        let mut store = Store {
            latest: u64::MAX - 1,
            head: 0,
            data: None,
        };
        let ticket = store.begin().unwrap();
        assert_eq!(ticket, (0, u64::MAX));
        assert_eq!(store.begin(), None);
        assert_eq!(store.finish(ticket, Some(8)), Some(u64::MAX));
        assert_eq!(store.begin(), None);
        assert_eq!((store.head, store.data), (u64::MAX, Some(8)));
    }

    #[test]
    fn delayed_notifications_preserve_the_newer_graph_snapshot() {
        let current = Arc::new(42);
        let mut seen = 1;
        let mut data = None;
        assert!(install(&mut seen, &mut data, 5, Some(current.clone())));
        assert!(!install(&mut seen, &mut data, 4, Some(Arc::new(10))));
        assert!(!install(&mut seen, &mut data, 5, None));
        assert_eq!(seen, 5);
        assert!(Arc::ptr_eq(data.as_ref().unwrap(), &current));
    }
}
