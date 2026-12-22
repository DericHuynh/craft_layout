//! craft_planes' edges and slot reuse (`src/lib.rs`: `record`,
//! `reconcile`, `unsubscribe`, `absent_key`, `keyed_reuse`, `insert`,
//! `remove`; `reuse_member` for `which` is the same rule over a family).
//!
//! A read is a triple (reader, slot, key it meant). Reads made by a running
//! rule sit on the graph's `reads` stack (`pending`) until its run ends;
//! `reconcile` makes them the rule's sources, subscribing the rule to each
//! slot (`readers`) and unsubscribing it from slots it read no more. A
//! slot with no entry (`ghost`, not present: made for a missing key's read,
//! or its entry removed, `entry_gone`) whose readers are gone may be reused
//! for another key, a missing one or an insert's: its old key taken off the
//! index, the new one put on.
//!
//! Proved, for every transition:
//! - the index is one-to-one with the slots' keys (`index[k] == s` iff
//!   `key[s] == k`);
//! - readers and sources agree: a rule is among a slot's readers iff a
//!   read of that slot is among its sources;
//! - every read, pending or reconciled, is of its slot's key now: no rule
//!   holds a read of a slot that has since been given another key.
//! So an insert of key `k` raises the readers of `index[k]`, and those are
//! every rule whose sources hold a read of `k` (`lemma_insert_wakes`).
//! Also proved: the rule before the fix (reuse when no reader is
//! subscribed, ignoring reads pending in running frames) breaks it
//! (`lemma_old_reuse_breaks_it`): the bug `tests/model.rs` (seed 8404)
//! found.
use vstd::prelude::*;

