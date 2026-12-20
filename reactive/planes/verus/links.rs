//! craft_space's links (`space/src/lib.rs`): each live slot's parent, first
//! and last child, next and previous sibling, and depth, written by
//! `make`, `free`, `attach` (with the subtree's depths) and `detach`
//! (`move_to` is the two). Modelled as maps from slot to link (`NONE` is
//! `-1`), with each parent's children as a ghost sequence (`kids`).
//!
//! The invariants (`wf`): a list per parent (each child is in its
//! parent's sequence exactly once, and a slot in a parent's sequence has
//! that parent; `first`, `last`, `next` and `prev` are that sequence's
//! links, and a detached slot has no siblings), and depth = parent's + 1
//! for every attached slot. Proved: `make`, `free`, `attach` and `detach`,
//! with the pointer writes as the engine makes them, keep them. `attach`
//! redepths the child's subtree (`below`, closed under children, which the
//! engine's walk visits); its precondition that the parent is not in it is
//! what the engine's debug checks leave to the caller.
use vstd::prelude::*;

verus! {

pub open spec fn none() -> int { -1 }

pub struct Space {
    pub alive: Set<int>,
    pub parent: Map<int, int>,
    pub first: Map<int, int>,
    pub last: Map<int, int>,
    pub next: Map<int, int>,
    pub prev: Map<int, int>,
    pub depth: Map<int, int>,
    /// Ghost: each live slot's children, in order.
    pub kids: Map<int, Seq<int>>,
}

pub open spec fn doms(s: Space) -> bool {
    &&& s.parent.dom() == s.alive && s.first.dom() == s.alive && s.last.dom() == s.alive
    &&& s.next.dom() == s.alive && s.prev.dom() == s.alive && s.depth.dom() == s.alive && s.kids.dom() == s.alive
    &&& !s.alive.contains(none())
}

pub open spec fn kid(s: Space, p: int, i: int) -> bool { s.alive.contains(p) && 0 <= i < s.kids[p].len() }

/// A list per parent.
pub open spec fn lists(s: Space) -> bool {
    &&& forall|p: int, i: int| #[trigger] kid(s, p, i) ==> s.alive.contains(s.kids[p][i]) && s.parent[s.kids[p][i]] == p
    &&& forall|p: int, i: int, j: int| kid(s, p, i) && kid(s, p, j) && i != j ==> s.kids[p][i] != s.kids[p][j]
    &&& forall|c: int| #[trigger] s.alive.contains(c) && s.parent[c] != none() ==> s.alive.contains(s.parent[c]) && s.kids[s.parent[c]].contains(c)
    &&& forall|p: int| #[trigger] s.alive.contains(p) ==> s.first[p] == (if s.kids[p].len() == 0 { none() } else { s.kids[p][0] })
    &&& forall|p: int| #[trigger] s.alive.contains(p) ==> s.last[p] == (if s.kids[p].len() == 0 { none() } else { s.kids[p].last() })
    &&& forall|p: int, i: int| #[trigger] kid(s, p, i) ==> s.next[s.kids[p][i]] == (if i + 1 < s.kids[p].len() { s.kids[p][i + 1] } else { none() })
    &&& forall|p: int, i: int| #[trigger] kid(s, p, i) ==> s.prev[s.kids[p][i]] == (if i > 0 { s.kids[p][i - 1] } else { none() })
    &&& forall|c: int| #[trigger] s.alive.contains(c) && s.parent[c] == none() ==> s.next[c] == none() && s.prev[c] == none()
}

/// Depth = parent's + 1.
pub open spec fn depths(s: Space) -> bool {
    forall|c: int| #[trigger] s.alive.contains(c) && s.parent[c] != none() ==> s.depth[c] == s.depth[s.parent[c]] + 1
}

pub open spec fn wf(s: Space) -> bool { doms(s) && lists(s) && depths(s) }

/// A slot in a parent's list has that parent (so in no other list).
pub proof fn in_list(s: Space, p: int, c: int)
    requires wf(s), s.alive.contains(p), s.kids[p].contains(c),
    ensures s.parent[c] == p,
{
    let i = choose|i: int| 0 <= i < s.kids[p].len() && s.kids[p][i] == c;
    assert(kid(s, p, i));
}

// ------------------------------------------------------------ make, free

pub open spec fn make(s: Space, n: int) -> Space {
    Space {
        alive: s.alive.insert(n),
        parent: s.parent.insert(n, none()), first: s.first.insert(n, none()), last: s.last.insert(n, none()),
        next: s.next.insert(n, none()), prev: s.prev.insert(n, none()), depth: s.depth.insert(n, 0),
        kids: s.kids.insert(n, Seq::empty()),
    }
}

pub proof fn make_keeps(s: Space, n: int)
    requires wf(s), !s.alive.contains(n), n != none(),
    ensures wf(make(s, n)),
{
    let t = make(s, n);
    assert(t.parent.dom() == t.alive);
    assert(t.first.dom() == t.alive);
    assert(t.last.dom() == t.alive);
    assert(t.next.dom() == t.alive);
    assert(t.prev.dom() == t.alive);
    assert(t.depth.dom() == t.alive);
    assert(t.kids.dom() == t.alive);
    assert forall|p: int, i: int| #[trigger] kid(t, p, i) implies kid(s, p, i) && t.kids[p] == s.kids[p] && s.kids[p][i] != n by {
        if p == n { assert(t.kids[p].len() == 0); }
    }
    assert forall|p: int, i: int, j: int| kid(t, p, i) && kid(t, p, j) && i != j implies t.kids[p][i] != t.kids[p][j] by {
        assert(kid(s, p, i) && kid(s, p, j));
    }
    assert forall|c: int| #[trigger] t.alive.contains(c) && t.parent[c] != none() implies t.alive.contains(t.parent[c]) && t.kids[t.parent[c]].contains(c) by {
        assert(c != n);
        if s.parent[c] == n {} // n was not alive: impossible.
    }
}

