//! Pearce and Kelly's dynamic topological order for an acyclic dependency graph.
//!
//! Inserting `x -> y` when `rank[x] > rank[y]` searches forward from `y` through
//! ranks below `rank[x]`, failing if it reaches `x`, and backward from `x` through
//! ranks above `rank[y]`. Those two regions exchange their ranks: the backward
//! region takes the lowest ones and the forward region the rest, each keeping
//! its order. Every other rank is unchanged, so the work is bounded by the
//! affected region and its edges rather than the graph. The regions are merge
//! sorted, with insertion sort for short runs. [Pearce and Kelly 2006, JEA 11]
//!
//! The proof covers the executable code: an accepted edge leaves a topological
//! ranking of the extended graph, a rejected edge leaves everything unchanged
//! and has a witness path from `y` to `x`, and the ranked predecessor lists
//! satisfy the strict ordering premise of the rank queue in `dependencies.rs`.
use vstd::prelude::*;

verus! {

// ---------------------------------------------------------------- graphs

pub type Graph = Seq<Seq<usize>>;

pub open spec fn edge(g: Graph, u: int, v: int) -> bool {
    &&& 0 <= u < g.len()
    &&& exists|k: int| 0 <= k < g[u].len() && #[trigger] g[u][k] as int == v
}

pub open spec fn closed(g: Graph) -> bool {
    forall|u: int, k: int| 0 <= u < g.len() && 0 <= k < g[u].len() ==> (#[trigger] g[u][k]) < g.len()
}

/// `p` lists the predecessors recorded by the successor lists `g`.
pub open spec fn mirrors(g: Graph, p: Graph) -> bool {
    &&& p.len() == g.len()
    &&& forall|u: int, k: int| 0 <= u < g.len() && 0 <= k < g[u].len()
        ==> edge(p, #[trigger] g[u][k] as int, u)
    &&& forall|v: int, j: int| 0 <= v < p.len() && 0 <= j < p[v].len()
        ==> edge(g, #[trigger] p[v][j] as int, v)
}

/// Distinct ranks below `n`, one per vertex.
pub open spec fn ranking(o: Seq<usize>, n: int) -> bool {
    &&& o.len() == n
    &&& forall|u: int| 0 <= u < n ==> (#[trigger] o[u]) < n
    &&& forall|u: int, v: int| 0 <= u < n && 0 <= v < n && u != v ==> #[trigger] o[u] != #[trigger] o[v]
}

pub open spec fn topological(g: Graph, o: Seq<usize>) -> bool {
    forall|u: int, k: int| 0 <= u < g.len() && 0 <= k < g[u].len() ==> o[u] < o[#[trigger] g[u][k] as int]
}

pub open spec fn with_edge(g: Graph, x: int, y: int) -> Graph {
    g.update(x, g[x].push(y as usize))
}

pub open spec fn is_path(g: Graph, p: Seq<int>, a: int, b: int) -> bool {
    &&& p.len() >= 1
    &&& p[0] == a
    &&& p.last() == b
    &&& forall|i: int| 0 <= i < p.len() - 1 ==> edge(g, #[trigger] p[i], p[i + 1])
}

pub open spec fn reaches(g: Graph, a: int, b: int) -> bool {
    exists|p: Seq<int>| is_path(g, p, a, b)
}

pub proof fn reach_self(g: Graph, a: int)
    ensures reaches(g, a, a),
{
    assert(is_path(g, seq![a], a, a));
}

pub proof fn reach_step(g: Graph, a: int, b: int, c: int)
    requires reaches(g, a, b), edge(g, b, c),
    ensures reaches(g, a, c),
{
    let p = choose|p: Seq<int>| is_path(g, p, a, b);
    let q = p.push(c);
    assert forall|i: int| 0 <= i < q.len() - 1 implies edge(g, #[trigger] q[i], q[i + 1]) by {
        if i < p.len() - 1 { assert(q[i] == p[i] && q[i + 1] == p[i + 1]); }
    }
    assert(is_path(g, q, a, c));
}

/// Ranks increase strictly along every edge, hence along every path.
pub proof fn path_ranks(g: Graph, o: Seq<usize>, p: Seq<int>, a: int, b: int)
    requires topological(g, o), o.len() == g.len(), is_path(g, p, a, b),
    ensures p.len() > 1 ==> o[a] < o[b], p.len() == 1 ==> a == b,
    decreases p.len(),
{
    if p.len() > 1 {
        let q = p.drop_last();
        let m = q.last();
        assert forall|i: int| 0 <= i < q.len() - 1 implies edge(g, #[trigger] q[i], q[i + 1]) by {
            assert(q[i] == p[i] && q[i + 1] == p[i + 1]);
        }
        assert(is_path(g, q, a, m));
        path_ranks(g, o, q, a, m);
        assert(edge(g, p[p.len() - 2], p[p.len() - 1]));
        let k = choose|k: int| 0 <= k < g[m].len() && #[trigger] g[m][k] as int == b;
        assert(o[m] < o[g[m][k] as int]);
    }
}

/// An edge `x -> y` closes a cycle when `y` already reaches `x`; then no
/// ranking of the extended graph is topological.
pub proof fn rejected_edge_has_no_order(g: Graph, o: Seq<usize>, x: int, y: int)
    requires closed(g), g.len() <= usize::MAX, 0 <= x < g.len(), 0 <= y < g.len(), reaches(g, y, x),
        o.len() == g.len(), topological(with_edge(g, x, y), o),
    ensures false,
{
    let h = with_edge(g, x, y);
    assert forall|u: int, v: int| edge(g, u, v) implies edge(h, u, v) by {
        let k = choose|k: int| 0 <= k < g[u].len() && #[trigger] g[u][k] as int == v;
        assert(h[u][k] == g[u][k]);
    }
    let p = choose|p: Seq<int>| is_path(g, p, y, x);
    assert forall|i: int| 0 <= i < p.len() - 1 implies edge(h, #[trigger] p[i], p[i + 1]) by {
        assert(edge(g, p[i], p[i + 1]));
    }
    assert(is_path(h, p, y, x));
    path_ranks(h, o, p, y, x);
    let k = g[x].len() as int;
    assert(h.len() == g.len() && h[x].len() == k + 1);
    assert(h[x][k] == y as usize);
    assert(o[x] < o[h[x][k] as int]);
    assert(h[x][k] as int == y);
    if p.len() == 1 { assert(y == x); } else { assert(o[y] < o[x]); }
}

pub proof fn distinct_bounded(s: Seq<usize>, n: int)
    requires n >= 0, s.no_duplicates(), forall|i: int| 0 <= i < s.len() ==> (#[trigger] s[i]) < n,
    ensures s.len() <= n,
    decreases s.len(),
{
    if s.len() > 0 {
        // Remove the largest element, which is distinct from all others.
        let t = s.drop_last();
        assert forall|a: int, b: int| 0 <= a < t.len() && 0 <= b < t.len() && a != b implies t[a] != t[b] by {
            assert(t[a] == s[a] && t[b] == s[b]);
        }
        let top = s.last();
        // Relabel so that the removed value becomes the bound n - 1.
        let u = t.map_values(|v: usize| if v as int == n - 1 { top } else { v });
        assert forall|a: int, b: int| 0 <= a < u.len() && 0 <= b < u.len() && a != b implies u[a] != u[b] by {
            assert(t[a] != t[b]);
            assert(t[a] != top && t[b] != top) by {
                assert(t[a] == s[a] && s[a] != s[s.len() - 1]);
                assert(t[b] == s[b] && s[b] != s[s.len() - 1]);
            }
        }
        assert forall|j: int| 0 <= j < u.len() implies (#[trigger] u[j]) < n - 1 by {
            assert(t[j] == s[j] && s[j] != top);
            if t[j] as int == n - 1 {
                assert(top < n && top as int != n - 1);
            }
        }
        assert(s[0] < n);
        distinct_bounded(u, n - 1);
    }
}

pub proof fn push_contains(s: Seq<usize>, a: usize)
    ensures forall|b: usize| #[trigger] s.push(a).contains(b) <==> (s.contains(b) || b == a),
{
    assert forall|b: usize| #[trigger] s.push(a).contains(b) <==> (s.contains(b) || b == a) by {
        if s.contains(b) {
            let i = choose|i: int| 0 <= i < s.len() && s[i] == b;
            assert(s.push(a)[i] == b);
        }
        if b == a { assert(s.push(a)[s.len() as int] == b); }
        if s.push(a).contains(b) {
            let i = choose|i: int| 0 <= i < s.len() + 1 && s.push(a)[i] == b;
            if i < s.len() { assert(s[i] == b); }
        }
    }
}


// ---------------------------------------------------------------- executable helpers

pub open spec fn rows_are(rows: Seq<Vec<usize>>, g: Graph) -> bool {
    &&& rows.len() == g.len()
    &&& forall|u: int| 0 <= u < g.len() ==> (#[trigger] rows[u])@ == g[u]
}

pub open spec fn marks_are(m: Seq<bool>, s: Seq<usize>) -> bool {
    forall|w: int| 0 <= w < m.len() ==> (#[trigger] m[w] <==> s.contains(w as usize))
}

pub open spec fn below(s: Seq<usize>, n: int) -> bool {
    forall|i: int| 0 <= i < s.len() ==> (#[trigger] s[i]) < n
}

/// `value` is the rank of a vertex in one of the two regions.
pub open spec fn rank_of_region(b: Seq<usize>, f: Seq<usize>, o: Seq<usize>, value: usize) -> bool {
    exists|a: usize| (b.contains(a) || f.contains(a)) && o[a as int] == value
}

pub open spec fn sorted_by(s: Seq<usize>, o: Seq<usize>) -> bool {
    forall|i: int, j: int| 0 <= i < j < s.len() ==> o[#[trigger] s[i] as int] < o[#[trigger] s[j] as int]
}

/// Clears the marks of `s`. Marks outside `s` must belong to `rest`.
fn clear_marks(mark: &mut Vec<bool>, s: &Vec<usize>, Ghost(rest): Ghost<Seq<usize>>)
    requires
        below(s@, old(mark)@.len() as int),
        forall|w: int| 0 <= w < old(mark)@.len() && #[trigger] old(mark)@[w]
            ==> s@.contains(w as usize) || rest.contains(w as usize),
    ensures
        final(mark)@.len() == old(mark)@.len(),
        forall|w: int| 0 <= w < final(mark)@.len() && #[trigger] final(mark)@[w] ==> rest.contains(w as usize),
{
    let mut i = 0;
    let len = mark.len();
    proof {
        assert(mark@.len() == len as int);
        assert forall|w: int| 0 <= w < mark@.len() && #[trigger] mark@[w] && !rest.contains(w as usize)
            implies exists|j: int| 0 <= j < s.len() && s@[j] as int == w by {
            assert(s@.contains(w as usize));
            let j = choose|j: int| 0 <= j < s@.len() && s@[j] == w as usize;
            assert(s@[j] as int == w);
        }
    }
    while i < s.len()
        invariant
            0 <= i <= s.len(), mark@.len() == old(mark)@.len(), below(s@, old(mark)@.len() as int),
            forall|w: int| 0 <= w < mark@.len() && #[trigger] mark@[w] && !rest.contains(w as usize)
                ==> exists|j: int| i <= j < s.len() && s@[j] as int == w,
        decreases s.len() - i,
    {
        let w = s[i];
        mark.set(w, false);
        i += 1;
    }
}

pub proof fn swap_keeps_elements(s: Seq<usize>, a: int, b: int)
    requires 0 <= a < s.len(), 0 <= b < s.len(), s.no_duplicates(),
    ensures ({
        let t = s.update(a, s[b]).update(b, s[a]);
        &&& t.len() == s.len()
        &&& t.no_duplicates()
        &&& forall|w: usize| #[trigger] t.contains(w) <==> s.contains(w)
    }),
{
    let t = s.update(a, s[b]).update(b, s[a]);
    let back = |i: int| if i == a { b } else if i == b { a } else { i };
    assert forall|i: int| 0 <= i < t.len() implies #[trigger] t[i] == s[back(i)] by {}
    assert forall|i: int, j: int| 0 <= i < t.len() && 0 <= j < t.len() && i != j implies t[i] != t[j] by {
        assert(t[i] == s[back(i)] && t[j] == s[back(j)]);
    }
    assert forall|w: usize| #[trigger] t.contains(w) <==> s.contains(w) by {
        if t.contains(w) {
            let i = choose|i: int| 0 <= i < t.len() && t[i] == w;
            assert(s[back(i)] == w);
        }
        if s.contains(w) {
            let i = choose|i: int| 0 <= i < s.len() && s[i] == w;
            assert(t[back(i)] == w);
        }
    }
}

/// Insertion sort by rank, used for short runs.
fn insertion_sort_by_rank(v: &mut Vec<usize>, rank: &Vec<usize>)
    requires old(v)@.no_duplicates(), below(old(v)@, rank@.len() as int), ranking(rank@, rank@.len() as int),
    ensures
        final(v)@.len() == old(v)@.len(), final(v)@.no_duplicates(), below(final(v)@, rank@.len() as int),
        forall|w: usize| #[trigger] final(v)@.contains(w) <==> old(v)@.contains(w),
        sorted_by(final(v)@, rank@),
{
    if v.len() < 2 { return; }
    let mut i: usize = 1;
    while i < v.len()
        invariant
            1 <= i <= v@.len(), v@.len() == old(v)@.len(), v@.no_duplicates(),
            below(v@, rank@.len() as int), ranking(rank@, rank@.len() as int),
            forall|w: usize| #[trigger] v@.contains(w) <==> old(v)@.contains(w),
            forall|a: int, b: int| 0 <= a < b < i ==> rank@[#[trigger] v@[a] as int] < rank@[#[trigger] v@[b] as int],
        decreases v@.len() - i,
    {
        let mut j: usize = i;
        while j > 0 && rank[v[j - 1]] > rank[v[j]]
            invariant
                0 <= j <= i < v@.len(), v@.len() == old(v)@.len(), v@.no_duplicates(),
                below(v@, rank@.len() as int), ranking(rank@, rank@.len() as int),
                forall|w: usize| #[trigger] v@.contains(w) <==> old(v)@.contains(w),
                forall|a: int, b: int| 0 <= a < b <= i && b != j
                    ==> rank@[#[trigger] v@[a] as int] < rank@[#[trigger] v@[b] as int],
            decreases j,
        {
            let ghost before = v@;
            proof { swap_keeps_elements(before, j - 1, j as int); }
            let low = v[j - 1];
            let high = v[j];
            v.set(j - 1, high);
            v.set(j, low);
            proof {
                assert(v@ == before.update(j - 1, before[j as int]).update(j as int, before[j - 1]));
                assert forall|a: int, b: int| 0 <= a < b <= i && b != j - 1
                    implies rank@[#[trigger] v@[a] as int] < rank@[#[trigger] v@[b] as int] by {
                    if b == j {
                        if a < j - 1 { assert(rank@[before[a] as int] < rank@[before[j - 1] as int]); }
                    } else if b > j {
                        if a == j { assert(rank@[before[j - 1] as int] < rank@[before[b] as int]); }
                        else if a == j - 1 { assert(rank@[before[j as int] as int] < rank@[before[b] as int]); }
                        else { assert(rank@[before[a] as int] < rank@[before[b] as int]); }
                    } else {
                        assert(rank@[before[a] as int] < rank@[before[b] as int]);
                    }
                }
            }
            j -= 1;
        }
        proof {
            assert forall|a: int, b: int| 0 <= a < b <= i
                implies rank@[#[trigger] v@[a] as int] < rank@[#[trigger] v@[b] as int] by {
                if b == j {
                    assert(v@[j - 1] != v@[j as int]);
                    assert(rank@[v@[j - 1] as int] != rank@[v@[j as int] as int]);
                    if a < j - 1 { assert(rank@[v@[a] as int] < rank@[v@[j - 1] as int]); }
                }
            }
        }
        i += 1;
    }
}

pub proof fn sorted_distinct(s: Seq<usize>, o: Seq<usize>)
    requires sorted_by(s, o),
    ensures s.no_duplicates(),
{
    assert forall|i: int, j: int| 0 <= i < s.len() && 0 <= j < s.len() && i != j implies s[i] != s[j] by {
        if i < j { assert(o[s[i] as int] < o[s[j] as int]); } else { assert(o[s[j] as int] < o[s[i] as int]); }
    }
}

/// Merges two sorted sequences of distinct vertices.
fn merge_sorted(a: &Vec<usize>, b: &Vec<usize>, rank: &Vec<usize>) -> (out: Vec<usize>)
    requires
        ranking(rank@, rank@.len() as int), below(a@, rank@.len() as int), below(b@, rank@.len() as int),
        sorted_by(a@, rank@), sorted_by(b@, rank@),
        forall|i: int, j: int| 0 <= i < a@.len() && 0 <= j < b@.len() ==> #[trigger] a@[i] != #[trigger] b@[j],
    ensures
        out@.len() == a@.len() + b@.len(), sorted_by(out@, rank@), out@.no_duplicates(),
        below(out@, rank@.len() as int),
        forall|w: usize| #[trigger] out@.contains(w) <==> (a@.contains(w) || b@.contains(w)),
{
    let mut out: Vec<usize> = Vec::new();
    let mut i: usize = 0;
    let mut j: usize = 0;
    while i < a.len() || j < b.len()
        invariant
            ranking(rank@, rank@.len() as int), below(a@, rank@.len() as int), below(b@, rank@.len() as int),
            sorted_by(a@, rank@), sorted_by(b@, rank@),
            forall|i: int, j: int| 0 <= i < a@.len() && 0 <= j < b@.len() ==> #[trigger] a@[i] != #[trigger] b@[j],
            i <= a@.len(), j <= b@.len(), out@.len() == i + j,
            sorted_by(out@, rank@), below(out@, rank@.len() as int),
            i < a@.len() ==> forall|p: int| 0 <= p < out@.len() ==> rank@[#[trigger] out@[p] as int] < rank@[a@[i as int] as int],
            j < b@.len() ==> forall|p: int| 0 <= p < out@.len() ==> rank@[#[trigger] out@[p] as int] < rank@[b@[j as int] as int],
            forall|p: int| 0 <= p < out@.len() ==> (exists|q: int| 0 <= q < i && a@[q] == #[trigger] out@[p])
                || (exists|q: int| 0 <= q < j && b@[q] == out@[p]),
            forall|q: int| 0 <= q < i ==> out@.contains(#[trigger] a@[q]),
            forall|q: int| 0 <= q < j ==> out@.contains(#[trigger] b@[q]),
        decreases a@.len() + b@.len() - i - j,
    {
        let take_a = j == b.len() || (i < a.len() && rank[a[i]] < rank[b[j]]);
        let ghost before = out@;
        let e = if take_a { a[i] } else { b[j] };
        proof {
            if take_a && j < b@.len() { assert(rank@[a@[i as int] as int] < rank@[b@[j as int] as int]); }
            if !take_a && i < a@.len() {
                assert(a@[i as int] != b@[j as int]);
                assert(rank@[a@[i as int] as int] != rank@[b@[j as int] as int]);
            }
        }
        out.push(e);
        proof {
            push_contains(before, e);
            assert(out@[out@.len() - 1] == e);
            assert forall|p: int, q: int| 0 <= p < q < out@.len()
                implies rank@[#[trigger] out@[p] as int] < rank@[#[trigger] out@[q] as int] by {
                if q < before.len() { assert(out@[p] == before[p] && out@[q] == before[q]); }
                else { assert(out@[p] == before[p]); }
            }
            assert forall|p: int| 0 <= p < out@.len() implies (#[trigger] out@[p]) < rank@.len() by {
                if p < before.len() { assert(out@[p] == before[p]); }
            }
        }
        if take_a {
            proof {
                if i + 1 < a@.len() { assert(rank@[a@[i as int] as int] < rank@[a@[i + 1] as int]); }
                assert forall|p: int| 0 <= p < out@.len() implies (exists|q: int| 0 <= q < i + 1 && a@[q] == #[trigger] out@[p])
                    || (exists|q: int| 0 <= q < j && b@[q] == out@[p]) by {
                    if p < before.len() { assert(out@[p] == before[p]); } else { assert(a@[i as int] == out@[p]); }
                }
                assert forall|q: int| 0 <= q < i + 1 implies out@.contains(#[trigger] a@[q]) by {
                    if q < i { assert(before.contains(a@[q])); }
                }
                assert forall|q: int| 0 <= q < j implies out@.contains(#[trigger] b@[q]) by {
                    assert(before.contains(b@[q]));
                }
            }
            i += 1;
        } else {
            proof {
                if j + 1 < b@.len() { assert(rank@[b@[j as int] as int] < rank@[b@[j + 1] as int]); }
                assert forall|p: int| 0 <= p < out@.len() implies (exists|q: int| 0 <= q < i && a@[q] == #[trigger] out@[p])
                    || (exists|q: int| 0 <= q < j + 1 && b@[q] == out@[p]) by {
                    if p < before.len() { assert(out@[p] == before[p]); } else { assert(b@[j as int] == out@[p]); }
                }
                assert forall|q: int| 0 <= q < i implies out@.contains(#[trigger] a@[q]) by {
                    assert(before.contains(a@[q]));
                }
                assert forall|q: int| 0 <= q < j + 1 implies out@.contains(#[trigger] b@[q]) by {
                    if q < j { assert(before.contains(b@[q])); }
                }
            }
            j += 1;
        }
    }
    proof {
        sorted_distinct(out@, rank@);
        assert forall|w: usize| #[trigger] out@.contains(w) <==> (a@.contains(w) || b@.contains(w)) by {
            if out@.contains(w) {
                let p = choose|p: int| 0 <= p < out@.len() && out@[p] == w;
                if exists|q: int| 0 <= q < i && a@[q] == out@[p] {
                    let q = choose|q: int| 0 <= q < i && a@[q] == out@[p];
                    assert(a@.contains(a@[q]));
                } else {
                    let q = choose|q: int| 0 <= q < j && b@[q] == out@[p];
                    assert(b@.contains(b@[q]));
                }
            }
            if a@.contains(w) { let q = choose|q: int| 0 <= q < a@.len() && a@[q] == w; assert(out@.contains(a@[q])); }
            if b@.contains(w) { let q = choose|q: int| 0 <= q < b@.len() && b@[q] == w; assert(out@.contains(b@[q])); }
        }
    }
    out
}

/// Checks for an ascending run in one pass, stopping at the first descent.
fn ascending_run(v: &Vec<usize>, rank: &Vec<usize>) -> (ascending: bool)
    requires below(v@, rank@.len() as int),
    ensures ascending ==> sorted_by(v@, rank@),
{
    let mut i: usize = 1;
    while i < v.len()
        invariant
            1 <= i, below(v@, rank@.len() as int),
            forall|a: int, b: int| 0 <= a < b < i && b < v@.len() ==> rank@[#[trigger] v@[a] as int] < rank@[#[trigger] v@[b] as int],
        decreases v@.len() - i,
    {
        if rank[v[i - 1]] >= rank[v[i]] {
            return false;
        }
        proof {
            assert forall|a: int, b: int| 0 <= a < b < i + 1 && b < v@.len()
                implies rank@[#[trigger] v@[a] as int] < rank@[#[trigger] v@[b] as int] by {
                if b == i && a < i - 1 { assert(rank@[v@[a] as int] < rank@[v@[i - 1] as int]); }
            }
        }
        i += 1;
    }
    true
}

pub open spec fn descending_by(s: Seq<usize>, o: Seq<usize>) -> bool {
    forall|i: int, j: int| 0 <= i < j < s.len() ==> o[#[trigger] s[i] as int] > o[#[trigger] s[j] as int]
}

/// Checks for a strictly descending run in one pass, stopping at the first ascent.
fn descending_run(v: &Vec<usize>, rank: &Vec<usize>) -> (descending: bool)
    requires below(v@, rank@.len() as int),
    ensures descending ==> descending_by(v@, rank@),
{
    let mut i: usize = 1;
    while i < v.len()
        invariant
            1 <= i, below(v@, rank@.len() as int),
            forall|a: int, b: int| 0 <= a < b < i && b < v@.len() ==> rank@[#[trigger] v@[a] as int] > rank@[#[trigger] v@[b] as int],
        decreases v@.len() - i,
    {
        if rank[v[i - 1]] <= rank[v[i]] {
            return false;
        }
        proof {
            assert forall|a: int, b: int| 0 <= a < b < i + 1 && b < v@.len()
                implies rank@[#[trigger] v@[a] as int] > rank@[#[trigger] v@[b] as int] by {
                if b == i && a < i - 1 { assert(rank@[v@[a] as int] > rank@[v@[i - 1] as int]); }
            }
        }
        i += 1;
    }
    true
}

/// Reverses a descending run into an ascending one.
fn reverse_run(v: &Vec<usize>, Ghost(rank): Ghost<Seq<usize>>) -> (s: Vec<usize>)
    requires descending_by(v@, rank),
    ensures
        s@.len() == v@.len(), sorted_by(s@, rank),
        forall|k: int| 0 <= k < s@.len() ==> #[trigger] s@[k] == v@[v@.len() - 1 - k],
        forall|w: usize| #[trigger] s@.contains(w) <==> v@.contains(w),
{
    let mut s: Vec<usize> = Vec::new();
    let mut i = v.len();
    while i > 0
        invariant
            i <= v@.len(), s@.len() == v@.len() - i,
            forall|k: int| 0 <= k < s@.len() ==> #[trigger] s@[k] == v@[v@.len() - 1 - k],
        decreases i,
    {
        i -= 1;
        s.push(v[i]);
    }
    proof {
        let n = v@.len() as int;
        assert forall|a: int, b: int| 0 <= a < b < s@.len() implies rank[#[trigger] s@[a] as int] < rank[#[trigger] s@[b] as int] by {
            assert(rank[v@[n - 1 - b] as int] > rank[v@[n - 1 - a] as int]);
        }
        assert forall|w: usize| #[trigger] s@.contains(w) <==> v@.contains(w) by {
            if s@.contains(w) { let k = choose|k: int| 0 <= k < s@.len() && s@[k] == w; assert(v@[n - 1 - k] == w); }
            if v@.contains(w) { let k = choose|k: int| 0 <= k < n && v@[k] == w; assert(s@[n - 1 - k] == w); }
        }
    }
    s
}

/// Runs this short are sorted by insertion.
const SMALL_SORT: usize = 16;

/// Merge sort by rank, O(n log n) for the affected regions. Each level first
/// checks in one pass for an ascending or descending run.
fn sort_by_rank(v: Vec<usize>, rank: &Vec<usize>) -> (s: Vec<usize>)
    requires v@.no_duplicates(), below(v@, rank@.len() as int), ranking(rank@, rank@.len() as int),
    ensures
        s@.len() == v@.len(), s@.no_duplicates(), below(s@, rank@.len() as int),
        forall|w: usize| #[trigger] s@.contains(w) <==> v@.contains(w),
        sorted_by(s@, rank@),
    decreases v@.len(),
{
    // Ordered input, common in search discovery order, takes one pass.
    if ascending_run(&v, rank) {
        proof { sorted_distinct(v@, rank@); }
        return v;
    }
    if descending_run(&v, rank) {
        let s = reverse_run(&v, Ghost(rank@));
        proof {
            sorted_distinct(s@, rank@);
            assert forall|k: int| 0 <= k < s@.len() implies (#[trigger] s@[k]) < rank@.len() by {
                assert(s@[k] == v@[v@.len() - 1 - k]);
            }
        }
        return s;
    }
    let mut v = v;
    if v.len() <= SMALL_SORT {
        insertion_sort_by_rank(&mut v, rank);
        return v;
    }
    let ghost whole = v@;
    let mid = v.len() / 2;
    let right = v.split_off(mid);
    let ghost left0 = v@;
    let ghost right0 = right@;
    proof {
        assert(left0 =~= whole.subrange(0, mid as int));
        assert(right0 =~= whole.subrange(mid as int, whole.len() as int));
        assert forall|p: int, q: int| 0 <= p < left0.len() && 0 <= q < left0.len() && p != q implies left0[p] != left0[q] by {
            assert(left0[p] == whole[p] && left0[q] == whole[q]);
        }
        assert forall|p: int, q: int| 0 <= p < right0.len() && 0 <= q < right0.len() && p != q implies right0[p] != right0[q] by {
            assert(right0[p] == whole[p + mid] && right0[q] == whole[q + mid]);
        }
        assert forall|p: int| 0 <= p < left0.len() implies (#[trigger] left0[p]) < rank@.len() by { assert(left0[p] == whole[p]); }
        assert forall|p: int| 0 <= p < right0.len() implies (#[trigger] right0[p]) < rank@.len() by { assert(right0[p] == whole[p + mid]); }
    }
    let left = sort_by_rank(v, rank);
    let right = sort_by_rank(right, rank);
    proof {
        // The halves came from disjoint positions of a duplicate-free sequence.
        assert forall|i: int, j: int| 0 <= i < left@.len() && 0 <= j < right@.len() implies #[trigger] left@[i] != #[trigger] right@[j] by {
            assert(left@.contains(left@[i]) && right@.contains(right@[j]));
            assert(left0.contains(left@[i]) && right0.contains(right@[j]));
            let p = choose|p: int| 0 <= p < left0.len() && left0[p] == left@[i];
            let q = choose|q: int| 0 <= q < right0.len() && right0[q] == right@[j];
            assert(left0[p] == whole[p] && right0[q] == whole[q + mid]);
        }
    }
    let s = merge_sorted(&left, &right, rank);
    proof {
        assert forall|w: usize| #[trigger] s@.contains(w) <==> whole.contains(w) by {
            if whole.contains(w) {
                let p = choose|p: int| 0 <= p < whole.len() && whole[p] == w;
                if p < mid { assert(left0[p] == w); assert(left0.contains(w)); assert(left@.contains(w)); }
                else { assert(right0[p - mid] == w); assert(right0.contains(w)); assert(right@.contains(w)); }
            }
            if left@.contains(w) {
                assert(left0.contains(w));
                let p = choose|p: int| 0 <= p < left0.len() && left0[p] == w;
                assert(whole[p] == w);
            }
            if right@.contains(w) {
                assert(right0.contains(w));
                let p = choose|p: int| 0 <= p < right0.len() && right0[p] == w;
                assert(whole[p + mid] == w);
            }
        }
    }
    s
}

/// Merges the ranks of two disjoint sorted regions. The ghost positions show
/// that the merged rank at a backward index is no later than that vertex's own
/// rank, and that the rank at a forward index after the backward block is no
/// earlier than its own.
fn merge_ranks(b: &Vec<usize>, f: &Vec<usize>, rank: &Vec<usize>) -> (r: Vec<usize>)
    requires
        ranking(rank@, rank@.len() as int), below(b@, rank@.len() as int), below(f@, rank@.len() as int),
        sorted_by(b@, rank@), sorted_by(f@, rank@),
        forall|i: int, j: int| 0 <= i < b@.len() && 0 <= j < f@.len() ==> #[trigger] b@[i] != #[trigger] f@[j],
    ensures
        r@.len() == b@.len() + f@.len(),
        forall|i: int, j: int| 0 <= i < j < r@.len() ==> #[trigger] r@[i] < #[trigger] r@[j],
        forall|k: int| 0 <= k < b@.len() ==> #[trigger] r@[k] <= rank@[b@[k] as int],
        forall|k: int| 0 <= k < f@.len() ==> rank@[f@[k] as int] <= #[trigger] r@[b@.len() + k],
        forall|k: int| 0 <= k < r@.len() ==> rank_of_region(b@, f@, rank@, #[trigger] r@[k]),
{
    let mut r: Vec<usize> = Vec::new();
    let mut i: usize = 0;
    let mut j: usize = 0;
    let ghost mut pb: Seq<int> = Seq::empty();
    let ghost mut pf: Seq<int> = Seq::empty();
    while i < b.len() || j < f.len()
        invariant
            ranking(rank@, rank@.len() as int), below(b@, rank@.len() as int), below(f@, rank@.len() as int),
            sorted_by(b@, rank@), sorted_by(f@, rank@),
            forall|i: int, j: int| 0 <= i < b@.len() && 0 <= j < f@.len() ==> #[trigger] b@[i] != #[trigger] f@[j],
            i <= b@.len(), j <= f@.len(), r@.len() == i + j,
            forall|p: int, q: int| 0 <= p < q < r@.len() ==> #[trigger] r@[p] < #[trigger] r@[q],
            i < b@.len() ==> forall|p: int| 0 <= p < r@.len() ==> #[trigger] r@[p] < rank@[b@[i as int] as int],
            j < f@.len() ==> forall|p: int| 0 <= p < r@.len() ==> #[trigger] r@[p] < rank@[f@[j as int] as int],
            pb.len() == i, pf.len() == j,
            forall|k: int| 0 <= k < i ==> k <= #[trigger] pb[k] < r@.len() && r@[pb[k]] == rank@[b@[k] as int],
            forall|k: int| 0 <= k < j ==> #[trigger] pf[k] <= k + b@.len() && 0 <= pf[k] < r@.len()
                && r@[pf[k]] == rank@[f@[k] as int],
            forall|k: int| 0 <= k < r@.len() ==> rank_of_region(b@, f@, rank@, #[trigger] r@[k]),
        decreases b@.len() + f@.len() - i - j,
    {
        let take_b = j == f.len() || (i < b.len() && rank[b[i]] < rank[f[j]]);
        let ghost old_r = r@;
        if take_b {
            let a = b[i];
            proof {
                if j < f@.len() {
                    assert(b@[i as int] != f@[j as int]);
                    assert(rank@[a as int] != rank@[f@[j as int] as int]);
                }
                assert(b@.contains(a));
            }
            r.push(rank[a]);
            proof {
                pb = pb.push((i + j) as int);
                if i + 1 < b@.len() { assert(rank@[b@[i as int] as int] < rank@[b@[i + 1] as int]); }
                assert forall|k: int| 0 <= k < r@.len() implies rank_of_region(b@, f@, rank@, #[trigger] r@[k]) by {
                    if k < old_r.len() { assert(r@[k] == old_r[k]); } else { assert(r@[k] == rank@[a as int]); }
                }
            }
            i += 1;
        } else {
            let a = f[j];
            proof {
                if i < b@.len() {
                    assert(b@[i as int] != f@[j as int]);
                    assert(rank@[a as int] != rank@[b@[i as int] as int]);
                }
                assert(f@.contains(a));
            }
            r.push(rank[a]);
            proof {
                pf = pf.push((i + j) as int);
                if j + 1 < f@.len() { assert(rank@[f@[j as int] as int] < rank@[f@[j + 1] as int]); }
                assert forall|k: int| 0 <= k < r@.len() implies rank_of_region(b@, f@, rank@, #[trigger] r@[k]) by {
                    if k < old_r.len() { assert(r@[k] == old_r[k]); } else { assert(r@[k] == rank@[a as int]); }
                }
            }
            j += 1;
        }
    }
    proof {
        assert forall|k: int| 0 <= k < b@.len() implies #[trigger] r@[k] <= rank@[b@[k] as int] by {
            if k < pb[k] { assert(r@[k] < r@[pb[k]]); }
        }
        assert forall|k: int| 0 <= k < f@.len() implies rank@[f@[k] as int] <= #[trigger] r@[b@.len() + k] by {
            if pf[k] < b@.len() + k { assert(r@[pf[k]] < r@[b@.len() + k]); }
        }
    }
    r
}


// ---------------------------------------------------------------- affected regions

/// Every successor of `u` avoids `x`, and is marked when its rank is below `x`'s.
pub open spec fn forward_closed(g: Graph, o: Seq<usize>, m: Seq<bool>, u: int, x: int) -> bool {
    forall|k: int| 0 <= k < g[u].len() ==> {
        let v = #[trigger] g[u][k];
        v as int != x && (o[v as int] < o[x] ==> m[v as int])
    }
}

/// The vertices that `y` reaches through ranks below `x`'s: Pearce and Kelly's
/// forward set. It never reaches `x`, so the new edge closes no cycle.
pub open spec fn forward_region(g: Graph, o: Seq<usize>, f: Seq<usize>, x: int, y: int) -> bool {
    &&& f.no_duplicates()
    &&& f.contains(y as usize)
    &&& forall|i: int| 0 <= i < f.len() ==> (#[trigger] f[i]) < g.len() && o[y] <= o[f[i] as int] < o[x]
    &&& forall|i: int, k: int| 0 <= i < f.len() && 0 <= k < g[f[i] as int].len() ==> {
            let v = #[trigger] g[f[i] as int][k];
            v as int != x && (o[v as int] < o[x] ==> f.contains(v))
        }
}

/// Every predecessor of `w` with rank above `y`'s is marked.
pub open spec fn backward_closed(p: Graph, o: Seq<usize>, m: Seq<bool>, w: int, y: int) -> bool {
    forall|j: int| 0 <= j < p[w].len() ==> {
        let u = #[trigger] p[w][j];
        o[y] < o[u as int] ==> m[u as int]
    }
}

/// The vertices that reach `x` through ranks above `y`'s: the backward set.
pub open spec fn backward_region(p: Graph, o: Seq<usize>, f: Seq<usize>, b: Seq<usize>, x: int, y: int) -> bool {
    &&& b.no_duplicates()
    &&& b.contains(x as usize)
    &&& forall|i: int| 0 <= i < b.len() ==> (#[trigger] b[i]) < p.len() && o[y] < o[b[i] as int] <= o[x]
            && !f.contains(b[i])
    &&& forall|i: int, j: int| 0 <= i < b.len() && 0 <= j < p[b[i] as int].len() ==> {
            let u = #[trigger] p[b[i] as int][j];
            o[y] < o[u as int] ==> (f.contains(u) || b.contains(u))
        }
}

pub open spec fn none_marked(m: Seq<bool>) -> bool {
    forall|w: int| 0 <= w < m.len() ==> !(#[trigger] m[w])
}

#[verifier::loop_isolation(false)]
fn search_forward(succ: &Vec<Vec<usize>>, rank: &Vec<usize>, mark: &mut Vec<bool>, x: usize, y: usize,
    Ghost(g): Ghost<Graph>) -> (found: Option<Vec<usize>>)
    requires
        rows_are(succ@, g), closed(g), ranking(rank@, g.len() as int), topological(g, rank@),
        old(mark)@.len() == g.len(), none_marked(old(mark)@),
        x < g.len(), y < g.len(), rank@[y as int] < rank@[x as int],
    ensures
        final(mark)@.len() == g.len(),
        match found {
            None => reaches(g, y as int, x as int) && none_marked(final(mark)@),
            Some(f) => forward_region(g, rank@, f@, x as int, y as int) && marks_are(final(mark)@, f@),
        },
{
    let ub = rank[x];
    let len = mark.len();
    let mut f: Vec<usize> = Vec::new();
    f.push(y);
    mark.set(y, true);
    let mut stack: Vec<usize> = Vec::new();
    stack.push(y);
    proof {
        reach_self(g, y as int);
        assert(mark@.len() == len as int);
        push_contains(Seq::empty(), y);
        assert(f@ =~= seq![y]);
        assert(f@[0] == y);
        assert forall|w: int| 0 <= w < mark@.len() implies (#[trigger] mark@[w] <==> f@.contains(w as usize)) by {
            if w == y as int { assert(f@[0] == y); }
            else if f@.contains(w as usize) { assert(f@[0] == w as usize); }
        }
    }
    while stack.len() > 0
        invariant
            mark@.len() == g.len(), marks_are(mark@, f@),
            f@.no_duplicates(), f@.contains(y), below(f@, g.len() as int),
            forall|i: int| 0 <= i < f@.len() ==> rank@[y as int] <= rank@[#[trigger] f@[i] as int] < ub,
            forall|i: int| 0 <= i < f@.len() ==> reaches(g, y as int, #[trigger] f@[i] as int),
            forall|i: int| 0 <= i < stack@.len() ==> f@.contains(#[trigger] stack@[i]),
            forall|i: int| 0 <= i < f@.len() && !stack@.contains(#[trigger] f@[i])
                ==> forward_closed(g, rank@, mark@, f@[i] as int, x as int),
        decreases g.len() - f@.len(), stack@.len(),
    {
        proof { distinct_bounded(f@, g.len() as int); }
        let ghost f0 = f@.len();
        let ghost s0 = stack@.len();
        let ghost stack0 = stack@;
        let u = stack.pop().unwrap();
        proof {
            assert(stack@ =~= stack0.drop_last());
            assert(stack0[stack0.len() - 1] == u);
            assert(f@.contains(u));
            let iu = choose|iu: int| 0 <= iu < f@.len() && f@[iu] == u;
            assert(u < g.len());
            assert forall|i: int| 0 <= i < f@.len() && !stack@.contains(#[trigger] f@[i]) && f@[i] != u
                implies forward_closed(g, rank@, mark@, f@[i] as int, x as int) by {
                if stack0.contains(f@[i]) {
                    let t = choose|t: int| 0 <= t < stack0.len() && stack0[t] == f@[i];
                    if t < stack0.len() - 1 { assert(stack@[t] == f@[i]); }
                }
            }
        }
        let row = &succ[u];
        proof { assert(row@ == g[u as int]); }
        let mut k: usize = 0;
        while k < row.len()
            invariant
                0 <= k <= row@.len(), row@ == g[u as int], u < g.len(), f@.contains(u),
                mark@.len() == g.len(), marks_are(mark@, f@),
                f@.no_duplicates(), f@.contains(y), below(f@, g.len() as int),
                forall|i: int| 0 <= i < f@.len() ==> rank@[y as int] <= rank@[#[trigger] f@[i] as int] < ub,
                forall|i: int| 0 <= i < f@.len() ==> reaches(g, y as int, #[trigger] f@[i] as int),
                forall|i: int| 0 <= i < stack@.len() ==> f@.contains(#[trigger] stack@[i]),
                forall|i: int| 0 <= i < f@.len() && !stack@.contains(#[trigger] f@[i]) && f@[i] != u
                    ==> forward_closed(g, rank@, mark@, f@[i] as int, x as int),
                forall|kk: int| 0 <= kk < k ==> {
                    let v = #[trigger] g[u as int][kk];
                    v != x && (rank@[v as int] < ub ==> mark@[v as int])
                },
                f@.len() >= f0, stack@.len() + f0 == s0 - 1 + f@.len(),
            decreases row@.len() - k,
        {
            let v = row[k];
            proof { assert(v == g[u as int][k as int]); assert(v < g.len()); }
            if v == x {
                proof {
                    let iu = choose|iu: int| 0 <= iu < f@.len() && f@[iu] == u;
                    assert(reaches(g, y as int, f@[iu] as int));
                    assert(edge(g, u as int, x as int));
                    reach_step(g, y as int, u as int, x as int);
                }
                clear_marks(mark, &f, Ghost(Seq::empty()));
                return None;
            }
            if !mark[v] && rank[v] < ub {
                let ghost before_mark = mark@;
                let ghost before_f = f@;
                let ghost before_stack = stack@;
                mark.set(v, true);
                f.push(v);
                stack.push(v);
                proof {
                    push_contains(before_f, v);
                    push_contains(before_stack, v);
                    assert(!before_f.contains(v));
                    let iu = choose|iu: int| 0 <= iu < before_f.len() && before_f[iu] == u;
                    assert(reaches(g, y as int, before_f[iu] as int));
                    assert(edge(g, u as int, v as int));
                    reach_step(g, y as int, u as int, v as int);
                    assert(f@[f@.len() - 1] == v);
                    assert forall|a: int, c: int| 0 <= a < f@.len() && 0 <= c < f@.len() && a != c
                        implies f@[a] != f@[c] by {
                        if a < before_f.len() && c < before_f.len() { assert(f@[a] == before_f[a] && f@[c] == before_f[c]); }
                        else if a < before_f.len() { assert(f@[a] == before_f[a] && before_f.contains(f@[a])); }
                        else if c < before_f.len() { assert(f@[c] == before_f[c] && before_f.contains(f@[c])); }
                    }
                    assert forall|i: int| 0 <= i < f@.len() implies reaches(g, y as int, #[trigger] f@[i] as int) by {
                        if i < before_f.len() { assert(f@[i] == before_f[i]); }
                    }
                    assert forall|i: int| 0 <= i < f@.len() && !stack@.contains(#[trigger] f@[i]) && f@[i] != u
                        implies forward_closed(g, rank@, mark@, f@[i] as int, x as int) by {
                        if i < before_f.len() {
                            assert(f@[i] == before_f[i]);
                            assert(!before_stack.contains(before_f[i]));
                            assert(forward_closed(g, rank@, before_mark, f@[i] as int, x as int));
                        }
                    }
                    assert forall|i: int| 0 <= i < stack@.len() implies f@.contains(#[trigger] stack@[i]) by {
                        if i < before_stack.len() { assert(stack@[i] == before_stack[i]); assert(before_f.contains(stack@[i])); }
                    }
                }
            }
            k += 1;
        }
        proof {
            assert(forward_closed(g, rank@, mark@, u as int, x as int));
            distinct_bounded(f@, g.len() as int);
        }
    }
    proof {
        assert forall|i: int, k: int| 0 <= i < f@.len() && 0 <= k < g[f@[i] as int].len() implies {
            let v = #[trigger] g[f@[i] as int][k];
            v as int != x && (rank@[v as int] < rank@[x as int] ==> f@.contains(v))
        } by {
            assert(!stack@.contains(f@[i]));
            assert(forward_closed(g, rank@, mark@, f@[i] as int, x as int));
            let v = g[f@[i] as int][k];
            assert(v < g.len());
        }
    }
    Some(f)
}


pub open spec fn marks_either(m: Seq<bool>, f: Seq<usize>, b: Seq<usize>) -> bool {
    forall|w: int| 0 <= w < m.len() ==> (#[trigger] m[w] <==> (f.contains(w as usize) || b.contains(w as usize)))
}

pub proof fn disjoint_union_bounded(f: Seq<usize>, b: Seq<usize>, n: int)
    requires n >= 0, f.no_duplicates(), b.no_duplicates(), below(f, n), below(b, n),
        forall|i: int| 0 <= i < b.len() ==> !f.contains(#[trigger] b[i]),
    ensures f.len() + b.len() <= n,
{
    let c = f + b;
    assert forall|i: int, j: int| 0 <= i < c.len() && 0 <= j < c.len() && i != j implies c[i] != c[j] by {
        if i < f.len() && j >= f.len() { assert(c[i] == f[i] && c[j] == b[j - f.len()]); assert(f.contains(c[i])); }
        else if j < f.len() && i >= f.len() { assert(c[j] == f[j] && c[i] == b[i - f.len()]); assert(f.contains(c[j])); }
    }
    assert forall|i: int| 0 <= i < c.len() implies (#[trigger] c[i]) < n by {
        if i < f.len() { assert(c[i] == f[i]); } else { assert(c[i] == b[i - f.len()]); }
    }
    distinct_bounded(c, n);
}

#[verifier::loop_isolation(false)]
fn search_backward(pred: &Vec<Vec<usize>>, rank: &Vec<usize>, mark: &mut Vec<bool>, x: usize, y: usize,
    f: &Vec<usize>, Ghost(g): Ghost<Graph>, Ghost(p): Ghost<Graph>) -> (b: Vec<usize>)
    requires
        rows_are(pred@, p), closed(p), closed(g), mirrors(g, p), ranking(rank@, g.len() as int),
        topological(g, rank@), old(mark)@.len() == g.len(), marks_are(old(mark)@, f@),
        x < g.len(), y < g.len(), rank@[y as int] < rank@[x as int],
        forward_region(g, rank@, f@, x as int, y as int),
    ensures
        final(mark)@.len() == g.len(),
        backward_region(p, rank@, f@, b@, x as int, y as int),
        marks_either(final(mark)@, f@, b@),
{
    let lb = rank[y];
    let len = mark.len();
    proof {
        assert(mark@.len() == len as int);
        if f@.contains(x) {
            let i = choose|i: int| 0 <= i < f@.len() && f@[i] == x;
            assert(rank@[f@[i] as int] < rank@[x as int]);
        }
    }
    let mut b: Vec<usize> = Vec::new();
    b.push(x);
    mark.set(x, true);
    let mut stack: Vec<usize> = Vec::new();
    stack.push(x);
    proof {
        assert(b@ =~= seq![x]);
        assert(b@[0] == x);
        assert forall|w: int| 0 <= w < mark@.len()
            implies (#[trigger] mark@[w] <==> (f@.contains(w as usize) || b@.contains(w as usize))) by {
            if b@.contains(w as usize) { let i = choose|i: int| 0 <= i < b@.len() && b@[i] == w as usize; assert(i == 0); }
            if w == x as int { assert(b@[0] == x); }
        }
    }
    while stack.len() > 0
        invariant
            mark@.len() == g.len(), marks_either(mark@, f@, b@),
            b@.no_duplicates(), b@.contains(x), below(b@, g.len() as int),
            forall|i: int| 0 <= i < b@.len() ==> lb < rank@[#[trigger] b@[i] as int] <= rank@[x as int]
                && !f@.contains(b@[i]),
            forall|i: int| 0 <= i < stack@.len() ==> b@.contains(#[trigger] stack@[i]),
            forall|i: int| 0 <= i < b@.len() && !stack@.contains(#[trigger] b@[i])
                ==> backward_closed(p, rank@, mark@, b@[i] as int, y as int),
        decreases g.len() - f@.len() - b@.len(), stack@.len(),
    {
        proof { disjoint_union_bounded(f@, b@, g.len() as int); }
        let ghost b0 = b@.len();
        let ghost s0 = stack@.len();
        let ghost stack0 = stack@;
        let w = stack.pop().unwrap();
        proof {
            assert(stack@ =~= stack0.drop_last());
            assert(stack0[stack0.len() - 1] == w);
            assert(b@.contains(w));
            assert forall|i: int| 0 <= i < b@.len() && !stack@.contains(#[trigger] b@[i]) && b@[i] != w
                implies backward_closed(p, rank@, mark@, b@[i] as int, y as int) by {
                if stack0.contains(b@[i]) {
                    let t = choose|t: int| 0 <= t < stack0.len() && stack0[t] == b@[i];
                    if t < stack0.len() - 1 { assert(stack@[t] == b@[i]); }
                }
            }
        }
        let row = &pred[w];
        proof { assert(row@ == p[w as int]); }
        let mut j: usize = 0;
        while j < row.len()
            invariant
                0 <= j <= row@.len(), row@ == p[w as int], w < g.len(), b@.contains(w),
                mark@.len() == g.len(), marks_either(mark@, f@, b@),
                b@.no_duplicates(), b@.contains(x), below(b@, g.len() as int),
                forall|i: int| 0 <= i < b@.len() ==> lb < rank@[#[trigger] b@[i] as int] <= rank@[x as int]
                    && !f@.contains(b@[i]),
                forall|i: int| 0 <= i < stack@.len() ==> b@.contains(#[trigger] stack@[i]),
                forall|i: int| 0 <= i < b@.len() && !stack@.contains(#[trigger] b@[i]) && b@[i] != w
                    ==> backward_closed(p, rank@, mark@, b@[i] as int, y as int),
                forall|jj: int| 0 <= jj < j ==> {
                    let u = #[trigger] p[w as int][jj];
                    lb < rank@[u as int] ==> mark@[u as int]
                },
                b@.len() >= b0, stack@.len() + b0 == s0 - 1 + b@.len(),
            decreases row@.len() - j,
        {
            let u = row[j];
            proof { assert(u == p[w as int][j as int]); assert(u < g.len()); }
            if !mark[u] && rank[u] > lb {
                let ghost before_mark = mark@;
                let ghost before_b = b@;
                let ghost before_stack = stack@;
                mark.set(u, true);
                b.push(u);
                stack.push(u);
                proof {
                    push_contains(before_b, u);
                    push_contains(before_stack, u);
                    assert(!before_b.contains(u) && !f@.contains(u));
                    assert(b@[b@.len() - 1] == u);
                    assert forall|a: int, c: int| 0 <= a < b@.len() && 0 <= c < b@.len() && a != c
                        implies b@[a] != b@[c] by {
                        if a < before_b.len() && c < before_b.len() { assert(b@[a] == before_b[a] && b@[c] == before_b[c]); }
                        else if a < before_b.len() { assert(b@[a] == before_b[a] && before_b.contains(b@[a])); }
                        else if c < before_b.len() { assert(b@[c] == before_b[c] && before_b.contains(b@[c])); }
                    }
                    assert forall|i: int| 0 <= i < b@.len() implies lb < rank@[#[trigger] b@[i] as int] <= rank@[x as int]
                        && !f@.contains(b@[i]) by {
                        if i < before_b.len() { assert(b@[i] == before_b[i]); }
                        else {
                            // A predecessor of a backward vertex is ranked below it.
                            assert(p[w as int][j as int] == u);
                            assert(edge(g, u as int, w as int));
                            let kk = choose|kk: int| 0 <= kk < g[u as int].len() && #[trigger] g[u as int][kk] as int == w as int;
                            assert(rank@[u as int] < rank@[g[u as int][kk] as int]);
                            let ib = choose|ib: int| 0 <= ib < before_b.len() && before_b[ib] == w;
                            assert(rank@[before_b[ib] as int] <= rank@[x as int]);
                            assert(b@[i] == u);
                        }
                    }
                    assert forall|i: int| 0 <= i < b@.len() && !stack@.contains(#[trigger] b@[i]) && b@[i] != w
                        implies backward_closed(p, rank@, mark@, b@[i] as int, y as int) by {
                        if i < before_b.len() {
                            assert(b@[i] == before_b[i]);
                            assert(!before_stack.contains(before_b[i]));
                            assert(backward_closed(p, rank@, before_mark, b@[i] as int, y as int));
                        }
                    }
                    assert forall|i: int| 0 <= i < stack@.len() implies b@.contains(#[trigger] stack@[i]) by {
                        if i < before_stack.len() { assert(stack@[i] == before_stack[i]); assert(before_b.contains(stack@[i])); }
                    }
                }
            }
            j += 1;
        }
        proof {
            assert(backward_closed(p, rank@, mark@, w as int, y as int));
            disjoint_union_bounded(f@, b@, g.len() as int);
        }
    }
    proof {
        assert forall|i: int, j: int| 0 <= i < b@.len() && 0 <= j < p[b@[i] as int].len() implies {
            let u = #[trigger] p[b@[i] as int][j];
            rank@[y as int] < rank@[u as int] ==> (f@.contains(u) || b@.contains(u))
        } by {
            assert(!stack@.contains(b@[i]));
            assert(backward_closed(p, rank@, mark@, b@[i] as int, y as int));
            let u = p[b@[i] as int][j];
            assert(u < g.len());
        }
    }
    b
}


// ---------------------------------------------------------------- reordering

pub open spec fn merged(o: Seq<usize>, f: Seq<usize>, b: Seq<usize>, r: Seq<usize>) -> bool {
    &&& r.len() == b.len() + f.len()
    &&& forall|i: int, j: int| 0 <= i < j < r.len() ==> #[trigger] r[i] < #[trigger] r[j]
    &&& forall|k: int| 0 <= k < b.len() ==> #[trigger] r[k] <= o[b[k] as int]
    &&& forall|k: int| 0 <= k < f.len() ==> o[f[k] as int] <= #[trigger] r[b.len() + k]
    &&& forall|k: int| 0 <= k < r.len() ==> rank_of_region(b, f, o, #[trigger] r[k])
}

/// The backward block takes the smallest merged ranks, then the forward block.
pub open spec fn reassigned(o0: Seq<usize>, o1: Seq<usize>, f: Seq<usize>, b: Seq<usize>, r: Seq<usize>) -> bool {
    &&& o1.len() == o0.len()
    &&& forall|j: int| 0 <= j < b.len() ==> o1[#[trigger] b[j] as int] == r[j]
    &&& forall|i: int| 0 <= i < f.len() ==> o1[#[trigger] f[i] as int] == r[b.len() + i]
    &&& forall|w: int| 0 <= w < o0.len() && !f.contains(w as usize) && !b.contains(w as usize)
        ==> #[trigger] o1[w] == o0[w]
}

proof fn sorted_index(s: Seq<usize>, o: Seq<usize>, i: int, j: int)
    requires sorted_by(s, o), 0 <= i < s.len(), 0 <= j < s.len(), o[s[i] as int] < o[s[j] as int],
    ensures i < j,
{
    if i > j { assert(o[s[j] as int] < o[s[i] as int]); }
}

pub proof fn index_of(s: Seq<usize>, w: int) -> (i: int)
    requires s.contains(w as usize), 0 <= w <= usize::MAX,
    ensures 0 <= i < s.len(), s[i] as int == w,
{
    choose|i: int| 0 <= i < s.len() && s[i] == w as usize
}

/// Common hypotheses of the reordering lemmas.
pub open spec fn reorder_inputs(g: Graph, p: Graph, o0: Seq<usize>, o1: Seq<usize>,
    f: Seq<usize>, b: Seq<usize>, r: Seq<usize>, x: int, y: int) -> bool {
    &&& closed(g) && mirrors(g, p) && g.len() <= usize::MAX
    &&& ranking(o0, g.len() as int) && topological(g, o0)
    &&& 0 <= x < g.len() && 0 <= y < g.len() && o0[y] < o0[x]
    &&& forward_region(g, o0, f, x, y) && backward_region(p, o0, f, b, x, y)
    &&& sorted_by(f, o0) && sorted_by(b, o0) && merged(o0, f, b, r) && reassigned(o0, o1, f, b, r)
}

/// Every merged rank lies in the window [rank[y], rank[x]] and belongs to an
/// affected vertex, so it differs from the rank of every unaffected vertex.
proof fn merged_window(g: Graph, p: Graph, o0: Seq<usize>, o1: Seq<usize>,
    f: Seq<usize>, b: Seq<usize>, r: Seq<usize>, x: int, y: int)
    requires reorder_inputs(g, p, o0, o1, f, b, r, x, y),
    ensures
        forall|k: int| 0 <= k < r.len() ==> o0[y] <= #[trigger] r[k] <= o0[x],
        forall|k: int, w: int| 0 <= k < r.len() && 0 <= w < g.len() && !f.contains(w as usize) && !b.contains(w as usize)
            ==> #[trigger] r[k] != #[trigger] o0[w],
{
    assert forall|k: int| 0 <= k < r.len() implies o0[y] <= #[trigger] r[k] <= o0[x] by {
        assert(rank_of_region(b, f, o0, r[k]));
        let a = choose|a: usize| (b.contains(a) || f.contains(a)) && o0[a as int] == r[k];
        if b.contains(a) { let i = index_of(b, a as int); assert(o0[b[i] as int] <= o0[x]); }
        else { let i = index_of(f, a as int); assert(o0[f[i] as int] < o0[x]); }
    }
    assert forall|k: int, w: int| 0 <= k < r.len() && 0 <= w < g.len() && !f.contains(w as usize) && !b.contains(w as usize)
        implies #[trigger] r[k] != #[trigger] o0[w] by {
        assert(rank_of_region(b, f, o0, r[k]));
        let a = choose|a: usize| (b.contains(a) || f.contains(a)) && o0[a as int] == r[k];
        if b.contains(a) { let i = index_of(b, a as int); assert(b[i] < g.len() && a as int != w); }
        else { let i = index_of(f, a as int); assert(f[i] < g.len() && a as int != w); }
    }
}

/// The position in the merged ranks that an affected vertex receives.
proof fn slot_of(o1: Seq<usize>, f: Seq<usize>, b: Seq<usize>, r: Seq<usize>, o0: Seq<usize>, w: int) -> (k: int)
    requires reassigned(o0, o1, f, b, r), r.len() == b.len() + f.len(), 0 <= w <= usize::MAX,
        b.contains(w as usize) || f.contains(w as usize),
    ensures 0 <= k < r.len(), o1[w] == r[k],
        b.contains(w as usize) ==> k < b.len() && b[k] as int == w,
        !b.contains(w as usize) ==> b.len() <= k && f[k - b.len()] as int == w,
{
    if b.contains(w as usize) {
        let j = index_of(b, w);
        assert(o1[b[j] as int] == r[j]);
        j
    } else {
        let i = index_of(f, w);
        assert(o1[f[i] as int] == r[b.len() + i]);
        b.len() + i
    }
}

proof fn reorder_ranking(g: Graph, p: Graph, o0: Seq<usize>, o1: Seq<usize>,
    f: Seq<usize>, b: Seq<usize>, r: Seq<usize>, x: int, y: int)
    requires reorder_inputs(g, p, o0, o1, f, b, r, x, y),
    ensures ranking(o1, g.len() as int),
{
    let n = g.len() as int;
    merged_window(g, p, o0, o1, f, b, r, x, y);
    assert forall|w: int| 0 <= w < n implies (#[trigger] o1[w]) < n by {
        if b.contains(w as usize) || f.contains(w as usize) {
            let k = slot_of(o1, f, b, r, o0, w);
            assert(r[k] <= o0[x]);
        } else { assert(o1[w] == o0[w]); }
    }
    assert forall|u: int, v: int| 0 <= u < n && 0 <= v < n && u != v implies #[trigger] o1[u] != #[trigger] o1[v] by {
        let ua = b.contains(u as usize) || f.contains(u as usize);
        let va = b.contains(v as usize) || f.contains(v as usize);
        if ua && va {
            let ku = slot_of(o1, f, b, r, o0, u);
            let kv = slot_of(o1, f, b, r, o0, v);
            if ku < kv { assert(r[ku] < r[kv]); } else if kv < ku { assert(r[kv] < r[ku]); }
        } else if ua {
            let ku = slot_of(o1, f, b, r, o0, u);
            assert(o1[v] == o0[v] && r[ku] != o0[v]);
        } else if va {
            let kv = slot_of(o1, f, b, r, o0, v);
            assert(o1[u] == o0[u] && r[kv] != o0[u]);
        } else {
            assert(o1[u] == o0[u] && o1[v] == o0[v]);
        }
    }
}

/// An edge leaving the forward set: its head is forward or ranked above x.
proof fn forward_tail_edge(g: Graph, p: Graph, o0: Seq<usize>, o1: Seq<usize>,
    f: Seq<usize>, b: Seq<usize>, r: Seq<usize>, x: int, y: int, u: int, k: int)
    requires reorder_inputs(g, p, o0, o1, f, b, r, x, y), 0 <= u < g.len(), 0 <= k < g[u].len(),
        f.contains(u as usize),
        forall|k: int| 0 <= k < r.len() ==> o0[y] <= #[trigger] r[k] <= o0[x],
    ensures o1[u] < o1[g[u][k] as int],
{
    let v = g[u][k] as int;
    let nb = b.len() as int;
    assert(o0[u] < o0[v] && 0 <= v < g.len());
    let iu = index_of(f, u);
    assert(g[f[iu] as int][k] as int == v);
    assert(v != x && (o0[v] < o0[x] ==> f.contains(v as usize)));
    assert(o1[u] == r[nb + iu]);
    assert(o0[v] != o0[x]);
    if f.contains(v as usize) {
        let iv = index_of(f, v);
        sorted_index(f, o0, iu, iv);
        assert(o1[v] == r[nb + iv]);
        assert(r[nb + iu] < r[nb + iv]);
    } else if b.contains(v as usize) {
        let jv = index_of(b, v);
        assert(o0[b[jv] as int] <= o0[x] && !f.contains(b[jv]));
    } else {
        assert(r[nb + iu] <= o0[x]);
        assert(o1[v] == o0[v]);
    }
}

/// An edge leaving the backward set: backward vertices only move down.
proof fn backward_tail_edge(g: Graph, p: Graph, o0: Seq<usize>, o1: Seq<usize>,
    f: Seq<usize>, b: Seq<usize>, r: Seq<usize>, x: int, y: int, u: int, k: int)
    requires reorder_inputs(g, p, o0, o1, f, b, r, x, y), 0 <= u < g.len(), 0 <= k < g[u].len(),
        b.contains(u as usize),
    ensures o1[u] < o1[g[u][k] as int],
{
    let v = g[u][k] as int;
    let nb = b.len() as int;
    assert(o0[u] < o0[v] && 0 <= v < g.len());
    let ju = index_of(b, u);
    assert(o1[u] == r[ju]);
    if f.contains(v as usize) {
        let iv = index_of(f, v);
        assert(o1[v] == r[nb + iv]);
        assert(r[ju] < r[nb + iv]);
    } else if b.contains(v as usize) {
        let jv = index_of(b, v);
        sorted_index(b, o0, ju, jv);
        assert(o1[v] == r[jv]);
        assert(r[ju] < r[jv]);
    } else {
        assert(r[ju] <= o0[b[ju] as int]);
        assert(o1[v] == o0[v]);
    }
}

/// An edge from an unaffected vertex: forward heads only move up, and a
/// backward head has an unaffected predecessor ranked below y.
proof fn outside_tail_edge(g: Graph, p: Graph, o0: Seq<usize>, o1: Seq<usize>,
    f: Seq<usize>, b: Seq<usize>, r: Seq<usize>, x: int, y: int, u: int, k: int)
    requires reorder_inputs(g, p, o0, o1, f, b, r, x, y), 0 <= u < g.len(), 0 <= k < g[u].len(),
        !f.contains(u as usize), !b.contains(u as usize),
        forall|k: int| 0 <= k < r.len() ==> o0[y] <= #[trigger] r[k] <= o0[x],
    ensures o1[u] < o1[g[u][k] as int],
{
    let v = g[u][k] as int;
    let nb = b.len() as int;
    assert(o0[u] < o0[v] && 0 <= v < g.len());
    assert(o1[u] == o0[u]);
    if f.contains(v as usize) {
        let iv = index_of(f, v);
        assert(o1[v] == r[nb + iv]);
        assert(o0[f[iv] as int] <= r[nb + iv]);
    } else if b.contains(v as usize) {
        let jv = index_of(b, v);
        assert(o1[v] == r[jv]);
        assert(edge(p, g[u][k] as int, u));
        let jj = choose|jj: int| 0 <= jj < p[v].len() && #[trigger] p[v][jj] as int == u;
        assert(p[b[jv] as int][jj] as int == u);
        assert(!(o0[y] < o0[u]));
        assert(f.contains(y as usize) && u != y);
        assert(o0[u] != o0[y]);
        assert(o0[y] <= r[jv]);
    } else {
        assert(o1[v] == o0[v]);
    }
}

proof fn reorder_keeps_edge(g: Graph, p: Graph, o0: Seq<usize>, o1: Seq<usize>,
    f: Seq<usize>, b: Seq<usize>, r: Seq<usize>, x: int, y: int, u: int, k: int)
    requires reorder_inputs(g, p, o0, o1, f, b, r, x, y), 0 <= u < g.len(), 0 <= k < g[u].len(),
    ensures o1[u] < o1[g[u][k] as int],
{
    merged_window(g, p, o0, o1, f, b, r, x, y);
    if f.contains(u as usize) { forward_tail_edge(g, p, o0, o1, f, b, r, x, y, u, k); }
    else if b.contains(u as usize) { backward_tail_edge(g, p, o0, o1, f, b, r, x, y, u, k); }
    else { outside_tail_edge(g, p, o0, o1, f, b, r, x, y, u, k); }
}

/// Pearce and Kelly's reordering: the vertices that reach `x` take the lowest
/// ranks of the affected window and keep their order, followed by the vertices
/// that `y` reaches. Every other rank is unchanged.
pub proof fn reorder_is_topological(g: Graph, p: Graph, o0: Seq<usize>, o1: Seq<usize>,
    f: Seq<usize>, b: Seq<usize>, r: Seq<usize>, x: int, y: int)
    requires reorder_inputs(g, p, o0, o1, f, b, r, x, y),
    ensures ranking(o1, g.len() as int), topological(with_edge(g, x, y), o1),
{
    reorder_ranking(g, p, o0, o1, f, b, r, x, y);
    let h = with_edge(g, x, y);
    assert forall|u: int, k: int| 0 <= u < h.len() && 0 <= k < h[u].len() implies o1[u] < o1[#[trigger] h[u][k] as int] by {
        if u == x && k == g[x].len() {
            let kx = slot_of(o1, f, b, r, o0, x);
            assert(f.contains(y as usize));
            let iy = index_of(f, y);
            assert(o1[f[iy] as int] == r[b.len() + iy]);
            assert(h[u][k] as int == y);
            assert(r[kx] < r[b.len() + iy]);
        } else {
            assert(h[u][k] == g[u][k]);
            reorder_keeps_edge(g, p, o0, o1, f, b, r, x, y, u, k);
        }
    }
}


/// Sorting keeps both regions, since each property is stated by membership.
pub proof fn sorting_keeps_regions(g: Graph, p: Graph, o0: Seq<usize>, f0: Seq<usize>, b0: Seq<usize>,
    f: Seq<usize>, b: Seq<usize>, x: int, y: int)
    requires
        forward_region(g, o0, f0, x, y), backward_region(p, o0, f0, b0, x, y),
        0 <= x < g.len(), 0 <= y < g.len(), g.len() <= usize::MAX, p.len() == g.len(),
        f.no_duplicates(), b.no_duplicates(),
        forall|w: usize| #[trigger] f.contains(w) <==> f0.contains(w),
        forall|w: usize| #[trigger] b.contains(w) <==> b0.contains(w),
    ensures forward_region(g, o0, f, x, y), backward_region(p, o0, f, b, x, y),
{

            assert forall|i: int| 0 <= i < f.len() implies (#[trigger] f[i]) < g.len()
                && o0[y] <= o0[f[i] as int] < o0[x] by {
                assert(f.contains(f[i]));
                assert(f0.contains(f[i]));
                let j = index_of(f0, f[i] as int);
            }
            assert forall|i: int, k: int| 0 <= i < f.len() && 0 <= k < g[f[i] as int].len() implies {
                let v = #[trigger] g[f[i] as int][k];
                v as int != x && (o0[v as int] < o0[x] ==> f.contains(v))
            } by {
                assert(f.contains(f[i]));
                assert(f0.contains(f[i]));
                let j = index_of(f0, f[i] as int);
                assert(g[f0[j] as int][k] == g[f[i] as int][k]);
                let v = g[f[i] as int][k];
                if o0[v as int] < o0[x] { assert(f0.contains(v)); }
            }
            assert forall|i: int| 0 <= i < b.len() implies (#[trigger] b[i]) < p.len()
                && o0[y] < o0[b[i] as int] <= o0[x] && !f.contains(b[i]) by {
                assert(b.contains(b[i]));
                assert(b0.contains(b[i]));
                let j = index_of(b0, b[i] as int);
                if f.contains(b[i]) { assert(f0.contains(b0[j])); }
            }
            assert forall|i: int, j: int| 0 <= i < b.len() && 0 <= j < p[b[i] as int].len() implies {
                let u = #[trigger] p[b[i] as int][j];
                o0[y] < o0[u as int] ==> (f.contains(u) || b.contains(u))
            } by {
                assert(b.contains(b[i]));
                assert(b0.contains(b[i]));
                let jb = index_of(b0, b[i] as int);
                assert(p[b0[jb] as int][j] == p[b[i] as int][j]);
                let u = p[b[i] as int][j];
                if o0[y] < o0[u as int] {
                    assert(f0.contains(u) || b0.contains(u));
                    if f0.contains(u) { assert(f.contains(u)); } else { assert(b.contains(u)); }
                }
            }
            assert(forward_region(g, o0, f, x, y));
            assert(backward_region(p, o0, f, b, x, y));
        
}

/// Gives the backward block the first merged ranks and the forward block the rest.
fn assign_ranks(rank: &mut Vec<usize>, b: &Vec<usize>, f: &Vec<usize>, r: &Vec<usize>, Ghost(n): Ghost<int>)
    requires
        old(rank)@.len() == n, r@.len() == b@.len() + f@.len(),
        b@.no_duplicates(), f@.no_duplicates(), below(b@, n), below(f@, n),
        forall|a: int, c: int| 0 <= a < b@.len() && 0 <= c < f@.len() ==> #[trigger] b@[a] != #[trigger] f@[c],
    ensures reassigned(old(rank)@, final(rank)@, f@, b@, r@),
{
    let ghost o0 = rank@;
    let len = rank.len();
    proof { assert(rank@.len() == len as int); }
    let nb = b.len();
    let total = r.len();
    proof { assert(r@.len() == total as int); }
    let mut j: usize = 0;
    while j < nb
        invariant
            j <= nb, nb == b@.len(), r@.len() == nb + f@.len(), rank@.len() == o0.len(),
            o0.len() == n, n <= usize::MAX, r@.len() <= usize::MAX,
            b@.no_duplicates(), below(b@, n), below(f@, n),
            forall|jj: int| 0 <= jj < j ==> rank@[#[trigger] b@[jj] as int] == r@[jj],
            forall|w: int| 0 <= w < o0.len() && !(exists|jj: int| 0 <= jj < j && b@[jj] as int == w)
                ==> #[trigger] rank@[w] == o0[w],
        decreases nb - j,
    {
        let ghost before = rank@;
        let w = b[j];
        rank.set(w, r[j]);
        proof {
            assert forall|jj: int| 0 <= jj < j + 1 implies rank@[#[trigger] b@[jj] as int] == r@[jj] by {
                if jj < j { assert(b@[jj] != b@[j as int]); assert(before[b@[jj] as int] == r@[jj]); }
            }
            assert forall|w2: int| 0 <= w2 < o0.len() && !(exists|jj: int| 0 <= jj < j + 1 && b@[jj] as int == w2)
                implies #[trigger] rank@[w2] == o0[w2] by {
                assert(w2 != w as int);
                assert(!(exists|jj: int| 0 <= jj < j && b@[jj] as int == w2));
            }
        }
        j += 1;
    }
    let mut i: usize = 0;
    while i < f.len()
        invariant
            i <= f@.len(), nb == b@.len(), r@.len() == nb + f@.len(), rank@.len() == o0.len(),
            o0.len() == n, n <= usize::MAX, r@.len() <= usize::MAX,
            f@.no_duplicates(), below(b@, n), below(f@, n),
            forall|a: int, c: int| 0 <= a < b@.len() && 0 <= c < f@.len() ==> #[trigger] b@[a] != #[trigger] f@[c],
            forall|jj: int| 0 <= jj < nb ==> rank@[#[trigger] b@[jj] as int] == r@[jj],
            forall|ii: int| 0 <= ii < i ==> rank@[#[trigger] f@[ii] as int] == r@[nb + ii],
            forall|w: int| 0 <= w < o0.len() && !b@.contains(w as usize)
                && !(exists|ii: int| 0 <= ii < i && f@[ii] as int == w)
                ==> #[trigger] rank@[w] == o0[w],
        decreases f@.len() - i,
    {
        let ghost before = rank@;
        let w = f[i];
        rank.set(w, r[nb + i]);
        proof {
            assert forall|jj: int| 0 <= jj < nb implies rank@[#[trigger] b@[jj] as int] == r@[jj] by {
                assert(b@[jj] != f@[i as int]);
            }
            assert forall|ii: int| 0 <= ii < i + 1 implies rank@[#[trigger] f@[ii] as int] == r@[nb + ii] by {
                if ii < i { assert(f@[ii] != f@[i as int]); }
            }
            assert forall|w2: int| 0 <= w2 < o0.len() && !b@.contains(w2 as usize)
                && !(exists|ii: int| 0 <= ii < i + 1 && f@[ii] as int == w2)
                implies #[trigger] rank@[w2] == o0[w2] by {
                assert(w2 != w as int);
                assert(!(exists|ii: int| 0 <= ii < i && f@[ii] as int == w2));
            }
        }
        i += 1;
    }
    proof {
        assert forall|w: int| 0 <= w < o0.len() && !f@.contains(w as usize) && !b@.contains(w as usize)
            implies #[trigger] rank@[w] == o0[w] by {
            if exists|ii: int| 0 <= ii < f@.len() && f@[ii] as int == w {
                let ii = choose|ii: int| 0 <= ii < f@.len() && f@[ii] as int == w;
                assert(f@.contains(f@[ii]));
            }
            if exists|jj: int| 0 <= jj < nb && b@[jj] as int == w {
                let jj = choose|jj: int| 0 <= jj < nb && b@[jj] as int == w;
                assert(b@.contains(b@[jj]));
            }
        }
    }
}

// ---------------------------------------------------------------- the structure

pub proof fn insert_keeps_mirrors(g: Graph, p: Graph, x: int, y: int)
    requires closed(g), closed(p), mirrors(g, p), 0 <= x < g.len(), 0 <= y < g.len(), g.len() <= usize::MAX,
    ensures ({
        let h = with_edge(g, x, y);
        let q = with_edge(p, y, x);
        closed(h) && closed(q) && mirrors(h, q)
    }),
{
    let h = with_edge(g, x, y);
    let q = with_edge(p, y, x);
    assert forall|u: int, v: int| edge(g, u, v) implies edge(h, u, v) by {
        let k = choose|k: int| 0 <= k < g[u].len() && #[trigger] g[u][k] as int == v;
        assert(h[u][k] == g[u][k]);
    }
    assert forall|u: int, v: int| edge(p, u, v) implies edge(q, u, v) by {
        let k = choose|k: int| 0 <= k < p[u].len() && #[trigger] p[u][k] as int == v;
        assert(q[u][k] == p[u][k]);
    }
    assert forall|u: int, k: int| 0 <= u < h.len() && 0 <= k < h[u].len() implies (#[trigger] h[u][k]) < h.len() by {
        if !(u == x && k == g[x].len()) { assert(h[u][k] == g[u][k]); }
    }
    assert forall|u: int, k: int| 0 <= u < q.len() && 0 <= k < q[u].len() implies (#[trigger] q[u][k]) < q.len() by {
        if !(u == y && k == p[y].len()) { assert(q[u][k] == p[u][k]); }
    }
    assert forall|u: int, k: int| 0 <= u < h.len() && 0 <= k < h[u].len() implies edge(q, #[trigger] h[u][k] as int, u) by {
        if u == x && k == g[x].len() {
            assert(q[y][p[y].len() as int] as int == x);
        } else {
            assert(h[u][k] == g[u][k]);
            assert(edge(p, g[u][k] as int, u));
        }
    }
    assert forall|v: int, j: int| 0 <= v < q.len() && 0 <= j < q[v].len() implies edge(h, #[trigger] q[v][j] as int, v) by {
        if v == y && j == p[y].len() {
            assert(h[x][g[x].len() as int] as int == y);
        } else {
            assert(q[v][j] == p[v][j]);
            assert(edge(g, p[v][j] as int, v));
        }
    }
}

/// Successor and predecessor lists of a dynamic DAG with a topological ranking.
pub struct DynamicOrder {
    pub succ: Vec<Vec<usize>>,
    pub pred: Vec<Vec<usize>>,
    pub rank: Vec<usize>,
    /// Scratch marks, all clear between operations.
    pub mark: Vec<bool>,
}

pub open spec fn rows(v: Seq<Vec<usize>>) -> Graph {
    v.map_values(|row: Vec<usize>| row@)
}

impl DynamicOrder {
    pub open spec fn graph(&self) -> Graph { rows(self.succ@) }

    pub open spec fn preds(&self) -> Graph { rows(self.pred@) }

    pub open spec fn inv(&self) -> bool {
        let g = self.graph();
        &&& g.len() <= usize::MAX
        &&& self.pred@.len() == g.len() && self.rank@.len() == g.len() && self.mark@.len() == g.len()
        &&& closed(g) && closed(self.preds()) && mirrors(g, self.preds())
        &&& ranking(self.rank@, g.len() as int) && topological(g, self.rank@)
        &&& none_marked(self.mark@)
    }

    /// `n` vertices, no edges, ranked by index.
    pub fn new(n: usize) -> (d: Self)
        ensures d.inv(), d.graph().len() == n,
            forall|u: int| 0 <= u < n ==> (#[trigger] d.graph()[u]).len() == 0,
    {
        let mut succ: Vec<Vec<usize>> = Vec::new();
        let mut pred: Vec<Vec<usize>> = Vec::new();
        let mut rank: Vec<usize> = Vec::new();
        let mut mark: Vec<bool> = Vec::new();
        let mut i: usize = 0;
        while i < n
            invariant
                i <= n, succ@.len() == i, pred@.len() == i, rank@.len() == i, mark@.len() == i,
                forall|u: int| 0 <= u < i ==> (#[trigger] succ@[u])@.len() == 0,
                forall|u: int| 0 <= u < i ==> (#[trigger] pred@[u])@.len() == 0,
                forall|u: int| 0 <= u < i ==> #[trigger] rank@[u] == u,
                forall|u: int| 0 <= u < i ==> !(#[trigger] mark@[u]),
            decreases n - i,
        {
            succ.push(Vec::new());
            pred.push(Vec::new());
            rank.push(i);
            mark.push(false);
            i += 1;
        }
        let d = DynamicOrder { succ, pred, rank, mark };
        proof {
            assert forall|u: int| 0 <= u < n implies (#[trigger] d.graph()[u]).len() == 0 by {
                assert(d.graph()[u] == d.succ@[u]@);
            }
            assert forall|u: int| 0 <= u < n implies (#[trigger] d.preds()[u]).len() == 0 by {
                assert(d.preds()[u] == d.pred@[u]@);
            }
            assert(closed(d.graph()) && closed(d.preds()) && mirrors(d.graph(), d.preds()));
            assert(topological(d.graph(), d.rank@));
            assert(ranking(d.rank@, n as int));
        }
        d
    }

    /// Inserts `x -> y` and repairs the ranking, or returns false without any
    /// change when `y` already reaches `x`, so that the edge would close a cycle.
    pub fn insert_edge(&mut self, x: usize, y: usize) -> (inserted: bool)
        requires old(self).inv(), x < old(self).graph().len(), y < old(self).graph().len(),
        ensures
            final(self).inv(),
            inserted ==> final(self).graph() == with_edge(old(self).graph(), x as int, y as int),
            !inserted ==> final(self).graph() == old(self).graph() && final(self).rank@ == old(self).rank@
                && reaches(old(self).graph(), y as int, x as int),
    {
        let ghost g = self.graph();
        let ghost p = self.preds();
        proof {
            assert(rows_are(self.succ@, g));
            assert(rows_are(self.pred@, p));
        }
        if x == y {
            proof { reach_self(g, y as int); }
            return false;
        }
        if self.rank[x] < self.rank[y] {
            self.push_edge(x, y);
            proof {
                let h = with_edge(g, x as int, y as int);
                assert forall|u: int, k: int| 0 <= u < h.len() && 0 <= k < h[u].len()
                    implies self.rank@[u] < self.rank@[#[trigger] h[u][k] as int] by {
                    if !(u == x && k == g[x as int].len()) { assert(h[u][k] == g[u][k]); }
                }
            }
            return true;
        }
        let ghost o0 = self.rank@;
        let found = search_forward(&self.succ, &self.rank, &mut self.mark, x, y, Ghost(g));
        let f = match found {
            None => { return false; }
            Some(f) => f,
        };
        let b = search_backward(&self.pred, &self.rank, &mut self.mark, x, y, &f, Ghost(g), Ghost(p));
        proof {
            assert forall|w: int| 0 <= w < self.mark@.len() && #[trigger] self.mark@[w]
                implies f@.contains(w as usize) || b@.contains(w as usize) by {}
        }
        clear_marks(&mut self.mark, &f, Ghost(b@));
        clear_marks(&mut self.mark, &b, Ghost(Seq::empty()));
        let ghost f0 = f@;
        let ghost b0 = b@;
        let f = sort_by_rank(f, &self.rank);
        let b = sort_by_rank(b, &self.rank);
        proof { sorting_keeps_regions(g, p, o0, f0, b0, f@, b@, x as int, y as int); }
        let r = merge_ranks(&b, &f, &self.rank);
        assign_ranks(&mut self.rank, &b, &f, &r, Ghost(g.len() as int));
        proof {
            assert(reassigned(o0, self.rank@, f@, b@, r@));
            assert(merged(o0, f@, b@, r@));
            reorder_is_topological(g, p, o0, self.rank@, f@, b@, r@, x as int, y as int);
        }
        self.push_edge(x, y);
        true
    }

    /// Appends `x -> y` to both adjacency lists, leaving the ranks unchanged.
    fn push_edge(&mut self, x: usize, y: usize)
        requires
            old(self).graph().len() <= usize::MAX, x < old(self).graph().len(), y < old(self).graph().len(),
            old(self).pred@.len() == old(self).graph().len(),
            closed(old(self).graph()), closed(old(self).preds()), mirrors(old(self).graph(), old(self).preds()),
        ensures
            final(self).graph() == with_edge(old(self).graph(), x as int, y as int),
            final(self).preds() == with_edge(old(self).preds(), y as int, x as int),
            final(self).rank@ == old(self).rank@, final(self).mark@ == old(self).mark@,
            final(self).pred@.len() == final(self).graph().len(),
            closed(final(self).graph()), closed(final(self).preds()),
            mirrors(final(self).graph(), final(self).preds()),
    {
        let ghost g = self.graph();
        let ghost p = self.preds();
        self.succ[x].push(y);
        self.pred[y].push(x);
        proof {
            assert(self.graph() =~= with_edge(g, x as int, y as int)) by {
                assert forall|u: int| 0 <= u < g.len() implies #[trigger] self.graph()[u] == with_edge(g, x as int, y as int)[u] by {
                    if u != x as int { assert(self.succ@[u] == old(self).succ@[u]); }
                }
            }
            assert(self.preds() =~= with_edge(p, y as int, x as int)) by {
                assert forall|u: int| 0 <= u < p.len() implies #[trigger] self.preds()[u] == with_edge(p, y as int, x as int)[u] by {
                    if u != y as int { assert(self.pred@[u] == old(self).pred@[u]); }
                }
            }
            insert_keeps_mirrors(g, p, x as int, y as int);
        }
    }
}


// ---------------------------------------------------------------- rank queue

/// An injective ranking of `n` vertices below `n` uses every rank.
pub proof fn ranking_is_onto(o: Seq<usize>, n: int, t: int)
    requires ranking(o, n), 0 <= t < n,
    ensures exists|u: int| 0 <= u < n && o[u] as int == t,
{
    if !(exists|u: int| 0 <= u < n && o[u] as int == t) {
        // Moving rank n - 1 into the unused rank t leaves n distinct ranks below n - 1.
        let q = o.map_values(|v: usize| if v as int == n - 1 { t as usize } else { v });
        assert forall|a: int, c: int| 0 <= a < q.len() && 0 <= c < q.len() && a != c implies q[a] != q[c] by {
            assert(o[a] != o[c]);
            assert(o[a] as int != t && o[c] as int != t);
        }
        assert forall|j: int| 0 <= j < q.len() implies (#[trigger] q[j]) < n - 1 by {
            assert(o[j] < n && o[j] as int != t);
        }
        distinct_bounded(q, n - 1);
    }
}

pub open spec fn vertex_at(o: Seq<usize>, t: int) -> int {
    choose|u: int| 0 <= u < o.len() && o[u] as int == t
}

/// The dependency graph listed by rank, as the rank queue consumes it: the
/// inputs of rank `t` are the ranks of its vertex's predecessors.
pub open spec fn reads_by_rank(p: Graph, o: Seq<usize>) -> Seq<Seq<int>> {
    Seq::new(o.len(), |t: int| p[vertex_at(o, t)].map_values(|u: usize| o[u as int] as int))
}

/// After every insertion the ranked dependency lists satisfy the ordering
/// premise of the queue proof: each input is read at a strictly lower rank.
pub proof fn ranks_order_reads(d: DynamicOrder)
    requires d.inv(),
    ensures ({
        let reads = reads_by_rank(d.preds(), d.rank@);
        &&& reads.len() == d.graph().len()
        &&& forall|t: int, k: int| 0 <= t < reads.len() && 0 <= k < reads[t].len()
            ==> 0 <= #[trigger] reads[t][k] < t
    }),
{
    let g = d.graph();
    let p = d.preds();
    let o = d.rank@;
    let n = g.len() as int;
    let reads = reads_by_rank(p, o);
    assert forall|t: int, k: int| 0 <= t < reads.len() && 0 <= k < reads[t].len()
        implies 0 <= #[trigger] reads[t][k] < t by {
        ranking_is_onto(o, n, t);
        let v = vertex_at(o, t);
        assert(0 <= v < n && o[v] as int == t);
        let u = p[v][k];
        assert(reads[t][k] == o[u as int] as int);
        assert(edge(g, u as int, v));
        let kk = choose|kk: int| 0 <= kk < g[u as int].len() && #[trigger] g[u as int][kk] as int == v;
        assert(o[u as int] < o[g[u as int][kk] as int]);
    }
}

}
