//! Where pointer and key events go, verified with Verus (`ui/proofs/
//! repaint.rs` includes this file).
//!
//! `events.rs` delivers events along element paths (an element and its
//! ancestors, deepest first, as `Graph::path` lists them). The decisions
//! of whom an event reaches are made here, each proven to compute its spec:
//!
//! - Hover: a move from the hovered path to a new one leaves `minus(old,
//!   new)` and enters `minus(new, old)`. `hover_notes_alternate`: over any
//!   sequence of moves, each element's hover notifications alternate
//!   enter, leave, enter, ..., and it was last told it is hovered exactly
//!   when it lies on the current path.
//! - Clicks: a release clicks `both(pressed, path)`, the elements under
//!   the pointer at both the press and the release, deepest first
//!   (`clicks_are_pressed_and_released`).
//! - Wheel: the innermost element on the path that can scroll takes the
//!   scroll (`first_flagged`), and so do presses for focus: the innermost
//!   focusable element.
//! - Tab: the next focusable element in tree order, wrapping; Shift+Tab
//!   undoes Tab (`tab_back_undoes`) and Tab visits every focusable element
//!   once before returning (`tab_visits_all`).
//! - Propagation: every dispatch runs `propagate`, which delivers to a
//!   path's elements in order and stops right after the first whose
//!   handlers stop propagation (`delivered`).
//! - Capture: while a button is held, moves go to the elements the press
//!   hit, whatever is under the pointer now; with none held, to the hover
//!   path (`move_targets`, `moves_follow_the_press`).
//! - Dismiss layers: a press dismisses only the topmost open layer, and
//!   only when it lands outside it (`dismisses`); Escape dismisses the
//!   topmost.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::memory::VecMemory;
#[allow(unused_imports)]
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Elements, compared by identity.
#[cfg(verus_keep_ghost)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub trait Key: Copy + Sized {
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (*self == *other), no_unwind))]
    fn same(&self, other: &Self) -> bool;
}

/// Elements, compared by identity.
#[cfg(not(verus_keep_ghost))]
pub trait Key: Copy + Sized {
    fn same(&self, other: &Self) -> bool;
}