/// `free`: a detached, childless slot.
pub open spec fn free(s: Space, n: int) -> Space {
    Space {
        alive: s.alive.remove(n),
        parent: s.parent.remove(n), first: s.first.remove(n), last: s.last.remove(n),
        next: s.next.remove(n), prev: s.prev.remove(n), depth: s.depth.remove(n),
        kids: s.kids.remove(n),
    }
}

pub proof fn free_keeps(s: Space, n: int)
    requires wf(s), s.alive.contains(n), s.parent[n] == none(), s.first[n] == none(),
    ensures wf(free(s, n)),
{
    let t = free(s, n);
    if s.kids[n].len() > 0 { assert(kid(s, n, 0)); }
    assert(s.kids[n].len() == 0);
    assert(t.parent.dom() == t.alive);
    assert(t.first.dom() == t.alive);
    assert(t.last.dom() == t.alive);
    assert(t.next.dom() == t.alive);
    assert(t.prev.dom() == t.alive);
    assert(t.depth.dom() == t.alive);
    assert(t.kids.dom() == t.alive);
    assert forall|p: int, i: int| #[trigger] kid(t, p, i) implies t.alive.contains(t.kids[p][i]) && t.parent[t.kids[p][i]] == p by {
        assert(kid(s, p, i));
    }
    assert forall|p: int, i: int, j: int| kid(t, p, i) && kid(t, p, j) && i != j implies t.kids[p][i] != t.kids[p][j] by {
        assert(kid(s, p, i) && kid(s, p, j));
    }
    assert forall|c: int| #[trigger] t.alive.contains(c) && t.parent[c] != none() implies t.alive.contains(t.parent[c]) && t.kids[t.parent[c]].contains(c) by {
        if s.parent[c] == n {
            assert(s.kids[n].contains(c));
        }
    }
    assert forall|p: int, i: int| #[trigger] kid(t, p, i) implies t.next[t.kids[p][i]] == (if i + 1 < t.kids[p].len() { t.kids[p][i + 1] } else { none() }) by {
        assert(kid(s, p, i));
    }
    assert forall|p: int, i: int| #[trigger] kid(t, p, i) implies t.prev[t.kids[p][i]] == (if i > 0 { t.kids[p][i - 1] } else { none() }) by {
        assert(kid(s, p, i));
    }
}

// ------------------------------------------------------------ detach

/// `detach` of `c` at `k` in its parent's list, as written: the neighbours'
/// links (or the parent's first and last) skip it; its own siblings and
/// parent cleared. Its subtree and depths stay.
pub open spec fn detach(s: Space, c: int) -> Space {
    let p = s.parent[c];
    let (pr, nx) = (s.prev[c], s.next[c]);
    let ks = s.kids[p];
    let k = ks.index_of(c);
    Space {
        alive: s.alive,
        parent: s.parent.insert(c, none()),
        first: if pr == none() { s.first.insert(p, nx) } else { s.first },
        last: if nx == none() { s.last.insert(p, pr) } else { s.last },
        next: (if pr == none() { s.next } else { s.next.insert(pr, nx) }).insert(c, none()),
        prev: (if nx == none() { s.prev } else { s.prev.insert(nx, pr) }).insert(c, none()),
        depth: s.depth,
        kids: s.kids.insert(p, ks.remove(k)),
    }
}

