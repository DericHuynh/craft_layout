//! Holds reveal atomically: a merged hold commits only when every fetch in
//! every part it merged has landed.
//!
//! The model is the engine's hold bookkeeping (`Graph::find`, `union`,
//! `new_group`, the fetcher's count and the delivery's decrement), over
//! union-find with path compression. Proved:
//!
//! - `find` returns the root and keeps every group's root (compression only
//!   shortens paths);
//! - `union` moves one class into the other, adding its flights;
//! - the accounting invariant `counts`: a root's `in_flight` is the number
//!   of counted fetches whose group is in its class;
//! - `lemma_commit_is_atomic`: a root with no flights has no counted fetch
//!   in its class, so committing it reveals every part together.
use vstd::prelude::*;

verus! {

pub struct Holds {
    /// Per group, its parent (a root is its own parent).
    pub parent: Vec<usize>,
    /// Per root, its fetches in flight.
    pub in_flight: Vec<u64>,
    /// Per fetcher (resource), its group, and whether it is counted.
    pub group: Vec<usize>,
    pub counted: Vec<bool>,
    /// A rank that rises along parent links (for `find`'s termination),
    /// bounded by `top`.
    pub level: Ghost<Seq<nat>>,
    pub top: Ghost<nat>,
}

/// The root of `g`.
pub open spec fn root(parent: Seq<usize>, level: Seq<nat>, top: nat, g: int) -> int
    decreases top - (if 0 <= g < level.len() { level[g] } else { top }),
{
    if 0 <= g < parent.len() && 0 <= g < level.len() && parent[g] as int != g && 0 <= parent[g] < parent.len()
        && parent[g] < level.len() && level[g] < level[parent[g] as int] && level[parent[g] as int] <= top
    { root(parent, level, top, parent[g] as int) } else { g }
}

/// The counted fetches among the first `k` whose group's root is `r`.
pub open spec fn flights(h: &Holds, r: int, k: int) -> nat
    decreases k,
{
    if k <= 0 { 0 } else {
        flights(h, r, k - 1) + if h.counted@[k - 1] && h.root_of(h.group@[k - 1] as int) == r { 1nat } else { 0nat }
    }
}

impl Holds {
    pub open spec fn root_of(&self, g: int) -> int { root(self.parent@, self.level@, self.top@, g) }

    pub open spec fn wf(&self) -> bool {
        &&& self.in_flight.len() == self.parent.len() && self.level@.len() == self.parent.len()
        &&& self.counted.len() == self.group.len()
        &&& forall|g: int| 0 <= g < self.parent.len() ==> #[trigger] self.parent@[g] < self.parent.len()
        &&& forall|g: int| 0 <= g < self.parent.len() ==> #[trigger] self.level@[g] <= self.top@
        &&& forall|g: int| 0 <= g < self.parent.len() && #[trigger] self.parent@[g] as int != g
            ==> self.level@[g] < self.level@[self.parent@[g] as int]
        &&& forall|x: int| 0 <= x < self.group.len() ==> #[trigger] self.group@[x] < self.parent.len()
    }

    /// A root's flights are the counted fetches in its class.
    pub open spec fn counts(&self) -> bool {
        forall|r: int| 0 <= r < self.parent.len() && #[trigger] self.parent@[r] as int == r
            ==> self.in_flight@[r] as nat == flights(self, r, self.group.len() as int)
    }

    pub open spec fn inv(&self) -> bool { self.wf() && self.counts() }
}

/// In a well-formed forest, a root is a root, and the root of `g` is the
/// root of its parent.
proof fn lemma_root(h: &Holds, g: int)
    requires h.wf(), 0 <= g < h.parent.len(),
    ensures
        0 <= h.root_of(g) < h.parent.len(),
        h.parent@[h.root_of(g)] as int == h.root_of(g),
        h.parent@[g] as int != g ==> h.root_of(g) == h.root_of(h.parent@[g] as int),
        h.parent@[g] as int == g ==> h.root_of(g) == g,
    decreases h.top@ - h.level@[g],
{
    if h.parent@[g] as int != g { lemma_root(h, h.parent@[g] as int); }
}

/// Redirecting `g`'s parent link to an ancestor with the same root keeps
/// every root.
proof fn lemma_compress(a: &Holds, b: &Holds, g: int, n: int)
    requires
        a.wf(), b.wf(), 0 <= g < a.parent.len(), 0 <= n < a.parent.len(),
        a.level@ == b.level@, a.top@ == b.top@, a.parent.len() == b.parent.len(),
        forall|x: int| 0 <= x < a.parent.len() && x != g ==> #[trigger] b.parent@[x] == a.parent@[x],
        a.root_of(b.parent@[g] as int) == a.root_of(g), b.parent@[g] as int != g || a.parent@[g] as int == g,
    ensures b.root_of(n) == a.root_of(n),
    decreases a.top@ - a.level@[n],
{
    lemma_root(a, n);
    lemma_root(b, n);
    if b.parent@[n] as int != n {
        lemma_compress(a, b, g, b.parent@[n] as int);
        if n == g { lemma_root(a, b.parent@[n] as int); }
    } else if n == g && a.parent@[g] as int != g {
        assert(false);
    }
}

/// `flights` depends only on roots and counts.
proof fn lemma_flights_same(a: &Holds, b: &Holds, r: int, k: int)
    requires
        0 <= k <= a.group.len(), a.group@ == b.group@, a.counted@ == b.counted@,
        forall|x: int| 0 <= x < k ==> #[trigger] b.root_of(b.group@[x] as int) == a.root_of(a.group@[x] as int),
    ensures flights(b, r, k) == flights(a, r, k),
    decreases k,
{
    if k > 0 { lemma_flights_same(a, b, r, k - 1); }
}

impl Holds {
    /// `Graph::find`, with path compression (halving).
    pub fn find(&mut self, g: usize) -> (r: usize)
        requires old(self).inv(), g < old(self).parent.len(),
        ensures
            final(self).inv(), r as int == old(self).root_of(g as int), (r as int) < final(self).parent.len(),
            final(self).parent@[r as int] as int == r as int,
            final(self).parent.len() == old(self).parent.len(),
            final(self).group@ == old(self).group@, final(self).counted@ == old(self).counted@, final(self).in_flight@ == old(self).in_flight@,
            final(self).level@ == old(self).level@, final(self).top@ == old(self).top@,
            forall|n: int| 0 <= n < final(self).parent.len() ==> #[trigger] final(self).root_of(n) == old(self).root_of(n),
            forall|n: int| 0 <= n < final(self).parent.len() ==> (#[trigger] final(self).parent@[n] as int == n) == (old(self).parent@[n] as int == n),
    {
        let ghost start = *self;
        let ghost g0 = g as int;
        let mut g = g;
        while self.parent[g] != g
            invariant
                self.inv(), start.inv(), g < self.parent.len(), self.parent.len() == start.parent.len(), g0 < start.parent.len(), 0 <= g0,
                start.root_of(g as int) == start.root_of(g0),
                self.group@ == start.group@, self.counted@ == start.counted@, self.in_flight@ == start.in_flight@,
                self.level@ == start.level@, self.top@ == start.top@,
                forall|n: int| 0 <= n < self.parent.len() ==> #[trigger] self.root_of(n) == start.root_of(n),
                forall|n: int| 0 <= n < self.parent.len() ==> (#[trigger] self.parent@[n] as int == n) == (start.parent@[n] as int == n),
            decreases self.top@ - self.level@[g as int],
        {
            let p = self.parent[g];
            let gp = self.parent[p];
            let ghost before = *self;
            proof { lemma_root(self, g as int); lemma_root(self, p as int); }
            self.parent.set(g, gp);
            proof {
                assert forall|n: int| 0 <= n < self.parent.len() implies #[trigger] self.parent@[n] < self.parent.len() by {};
                assert forall|n: int| 0 <= n < self.parent.len() && #[trigger] self.parent@[n] as int != n
                    implies self.level@[n] < self.level@[self.parent@[n] as int] by {
                    if n == g as int && p != gp { assert(before.level@[p as int] < before.level@[gp as int]); }
                };
                assert forall|n: int| 0 <= n < self.parent.len() implies #[trigger] self.root_of(n) == start.root_of(n) by {
                    lemma_compress(&before, self, g as int, n);
                };
                assert forall|n: int| 0 <= n < self.parent.len() implies (#[trigger] self.parent@[n] as int == n) == (start.parent@[n] as int == n) by {
                    if n == g as int { assert(gp != g) by { if p != gp { assert(before.level@[g as int] < before.level@[p as int]); } } }
                };
                lemma_flights_inv(&start, self);
                lemma_root(&before, g as int);
                assert(start.root_of(p as int) == start.root_of(g0)) by {
                    assert(before.root_of(g as int) == before.root_of(p as int));
                };
            }
            g = p;
        }
        proof { lemma_root(self, g as int); }
        g
    }
}

/// The invariant holds after any change that keeps roots, groups and counts.
proof fn lemma_flights_inv(a: &Holds, b: &Holds)
    requires
        a.inv(), b.wf(), a.group@ == b.group@, a.counted@ == b.counted@, a.in_flight@ == b.in_flight@, a.parent.len() == b.parent.len(),
        forall|n: int| 0 <= n < b.parent.len() ==> #[trigger] b.root_of(n) == a.root_of(n),
        forall|n: int| 0 <= n < b.parent.len() ==> (#[trigger] b.parent@[n] as int == n) == (a.parent@[n] as int == n),
    ensures b.inv(),
{
    assert forall|r: int| 0 <= r < b.parent.len() && #[trigger] b.parent@[r] as int == r
        implies b.in_flight@[r] as nat == flights(b, r, b.group.len() as int) by {
        assert(a.parent@[r] as int == r);
        assert forall|x: int| 0 <= x < b.group.len() as int implies #[trigger] b.root_of(b.group@[x] as int) == a.root_of(a.group@[x] as int) by {
            assert(b.group@[x] < b.parent.len());
        };
        lemma_flights_same(a, b, r, b.group.len() as int);
    };
}

/// Theorem: committing a root with no flights reveals no fetch still in
/// flight, in any part merged into it.
pub proof fn lemma_commit_is_atomic(h: &Holds, r: int, x: int)
    requires h.inv(), 0 <= r < h.parent.len(), h.parent@[r] as int == r, h.in_flight@[r] == 0,
        0 <= x < h.group.len(), h.root_of(h.group@[x] as int) == r,
    ensures !h.counted@[x],
{
    if h.counted@[x] { lemma_flights_member(h, r, x, h.group.len() as int); }
}

/// A counted member of `r`'s class contributes to its flights.
proof fn lemma_flights_member(h: &Holds, r: int, x: int, k: int)
    requires 0 <= x < k <= h.group.len(), h.counted@[x], h.root_of(h.group@[x] as int) == r,
    ensures flights(h, r, k) >= 1,
    decreases k,
{
    if x < k - 1 { lemma_flights_member(h, r, x, k - 1); }
}

/// Counting facts: flights are bounded by the fetchers counted, and two
/// classes together count no more than all fetchers.
proof fn lemma_flights_bound(h: &Holds, a: int, b: int, k: int)
    requires 0 <= k <= h.group.len(), a != b,
    ensures flights(h, a, k) + flights(h, b, k) <= k, flights(h, a, k) <= k,
    decreases k,
{
    if k > 0 { lemma_flights_bound(h, a, b, k - 1); }
}

/// After `union(a, b)`: roots in `b`'s class move to `a`.
proof fn lemma_union_roots(o: &Holds, h: &Holds, a: int, b: int, n: int)
    requires
        o.wf(), h.wf(), 0 <= a < o.parent.len(), 0 <= b < o.parent.len(), a != b,
        o.parent@[a] as int == a, o.parent@[b] as int == b, h.parent@[b] as int == a,
        h.parent.len() == o.parent.len(), h.top@ >= o.top@,
        forall|x: int| 0 <= x < o.parent.len() && x != b ==> #[trigger] h.parent@[x] == o.parent@[x],
        forall|x: int| 0 <= x < o.parent.len() && x != a ==> #[trigger] h.level@[x] == o.level@[x],
        h.level@[a] >= o.level@[a], 0 <= n < o.parent.len(),
    ensures h.root_of(n) == if o.root_of(n) == b { a } else { o.root_of(n) },
    decreases o.top@ - o.level@[n],
{
    lemma_root(o, n);
    lemma_root(h, n);
    if o.parent@[n] as int != n {
        lemma_union_roots(o, h, a, b, o.parent@[n] as int);
    } else if n == b {
        lemma_root(h, a);
    }
}

/// Flights after a change of roots or counts, member by member.
proof fn lemma_flights_map(o: &Holds, h: &Holds, a: int, b: int, k: int)
    requires
        0 <= k <= o.group.len(), o.group@ == h.group@, o.counted@ == h.counted@, a != b,
        forall|x: int| 0 <= x < k ==> #[trigger] h.root_of(h.group@[x] as int)
            == if o.root_of(o.group@[x] as int) == b { a } else { o.root_of(o.group@[x] as int) },
    ensures
        flights(h, a, k) == flights(o, a, k) + flights(o, b, k),
        forall|r: int| r != a && r != b ==> #[trigger] flights(h, r, k) == flights(o, r, k),
    decreases k,
{
    if k > 0 {
        lemma_flights_map(o, h, a, b, k - 1);
        assert forall|r: int| r != a && r != b implies #[trigger] flights(h, r, k) == flights(o, r, k) by {
            assert(flights(h, r, k - 1) == flights(o, r, k - 1));
        };
    }
}

/// Flights after one fetcher's count changes.
proof fn lemma_flights_count(o: &Holds, h: &Holds, x: int, k: int)
    requires
        0 <= x < o.group.len(), 0 <= k <= o.group.len(), o.group.len() == h.group.len(),
        forall|y: int| #![trigger h.counted@[y]] #![trigger h.group@[y]] 0 <= y < o.group.len() && y != x ==> h.counted@[y] == o.counted@[y] && h.group@[y] == o.group@[y],
        forall|y: int| 0 <= y < o.group.len() ==> #[trigger] h.root_of(h.group@[y] as int) == o.root_of(h.group@[y] as int),
        forall|y: int| 0 <= y < o.group.len() && y != x ==> #[trigger] h.root_of(h.group@[y] as int) == o.root_of(o.group@[y] as int),
    ensures
        forall|r: int| #[trigger] flights(h, r, k) + (if x < k && o.counted@[x] && o.root_of(o.group@[x] as int) == r { 1int } else { 0 })
            == flights(o, r, k) + (if x < k && h.counted@[x] && h.root_of(h.group@[x] as int) == r { 1int } else { 0 }),
    decreases k,
{
    if k > 0 {
        lemma_flights_count(o, h, x, k - 1);
        assert forall|r: int| #[trigger] flights(h, r, k) + (if x < k && o.counted@[x] && o.root_of(o.group@[x] as int) == r { 1int } else { 0 })
            == flights(o, r, k) + (if x < k && h.counted@[x] && h.root_of(h.group@[x] as int) == r { 1int } else { 0 }) by {
            let y = k - 1;
            assert(flights(h, r, k - 1) + (if x < k - 1 && o.counted@[x] && o.root_of(o.group@[x] as int) == r { 1int } else { 0 })
                == flights(o, r, k - 1) + (if x < k - 1 && h.counted@[x] && h.root_of(h.group@[x] as int) == r { 1int } else { 0 }));
            if y != x {
                assert(h.counted@[y] == o.counted@[y] && h.group@[y] == o.group@[y]);
                assert(h.root_of(h.group@[y] as int) == o.root_of(o.group@[y] as int));
            }
        };
    }
}

impl Holds {
    /// `Graph::union`: merges `b`'s hold into `a`'s; flights add up.
    pub fn union(&mut self, a: usize, b: usize) -> (r: usize)
        requires old(self).inv(), a < old(self).parent.len(), b < old(self).parent.len(),
        ensures
            final(self).inv(), final(self).group@ == old(self).group@, final(self).counted@ == old(self).counted@,
            final(self).parent.len() == old(self).parent.len(),
            forall|n: int| 0 <= n < old(self).parent.len() ==> #[trigger] final(self).root_of(n)
                == if old(self).root_of(n) == old(self).root_of(b as int) { old(self).root_of(a as int) } else { old(self).root_of(n) },
            r as int == old(self).root_of(a as int),
    {
        let ghost start = *self;
        let a = self.find(a);
        let b = self.find(b);
        if a == b { return a; }
        let ghost o = *self;
        proof {
            lemma_root(&o, a as int); lemma_root(&o, b as int);
            lemma_flights_bound(&o, a as int, b as int, o.group.len() as int);
        }
        let moved = self.in_flight[b];
        let total = self.in_flight[a] + moved;
        self.in_flight.set(a, total);
        self.parent.set(b, a);
        proof {
            let la = if o.level@[a as int] > o.level@[b as int] { o.level@[a as int] } else { o.level@[b as int] + 1 };
            self.level@ = o.level@.update(a as int, la);
            self.top@ = if la > o.top@ { la } else { o.top@ };
            assert forall|n: int| 0 <= n < self.parent.len() && #[trigger] self.parent@[n] as int != n
                implies self.level@[n] < self.level@[self.parent@[n] as int] by {
                if n != b as int { assert(o.parent@[n] as int != n); }
            };
            assert forall|n: int| 0 <= n < self.parent.len() implies #[trigger] self.level@[n] <= self.top@ by {};
            assert forall|n: int| 0 <= n < self.parent.len() implies #[trigger] self.root_of(n)
                == if o.root_of(n) == b as int { a as int } else { o.root_of(n) } by {
                lemma_union_roots(&o, self, a as int, b as int, n);
            };
            assert forall|x: int| 0 <= x < self.group.len() implies #[trigger] self.root_of(self.group@[x] as int)
                == if o.root_of(o.group@[x] as int) == b as int { a as int } else { o.root_of(o.group@[x] as int) } by {
                assert(self.group@[x] < self.parent.len());
            };
            lemma_flights_map(&o, self, a as int, b as int, self.group.len() as int);
            assert forall|r: int| 0 <= r < self.parent.len() && #[trigger] self.parent@[r] as int == r
                implies self.in_flight@[r] as nat == flights(self, r, self.group.len() as int) by {
                if r != a as int { assert(o.parent@[r] as int == r); }
            };
        }
        a
    }

    /// A fetch starts in group `g`: counted in its root's flights.
    pub fn count(&mut self, x: usize, g: usize)
        requires old(self).inv(), x < old(self).group.len(), g < old(self).parent.len(), !old(self).counted@[x as int],
        ensures final(self).inv(), final(self).counted@[x as int], final(self).root_of(final(self).group@[x as int] as int) == old(self).root_of(g as int),
    {
        let r = self.find(g);
        let ghost o = *self;
        proof {
            lemma_root(&o, g as int);
            lemma_flights_bound(&o, r as int, r as int + 1, o.group.len() as int);
            // `x` is not counted yet: the bound has room for it.
            lemma_flights_uncounted(&o, r as int, x as int, o.group.len() as int);
        }
        self.group.set(x, g);
        self.counted.set(x, true);
        self.in_flight.set(r, self.in_flight[r] + 1);
        proof {
            assert forall|y: int| 0 <= y < o.group.len() implies #[trigger] self.root_of(self.group@[y] as int) == o.root_of(self.group@[y] as int) by {};
            lemma_flights_count(&o, self, x as int, o.group.len() as int);
            assert forall|q: int| 0 <= q < self.parent.len() && #[trigger] self.parent@[q] as int == q
                implies self.in_flight@[q] as nat == flights(self, q, self.group.len() as int) by {
                assert(flights(self, q, self.group.len() as int) + (if o.counted@[x as int] && o.root_of(o.group@[x as int] as int) == q { 1int } else { 0 })
                    == flights(&o, q, o.group.len() as int) + (if self.counted@[x as int] && self.root_of(self.group@[x as int] as int) == q { 1int } else { 0 }));
                lemma_root(&o, q);
            };
        }
    }

    /// A counted fetch lands: its root has one flight less. Returns the
    /// root, and whether it has none left (ready to commit).
    pub fn land(&mut self, x: usize) -> (r: (usize, bool))
        requires old(self).inv(), x < old(self).group.len(), old(self).counted@[x as int],
        ensures final(self).inv(), !final(self).counted@[x as int],
            r.0 as int == old(self).root_of(old(self).group@[x as int] as int),
            r.1 == (final(self).in_flight@[r.0 as int] == 0),
    {
        let g = self.group[x];
        let r = self.find(g);
        let ghost o = *self;
        proof {
            lemma_root(&o, g as int);
            lemma_flights_member(&o, r as int, x as int, o.group.len() as int);
        }
        self.counted.set(x, false);
        self.in_flight.set(r, self.in_flight[r] - 1);
        proof {
            assert forall|y: int| 0 <= y < o.group.len() implies #[trigger] self.root_of(self.group@[y] as int) == o.root_of(self.group@[y] as int) by {};
            lemma_flights_count(&o, self, x as int, o.group.len() as int);
            assert forall|q: int| 0 <= q < self.parent.len() && #[trigger] self.parent@[q] as int == q
                implies self.in_flight@[q] as nat == flights(self, q, self.group.len() as int) by {
                assert(flights(self, q, self.group.len() as int) + (if o.counted@[x as int] && o.root_of(o.group@[x as int] as int) == q { 1int } else { 0 })
                    == flights(&o, q, o.group.len() as int) + (if self.counted@[x as int] && self.root_of(self.group@[x as int] as int) == q { 1int } else { 0 }));
            };
        }
        (r, self.in_flight[r] == 0)
    }
}

/// An uncounted fetcher leaves room: a class counts fewer than all fetchers.
proof fn lemma_flights_uncounted(h: &Holds, r: int, x: int, k: int)
    requires 0 <= x < k <= h.group.len(), !h.counted@[x],
    ensures flights(h, r, k) < k,
    decreases k,
{
    if x < k - 1 { lemma_flights_uncounted(h, r, x, k - 1); lemma_flights_bound(h, r, r + 1, k - 1); }
    else { lemma_flights_bound(h, r, r + 1, k - 1); }
}

} // verus!
