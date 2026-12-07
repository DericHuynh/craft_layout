//! craft_planes' model field marking (`src/model.rs`: `mark_field`, the
//! slots `#[derive(Model)]` lays out). A model's fields are slots in
//! pre-order: a field, then the slots below it (`first..end`, a nested
//! model's fields), each slot's enclosing field in `ups` (`NO_UP`: the
//! top). A write to field `f` marks `f`, its enclosing fields (the `ups`
//! chain), the slots below it, and the whole value.
//!
//! Proved: the slots marked (`mark_field`'s loops, as written) are exactly
//! `f`, its ancestors and its descendants; and those are exactly the fields
//! whose value can change when `f` is written: in a tree laid out in
//! pre-order every other field's slots are disjoint from `f`'s (siblings,
//! cousins: left alone), so nothing that changed is left unmarked and
//! nothing that did not is marked.
//!
//! The entry hook: a collection entry's field write takes the model's
//! hook off the collection's `notify` list (`swap_remove`), notes the
//! others (`note_whole`), and pushes the hook back. Proved: the list after
//! holds the same entries (as a multiset: the order of independent notes
//! does not matter), the hook is not noted, every other entry once.
use vstd::prelude::*;
use vstd::multiset::*;

verus! {

pub open spec fn no_up() -> int { -1 }

/// The fields' layout: each slot's enclosing field (before it, or none)
/// and the end of the slots below it.
pub struct T { pub up: Seq<int>, pub end: Seq<int> }

/// `a` encloses `x` (through `n` or fewer `ups`).
pub open spec fn encloses(t: T, a: int, x: int) -> bool
    decreases x
{
    if !(0 <= x < t.up.len()) || t.up[x] == no_up() || !(0 <= t.up[x] < x) { false }
    else { t.up[x] == a || encloses(t, a, t.up[x]) }
}

/// Pre-order: a slot's enclosing field is before it; the slots below `a`
/// are `a + 1 .. end[a]`, exactly those it encloses.
pub open spec fn wf(t: T) -> bool {
    &&& t.up.len() == t.end.len()
    &&& forall|x: int| 0 <= x < t.up.len() ==> #[trigger] t.up[x] == no_up() || 0 <= t.up[x] < x
    &&& forall|a: int| 0 <= a < t.up.len() ==> a < #[trigger] t.end[a] <= t.up.len()
    &&& forall|a: int, x: int| 0 <= a < t.up.len() && 0 <= x < t.up.len() ==> (#[trigger] encloses(t, a, x) <==> a < x < t.end[a])
}

/// What changes when `f` is written: `f`, what encloses it, what it
/// encloses.
pub open spec fn affected(t: T, f: int, g: int) -> bool { g == f || encloses(t, g, f) || encloses(t, f, g) }

/// `mark_field`, as written: `f`, its `ups` chain, `first..end` (the
/// slots below it, `f + 1 .. end[f]`). Gives each slot whether marked.
pub fn mark_field(up: &Vec<i64>, end: &Vec<i64>, f: usize) -> (marked: Vec<bool>)
    requires
        wf(T { up: up@.map_values(|v: i64| v as int), end: end@.map_values(|v: i64| v as int) }),
        f < up.len(), up.len() < 1_000_000,
    ensures ({
        let t = T { up: up@.map_values(|v: i64| v as int), end: end@.map_values(|v: i64| v as int) };
        marked.len() == up.len() && forall|g: int| 0 <= g < up.len() ==> (#[trigger] marked[g] <==> affected(t, f as int, g))
    }),
{
    let ghost t = T { up: up@.map_values(|v: i64| v as int), end: end@.map_values(|v: i64| v as int) };
    let n = up.len();
    let mut marked: Vec<bool> = Vec::new();
    let mut i = 0;
    while i < n
        invariant i <= n, n == up.len(), marked.len() == i, forall|g: int| 0 <= g < i ==> !#[trigger] marked[g],
        decreases n - i
    {
        marked.push(false);
        i += 1;
    }
    marked.set(f, true);
    // The `ups` chain: each field enclosing `f`.
    let mut u = up[f];
    proof {
        assert(t.up[f as int] == u as int);
        assert(u == -1 || 0 <= u < f as int);
        if u == -1 { assert forall|a: int| 0 <= a < n && encloses(t, a, f as int) implies #[trigger] marked[a] by { assert(t.up[f as int] == no_up()); } }
        else {
            assert forall|a: int| 0 <= a < n && encloses(t, a, f as int) && !(#[trigger] marked[a]) implies a == u || encloses(t, a, u as int) by {}
        }
    }
    while u != -1
        invariant
            wf(t), n == up.len(), f < n, marked.len() == n, t == (T { up: up@.map_values(|v: i64| v as int), end: end@.map_values(|v: i64| v as int) }),
            u == -1 || (0 <= u < f && (u == t.up[f as int] || encloses(t, u as int, f as int))),
            marked[f as int],
            u != -1 ==> forall|a: int| 0 <= a < n && encloses(t, a, f as int) && !(#[trigger] marked[a]) ==> a == u || encloses(t, a, u as int),
            u == -1 ==> forall|a: int| 0 <= a < n && encloses(t, a, f as int) ==> #[trigger] marked[a],
            forall|g: int| 0 <= g < n && #[trigger] marked[g] ==> g == f || encloses(t, g, f as int),
        decreases u + 1
    {
        let ghost uu = u as int;
        proof {
            assert(encloses(t, uu, f as int)) by { if uu == t.up[f as int] {} }
        }
        marked.set(u as usize, true);
        let next = up[u as usize];
        proof {
            assert(t.up[uu] == next as int);
            assert forall|a: int| 0 <= a < n && encloses(t, a, f as int) && !(#[trigger] marked[a]) implies (next != -1 && (a == next || encloses(t, a, next as int))) by {
                // `a` encloses `uu` (it is not `uu`): so it is `uu`'s
                // enclosing field or encloses that.
                assert(a != uu);
                assert(encloses(t, a, uu));
            }
            if next != -1 {
                assert(encloses(t, next as int, f as int)) by {
                    assert(encloses(t, next as int, uu));
                    lemma_enclose_trans(t, next as int, uu, f as int);
                }
            }
        }
        u = next;
    }
    // The slots below `f`.
    let mut s = f + 1;
    proof { assert(t.end[f as int] == end[f as int] as int); assert(f < t.end[f as int] <= n); }
    let e = end[f] as usize;
    while s < e
        invariant
            wf(t), n == up.len(), f < n, marked.len() == n, e == t.end[f as int], f + 1 <= s, s <= e, e <= n,
            t == (T { up: up@.map_values(|v: i64| v as int), end: end@.map_values(|v: i64| v as int) }),
            forall|a: int| 0 <= a < n && encloses(t, a, f as int) ==> #[trigger] marked[a],
            forall|g: int| f < g < s ==> #[trigger] marked[g],
            marked[f as int],
            forall|g: int| 0 <= g < n && #[trigger] marked[g] ==> affected(t, f as int, g) || (f < g < s),
        decreases e - s
    {
        marked.set(s, true);
        s += 1;
    }
    proof {
        assert forall|g: int| 0 <= g < n implies (#[trigger] marked[g] <==> affected(t, f as int, g)) by {
            if f < g < e { assert(encloses(t, f as int, g)); }
            if encloses(t, f as int, g) { assert(f < g < e); }
        }
    }
    marked
}

/// Enclosing is transitive.
pub proof fn lemma_enclose_trans(t: T, a: int, b: int, x: int)
    requires wf(t), 0 <= a < t.up.len(), 0 <= b < t.up.len(), 0 <= x < t.up.len(), encloses(t, a, b), encloses(t, b, x),
    ensures encloses(t, a, x),
{
    assert(a < b < t.end[a]);
    assert(b < x < t.end[b]);
    // `x` is below `b`, which is below `a`: `b`'s slots are inside `a`'s.
    lemma_nested(t, a, b);
    assert(a < x < t.end[a]);
}

/// A field's slots are inside each field enclosing it.
pub proof fn lemma_nested(t: T, a: int, b: int)
    requires wf(t), 0 <= a < t.up.len(), 0 <= b < t.up.len(), encloses(t, a, b),
    ensures t.end[b] <= t.end[a],
{
    if t.end[b] > t.end[a] {
        // The slot at `a`'s end (below `b`, not below `a`) would be.
        let y = t.end[a];
        assert(b < y < t.end[b]);
        assert(encloses(t, b, y));
        assert(!encloses(t, a, y));
        lemma_enclose_up(t, a, b, y);
    }
}

/// What encloses `b` and is enclosed by... : `a` encloses `b`, `b`
/// encloses `y`: `a` encloses `y` (by the `ups` chain from `y`).
pub proof fn lemma_enclose_up(t: T, a: int, b: int, y: int)
    requires wf(t), 0 <= a < t.up.len(), 0 <= b < t.up.len(), 0 <= y < t.up.len(), encloses(t, a, b), encloses(t, b, y),
    ensures encloses(t, a, y),
    decreases y
{
    let p = t.up[y];
    if p == b { assert(encloses(t, a, y)); }
    else {
        assert(encloses(t, b, p));
        lemma_enclose_up(t, a, b, p);
    }
}

/// Fields not affected by a write to `f` occupy slots apart from `f`'s:
/// writing `f` leaves their values as they were.
pub proof fn lemma_others_apart(t: T, f: int, g: int)
    requires wf(t), 0 <= f < t.up.len(), 0 <= g < t.up.len(), !affected(t, f, g),
    ensures g < f ==> t.end[g] <= f, g > f ==> g >= t.end[f],
{
    if g < f && t.end[g] > f { assert(encloses(t, g, f)); }
    if g > f && g < t.end[f] { assert(encloses(t, f, g)); }
}

// ------------------------------------------------------------ the entry hook

/// `swap_remove(i)`: the last moved to `i`.
pub open spec fn swap_remove(l: Seq<int>, i: int) -> Seq<int> { l.update(i, l.last()).drop_last() }

/// The list after: the hook taken off, then pushed back.
pub proof fn lemma_hook_swap(l: Seq<int>, i: int)
    requires 0 <= i < l.len(),
    ensures
        swap_remove(l, i).push(l[i]).to_multiset() == l.to_multiset(),
        swap_remove(l, i).to_multiset() == l.to_multiset().remove(l[i]),
{
    let r = swap_remove(l, i);
    let last = l.last();
    l.to_multiset_ensures();
    l.drop_last().to_multiset_ensures();
    r.to_multiset_ensures();
    if i == l.len() - 1 {
        assert(r =~= l.drop_last());
        assert(l =~= l.drop_last().push(l[i]));
    } else {
        // `l` = `p ++ [l[i]] ++ q ++ [last]`, `r` = `p ++ [last] ++ q`.
        assert(l.drop_last() =~= l.drop_last().update(i, l[i]));
        lemma_update_multiset(l.drop_last(), i, last);
        assert(r =~= l.drop_last().update(i, last));
        assert(l =~= l.drop_last().push(last));
    }
    r.push(l[i]).to_multiset_ensures();
    assert(r.push(l[i]).to_multiset() =~= r.to_multiset().insert(l[i]));
}

/// Replacing one element of a sequence, as multisets.
pub proof fn lemma_update_multiset(s: Seq<int>, i: int, v: int)
    requires 0 <= i < s.len(),
    ensures s.update(i, v).to_multiset() == s.to_multiset().remove(s[i]).insert(v),
    decreases s.len()
{
    s.to_multiset_ensures();
    let u = s.update(i, v);
    u.to_multiset_ensures();
    if i == s.len() - 1 {
        assert(u =~= s.drop_last().push(v));
        assert(s =~= s.drop_last().push(s[i]));
        s.drop_last().to_multiset_ensures();
        assert(u.to_multiset() =~= s.drop_last().to_multiset().insert(v));
        assert(s.to_multiset() =~= s.drop_last().to_multiset().insert(s[i]));
        assert(s.to_multiset().remove(s[i]) =~= s.drop_last().to_multiset());
    } else {
        lemma_update_multiset(s.drop_last(), i, v);
        assert(u =~= s.drop_last().update(i, v).push(s.last()));
        assert(s =~= s.drop_last().push(s.last()));
        s.drop_last().to_multiset_ensures();
        s.drop_last().update(i, v).to_multiset_ensures();
        assert(u.to_multiset() =~= s.drop_last().update(i, v).to_multiset().insert(s.last()));
        assert(s.to_multiset() =~= s.drop_last().to_multiset().insert(s.last()));
        assert(s.drop_last()[i] == s[i]);
        assert(s.to_multiset().remove(s[i]).insert(v) =~= s.drop_last().to_multiset().remove(s[i]).insert(v).insert(s.last()));
    }
}

/// While the hook is off the list (it is on it once), `note_whole` notes
/// every other entry, as often as it is on the list, and not the hook.
pub proof fn lemma_hook_not_noted(l: Seq<int>, i: int, x: int)
    requires 0 <= i < l.len(), l.to_multiset().count(l[i]) == 1,
    ensures swap_remove(l, i).to_multiset().count(l[i]) == 0,
        x != l[i] ==> swap_remove(l, i).to_multiset().count(x) == l.to_multiset().count(x),
{
    lemma_hook_swap(l, i);
}

} // verus!