pub proof fn detach_keeps(s: Space, c: int)
    requires wf(s), s.alive.contains(c), s.parent[c] != none(),
    ensures wf(detach(s, c)), detach(s, c).parent[c] == none(),
{
    let t = detach(s, c);
    let p = s.parent[c];
    let ks = s.kids[p];
    assert(ks.contains(c));
    let k = ks.index_of(c);
    assert(0 <= k < ks.len() && ks[k] == c);
    assert(kid(s, p, k));
    let nk = ks.remove(k);
    assert(t.kids[p] == nk);
    // The neighbours: in the list at `k - 1` and `k + 1`.
    if k > 0 { assert(s.prev[c] == ks[k - 1]); assert(kid(s, p, k - 1)); } else { assert(s.prev[c] == none()); }
    if k + 1 < ks.len() { assert(s.next[c] == ks[k + 1]); assert(kid(s, p, k + 1)); } else { assert(s.next[c] == none()); }
    // Where a slot of the new list was in the old.
    assert forall|i: int| 0 <= i < nk.len() implies nk[i] == ks[if i < k { i } else { i + 1 }] && kid(s, p, if i < k { i } else { i + 1 }) by {}
    assert(t.parent.dom() == t.alive);
    assert(t.first.dom() == t.alive);
    assert(t.last.dom() == t.alive);
    assert(t.next.dom() == t.alive);
    assert(t.prev.dom() == t.alive);
    assert(t.kids.dom() == t.alive);
    assert forall|q: int, i: int| #[trigger] kid(t, q, i) implies t.alive.contains(t.kids[q][i]) && t.parent[t.kids[q][i]] == q by {
        if q == p {
            let i0 = if i < k { i } else { i + 1 };
            assert(kid(s, p, i0));
            assert(i0 != k);
        } else {
            assert(kid(s, q, i));
            assert(s.kids[q][i] != c);
        }
    }
    assert forall|q: int, i: int, j: int| kid(t, q, i) && kid(t, q, j) && i != j implies t.kids[q][i] != t.kids[q][j] by {
        if q == p {
            let i0 = if i < k { i } else { i + 1 };
            let j0 = if j < k { j } else { j + 1 };
            assert(kid(s, p, i0) && kid(s, p, j0));
        } else { assert(kid(s, q, i) && kid(s, q, j)); }
    }
    assert forall|x: int| #[trigger] t.alive.contains(x) && t.parent[x] != none() implies t.alive.contains(t.parent[x]) && t.kids[t.parent[x]].contains(x) by {
        assert(x != c);
        if s.parent[x] == p {
            let i = s.kids[p].index_of(x);
            assert(kid(s, p, i));
            assert(i != k);
            let i1 = if i < k { i } else { i - 1 };
            assert(nk[i1] == x);
        }
    }
    assert forall|q: int| #[trigger] t.alive.contains(q) implies t.first[q] == (if t.kids[q].len() == 0 { none() } else { t.kids[q][0] }) by {
        if q == p {
            if k > 0 { assert(nk[0] == ks[0]); assert(s.prev[c] != none()); }
        } else if s.prev[c] == none() && s.next[c] != none() {
        }
    }
    assert forall|q: int| #[trigger] t.alive.contains(q) implies t.last[q] == (if t.kids[q].len() == 0 { none() } else { t.kids[q].last() }) by {
        if q == p {
            if k + 1 < ks.len() { assert(nk.last() == ks.last()); assert(s.next[c] != none()); }
            else if k > 0 { assert(nk.last() == ks[k - 1]); }
        }
    }
    assert forall|q: int, i: int| #[trigger] kid(t, q, i) implies t.next[t.kids[q][i]] == (if i + 1 < t.kids[q].len() { t.kids[q][i + 1] } else { none() }) by {
        if q == p {
            let i0 = if i < k { i } else { i + 1 };
            assert(kid(s, p, i0));
            if i + 1 < nk.len() { let j0 = if i + 1 < k { i + 1 } else { i + 2 }; assert(kid(s, p, j0)); }
            if k > 0 && i == k - 1 {} else if k > 0 { assert(nk[i] != s.prev[c]); }
        } else {
            assert(kid(s, q, i));
            let x = s.kids[q][i];
            assert(x != c);
            if s.prev[c] != none() { assert(x != s.prev[c]) by { assert(s.parent[s.prev[c]] == p); } }
            if i + 1 < s.kids[q].len() { assert(kid(s, q, i + 1)); }
        }
    }
    assert forall|q: int, i: int| #[trigger] kid(t, q, i) implies t.prev[t.kids[q][i]] == (if i > 0 { t.kids[q][i - 1] } else { none() }) by {
        if q == p {
            let i0 = if i < k { i } else { i + 1 };
            assert(kid(s, p, i0));
            if i > 0 { let j0 = if i - 1 < k { i - 1 } else { i }; assert(kid(s, p, j0)); }
            if k + 1 < ks.len() && i == k {} else if k + 1 < ks.len() { assert(nk[i] != s.next[c]); }
        } else {
            assert(kid(s, q, i));
            let x = s.kids[q][i];
            assert(x != c);
            if s.next[c] != none() { assert(x != s.next[c]) by { assert(s.parent[s.next[c]] == p); } }
            if i > 0 { assert(kid(s, q, i - 1)); }
        }
    }
    assert forall|x: int| #[trigger] t.alive.contains(x) && t.parent[x] == none() implies t.next[x] == none() && t.prev[x] == none() by {
        if x != c {
            assert(s.parent[x] == none());
            if s.prev[c] != none() { assert(s.parent[s.prev[c]] == p); }
            if s.next[c] != none() { assert(s.parent[s.next[c]] == p); }
        }
    }
    assert forall|x: int| #[trigger] t.alive.contains(x) && t.parent[x] != none() implies t.depth[x] == t.depth[t.parent[x]] + 1 by {}
}

