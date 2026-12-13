//! How a frame's composited layers follow the last frame's, verified with
//! Verus (`ui/proofs/repaint.rs` includes this file).
//!
//! Each frame the compositor chooses its layers afresh. `between` says,
//! for each chosen layer, where it comes from: kept from the last frame,
//! woken from sleep, or entering; and which of the last frame's layers go.
//! The pixel theorems for each case are in `proofs/repaint.rs`
//! (`layer_change_repaint`, `sleep_then_wake_is_full_repaint`,
//! `composite_is_flat_at`, `incremental_composite`); what they need of this bookkeeping is proven here:
//!
//! - a layer keeps tiles only from a layer that was the same layer in the
//!   same space (`Key::space`), so tiles are only reused where their pixels
//!   are true (`kept_ok`, `woken_ok`);
//! - no layer of the last frame, and no sleeping layer, is taken twice;
//! - `gone` is exactly the last frame's layers not kept, ascending, so each
//!   is damaged on the canvas where it showed, or sleeps;
//! - nothing enters (a full raster and canvas damage) while a layer it
//!   could have kept, or woken, was left (`entered_ok`).
#![allow(unexpected_cfgs)]

use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What `between` compares of a layer: which layer it is (`el`, `kind`),
/// the space its tiles are painted in (`space`: its shift, the color its
/// tiles clear to and its parent layer, as bits), and whether it may sleep
/// with its tiles.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub el: u64,
    pub kind: u8,
    pub space: (u64, u64, u64, u64),
    pub sleeps: bool,
}

/// Where a chosen layer comes from.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// It composited last frame too, as layer `prev`; with `tiles`, its
    /// tiles and damage carry over.
    Kept { prev: usize, tiles: bool },
    /// It slept as dormant layer `dormant` and composites again; with
    /// `tiles`, the tiles it slept with and the damage it gathered carry
    /// over.
    Woken { dormant: usize, tiles: bool },
    /// It composites for the first time.
    Entered,
}

#[cfg(verus_keep_ghost)]
verus! {

pub open spec fn same_layer_s(a: Key, b: Key) -> bool {
    a.el == b.el && a.kind == b.kind
}

pub open spec fn same_space_s(a: Key, b: Key) -> bool {
    a.space == b.space
}

/// `s` keeps last frame's layer `i`.
pub open spec fn keeps(s: Source, i: int) -> bool {
    match s { Source::Kept { prev, .. } => prev as int == i, _ => false }
}

/// `s` wakes sleeping layer `d`.
pub open spec fn wakes(s: Source, d: int) -> bool {
    match s { Source::Woken { dormant, .. } => dormant as int == d, _ => false }
}

/// Some choice keeps last frame's layer `i`.
pub open spec fn kept_by(sources: Seq<Source>, i: int) -> bool {
    exists|k: int| 0 <= k < sources.len() && #[trigger] keeps(sources[k], i)
}

/// Some choice wakes sleeping layer `d`.
pub open spec fn woken_by(sources: Seq<Source>, d: int) -> bool {
    exists|k: int| 0 <= k < sources.len() && #[trigger] wakes(sources[k], d)
}

/// A kept layer is the same layer it was; it keeps its tiles exactly when
/// its space is the same.
pub open spec fn kept_ok(prev: Seq<Key>, next: Key, s: Source) -> bool {
    match s {
        Source::Kept { prev: i, tiles } => i < prev.len() && same_layer_s(prev[i as int], next) && tiles == same_space_s(prev[i as int], next),
        _ => true,
    }
}

/// A woken layer may sleep and is the same layer as the sleeper; it keeps
/// its tiles exactly when its space is the same.
pub open spec fn woken_ok(dormant: Seq<Key>, next: Key, s: Source) -> bool {
    match s {
        Source::Woken { dormant: d, tiles } => next.sleeps && d < dormant.len() && same_layer_s(dormant[d as int], next) && tiles == same_space_s(dormant[d as int], next),
        _ => true,
    }
}

/// A layer enters only when every last-frame layer that is the same layer
/// was kept by an earlier choice, and, if it may sleep, every sleeper that
/// is the same layer was woken by one.
pub open spec fn entered_ok(prev: Seq<Key>, dormant: Seq<Key>, next: Seq<Key>, sources: Seq<Source>, k: int) -> bool {
    sources[k] == Source::Entered ==> (
        (forall|i: int| 0 <= i < prev.len() && same_layer_s(#[trigger] prev[i], next[k]) ==> exists|k2: int| 0 <= k2 < k && #[trigger] keeps(sources[k2], i))
        && (next[k].sleeps ==> forall|d: int| 0 <= d < dormant.len() && same_layer_s(#[trigger] dormant[d], next[k]) ==> exists|k2: int| 0 <= k2 < k && #[trigger] wakes(sources[k2], d))
    )
}

/// What `between` guarantees.
pub open spec fn change_ok(prev: Seq<Key>, dormant: Seq<Key>, next: Seq<Key>, sources: Seq<Source>, gone: Seq<usize>) -> bool {
    &&& sources.len() == next.len()
    &&& forall|k: int| 0 <= k < sources.len() ==> kept_ok(prev, #[trigger] next[k], sources[k]) && woken_ok(dormant, next[k], sources[k])
    &&& forall|k: int| 0 <= k < sources.len() ==> entered_ok(prev, dormant, next, sources, k)
    &&& forall|k1: int, k2: int, i: int| 0 <= k1 < k2 < sources.len() && #[trigger] keeps(sources[k1], i) ==> !(#[trigger] keeps(sources[k2], i))
    &&& forall|k1: int, k2: int, d: int| 0 <= k1 < k2 < sources.len() && #[trigger] wakes(sources[k1], d) ==> !(#[trigger] wakes(sources[k2], d))
    &&& forall|a: int, b: int| 0 <= a < b < gone.len() ==> #[trigger] gone[a] < #[trigger] gone[b]
    &&& forall|a: int| 0 <= a < gone.len() ==> #[trigger] gone[a] < prev.len()
    &&& forall|i: int| 0 <= i < prev.len() ==> (gone.contains(i as usize) <==> !#[trigger] kept_by(sources, i))
}

} // verus!

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == same_layer_s(*a, *b), no_unwind))]
pub fn same_layer(a: &Key, b: &Key) -> bool {
    a.el == b.el && a.kind == b.kind
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == same_space_s(*a, *b), no_unwind))]
pub fn same_space(a: &Key, b: &Key) -> bool {
    a.space.0 == b.space.0 && a.space.1 == b.space.1 && a.space.2 == b.space.2 && a.space.3 == b.space.3
}

/// The first `i` with `!taken[i]` and `keys[i]` the same layer as `key`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires taken@.len() == keys@.len(),
    ensures
        match r {
            Some(i) => i < keys@.len() && !taken@[i as int] && same_layer_s(keys@[i as int], *key),
            None => forall|i: int| 0 <= i < keys@.len() && same_layer_s(#[trigger] keys@[i], *key) ==> taken@[i],
        },
    no_unwind))]