#[cfg(verus_keep_ghost)]
verus! {

/// `a` without the elements of `b`, in order.
pub open spec fn minus<K>(a: Seq<K>, b: Seq<K>) -> Seq<K>
    decreases a.len()
{
    if a.len() == 0 {
        Seq::empty()
    } else {
        let rest = minus(a.drop_last(), b);
        if b.contains(a.last()) { rest } else { rest.push(a.last()) }
    }
}

/// The elements of `a` also in `b`, in order.
pub open spec fn both<K>(a: Seq<K>, b: Seq<K>) -> Seq<K>
    decreases a.len()
{
    if a.len() == 0 {
        Seq::empty()
    } else {
        let rest = both(a.drop_last(), b);
        if b.contains(a.last()) { rest.push(a.last()) } else { rest }
    }
}

pub proof fn minus_contains<K>(a: Seq<K>, b: Seq<K>, x: K)
    ensures minus(a, b).contains(x) == (a.contains(x) && !b.contains(x)),
    decreases a.len()
{
    if a.len() > 0 {
        minus_contains(a.drop_last(), b, x);
        assert(a =~= a.drop_last().push(a.last()));
        assert(a.contains(x) == (a.drop_last().contains(x) || a.last() == x)) by {
            if a.contains(x) && a.last() != x {
                let i = choose|i: int| 0 <= i < a.len() && a[i] == x;
                assert(a.drop_last()[i] == x);
            }
            if a.drop_last().contains(x) {
                let i = choose|i: int| 0 <= i < a.drop_last().len() && a.drop_last()[i] == x;
                assert(a[i] == x);
            }
        }
        let rest = minus(a.drop_last(), b);
        assert(rest.push(a.last()).contains(x) == (rest.contains(x) || a.last() == x)) by {
            if rest.push(a.last()).contains(x) && a.last() != x {
                let i = choose|i: int| 0 <= i < rest.push(a.last()).len() && rest.push(a.last())[i] == x;
                assert(rest[i] == x);
            }
            if rest.contains(x) {
                let i = choose|i: int| 0 <= i < rest.len() && rest[i] == x;
                assert(rest.push(a.last())[i] == x);
            }
            if a.last() == x {
                assert(rest.push(a.last())[rest.len() as int] == x);
            }
        }
    }
}

pub proof fn both_contains<K>(a: Seq<K>, b: Seq<K>, x: K)
    ensures both(a, b).contains(x) == (a.contains(x) && b.contains(x)),
    decreases a.len()
{
    if a.len() > 0 {
        both_contains(a.drop_last(), b, x);
        assert(a.contains(x) == (a.drop_last().contains(x) || a.last() == x)) by {
            if a.contains(x) && a.last() != x {
                let i = choose|i: int| 0 <= i < a.len() && a[i] == x;
                assert(a.drop_last()[i] == x);
            }
            if a.drop_last().contains(x) {
                let i = choose|i: int| 0 <= i < a.drop_last().len() && a.drop_last()[i] == x;
                assert(a[i] == x);
            }
        }
        let rest = both(a.drop_last(), b);
        assert(rest.push(a.last()).contains(x) == (rest.contains(x) || a.last() == x)) by {
            if rest.push(a.last()).contains(x) && a.last() != x {
                let i = choose|i: int| 0 <= i < rest.push(a.last()).len() && rest.push(a.last())[i] == x;
                assert(rest[i] == x);
            }
            if rest.contains(x) {
                let i = choose|i: int| 0 <= i < rest.len() && rest[i] == x;
                assert(rest.push(a.last())[i] == x);
            }
            if a.last() == x {
                assert(rest.push(a.last())[rest.len() as int] == x);
            }
        }
    }
}

/// Without duplicates in `a`, none in `minus(a, b)`: each element is told
/// at most once per move.
pub proof fn minus_no_duplicates<K>(a: Seq<K>, b: Seq<K>)
    requires a.no_duplicates(),
    ensures minus(a, b).no_duplicates(),
    decreases a.len()
{
    if a.len() > 0 {
        let d = a.drop_last();
        assert(d.no_duplicates()) by {
            assert forall|i: int, j: int| 0 <= i < d.len() && 0 <= j < d.len() && i != j implies d[i] != d[j] by {
                assert(d[i] == a[i] && d[j] == a[j]);
            }
        }
        minus_no_duplicates(d, b);
        let rest = minus(d, b);
        if !b.contains(a.last()) {
            minus_contains(d, b, a.last());
            assert(!d.contains(a.last())) by {
                if d.contains(a.last()) {
                    let i = choose|i: int| 0 <= i < d.len() && d[i] == a.last();
                    assert(a[i] == a[a.len() - 1]);
                }
            }
            let p = rest.push(a.last());
            assert forall|i: int, j: int| 0 <= i < p.len() && 0 <= j < p.len() && i != j implies p[i] != p[j] by {
                if i < rest.len() && j < rest.len() {
                    assert(p[i] == rest[i] && p[j] == rest[j]);
                } else if i < rest.len() {
                    assert(rest.contains(p[i]));
                } else {
                    assert(rest.contains(p[j]));
                }
            }
        }
    }
}

// The hover model: the hovered path after each move, and what each move
// tells an element `x`.

pub open spec fn hovered_after<K>(paths: Seq<Seq<K>>) -> Seq<K> {
    if paths.len() == 0 { Seq::empty() } else { paths.last() }
}

/// What a move from `old` to `new` tells `x`: entered (`true`), left
/// (`false`), or nothing.
pub open spec fn hover_note<K>(old: Seq<K>, new: Seq<K>, x: K) -> Seq<bool> {
    if minus(new, old).contains(x) {
        seq![true]
    } else if minus(old, new).contains(x) {
        seq![false]
    } else {
        Seq::empty()
    }
}

/// Everything a sequence of moves (from nothing hovered) tells `x`.
pub open spec fn hover_notes<K>(paths: Seq<Seq<K>>, x: K) -> Seq<bool>
    decreases paths.len()
{
    if paths.len() == 0 {
        Seq::empty()
    } else {
        hover_notes(paths.drop_last(), x) + hover_note(hovered_after(paths.drop_last()), paths.last(), x)
    }
}

pub open spec fn alternates(s: Seq<bool>) -> bool {
    forall|i: int| 0 <= i < s.len() ==> #[trigger] s[i] == (i % 2 == 0)
}

/// Hover notifications alternate enter, leave, enter, ... for every
/// element, and the last says "hovered" exactly when it is on the current
/// path.
pub proof fn hover_notes_alternate<K>(paths: Seq<Seq<K>>, x: K)
    ensures
        alternates(hover_notes(paths, x)),
        (hover_notes(paths, x).len() % 2 == 1) == hovered_after(paths).contains(x),
    decreases paths.len()
{
    if paths.len() > 0 {
        let before = paths.drop_last();
        hover_notes_alternate(before, x);
        let (old, new) = (hovered_after(before), paths.last());
        minus_contains(new, old, x);
        minus_contains(old, new, x);
        let s = hover_notes(before, x);
        let n = hover_note(old, new, x);
        assert(hover_notes(paths, x) == s + n);
        assert forall|i: int| 0 <= i < (s + n).len() implies #[trigger] (s + n)[i] == (i % 2 == 0) by {
            if i < s.len() {
                assert((s + n)[i] == s[i]);
            }
        }
    }
}