// ------------------------------------------------------------ attach

/// `b` is the subtree of `c`: it holds `c`, is closed under children, and
/// every other slot in it has its parent in it.
pub open spec fn below(s: Space, c: int, b: Set<int>) -> bool {
    &&& b.contains(c) && b.subset_of(s.alive)
    &&& forall|x: int, i: int| b.contains(x) && #[trigger] kid(s, x, i) ==> b.contains(s.kids[x][i])
    &&& forall|x: int| #[trigger] b.contains(x) && x != c ==> b.contains(s.parent[x])
}

/// `attach` of detached `c` under `p` at `k` (before `kids[p][k]`, or
/// last), as written: its links, the neighbours' (or `p`'s first and
/// last), then its subtree's depths moved to start at `p`'s + 1.
pub open spec fn attach(s: Space, c: int, p: int, k: int, b: Set<int>) -> Space {
    let ks = s.kids[p];
    let nx = if k < ks.len() { ks[k] } else { none() };
    let pr = if k < ks.len() { s.prev[nx] } else { s.last[p] };
    let delta = s.depth[p] + 1 - s.depth[c];
    Space {
        alive: s.alive,
        parent: s.parent.insert(c, p),
        first: if pr == none() { s.first.insert(p, c) } else { s.first },
        last: if nx == none() { s.last.insert(p, c) } else { s.last },
        next: (if pr == none() { s.next } else { s.next.insert(pr, c) }).insert(c, nx),
        prev: (if nx == none() { s.prev } else { s.prev.insert(nx, c) }).insert(c, pr),
        depth: Map::new(s.alive, |x: int| if b.contains(x) { s.depth[x] + delta } else { s.depth[x] }),
        kids: s.kids.insert(p, ks.insert(k, c)),
    }
}

