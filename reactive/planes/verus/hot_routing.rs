//! Instance routing and snapshot adoption for automatic patches. Verify the
//! shipped loops and state transition directly.
//!
//! Model the downstream graph at the boundary where a consumer reads a
//! registered edit token. Number these effective inputs first and refresh
//! them by membership in the actual returned sequence of u64 IDs. Other slots
//! can be any mix of application inputs and dynamic computations. Integers
//! stand for immutable values with exact equality.
//!
//! Compare the graph's own snapshot against the latest snapshot, allowing
//! any number of skipped publications. The mask may over-report changes.
//! At each downstream computation retain the cached answer if all the
//! values in its last read trace still agree, otherwise evaluate the rule
//! again (possibly reading different slots). Prove this has exactly the
//! same solutions as rebuilding every token and running every rule, and
//! that any two such answers coincide.
//!
//! Assumes stable registration identity, a sound change mask, deterministic
//! rules, and an unchanged downstream program. A structural edit is data
//! to that program. This does not verify parsing, mounting or scheduling.
#![allow(unexpected_cfgs, dead_code)]
#![feature(proc_macro_hygiene)]
#![no_std]

extern crate alloc;

#[path = "../src/hot/automatic/adoption.rs"]
mod adoption;
mod dynamic;
#[path = "../src/hot/automatic/epoch.rs"]
mod epoch;
#[path = "../src/hot/automatic/routing.rs"]
mod routing;

use alloc::vec::Vec;
use dynamic::*;
use vstd::prelude::*;