/// A release clicks exactly the elements under the pointer at the press
/// and at the release, deepest first (in the pressed path's order).
pub proof fn clicks_are_pressed_and_released<K>(pressed: Seq<K>, released: Seq<K>, x: K)
    ensures
        both(pressed, released).contains(x) == (pressed.contains(x) && released.contains(x)),
        crate::walk::subseq(both(pressed, released), pressed),
    decreases pressed.len()
{
    both_contains(pressed, released, x);
    both_subseq(pressed, released);
}

proof fn both_subseq<K>(a: Seq<K>, b: Seq<K>)
    ensures crate::walk::subseq(both(a, b), a),
    decreases a.len()
{
    if a.len() > 0 {
        both_subseq(a.drop_last(), b);
        subseq_push(both(a.drop_last(), b), a.drop_last(), a.last(), b.contains(a.last()));
        assert(a =~= a.drop_last().push(a.last()));
    }
}

/// Extending both sides of a subsequence by one element, or only the
/// longer.
proof fn subseq_push<K>(s: Seq<K>, a: Seq<K>, x: K, take: bool)
    requires crate::walk::subseq(s, a),
    ensures crate::walk::subseq(if take { s.push(x) } else { s }, a.push(x)),
    decreases a.len(), s.len()
{
    let t = if take { s.push(x) } else { s };
    if s.len() == 0 {
        if take {
            last_subseq(a, x);
            assert(s.push(x) =~= seq![x]);
        }
    } else {
        assert(a.len() > 0);
        assert(a.push(x).drop_first() =~= a.drop_first().push(x));
        assert(a.push(x)[0] == a[0] && a.push(x).len() > 0 && t.len() > 0);
        assert(t[0] == s[0]);
        if take {
            assert(s.push(x).drop_first() =~= s.drop_first().push(x));
        }
        if s[0] == a[0] && crate::walk::subseq(s.drop_first(), a.drop_first()) {
            subseq_push(s.drop_first(), a.drop_first(), x, take);
            assert(t.drop_first() == if take { s.drop_first().push(x) } else { s.drop_first() });
            assert(crate::walk::subseq(t.drop_first(), a.push(x).drop_first()));
            assert(t[0] == a.push(x)[0]);
        } else {
            assert(crate::walk::subseq(s, a.drop_first()));
            subseq_push(s, a.drop_first(), x, take);
            assert(crate::walk::subseq(t, a.push(x).drop_first()));
        }
    }
}

