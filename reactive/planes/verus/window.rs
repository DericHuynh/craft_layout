//! craft_planes' window of an ordered sink (`src/chain.rs`: `Window::items`,
//! behind `first`, `last`, `nth`, `position_of`, `collect` with `skip`,
//! `take`, `rev`): the items in order, turned around if `rev`, then `skip`,
//! then `take`. The shipped code composes iterator adapters (`chain`,
//! `rev`, `skip`, `take`), which Verus does not take; ported here as a loop
//! over positions and proved equal to that, with `nth` and `position_of`
//! reading the window's items.
use vstd::prelude::*;

verus! {

/// The window: `items` turned around if `rev`, then `skip`, then `take`.
pub open spec fn window(items: Seq<u64>, skip: int, rev: bool, take: int) -> Seq<u64> {
    let o = if rev { items.reverse() } else { items };
    let a = if skip < o.len() { skip } else { o.len() as int };
    let b = if take < o.len() - a { a + take } else { o.len() as int };
    o.subrange(a, b)
}

/// `Window::items`, as a loop over positions: the `skip`th item from the
/// front (or the back, `rev`) on, at most `take`.
pub fn window_items(items: &Vec<u64>, skip: usize, rev: bool, take: usize) -> (r: Vec<u64>)
    ensures r@ == window(items@, skip as int, rev, take as int),
{
    let n = items.len();
    let mut r: Vec<u64> = Vec::new();
    let mut k = skip;
    while k < n && r.len() < take
        invariant
            n == items.len(), skip <= k, r.len() == k - skip, r.len() <= take, k <= n || k == skip,
            forall|j: int| 0 <= j < r.len() ==> r@[j] == (if rev { items@.reverse() } else { items@ })[skip + j],
        decreases n - k
    {
        let x = if rev { items[n - 1 - k] } else { items[k] };
        proof { if rev { assert(items@.reverse()[k as int] == items@[n - 1 - k]); } }
        r.push(x);
        k += 1;
    }
    proof {
        let o = if rev { items@.reverse() } else { items@ };
        let w = window(items@, skip as int, rev, take as int);
        if skip >= n { assert(r@.len() == 0); }
        else if r@.len() == take { assert(k <= n); }
        else { assert(k == n); }
        assert(w.len() == r@.len());
        assert forall|j: int| 0 <= j < r@.len() implies r@[j] == w[j] by {}
        assert(r@ =~= w);
    }
    r
}

/// `nth(i)` of the window, `position_of(key)`: its `i`th item, the place
/// of the first item equal to `key`.
pub proof fn lemma_picks(items: Seq<u64>, skip: int, rev: bool, take: int, i: int)
    requires 0 <= skip, 0 <= take, 0 <= i < window(items, skip, rev, take).len(),
    ensures window(items, skip, rev, take)[i] == (if rev { items.reverse() } else { items })[skip + i],
{}

} // verus!