fn free_match(keys: &[Key], taken: &[bool], key: &Key) -> Option<usize> {
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= keys@.len(),
            taken@.len() == keys@.len(),
            forall|j: int| 0 <= j < i && same_layer_s(#[trigger] keys@[j], *key) ==> taken@[j],
        decreases keys@.len() - i
    ))]
    while i < keys.len() {
        if !taken[i] && same_layer(&keys[i], key) {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// From the last frame's layers `prev`, the sleeping ones and this frame's
/// choice `next`: where each chosen layer comes from, and the last frame's
/// layers that go, ascending. A layer is kept when the same layer
/// composited last frame (the first one not kept yet); else one that may
/// sleep wakes when it sleeps; else it enters. Its tiles carry over when
/// its space is the same.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures change_ok(prev@, dormant@, next@, r.0@, r.1@),
))]
pub fn between(prev: &[Key], dormant: &[Key], next: &[Key]) -> (Vec<Source>, Vec<usize>) {
    let mut used: Vec<bool> = Vec::new();
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= prev@.len(),
            used@.len() == i,
            forall|j: int| 0 <= j < i ==> !#[trigger] used@[j],
        decreases prev@.len() - i
    ))]
    while i < prev.len() {
        used.push(false);
        i += 1;
    }
    let mut woken: Vec<bool> = Vec::new();
    let mut d = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            d <= dormant@.len(),
            woken@.len() == d,
            forall|j: int| 0 <= j < d ==> !#[trigger] woken@[j],
        decreases dormant@.len() - d
    ))]
    while d < dormant.len() {
        woken.push(false);
        d += 1;
    }
    let mut sources: Vec<Source> = Vec::new();
    let mut k = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            k <= next@.len(),
            sources@.len() == k,
            used@.len() == prev@.len(),
            woken@.len() == dormant@.len(),
            forall|j: int| 0 <= j < k ==> kept_ok(prev@, #[trigger] next@[j], sources@[j]) && woken_ok(dormant@, next@[j], sources@[j]),
            forall|j: int| 0 <= j < k ==> entered_ok(prev@, dormant@, next@, sources@, j),
            forall|p: int| 0 <= p < prev@.len() ==> (#[trigger] used@[p] <==> kept_by(sources@, p)),
            forall|q: int| 0 <= q < dormant@.len() ==> (#[trigger] woken@[q] <==> woken_by(sources@, q)),
            forall|k1: int, k2: int, p: int| 0 <= k1 < k2 < k && #[trigger] keeps(sources@[k1], p) ==> !(#[trigger] keeps(sources@[k2], p)),
            forall|k1: int, k2: int, q: int| 0 <= k1 < k2 < k && #[trigger] wakes(sources@[k1], q) ==> !(#[trigger] wakes(sources@[k2], q)),
        decreases next@.len() - k
    ))]
    while k < next.len() {
        let key = &next[k];
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost used0 = used@; let ghost woken0 = woken@; }
        let source = match free_match(prev, &used, key) {
            Some(p) => {
                used[p] = true;
                Source::Kept { prev: p, tiles: same_space(&prev[p], key) }
            }
            None => {
                let found = if key.sleeps { free_match(dormant, &woken, key) } else { None };
                match found {
                    Some(q) => {
                        woken[q] = true;
                        Source::Woken { dormant: q, tiles: same_space(&dormant[q], key) }
                    }
                    None => Source::Entered,
                }
            }
        };
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = sources@; }
        sources.push(source);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(sources@ == before.push(source));
            assert forall|j: int| 0 <= j < k + 1 implies entered_ok(prev@, dormant@, next@, sources@, j) by {
                if j < k {
                    assert(sources@[j] == before[j]);
                    if sources@[j] == Source::Entered {
                        assert forall|p: int| 0 <= p < prev@.len() && same_layer_s(#[trigger] prev@[p], next@[j]) implies exists|k2: int| 0 <= k2 < j && #[trigger] keeps(sources@[k2], p) by {
                            assert(entered_ok(prev@, dormant@, next@, before, j));
                            let k2 = choose|k2: int| 0 <= k2 < j && keeps(#[trigger] before[k2], p);
                            assert(sources@[k2] == before[k2]);
                        }
                        if next@[j].sleeps {
                            assert forall|q: int| 0 <= q < dormant@.len() && same_layer_s(#[trigger] dormant@[q], next@[j]) implies exists|k2: int| 0 <= k2 < j && #[trigger] wakes(sources@[k2], q) by {
                                assert(entered_ok(prev@, dormant@, next@, before, j));
                                let k2 = choose|k2: int| 0 <= k2 < j && wakes(#[trigger] before[k2], q);
                                assert(sources@[k2] == before[k2]);
                            }
                        }
                    }
                } else if source == Source::Entered {
                    assert forall|p: int| 0 <= p < prev@.len() && same_layer_s(#[trigger] prev@[p], next@[j]) implies exists|k2: int| 0 <= k2 < j && #[trigger] keeps(sources@[k2], p) by {
                        assert(used@[p]);
                        let k2 = choose|k2: int| 0 <= k2 < k && #[trigger] keeps(before[k2], p);
                        assert(sources@[k2] == before[k2]);
                    }
                    if next@[j].sleeps {
                        assert forall|q: int| 0 <= q < dormant@.len() && same_layer_s(#[trigger] dormant@[q], next@[j]) implies exists|k2: int| 0 <= k2 < j && #[trigger] wakes(sources@[k2], q) by {
                            assert(woken@[q]);
                            let k2 = choose|k2: int| 0 <= k2 < k && #[trigger] wakes(before[k2], q);
                            assert(sources@[k2] == before[k2]);
                        }
                    }
                }
            }
            assert forall|p: int| 0 <= p < prev@.len() implies (#[trigger] used@[p] <==> kept_by(sources@, p)) by {
                assert(used@[p] == (used0[p] || keeps(source, p)));
                assert(used0[p] == kept_by(before, p));
                if keeps(source, p) {
                    assert(keeps(sources@[k as int], p));
                }
                if used0[p] {
                    let j = choose|j: int| 0 <= j < k && #[trigger] keeps(before[j], p);
                    assert(sources@[j] == before[j]);
                    assert(keeps(sources@[j], p));
                }
                if kept_by(sources@, p) {
                    let j = choose|j: int| 0 <= j < k + 1 && #[trigger] keeps(sources@[j], p);
                    if j < k { assert(sources@[j] == before[j]); assert(keeps(before[j], p)); assert(kept_by(before, p)); }
                }
            }
            assert forall|q: int| 0 <= q < dormant@.len() implies (#[trigger] woken@[q] <==> woken_by(sources@, q)) by {
                assert(woken@[q] == (woken0[q] || wakes(source, q)));
                assert(woken0[q] == woken_by(before, q));
                if wakes(source, q) {
                    assert(wakes(sources@[k as int], q));
                }
                if woken0[q] {
                    let j = choose|j: int| 0 <= j < k && #[trigger] wakes(before[j], q);
                    assert(sources@[j] == before[j]);
                    assert(wakes(sources@[j], q));
                }
                if woken_by(sources@, q) {
                    let j = choose|j: int| 0 <= j < k + 1 && #[trigger] wakes(sources@[j], q);
                    if j < k { assert(sources@[j] == before[j]); assert(wakes(before[j], q)); assert(woken_by(before, q)); }
                }
            }
            assert forall|k1: int, k2: int, p: int| 0 <= k1 < k2 < k + 1 && #[trigger] keeps(sources@[k1], p) implies !#[trigger] keeps(sources@[k2], p) by {
                assert(sources@[k1] == before[k1]);
                if k2 < k { assert(sources@[k2] == before[k2]); }
            }
            assert forall|k1: int, k2: int, q: int| 0 <= k1 < k2 < k + 1 && #[trigger] wakes(sources@[k1], q) implies !#[trigger] wakes(sources@[k2], q) by {
                assert(sources@[k1] == before[k1]);
                if k2 < k { assert(sources@[k2] == before[k2]); }
            }
        }
        k += 1;
    }
    let mut gone: Vec<usize> = Vec::new();
    let mut p = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            p <= prev@.len(),
            used@.len() == prev@.len(),
            forall|q: int| 0 <= q < prev@.len() ==> (#[trigger] used@[q] <==> kept_by(sources@, q)),
            forall|a: int, b: int| 0 <= a < b < gone@.len() ==> #[trigger] gone@[a] < #[trigger] gone@[b],
            forall|a: int| 0 <= a < gone@.len() ==> #[trigger] gone@[a] < p,
            forall|q: int| 0 <= q < p ==> (gone@.contains(q as usize) <==> !#[trigger] used@[q]),
        decreases prev@.len() - p
    ))]
    while p < prev.len() {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = gone@; }
        if !used[p] {
            gone.push(p);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|q: int| 0 <= q < p + 1 implies (gone@.contains(q as usize) <==> !#[trigger] used@[q]) by {
                if q < p {
                    if gone@.contains(q as usize) && !before.contains(q as usize) {
                        let a = choose|a: int| 0 <= a < gone@.len() && gone@[a] == q as usize;
                        assert(a == before.len());
                    }
                    if before.contains(q as usize) {
                        let a = choose|a: int| 0 <= a < before.len() && before[a] == q as usize;
                        assert(gone@[a] == before[a]);
                    }
                } else if !used@[p as int] {
                    assert(gone@[gone@.len() - 1] == p);
                } else {
                    assert(gone@ == before);
                    if before.contains(p) {
                        let a = choose|a: int| 0 <= a < before.len() && before[a] == p;
                    }
                }
            }
        }
        p += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|q: int| 0 <= q < prev@.len() implies (gone@.contains(q as usize) <==> !#[trigger] kept_by(sources@, q)) by {
            assert(used@[q] == kept_by(sources@, q));
        }
        assert(sources@.len() == next@.len());
    }
    (sources, gone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn key(el: u64, kind: u8, space: u64, sleeps: bool) -> Key {
        Key { el, kind, space: (space, 0, 0, 0), sleeps }
    }

    #[test]
    fn a_layer_composited_again_carries_over_with_its_tiles_while_its_space_holds() {
        let (sources, gone) = between(&[key(1, 0, 0, true), key(2, 1, 0, false)], &[], &[key(1, 0, 0, true), key(2, 1, 0, false)]);
        assert_eq!(sources, vec![Source::Kept { prev: 0, tiles: true }, Source::Kept { prev: 1, tiles: true }]);
        assert!(gone.is_empty());
        let (moved, _) = between(&[key(1, 0, 0, true)], &[], &[key(1, 0, 9, true)]);
        assert_eq!(moved, vec![Source::Kept { prev: 0, tiles: false }]);
    }

    #[test]
    fn the_same_element_as_another_kind_is_another_layer() {
        let (sources, gone) = between(&[key(1, 0, 0, true)], &[], &[key(1, 1, 0, false)]);
        assert_eq!(sources, vec![Source::Entered]);
        assert_eq!(gone, vec![0]);
    }

    #[test]
    fn a_sleeping_scroll_layer_wakes_and_others_enter() {
        // A nested scroll layer cannot sleep, so it never wakes.
        let nested = key(3, 0, 0, false);
        let (sources, gone) = between(&[key(9, 1, 0, false)], &[key(1, 0, 0, true), key(3, 0, 0, true)], &[key(1, 0, 0, true), nested, key(4, 1, 0, false)]);
        assert_eq!(sources, vec![Source::Woken { dormant: 0, tiles: true }, Source::Entered, Source::Entered]);
        assert_eq!(gone, vec![0]);
    }

    #[test]
    fn a_layer_composited_last_frame_does_not_wake_its_sleeping_copy() {
        let (sources, _) = between(&[key(1, 0, 0, true)], &[key(1, 0, 7, true)], &[key(1, 0, 0, true)]);
        assert_eq!(sources, vec![Source::Kept { prev: 0, tiles: true }]);
    }
}