proof fn last_subseq<K>(a: Seq<K>, x: K)
    ensures crate::walk::subseq(seq![x], a.push(x)),
    decreases a.len()
{
    if a.len() == 0 {
        assert(seq![x].drop_first() =~= Seq::<K>::empty());
        assert(a.push(x) =~= seq![x]);
        assert(a.push(x).drop_first() =~= Seq::<K>::empty());
        assert(crate::walk::subseq(Seq::<K>::empty(), Seq::<K>::empty()));
    } else {
        assert(a.push(x).drop_first() =~= a.drop_first().push(x));
        last_subseq(a.drop_first(), x);
        assert(seq![x].len() > 0 && a.push(x).len() > 0);
        assert(crate::walk::subseq(seq![x], a.push(x).drop_first()));
    }
}

// Tab order.

/// The focusable element Tab (or Shift+Tab, `back`) moves to among `len`,
/// from the one at `index`.
pub open spec fn tab(index: Option<int>, len: int, back: bool) -> int {
    match index {
        None => if back { len - 1 } else { 0 },
        Some(i) => if back { (i + len - 1) % len } else { (i + 1) % len },
    }
}

/// Shift+Tab undoes Tab, and Tab undoes Shift+Tab.
pub proof fn tab_back_undoes(i: int, len: int)
    requires 0 <= i < len,
    ensures tab(Some(tab(Some(i), len, false)), len, true) == i, tab(Some(tab(Some(i), len, true)), len, false) == i,
{
    let f = (i + 1) % len;
    let b = (i + len - 1) % len;
    assert(f == if i + 1 < len { i + 1 } else { 0 }) by {
        if i + 1 < len {
            vstd::arithmetic::div_mod::lemma_small_mod((i + 1) as nat, len as nat);
        } else {
            vstd::arithmetic::div_mod::lemma_mod_self_0(len);
        }
    }
    assert(b == if i > 0 { i - 1 } else { len - 1 }) by {
        if i > 0 {
            vstd::arithmetic::div_mod::lemma_mod_add_multiples_vanish(i - 1, len);
            vstd::arithmetic::div_mod::lemma_small_mod((i - 1) as nat, len as nat);
        } else {
            vstd::arithmetic::div_mod::lemma_small_mod((len - 1) as nat, len as nat);
        }
    }
    let fb = (f + len - 1) % len;
    assert(fb == i) by {
        if f > 0 {
            vstd::arithmetic::div_mod::lemma_mod_add_multiples_vanish(f - 1, len);
            vstd::arithmetic::div_mod::lemma_small_mod((f - 1) as nat, len as nat);
        } else {
            vstd::arithmetic::div_mod::lemma_small_mod((len - 1) as nat, len as nat);
        }
    }
    let bf = (b + 1) % len;
    assert(bf == i) by {
        if b + 1 < len {
            vstd::arithmetic::div_mod::lemma_small_mod((b + 1) as nat, len as nat);
        } else {
            vstd::arithmetic::div_mod::lemma_mod_self_0(len);
        }
    }
}

/// Tab pressed `k` times from the element at `i`.
pub open spec fn tabbed(i: int, len: int, k: nat) -> int
    decreases k
{
    if k == 0 { i } else { tab(Some(tabbed(i, len, (k - 1) as nat)), len, false) }
}

proof fn tabbed_is_mod(i: int, len: int, k: nat)
    requires 0 <= i < len,
    ensures tabbed(i, len, k) == (i + k) % len,
    decreases k
{
    if k == 0 {
        vstd::arithmetic::div_mod::lemma_small_mod(i as nat, len as nat);
    } else {
        tabbed_is_mod(i, len, (k - 1) as nat);
        vstd::arithmetic::div_mod::lemma_add_mod_noop_right(1, i + k - 1, len);
        assert(1 + (i + k - 1) == i + k);
    }
}

