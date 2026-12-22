//! Route a patch to instances, preserving their registration order.
//! Several live instances may have been built at the same source site.
#![allow(unexpected_cfgs)]

use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Validate the whole registration snapshot before the caller touches any
/// live instance. A missing site invalidates even a partially built route.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures match result {
        None => !valid(changed@, registrations@, registrations.len() as int),
        Some(out) => exact(changed@, registrations@, registrations.len() as int, out@),
    },
))]
pub(super) fn affected(changed: &[bool], registrations: &[usize]) -> Option<Vec<usize>> {
    let mut out = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= registrations.len(),
            exact(changed@, registrations@, i as int, out@),
        decreases registrations.len() - i,
    ))]
    while i < registrations.len() {
        let site = registrations[i];
        if site >= changed.len() {
            return None;
        }
        #[cfg(verus_keep_ghost)]
        proof! { extend(changed@, registrations@, i as int, out@); }
        if changed[site] {
            out.push(i);
        }
        i += 1;
    }
    Some(out)
}

/// Resolve registrations to live graph IDs before advancing the snapshot.
/// Preserve the input order even if IDs are not consecutive.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures match result {
        None => slots.len() != registrations.len() ||
            !valid(changed@, registrations@, registrations.len() as int),
        Some(out) => routed(changed@, registrations@, slots@, out@),
    },
))]
pub(super) fn route(changed: &[bool], registrations: &[usize], slots: &[u64]) -> Option<Vec<u64>> {
    if slots.len() != registrations.len() {
        return None;
    }
    let indices = match affected(changed, registrations) {
        Some(indices) => indices,
        None => return None,
    };
    let mut out = Vec::with_capacity(indices.len());
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            slots.len() == registrations.len(),
            exact(changed@, registrations@, registrations.len() as int, indices@),
            i == out.len() <= indices.len(),
            forall|j: int| 0 <= j < i ==> #[trigger] out[j] == slots[indices[j] as int],
        decreases indices.len() - i,
    ))]
    while i < indices.len() {
        out.push(slots[indices[i]]);
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { resolve(changed@, registrations@, slots@, indices@, out@); }
    Some(out)
}