verus! {

pub struct Graph {
    /// Each slot's key.
    pub key: Map<int, int>,
    /// Key to slot (the sorted index).
    pub index: Map<int, int>,
    pub present: Set<int>,
    pub ghost: Set<int>,
    /// Reconciled reads (reader, slot, key).
    pub sources: Set<(int, int, int)>,
    /// Reads of running rules, not reconciled yet.
    pub pending: Set<(int, int, int)>,
    /// Each slot's readers.
    pub readers: Map<int, Set<int>>,
}

pub open spec fn wf(g: Graph) -> bool {
    &&& g.key.dom() == g.readers.dom()
    &&& forall|s: int| #[trigger] g.present.contains(s) ==> g.key.dom().contains(s)
    &&& forall|s: int| #[trigger] g.ghost.contains(s) ==> g.key.dom().contains(s)
}

/// The index is one-to-one with the keys.
pub open spec fn indexed(g: Graph) -> bool {
    &&& forall|k: int| #[trigger] g.index.dom().contains(k) ==> g.key.dom().contains(g.index[k]) && g.key[g.index[k]] == k
    &&& forall|s: int| #[trigger] g.key.dom().contains(s) ==> g.index.dom().contains(g.key[s]) && g.index[g.key[s]] == s
}

/// Readers and sources agree.
pub open spec fn symmetric(g: Graph) -> bool {
    forall|r: int, s: int| #![trigger g.readers[s].contains(r)] g.key.dom().contains(s) ==>
        (g.readers[s].contains(r) <==> exists|k: int| #[trigger] g.sources.contains((r, s, k)))
}

/// Every read is of its slot's key now.
pub open spec fn meant(g: Graph) -> bool {
    &&& forall|r: int, s: int, k: int| #[trigger] g.sources.contains((r, s, k)) ==> g.key.dom().contains(s) && g.key[s] == k
    &&& forall|r: int, s: int, k: int| #[trigger] g.pending.contains((r, s, k)) ==> g.key.dom().contains(s) && g.key[s] == k
}

pub open spec fn inv(g: Graph) -> bool { wf(g) && indexed(g) && symmetric(g) && meant(g) }

pub open spec fn empty() -> Graph {
    Graph { key: Map::empty(), index: Map::empty(), present: Set::empty(), ghost: Set::empty(), sources: Set::empty(), pending: Set::empty(), readers: Map::empty() }
}

pub proof fn lemma_empty() ensures inv(empty()) {}

// ------------------------------------------------------------ transitions

/// A rule `r` reads key `k`, which has a slot (`get`'s `record`).
pub open spec fn read(g: Graph, r: int, k: int) -> Graph { Graph { pending: g.pending.insert((r, g.index[k], k)), ..g } }

/// A new slot `s` (never used) for key `k`: a missing key's (`ghost`) or
/// an insert's.
pub open spec fn make(g: Graph, s: int, k: int, ghost: bool) -> Graph {
    Graph {
        key: g.key.insert(s, k), index: g.index.insert(k, s), readers: g.readers.insert(s, Set::empty()),
        ghost: if ghost { g.ghost.insert(s) } else { g.ghost },
        ..g
    }
}

/// What `keyed_reuse` asks of a slot: a missing key's, absent, no reader
/// subscribed, and no read of it pending in a running frame.
pub open spec fn reusable(g: Graph, s: int) -> bool {
    g.key.dom().contains(s) && g.ghost.contains(s) && !g.present.contains(s) && g.readers[s].is_empty()
        && forall|r: int, k: int| !#[trigger] g.pending.contains((r, s, k))
}

/// `keyed_reuse`: slot `s` taken for missing key `k` (its old key off the
/// index).
pub open spec fn reuse(g: Graph, s: int, k: int) -> Graph {
    Graph { key: g.key.insert(s, k), index: g.index.remove(g.key[s]).insert(k, s), ..g }
}

/// `reconcile(r)`: `r`'s pending reads become its sources; its readers'
/// sets follow.
pub open spec fn reconcile(g: Graph, r: int) -> Graph {
    Graph {
        sources: g.sources.filter(|t: (int, int, int)| t.0 != r).union(g.pending.filter(|t: (int, int, int)| t.0 == r)),
        pending: g.pending.filter(|t: (int, int, int)| t.0 != r),
        readers: Map::new(g.readers.dom(), |s: int|
            if exists|k: int| g.pending.contains((r, s, k)) { g.readers[s].insert(r) } else { g.readers[s].remove(r) }),
        ..g
    }
}

/// `insert`: present (a missing key's slot keeps its mark: reusable only
/// while absent); `remove` (`entry_gone`): absent, another key's to take
/// once nothing reads it.
pub open spec fn insert(g: Graph, s: int) -> Graph { Graph { present: g.present.insert(s), ..g } }
pub open spec fn remove(g: Graph, s: int) -> Graph { Graph { present: g.present.remove(s), ghost: g.ghost.insert(s), ..g } }

/// Symmetry depends only on the keys' slots, the sources and the readers.
pub proof fn lemma_sym_same(g: Graph, h: Graph)
    requires symmetric(g), h.key.dom() == g.key.dom(), h.sources == g.sources, h.readers == g.readers,
    ensures symmetric(h),
{
    assert forall|q: int, t: int| #![trigger h.readers[t].contains(q)] h.key.dom().contains(t) implies
        (h.readers[t].contains(q) <==> exists|j: int| #[trigger] h.sources.contains((q, t, j))) by {
        assert(g.key.dom().contains(t));
        if h.readers[t].contains(q) {
            assert(g.readers[t].contains(q));
            let j = choose|j: int| #[trigger] g.sources.contains((q, t, j));
            assert(h.sources.contains((q, t, j)));
        }
        if exists|j: int| #[trigger] h.sources.contains((q, t, j)) {
            let j = choose|j: int| #[trigger] h.sources.contains((q, t, j));
            assert(g.sources.contains((q, t, j)));
            assert(g.readers[t].contains(q));
        }
    }
}

pub proof fn lemma_read(g: Graph, r: int, k: int)
    requires inv(g), g.index.dom().contains(k),
    ensures inv(read(g, r, k)),
{
    let h = read(g, r, k);
    assert(meant(h)) by {
        assert forall|q: int, t: int, j: int| #[trigger] h.pending.contains((q, t, j)) implies h.key.dom().contains(t) && h.key[t] == j by {
            if (q, t, j) != (r, g.index[k], k) { assert(g.pending.contains((q, t, j))); }
        }
    }
    assert(h.key.dom() =~= g.key.dom());
    lemma_sym_same(g, h);
}

pub proof fn lemma_make(g: Graph, s: int, k: int, ghost: bool)
    requires inv(g), !g.key.dom().contains(s), !g.index.dom().contains(k),
        forall|r: int, j: int| !#[trigger] g.pending.contains((r, s, j)),
        forall|r: int, j: int| !#[trigger] g.sources.contains((r, s, j)),
    ensures inv(make(g, s, k, ghost)),
{
    let h = make(g, s, k, ghost);
    assert(indexed(h)) by {
        assert forall|j: int| #[trigger] h.index.dom().contains(j) implies h.key.dom().contains(h.index[j]) && h.key[h.index[j]] == j by {
            if j != k { assert(g.index.dom().contains(j)); assert(g.index[j] != s); }
        }
        assert forall|t: int| #[trigger] h.key.dom().contains(t) implies h.index.dom().contains(h.key[t]) && h.index[h.key[t]] == t by {
            if t != s { assert(g.key[t] != k); }
        }
    }
    assert(symmetric(h)) by {
        assert forall|r: int, t: int| #![trigger h.readers[t].contains(r)] h.key.dom().contains(t) implies
            (h.readers[t].contains(r) <==> exists|j: int| #[trigger] h.sources.contains((r, t, j))) by {
            if t == s {
                assert(!h.readers[t].contains(r));
                assert(!exists|j: int| #[trigger] h.sources.contains((r, t, j)));
            } else {
                assert(g.key.dom().contains(t));
                assert(h.readers[t] == g.readers[t]);
                if h.readers[t].contains(r) {
                    let j = choose|j: int| #[trigger] g.sources.contains((r, t, j));
                    assert(h.sources.contains((r, t, j)));
                }
                if exists|j: int| #[trigger] h.sources.contains((r, t, j)) {
                    let j = choose|j: int| #[trigger] h.sources.contains((r, t, j));
                    assert(g.sources.contains((r, t, j)));
                }
            }
        }
    }
    assert(meant(h)) by {
        assert forall|q: int, t: int, j: int| #[trigger] h.sources.contains((q, t, j)) implies h.key.dom().contains(t) && h.key[t] == j by {
            assert(t != s);
        }
        assert forall|q: int, t: int, j: int| #[trigger] h.pending.contains((q, t, j)) implies h.key.dom().contains(t) && h.key[t] == j by {
            assert(t != s);
        }
    }
}