/// Tab visits every focusable element once before coming back: the `len`
/// elements after `i` are all different, and the `len`-th is `i`.
pub proof fn tab_visits_all(i: int, len: int, j: nat, k: nat)
    requires 0 <= i < len, j < k < len,
    ensures tabbed(i, len, j) != tabbed(i, len, k), tabbed(i, len, len as nat) == i,
{
    tabbed_is_mod(i, len, j);
    tabbed_is_mod(i, len, k);
    tabbed_is_mod(i, len, len as nat);
    vstd::arithmetic::div_mod::lemma_mod_add_multiples_vanish(i, len);
    vstd::arithmetic::div_mod::lemma_small_mod(i as nat, len as nat);
    let (a, b) = (i + j, i + k);
    let ra = if a < len { a } else { a - len };
    let rb = if b < len { b } else { b - len };
    assert(a % len == ra) by {
        if a >= len {
            vstd::arithmetic::div_mod::lemma_mod_add_multiples_vanish(a - len, len);
        }
        vstd::arithmetic::div_mod::lemma_small_mod(ra as nat, len as nat);
    }
    assert(b % len == rb) by {
        if b >= len {
            vstd::arithmetic::div_mod::lemma_mod_add_multiples_vanish(b - len, len);
        }
        vstd::arithmetic::div_mod::lemma_small_mod(rb as nat, len as nat);
    }
}

} // verus!

#[cfg(verus_keep_ghost)]
verus! {
/// Where events are delivered, one element at a time: the dispatch's
/// handlers for that element run, and report whether one stopped
/// propagation.
pub trait Deliver: Sized {
    type Id: Copy;
    /// Each element delivered to so far, with whether it stopped.
    spec fn log(&self) -> Seq<(Self::Id, bool)>;

    fn deliver(&mut self, el: Self::Id) -> (stopped: bool)
        ensures final(self).log() == old(self).log().push((el, stopped)),
        no_unwind;
}

/// Delivery along `path` added `l1` to `l0`: a prefix of the path, in
/// order, ending at the first element that stopped, or the whole path if
/// none did.
pub open spec fn delivered<I>(l0: Seq<(I, bool)>, l1: Seq<(I, bool)>, path: Seq<I>) -> bool {
    let new = l1.skip(l0.len() as int);
    &&& l1.len() >= l0.len() && l1.take(l0.len() as int) == l0
    &&& new.len() <= path.len()
    &&& forall|i: int| 0 <= i < new.len() ==> (#[trigger] new[i]).0 == path[i]
    &&& forall|i: int| 0 <= i < new.len() - 1 ==> !(#[trigger] new[i]).1
    &&& new.len() < path.len() ==> new.len() > 0 && new.last().1
}

// The capture model: the pressed path after each pointer event, and where
// each move goes.

pub enum Pointer<K> {
    /// A press hitting `path` (empty when it hits nothing).
    Down(Seq<K>),
    Move(Seq<K>),
    Up,
}

/// The elements a press holds after `events` (from none).
pub open spec fn pressed_after<K>(events: Seq<Pointer<K>>) -> Seq<K>
    decreases events.len()
{
    if events.len() == 0 {
        Seq::empty()
    } else {
        let before = pressed_after(events.drop_last());
        match events.last() {
            Pointer::Down(path) => if path.len() > 0 { path } else { before },
            Pointer::Up => Seq::empty(),
            Pointer::Move(_) => before,
        }
    }
}

/// The last press since the last release that hit something.
pub open spec fn held_press<K>(events: Seq<Pointer<K>>) -> Option<Seq<K>>
    decreases events.len()
{
    if events.len() == 0 {
        None
    } else {
        match events.last() {
            Pointer::Down(path) => if path.len() > 0 { Some(path) } else { held_press(events.drop_last()) },
            Pointer::Up => None,
            Pointer::Move(_) => held_press(events.drop_last()),
        }
    }
}

/// Moves follow the press: after any events, a move over `path` goes to
/// the path the held press hit, and to `path` when no press is held.
pub proof fn moves_follow_the_press<K>(events: Seq<Pointer<K>>, path: Seq<K>)
    ensures
        move_target(pressed_after(events), path) == match held_press(events) { Some(p) => p, None => path },
    decreases events.len()
{
    if events.len() > 0 {
        moves_follow_the_press(events.drop_last(), path);
    }
}

pub open spec fn move_target<K>(pressed: Seq<K>, path: Seq<K>) -> Seq<K> {
    if pressed.len() > 0 { pressed } else { path }
}
} // verus!

#[cfg(not(verus_keep_ghost))]
pub trait Deliver {
    type Id: Copy;
    /// Run the handlers for `el`; whether one stopped propagation.
    fn deliver(&mut self, el: Self::Id) -> bool;
}

/// A dispatch: each element of `path` in order, until one's handlers stop
/// propagation (`delivered`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures delivered(old(d).log(), final(d).log(), path@),
    no_unwind
))]
pub fn propagate<D: Deliver>(d: &mut D, path: &[D::Id]) {
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= path@.len(),
            d.log().len() == old(d).log().len() + i, d.log().take(old(d).log().len() as int) == old(d).log(),
            forall|j: int| 0 <= j < i ==> (#[trigger] d.log()[old(d).log().len() + j]).0 == path@[j]
                && !d.log()[old(d).log().len() + j].1,
        decreases path@.len() - i
    ))]
    while i < path.len() {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost l = d.log(); }
        let stopped = d.deliver(path[i]);
        #[cfg(verus_keep_ghost)]
        proof! {
            let n = old(d).log().len() as int;
            assert(d.log().take(n) =~= old(d).log()) by {
                assert forall|k: int| 0 <= k < n implies d.log()[k] == old(d).log()[k] by { assert(l.take(n)[k] == old(d).log()[k]); }
            }
            assert forall|j: int| 0 <= j < i implies (#[trigger] d.log()[n + j]).0 == path@[j] && !d.log()[n + j].1 by {
                if 0 <= j < i { assert(d.log()[n + j] == l[n + j]); }
            }
        }
        if stopped {
            #[cfg(verus_keep_ghost)]
            proof! { delivered_from(old(d).log(), d.log(), path@, i as int + 1); }
            return;
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { delivered_from(old(d).log(), d.log(), path@, i as int); }
}

