//! Commit the graph snapshot and return its exact work list together.
#![allow(unexpected_cfgs)]

use super::{epoch, routing};
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A valid newer snapshot must be installed even when no current instance
/// needs refreshing. Future registrations read the installed snapshot.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(work =>
    ensures
        if *old(seen) < head && slots.len() == registrations.len()
            && routing::valid(changed@, registrations@, registrations.len() as int) {
            &&& *final(seen) == head
            &&& *final(data) == next
            &&& routing::routed(changed@, registrations@, slots@, work@)
        } else {
            &&& *final(seen) == *old(seen)
            &&& *final(data) == *old(data)
            &&& work.len() == 0
        },
))]
pub(super) fn advance<T>(
    seen: &mut u64,
    data: &mut Option<T>,
    head: u64,
    next: Option<T>,
    changed: &[bool],
    registrations: &[usize],
    slots: &[u64],
) -> Vec<u64> {
    let Some(route) = routing::route(changed, registrations, slots) else {
        return Vec::new();
    };
    if epoch::install(seen, data, head, next) {
        route
    } else {
        Vec::new()
    }
}

#[cfg(all(test, not(verus_keep_ghost)))]
mod tests {
    use super::advance;
    use alloc::{sync::Arc, vec};

    #[test]
    fn invalid_and_stale_routes_leave_the_snapshot_untouched() {
        let current = Arc::new(42);
        let mut seen = 9;
        let mut data = Some(current.clone());
        for (head, sites, slots) in [
            (10, &[0, 1][..], &[2, 7][..]),
            (10, &[0, 0][..], &[2][..]),
            (9, &[0][..], &[2][..]),
            (8, &[0][..], &[2][..]),
        ] {
            let work = advance(&mut seen, &mut data, head, None, &[true], sites, slots);
            assert!(work.is_empty());
            assert_eq!(seen, 9);
            assert!(Arc::ptr_eq(data.as_ref().unwrap(), &current));
        }
    }

    #[test]
    fn a_new_snapshot_can_require_no_immediate_work() {
        let mut seen = 2;
        let mut data = None;
        let next = Arc::new(23);
        let work = advance(
            &mut seen,
            &mut data,
            7,
            Some(next.clone()),
            &[false, true],
            &[0],
            &[88],
        );
        assert!(work.is_empty());
        assert_eq!(seen, 7);
        assert!(Arc::ptr_eq(data.as_ref().unwrap(), &next));

        let work = advance(
            &mut seen,
            &mut data,
            8,
            None,
            &[false, true],
            &[1, 0, 1],
            &[35, 88, 94],
        );
        assert_eq!(work, vec![35, 94]);
        assert_eq!((seen, data), (8, None));
    }
}