pub proof fn lemma_reuse(g: Graph, s: int, k: int)
    requires inv(g), reusable(g, s), !g.index.dom().contains(k),
    ensures inv(reuse(g, s, k)),
{
    let h = reuse(g, s, k);
    let old_k = g.key[s];
    // No reconciled read of `s`: no reader subscribed (symmetry).
    assert forall|r: int, j: int| !g.sources.contains((r, s, j)) by {
        if g.sources.contains((r, s, j)) { assert(g.readers[s].contains(r)); }
    }
    assert(indexed(h)) by {
        assert forall|j: int| #[trigger] h.index.dom().contains(j) implies h.key.dom().contains(h.index[j]) && h.key[h.index[j]] == j by {
            if j != k { assert(j != old_k); assert(g.index.dom().contains(j)); assert(g.index[j] != s); }
        }
        assert forall|t: int| #[trigger] h.key.dom().contains(t) implies h.index.dom().contains(h.key[t]) && h.index[h.key[t]] == t by {
            if t != s { assert(g.key[t] != k); assert(g.key[t] != old_k); }
        }
    }
    assert(meant(h)) by {
        assert forall|r: int, t: int, j: int| #[trigger] h.sources.contains((r, t, j)) implies h.key.dom().contains(t) && h.key[t] == j by {
            assert(t != s);
        }
        assert forall|r: int, t: int, j: int| #[trigger] h.pending.contains((r, t, j)) implies h.key.dom().contains(t) && h.key[t] == j by {
            assert(t != s);
        }
    }
    assert(h.key.dom() == g.key.dom()) by { assert(h.key.dom() =~= g.key.dom()); }
    assert(h.key.dom() =~= g.key.dom());
    lemma_sym_same(g, h);
    assert(wf(h)) by {
        assert forall|t: int| #[trigger] h.present.contains(t) implies h.key.dom().contains(t) by { assert(g.key.dom().contains(t)); }
        assert forall|t: int| #[trigger] h.ghost.contains(t) implies h.key.dom().contains(t) by { assert(g.key.dom().contains(t)); }
    }
}

pub proof fn lemma_reconcile(g: Graph, r: int)
    requires inv(g),
    ensures inv(reconcile(g, r)),
{
    let h = reconcile(g, r);
    assert(symmetric(h)) by {
        assert forall|q: int, s: int| #![trigger h.readers[s].contains(q)] h.key.dom().contains(s) implies
            (h.readers[s].contains(q) <==> exists|k: int| #[trigger] h.sources.contains((q, s, k))) by {
            if q != r {
                if h.readers[s].contains(q) {
                    assert(g.readers[s].contains(q));
                    let k = choose|k: int| #[trigger] g.sources.contains((q, s, k));
                    assert(h.sources.contains((q, s, k)));
                }
                if exists|k: int| #[trigger] h.sources.contains((q, s, k)) {
                    let k = choose|k: int| #[trigger] h.sources.contains((q, s, k));
                    assert(g.sources.contains((q, s, k)));
                    assert(g.readers[s].contains(q));
                }
            } else {
                if exists|k: int| #[trigger] h.sources.contains((q, s, k)) {
                    let k = choose|k: int| #[trigger] h.sources.contains((q, s, k));
                    assert(g.pending.contains((r, s, k)));
                }
                if h.readers[s].contains(q) {
                    assert(exists|k: int| g.pending.contains((r, s, k)));
                    let k = choose|k: int| g.pending.contains((r, s, k));
                    assert(h.sources.contains((r, s, k)));
                }
            }
        }
    }
    assert(meant(h)) by {
        assert forall|q: int, t: int, j: int| #[trigger] h.sources.contains((q, t, j)) implies h.key.dom().contains(t) && h.key[t] == j by {
            if g.sources.contains((q, t, j)) {} else { assert(g.pending.contains((q, t, j))); }
        }
        assert forall|q: int, t: int, j: int| #[trigger] h.pending.contains((q, t, j)) implies h.key.dom().contains(t) && h.key[t] == j by {
            assert(g.pending.contains((q, t, j)));
        }
    }
    assert(h.readers.dom() == g.readers.dom());
}