#[cfg(verus_keep_ghost)]
verus! {
proof fn delivered_from<I>(l0: Seq<(I, bool)>, l1: Seq<(I, bool)>, path: Seq<I>, k: int)
    requires
        0 <= k <= path.len(), l1.len() == l0.len() + k, l1.take(l0.len() as int) == l0,
        forall|j: int| 0 <= j < k ==> (#[trigger] l1[l0.len() + j]).0 == path[j],
        forall|j: int| 0 <= j < k - 1 ==> !(#[trigger] l1[l0.len() + j]).1,
        k < path.len() ==> k > 0 && l1[l0.len() + k - 1].1,
    ensures delivered(l0, l1, path),
{
    let new = l1.skip(l0.len() as int);
    assert forall|i: int| 0 <= i < new.len() implies (#[trigger] new[i]).0 == path[i] by { assert(new[i] == l1[l0.len() + i]); }
    assert forall|i: int| 0 <= i < new.len() - 1 implies !(#[trigger] new[i]).1 by { assert(new[i] == l1[l0.len() + i]); }
    if new.len() < path.len() { assert(new.last() == l1[l0.len() + k - 1]); }
}
} // verus!

/// Where a move goes (`move_target`): the held press's elements, or the
/// hover path when no button is held.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r@ == move_target(pressed@, path@), no_unwind))]
pub fn move_targets<'a, K>(pressed: &'a [K], path: &'a [K]) -> &'a [K] {
    if pressed.len() > 0 { pressed } else { path }
}

/// Whether a press dismisses the topmost of `layers` open dismissable
/// layers: only when there is one and the press is outside it (`inside`:
/// it hit an element within the topmost). Layers below are never touched.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (layers > 0 && !inside), no_unwind))]
pub fn dismisses(layers: usize, inside: bool) -> bool {
    layers > 0 && !inside
}

/// Whether `s` holds `k`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == s@.contains(k), no_unwind))]
pub fn holds<K: Key>(s: &[K], k: K) -> bool {
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= s@.len(), forall|j: int| 0 <= j < i ==> s@[j] != k,
        decreases s@.len() - i
    ))]
    while i < s.len() {
        if s[i].same(&k) {
            return true;
        }
        i += 1;
    }
    false
}

/// `minus(a, b)` (when `keep` is false) or `both(a, b)` (when true).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures out@ == if keep { both(a@, b@) } else { minus(a@, b@) },
    no_unwind
))]
fn select<M: VecMemory, K: Key>(a: &[K], b: &[K], keep: bool) -> Vec<K> {
    let mut out = M::empty();
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= a@.len(), out@ == if keep { both(a@.take(i as int), b@) } else { minus(a@.take(i as int), b@) },
        decreases a@.len() - i
    ))]
    while i < a.len() {
        #[cfg(verus_keep_ghost)]
        proof! {
            let t = a@.take(i as int + 1);
            assert(t.drop_last() =~= a@.take(i as int));
            assert(t.last() == a@[i as int]);
        }
        if holds(b, a[i]) == keep {
            M::append(&mut out, a[i]);
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(a@.take(a@.len() as int) =~= a@);
    }
    out
}