pub proof fn attach_keeps(s: Space, c: int, p: int, k: int, b: Set<int>)
    requires
        wf(s), s.alive.contains(c), s.alive.contains(p), s.parent[c] == none(),
        0 <= k <= s.kids[p].len(), below(s, c, b), !b.contains(p),
    ensures wf(attach(s, c, p, k, b)), attach(s, c, p, k, b).depth[c] == attach(s, c, p, k, b).depth[p] + 1,
{
    let t = attach(s, c, p, k, b);
    let ks = s.kids[p];
    let nk = ks.insert(k, c);
    assert(t.kids[p] == nk);
    assert(c != p);
    // `c` is in no list.
    assert forall|q: int, i: int| #[trigger] kid(s, q, i) implies s.kids[q][i] != c by {}
    assert forall|i: int| 0 <= i < nk.len() && i != k implies nk[i] == ks[if i < k { i } else { i - 1 }] && kid(s, p, if i < k { i } else { i - 1 }) by {}
    let nx = if k < ks.len() { ks[k] } else { none() };
    let pr = if k < ks.len() { s.prev[nx] } else { s.last[p] };
    if k < ks.len() { assert(kid(s, p, k)); }
    if k > 0 {
        assert(kid(s, p, k - 1));
        assert(pr == ks[k - 1]);
    } else { assert(pr == none()); }
    if pr != none() { assert(s.parent[pr] == p); }
    if nx != none() { assert(s.parent[nx] == p); }
    assert(t.parent.dom() == t.alive);
    assert(t.first.dom() == t.alive);
    assert(t.last.dom() == t.alive);
    assert(t.next.dom() == t.alive);
    assert(t.prev.dom() == t.alive);
    assert(t.depth.dom() == t.alive);
    assert(t.kids.dom() == t.alive);
    assert forall|q: int, i: int| #[trigger] kid(t, q, i) implies t.alive.contains(t.kids[q][i]) && t.parent[t.kids[q][i]] == q by {
        if q == p { if i != k { assert(kid(s, p, if i < k { i } else { i - 1 })); } }
        else { assert(kid(s, q, i)); }
    }
    assert forall|q: int, i: int, j: int| kid(t, q, i) && kid(t, q, j) && i != j implies t.kids[q][i] != t.kids[q][j] by {
        if q == p {
            if i != k { assert(kid(s, p, if i < k { i } else { i - 1 })); }
            if j != k { assert(kid(s, p, if j < k { j } else { j - 1 })); }
        } else { assert(kid(s, q, i) && kid(s, q, j)); }
    }
    assert forall|x: int| #[trigger] t.alive.contains(x) && t.parent[x] != none() implies t.alive.contains(t.parent[x]) && t.kids[t.parent[x]].contains(x) by {
        if x == c { assert(nk[k] == c); }
        else if s.parent[x] == p {
            let i = ks.index_of(x);
            assert(kid(s, p, i));
            let i1 = if i < k { i } else { i + 1 };
            assert(nk[i1] == x);
        }
    }
    assert forall|q: int| #[trigger] t.alive.contains(q) implies t.first[q] == (if t.kids[q].len() == 0 { none() } else { t.kids[q][0] }) by {
        if q == p && k > 0 { assert(nk[0] == ks[0]); }
    }
    assert forall|q: int| #[trigger] t.alive.contains(q) implies t.last[q] == (if t.kids[q].len() == 0 { none() } else { t.kids[q].last() }) by {
        if q == p && k < ks.len() { assert(nk.last() == ks.last()); }
    }
    assert forall|q: int, i: int| #[trigger] kid(t, q, i) implies t.next[t.kids[q][i]] == (if i + 1 < t.kids[q].len() { t.kids[q][i + 1] } else { none() }) by {
        if q == p {
            if i != k {
                let i0 = if i < k { i } else { i - 1 };
                assert(kid(s, p, i0));
                if i0 + 1 < ks.len() { assert(kid(s, p, i0 + 1)); }
            }
        } else {
            assert(kid(s, q, i));
            if pr != none() { assert(s.kids[q][i] != pr); }
            if i + 1 < s.kids[q].len() { assert(kid(s, q, i + 1)); }
        }
    }
    assert forall|q: int, i: int| #[trigger] kid(t, q, i) implies t.prev[t.kids[q][i]] == (if i > 0 { t.kids[q][i - 1] } else { none() }) by {
        if q == p {
            if i != k {
                let i0 = if i < k { i } else { i - 1 };
                assert(kid(s, p, i0));
                if i0 > 0 { assert(kid(s, p, i0 - 1)); }
            }
        } else {
            assert(kid(s, q, i));
            if nx != none() { assert(s.kids[q][i] != nx); }
            if i > 0 { assert(kid(s, q, i - 1)); }
        }
    }
    assert forall|x: int| #[trigger] t.alive.contains(x) && t.parent[x] == none() implies t.next[x] == none() && t.prev[x] == none() by {
        assert(x != c);
    }
    assert forall|x: int| #[trigger] t.alive.contains(x) && t.parent[x] != none() implies t.depth[x] == t.depth[t.parent[x]] + 1 by {
        if x != c {
            let q = s.parent[x];
            if b.contains(x) { assert(b.contains(q)); }
            else if b.contains(q) {
                // A child of the subtree is in it.
                let i = s.kids[q].index_of(x);
                assert(kid(s, q, i));
            }
        }
    }
}

} // verus!