#[cfg(verus_keep_ghost)]
verus! {

pub(super) open spec fn valid(changed: Seq<bool>, sites: Seq<usize>, n: int) -> bool {
    forall|i: int| 0 <= i < n ==> #[trigger] sites[i] < changed.len()
}

pub(super) open spec fn exact(changed: Seq<bool>, sites: Seq<usize>, n: int, out: Seq<usize>) -> bool {
    &&& valid(changed, sites, n)
    &&& out.len() <= n
    &&& forall|j: int| 0 <= j < out.len() ==> #[trigger] out[j] < n && changed[sites[out[j] as int] as int]
    &&& forall|i: int| 0 <= i < n && changed[#[trigger] sites[i] as int] ==>
        exists|j: int| 0 <= j < out.len() && out[j] == i
    &&& forall|j: int, k: int| 0 <= j < k < out.len() ==> out[j] < out[k]
}

pub(super) open spec fn ordered(slots: Seq<u64>) -> bool {
    forall|j: int, k: int| 0 <= j < k < slots.len() ==> slots[j] < slots[k]
}

pub(super) open spec fn projection(
    changed: Seq<bool>, sites: Seq<usize>, slots: Seq<u64>, out: Seq<u64>, indices: Seq<usize>,
) -> bool {
    &&& exact(changed, sites, sites.len() as int, indices)
    &&& indices.len() == out.len()
    &&& forall|j: int| 0 <= j < out.len() ==> #[trigger] out[j] == slots[indices[j] as int]
}

// A witness for every occurrence, even on arbitrary unsorted or repeated
// IDs. For a live registry (BTreeMap), strict order also rules out duplicates.
pub(super) open spec fn routed(
    changed: Seq<bool>, sites: Seq<usize>, slots: Seq<u64>, out: Seq<u64>,
) -> bool {
    &&& slots.len() == sites.len()
    &&& valid(changed, sites, sites.len() as int)
    &&& exists|indices: Seq<usize>| projection(changed, sites, slots, out, indices)
    &&& forall|id: u64| #[trigger] out.contains(id) <==>
        exists|i: int| 0 <= i < slots.len() && changed[sites[i] as int] && slots[i] == id
    &&& ordered(slots) ==> ordered(out)
}

proof fn resolve(
    changed: Seq<bool>, sites: Seq<usize>, slots: Seq<u64>, indices: Seq<usize>, out: Seq<u64>,
)
    requires
        slots.len() == sites.len(),
        exact(changed, sites, sites.len() as int, indices),
        indices.len() == out.len(),
        forall|j: int| 0 <= j < out.len() ==> #[trigger] out[j] == slots[indices[j] as int],
    ensures routed(changed, sites, slots, out),
{
    assert(projection(changed, sites, slots, out, indices));
    if ordered(slots) {
        assert forall|j: int, k: int| 0 <= j < k < out.len() implies out[j] < out[k] by {
            assert(indices[j] < indices[k]);
        }
    }
    assert forall|id: u64| #[trigger] out.contains(id) <==>
        (exists|i: int| 0 <= i < slots.len() && changed[sites[i] as int] && slots[i] == id) by {
        if out.contains(id) {
            let j = choose|j: int| 0 <= j < out.len() && out[j] == id;
            let i = indices[j] as int;
            assert(slots[i] == id && changed[sites[i] as int]);
        } else if exists|i: int| 0 <= i < slots.len() && changed[sites[i] as int] && slots[i] == id {
            let i = choose|i: int| 0 <= i < slots.len() && changed[sites[i] as int] && slots[i] == id;
            let j = choose|j: int| 0 <= j < indices.len() && indices[j] == i;
            assert(out[j] == id);
        }
    }
}

proof fn extend(changed: Seq<bool>, sites: Seq<usize>, n: int, out: Seq<usize>)
    requires
        0 <= n < sites.len(),
        n <= usize::MAX,
        sites[n] < changed.len(),
        exact(changed, sites, n, out),
    ensures
        exact(changed, sites, n + 1, if changed[sites[n] as int] { out.push(n as usize) } else { out }),
{
    let next = if changed[sites[n] as int] { out.push(n as usize) } else { out };
    assert forall|i: int| 0 <= i < n + 1 && changed[#[trigger] sites[i] as int] implies
        exists|j: int| 0 <= j < next.len() && next[j] == i by {
        if i == n {
            assert(next[out.len() as int] == i);
        } else {
            let j = choose|j: int| 0 <= j < out.len() && out[j] == i;
            assert(next[j] == i);
        }
    }
}

}

#[cfg(all(test, not(verus_keep_ghost)))]
mod tests {
    use super::{affected, route};
    use alloc::vec;

    #[test]
    fn routes_every_live_instance_in_registration_order() {
        let sites = [2, 0, 1, 2, 1, 0, 2];
        assert_eq!(
            affected(&[false, true, true], &sites),
            Some(vec![0, 2, 3, 4, 6])
        );
        assert_eq!(affected(&[false; 3], &sites), Some(vec![]));
        assert_eq!(affected(&[], &[]), Some(vec![]));
    }

    #[test]
    fn returns_full_slot_ids_for_repeated_sites() {
        let slots = [1, 42, 1 << 40, u64::MAX];
        assert_eq!(
            route(&[true, false], &[1, 0, 1, 0], &slots),
            Some(vec![42, u64::MAX])
        );
        // Input order remains authoritative even without BTreeMap sorting.
        assert_eq!(
            route(&[true], &[0, 0, 0], &[11, 5, 11]),
            Some(vec![11, 5, 11])
        );
        assert_eq!(route(&[], &[], &[]), Some(vec![]));
    }

    #[test]
    fn rejects_mismatched_snapshots_before_returning_any_ids() {
        assert_eq!(route(&[true], &[0, 0], &[17]), None);
        assert_eq!(route(&[true], &[0], &[17, 19]), None);
        assert_eq!(route(&[true], &[0, 1], &[17, 19]), None);
    }

    #[test]
    fn a_missing_site_discards_the_whole_route() {
        assert_eq!(affected(&[true], &[0, 0, 1]), None);
        assert_eq!(affected(&[false], &[usize::MAX]), None);
        assert_eq!(affected(&[], &[0]), None);
    }
}