/// A move from the `hovered` path to `path`: the elements it enters, then
/// those it leaves (`minus(path, hovered)`, `minus(hovered, path)`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures out.0@ == minus(path@, hovered@), out.1@ == minus(hovered@, path@),
    no_unwind
))]
pub fn hover_change<M: VecMemory, K: Key>(hovered: &[K], path: &[K]) -> (Vec<K>, Vec<K>) {
    (select::<M, K>(path, hovered, false), select::<M, K>(hovered, path, false))
}

/// What a release on `path` clicks: the pressed elements still under the
/// pointer, deepest first (`both(pressed, path)`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out@ == both(pressed@, path@), no_unwind))]
pub fn click_targets<M: VecMemory, K: Key>(pressed: &[K], path: &[K]) -> Vec<K> {
    select::<M, K>(pressed, path, true)
}

/// The first flagged index: the innermost element on a path that can take
/// the event.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        match r {
            Some(i) => i < flags@.len() && flags@[i as int] && forall|j: int| 0 <= j < i ==> !flags@[j],
            None => forall|j: int| 0 <= j < flags@.len() ==> !flags@[j],
        },
    no_unwind
))]
pub fn first_flagged(flags: &[bool]) -> Option<usize> {
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= flags@.len(), forall|j: int| 0 <= j < i ==> !flags@[j],
        decreases flags@.len() - i
    ))]
    while i < flags.len() {
        if flags[i] {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// The focusable element Tab (Shift+Tab when `back`) moves to among `len`
/// from the one at `index` (`tab`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires len > 0, index matches Some(i) ==> i < len,
    ensures r < len, r == tab(match index { Some(i) => Some(i as int), None => None }, len as int, back),
    no_unwind
))]
pub fn tab_next(index: Option<usize>, len: usize, back: bool) -> usize {
    match index {
        None => {
            if back { len - 1 } else { 0 }
        }
        Some(i) => {
            if back {
                #[cfg(verus_keep_ghost)]
                proof! {
                    if i > 0 {
                        vstd::arithmetic::div_mod::lemma_mod_add_multiples_vanish(i - 1, len as int);
                        vstd::arithmetic::div_mod::lemma_small_mod((i - 1) as nat, len as nat);
                    } else {
                        vstd::arithmetic::div_mod::lemma_small_mod((len - 1) as nat, len as nat);
                    }
                }
                if i > 0 { i - 1 } else { len - 1 }
            } else {
                #[cfg(verus_keep_ghost)]
                proof! {
                    if i + 1 < len {
                        vstd::arithmetic::div_mod::lemma_small_mod((i + 1) as nat, len as nat);
                    } else {
                        vstd::arithmetic::div_mod::lemma_mod_self_0(len as int);
                    }
                }
                if i + 1 < len { i + 1 } else { 0 }
            }
        }
    }
}