verus! {

pub struct Patch {
    pub base: Seq<int>,
    pub latest: Seq<int>,
    // Different instances of the same site may capture different values.
    pub project: spec_fn(int, int) -> int,
}

spec fn compatible(g: G, p: Patch, changed: Seq<bool>, sites: Seq<usize>) -> bool {
    &&& ok(g)
    &&& p.base.len() == changed.len() == p.latest.len()
    &&& forall|s: int| 0 <= s < changed.len() && !#[trigger] changed[s] ==> p.base[s] == p.latest[s]
    &&& sites.len() <= g.vals.len()
    &&& routing::valid(changed, sites, sites.len() as int)
    &&& forall|i: int| 0 <= i < sites.len() ==>
        g.input[i] && g.vals[i] == (p.project)(i, p.base[#[trigger] sites[i] as int])
}

spec fn rebuilt(g: G, p: Patch, sites: Seq<usize>) -> G {
    G { vals: Seq::new(g.vals.len(), |x: int|
        if x < sites.len() { (p.project)(x, p.latest[sites[x] as int]) } else { g.vals[x] }
    ), ..g }
}

spec fn refresh(g: G, p: Patch, sites: Seq<usize>, slots: Seq<u64>, out: Seq<u64>, x: int) -> int {
    if x < sites.len() && out.contains(slots[x]) {
        (p.project)(x, p.latest[sites[x] as int])
    } else { g.vals[x] }
}

spec fn reuse_or_run(g: G, v: Seq<int>, x: int) -> bool {
    if fed(v, g.reads[x], g.seen[x]) {
        v[x] == g.vals[x]
    } else {
        exists|r: Seq<int>, s: Seq<int>| run_of(g.step, x, r, s, v[x]) && fed(v, r, s)
    }
}

spec fn incremental(
    g: G, p: Patch, sites: Seq<usize>, slots: Seq<u64>, out: Seq<u64>, v: Seq<int>,
) -> bool {
    &&& v.len() == g.vals.len()
    &&& forall|x: int| 0 <= x < v.len() && #[trigger] g.input[x] ==>
        v[x] == refresh(g, p, sites, slots, out, x)
    &&& forall|x: int| 0 <= x < v.len() && !#[trigger] g.input[x] ==>
        reuse_or_run(g, v, x)
}

proof fn equivalence(
    g: G, p: Patch, changed: Seq<bool>, sites: Seq<usize>, slots: Seq<u64>, out: Seq<u64>, v: Seq<int>,
)
    requires
        compatible(g, p, changed, sites),
        routing::routed(changed, sites, slots, out),
    ensures
        incremental(g, p, sites, slots, out, v) <==> from_scratch(rebuilt(g, p, sites), v),
{
    let h = rebuilt(g, p, sites);
    assert forall|x: int| 0 <= x < g.vals.len() implies #[trigger] h.vals[x] ==
        refresh(g, p, sites, slots, out, x) by {
        if x < sites.len() {
            if changed[sites[x] as int] {
                assert(out.contains(slots[x]));
            } else {
                assert(p.base[sites[x] as int] == p.latest[sites[x] as int]);
            }
        }
    }
    if incremental(g, p, sites, slots, out, v) {
        assert forall|x: int| 0 <= x < v.len() && #[trigger] h.input[x] implies v[x] == h.vals[x] by {
            assert(g.input[x]);
        }
        assert forall|x: int| 0 <= x < v.len() && !#[trigger] h.input[x] implies
            exists|r: Seq<int>, s: Seq<int>| run_of(h.step, x, r, s, v[x]) && fed(v, r, s) by {
            assert(!g.input[x]);
            if fed(v, g.reads[x], g.seen[x]) {
                assert(run_of(g.step, x, g.reads[x], g.seen[x], v[x]));
            }
        }
        assert(from_scratch(h, v));
    }
    if from_scratch(h, v) {
        assert forall|x: int| 0 <= x < v.len() && #[trigger] g.input[x] implies v[x] ==
            refresh(g, p, sites, slots, out, x) by {
            assert(h.input[x]);
            assert(v[x] == h.vals[x]);
        }
        assert forall|x: int| 0 <= x < v.len() && !#[trigger] g.input[x] implies
            reuse_or_run(g, v, x) by {
            assert(!h.input[x]);
            if fed(v, g.reads[x], g.seen[x]) {
                let (r, s) = choose|r: Seq<int>, s: Seq<int>|
                    run_of(g.step, x, r, s, v[x]) && fed(v, r, s);
                lemma_unique(g.step, x, v, g.reads[x], g.seen[x], g.vals[x], r, s, v[x]);
            }
        }
        assert(incremental(g, p, sites, slots, out, v));
    }
}

// Rule traces can branch on earlier reads. Induct on slot order, then use
// dynamic's trace uniqueness to show the branch and the answer agree.
proof fn same_answer(g: G, a: Seq<int>, b: Seq<int>, x: int)
    requires reads_before(g.step), from_scratch(g, a), from_scratch(g, b), 0 <= x < a.len(),
    ensures a[x] == b[x],
    decreases x,
{
    if !g.input[x] {
        let (r, s) = choose|r: Seq<int>, s: Seq<int>| run_of(g.step, x, r, s, a[x]) && fed(a, r, s);
        let (t, u) = choose|t: Seq<int>, u: Seq<int>| run_of(g.step, x, t, u, b[x]) && fed(b, t, u);
        assert forall|k: int| 0 <= k < r.len() implies 0 <= #[trigger] r[k] < b.len() && s[k] == b[r[k]] by {
            assert((g.step)(x, s.subrange(0, k)) == Step::Read(r[k]));
            same_answer(g, a, b, r[k]);
        }
        lemma_unique(g.step, x, b, r, s, a[x], t, u, b[x]);
    }
}

/// Tie the downstream theorem to both outputs of the actual commit. The
/// snapshot interpretation maps a table to its token at each interned site.
fn checked_advance<T>(
    seen: &mut u64, data: &mut Option<T>, head: u64, next: Option<T>,
    changed: &[bool], sites: &[usize], slots: &[u64],
    Ghost(g): Ghost<G>, Ghost(p): Ghost<Patch>,
    Ghost(snapshot): Ghost<spec_fn(Option<T>) -> Seq<int>>,
) -> (answer: Vec<u64>)
    requires
        *old(seen) < head,
        p.base == snapshot(*old(data)),
        p.latest == snapshot(next),
        compatible(g, p, changed@, sites@),
        slots.len() == sites.len(),
    ensures
        *final(seen) == head,
        *final(data) == next,
        snapshot(*final(data)) == p.latest,
        forall|v: Seq<int>| #[trigger] incremental(g, p, sites@, slots@, answer@, v) <==>
            from_scratch(rebuilt(g, p, sites@), v),
        forall|a: Seq<int>, b: Seq<int>| incremental(g, p, sites@, slots@, answer@, a)
            && from_scratch(rebuilt(g, p, sites@), b) ==> a == b,
{
    let result = adoption::advance(seen, data, head, next, changed, sites, slots);
    proof {
        let out = result@;
        let h = rebuilt(g, p, sites@);
        assert forall|v: Seq<int>| #[trigger] incremental(g, p, sites@, slots@, out, v) <==>
            from_scratch(h, v) by {
            equivalence(g, p, changed@, sites@, slots@, out, v);
        }
        assert forall|a: Seq<int>, b: Seq<int>| incremental(g, p, sites@, slots@, out, a)
            && from_scratch(h, b) implies a == b by {
            assert forall|x: int| 0 <= x < a.len() implies a[x] == b[x] by {
                same_answer(h, a, b, x);
            }
            assert(a =~= b);
        }
    }
    result
}

}