pub proof fn lemma_insert(g: Graph, s: int) requires inv(g), g.key.dom().contains(s) ensures inv(insert(g, s)) {
    let h = insert(g, s);
    assert(h.key.dom() =~= g.key.dom());
    lemma_sym_same(g, h);
}
pub proof fn lemma_remove(g: Graph, s: int) requires inv(g), g.key.dom().contains(s) ensures inv(remove(g, s)) {
    let h = remove(g, s);
    assert(h.key.dom() =~= g.key.dom());
    lemma_sym_same(g, h);
}

/// A removed key's slot is another's to take exactly when no rule reads
/// it: no reader subscribed, none pending. (A rule that read the entry and
/// has not run since the removal keeps the slot, so the key coming back
/// wakes it: `lemma_insert_wakes`.)
pub proof fn lemma_removed_reusable(g: Graph, s: int)
    requires inv(g), g.key.dom().contains(s),
    ensures reusable(remove(g, s), s) <==>
        (forall|r: int, k: int| !#[trigger] g.sources.contains((r, s, k))) && (forall|r: int, k: int| !#[trigger] g.pending.contains((r, s, k))),
{
    let h = remove(g, s);
    if reusable(h, s) {
        assert forall|r: int, k: int| !#[trigger] g.sources.contains((r, s, k)) by {
            if g.sources.contains((r, s, k)) { assert(g.readers[s].contains(r)); }
        }
        assert forall|r: int, k: int| !#[trigger] g.pending.contains((r, s, k)) by { assert(!h.pending.contains((r, s, k))); }
    }
    if (forall|r: int, k: int| !#[trigger] g.sources.contains((r, s, k))) && (forall|r: int, k: int| !#[trigger] g.pending.contains((r, s, k))) {
        assert forall|r: int| !#[trigger] g.readers[s].contains(r) by {
            if g.readers[s].contains(r) { let k = choose|k: int| #[trigger] g.sources.contains((r, s, k)); assert(false); }
        }
        assert(g.readers[s].is_empty());
    }
}

/// `insert` of a new key into a removed one's slot, its whole path.
pub proof fn lemma_remove_then_insert(g: Graph, s: int, k: int)
    requires inv(g), g.key.dom().contains(s), !g.index.dom().contains(k), reusable(remove(g, s), s),
    ensures inv(insert(reuse(remove(g, s), s, k), s)),
{
    lemma_remove(g, s);
    lemma_reuse(remove(g, s), s, k);
    lemma_insert(reuse(remove(g, s), s, k), s);
}

// ------------------------------------------------------------ what it gives

/// An insert of `k` raises the readers of `index[k]`: every rule whose
/// sources hold a read of `k`, at whatever slot it read it, is among them.
pub proof fn lemma_insert_wakes(g: Graph, r: int, s: int, k: int)
    requires inv(g), g.sources.contains((r, s, k)),
    ensures g.index.dom().contains(k), g.index[k] == s, g.readers[s].contains(r),
{}

// ------------------------------------------------------------ the bug

/// The rule before the fix: reuse when no reader is subscribed, whatever
/// is pending. A rule that read missing key 1 (slot 0, freed: its reader
/// had left) reads it again (pending), then a new missing key 2 in the
/// same run takes slot 0: the pending read of key 1 is now of key 2's
/// slot, and once reconciled, an insert of 1 (a new slot) raises nobody.
pub open spec fn reusable_old(g: Graph, s: int) -> bool {
    g.key.dom().contains(s) && g.ghost.contains(s) && !g.present.contains(s) && g.readers[s].is_empty()
}

pub proof fn lemma_old_reuse_breaks_it()
    ensures ({
        let g0 = make(empty(), 0, 1, true);
        let g1 = read(g0, 7, 1);
        let g2 = reuse(g1, 0, 2);
        reusable_old(g1, 0) && !reusable(g1, 0) && inv(g1) && !meant(g2)
    }),
{
    let g0 = make(empty(), 0, 1, true);
    lemma_empty();
    lemma_make(empty(), 0, 1, true);
    let g1 = read(g0, 7, 1);
    lemma_read(g0, 7, 1);
    assert(g1.pending.contains((7, 0, 1)));
    let g2 = reuse(g1, 0, 2);
    assert(g2.pending.contains((7, 0, 1)));
    assert(g2.key[0] == 2);
}

} // verus!
