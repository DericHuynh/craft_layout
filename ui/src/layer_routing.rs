//! Which layer an element paints in, verified with Verus
//! (`ui/proofs/repaint.rs` includes this file).
//!
//! An element's path runs from the body down to it. Each element on it
//! may be a composited scroll container (its children paint in its scroll
//! layer) and a composited effect root (it and its subtree paint in its
//! effect layer). `owner` gives the layer the element paints in, which is
//! where `Graph::context_at` sends its damage: the innermost effect root on
//! the path, the element included, or the innermost container strictly
//! above it, whichever is deeper; the canvas (the root layer) when there is
//! none.
//!
//! The walks that paint a layer (`frame::WalkScope`) start at its root and
//! skip what other layers paint: they do not enter effect roots other than
//! their start (`hides`), do not go below containers (`cuts`), and a scroll
//! layer's walk paints only its container's children (`opens`).
//! `damage_goes_where_it_paints` proves that the walk of a layer paints an
//! element exactly when that layer is the element's owner: every element
//! paints in exactly one layer, and its damage goes to that layer.
#![allow(unexpected_cfgs)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What an element on a path is, for compositing.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Mark {
    /// A composited scroll container.
    pub container: bool,
    /// A composited effect root.
    pub effect: bool,
}

/// A layer, by the index on the path of the element that roots it.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// The canvas.
    Root,
    /// The scroll layer of the container at this index.
    Scroll(usize),
    /// The effect layer of the root at this index.
    Effect(usize),
}

#[cfg(verus_keep_ghost)]
verus! {

/// The element at `j` decides the layer of the path's last element: an
/// effect root (itself or above), or a container strictly above.
pub open spec fn decides(p: Seq<Mark>, j: int) -> bool {
    p[j].effect || (p[j].container && j < p.len() - 1)
}

/// The deepest index below `k` that decides, or -1.
pub open spec fn innermost(p: Seq<Mark>, k: int) -> int
    decreases k,
{
    if k <= 0 { -1 } else if decides(p, k - 1) { k - 1 } else { innermost(p, k - 1) }
}

/// The layer the path's last element paints in.
pub open spec fn owner_of(p: Seq<Mark>) -> Owner {
    let j = innermost(p, p.len() as int);
    if j < 0 {
        Owner::Root
    } else if j < p.len() - 1 && p[j].container {
        Owner::Scroll(j as usize)
    } else {
        Owner::Effect(j as usize)
    }
}

/// Where a layer's walk starts, and whether it paints its start's own
/// operations (a scroll layer paints only its container's children).
pub open spec fn start_of(o: Owner) -> (int, bool) {
    match o {
        Owner::Root => (0, false),
        Owner::Scroll(s) => (s as int, true),
        Owner::Effect(s) => (s as int, false),
    }
}

/// A layer that exists for this path: the root, or one rooted at an
/// element of it with the matching mark.
pub open spec fn layer_on(p: Seq<Mark>, o: Owner) -> bool {
    match o {
        Owner::Root => true,
        Owner::Scroll(s) => s < p.len() && p[s as int].container,
        Owner::Effect(s) => s < p.len() && p[s as int].effect,
    }
}

/// The walk of layer `o` paints the path's last element: it starts on the
/// path, enters every element after its start (none of them an effect
/// root, which it hides), goes below every element before the last (none a
/// container, which it cuts, unless it is the start it opens), and paints
/// the last element's own operations (not a scroll layer's container).
pub open spec fn paints(p: Seq<Mark>, o: Owner) -> bool {
    let (s, skip) = start_of(o);
    let n = p.len() - 1;
    &&& 0 <= s <= n
    &&& forall|k: int| s < k <= n ==> !(#[trigger] p[k]).effect
    &&& forall|k: int| s <= k < n ==> (k == s && skip) || !(#[trigger] p[k]).container
    &&& !(s == n && skip)
}

proof fn innermost_is_deepest(p: Seq<Mark>, k: int)
    requires 0 <= k <= p.len(),
    ensures
        -1 <= innermost(p, k) < k,
        innermost(p, k) >= 0 ==> decides(p, innermost(p, k)),
        forall|i: int| innermost(p, k) < i < k ==> !decides(p, i),
    decreases k,
{
    if k > 0 && !decides(p, k - 1) {
        innermost_is_deepest(p, k - 1);
    }
}

/// Every element paints in exactly one layer, its owner: the walk of any
/// layer on its path paints it exactly when that layer owns it. (The body
/// starts the canvas's walk and is never an effect root.)
pub proof fn damage_goes_where_it_paints(p: Seq<Mark>, o: Owner)
    requires 0 < p.len() <= usize::MAX, !p[0].effect, layer_on(p, o),
    ensures paints(p, o) == (owner_of(p) == o),
{
    let len = p.len() as int;
    let n = len - 1;
    innermost_is_deepest(p, len);
    let j = innermost(p, len);
    match o {
        Owner::Root => {
            if paints(p, o) {
                assert forall|i: int| 0 <= i < len implies !decides(p, i) by {
                    if i > 0 { assert(!p[i].effect); }
                    if i < n { assert(!p[i].container); }
                }
            } else if j < 0 {
                assert forall|k: int| 0 < k <= n implies !(#[trigger] p[k]).effect by { assert(!decides(p, k)); }
                assert forall|k: int| 0 <= k < n implies !(#[trigger] p[k]).container by { assert(!decides(p, k)); }
            }
        }
        Owner::Scroll(s) => {
            let s = s as int;
            if paints(p, o) {
                assert(decides(p, s));
                assert forall|i: int| s < i < len implies !decides(p, i) by {
                    assert(!p[i].effect);
                    if i < n { assert(!p[i].container); }
                }
                if j > s { assert(!decides(p, j)); }
                if j < s { assert(!decides(p, s)); }
            } else if owner_of(p) == o {
                assert(0 <= j < len);
                assert(j == s);
                assert forall|k: int| s < k <= n implies !(#[trigger] p[k]).effect by { assert(!decides(p, k)); }
                assert forall|k: int| s <= k < n implies (k == s) || !(#[trigger] p[k]).container by {
                    if k > s { assert(!decides(p, k)); }
                }
            }
        }
        Owner::Effect(s) => {
            let s = s as int;
            if paints(p, o) {
                assert(decides(p, s));
                assert forall|i: int| s < i < len implies !decides(p, i) by {
                    assert(!p[i].effect);
                    if i < n { assert(!p[i].container); }
                }
                if j > s { assert(!decides(p, j)); }
                if j < s { assert(!decides(p, s)); }
                if s < n { assert(!p[s].container); }
            } else if owner_of(p) == o {
                assert(0 <= j < len);
                assert(j == s);
                assert forall|k: int| s < k <= n implies !(#[trigger] p[k]).effect by { assert(!decides(p, k)); }
                assert forall|k: int| s <= k < n implies !(#[trigger] p[k]).container by {
                    if k > s { assert(!decides(p, k)); }
                }
            }
        }
    }
}

} // verus!

/// The layer the last element of `path` (the body first) paints in.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(o =>
    requires path@.len() > 0,
    ensures o == owner_of(path@),
    no_unwind))]
pub fn owner(path: &[Mark]) -> Owner {
    let len = path.len();
    let mut k = len;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            k <= len, len == path@.len(), len > 0,
            innermost(path@, len as int) == innermost(path@, k as int),
        decreases k
    ))]
    while k > 0 {
        let j = k - 1;
        let m = path[j];
        if m.effect || (m.container && j < len - 1) {
            if j < len - 1 && m.container {
                return Owner::Scroll(j);
            }
            return Owner::Effect(j);
        }
        k = j;
    }
    Owner::Root
}

/// A scroll layer's walk opens its start: only its children paint there.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (skip_own && is_start), no_unwind))]
pub fn opens(skip_own: bool, is_start: bool) -> bool {
    skip_own && is_start
}

/// A walk does not go below a composited container it does not open.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (!opened && container), no_unwind))]
pub fn cuts(opened: bool, container: bool) -> bool {
    !opened && container
}

/// A walk does not enter an effect root other than its start.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (!is_start && effect), no_unwind))]
pub fn hides(is_start: bool, effect: bool) -> bool {
    !is_start && effect
}

#[cfg(test)]
mod tests {
    use super::{Mark, Owner, owner};

    const PLAIN: Mark = Mark { container: false, effect: false };
    const SCROLL: Mark = Mark { container: true, effect: false };
    const EFFECT: Mark = Mark { container: false, effect: true };

    #[test]
    fn the_innermost_layer_on_the_path_owns_an_element() {
        assert_eq!(owner(&[PLAIN, PLAIN]), Owner::Root);
        assert_eq!(owner(&[PLAIN, SCROLL, PLAIN]), Owner::Scroll(1));
        // A container paints itself in the layer around it.
        assert_eq!(owner(&[PLAIN, SCROLL]), Owner::Root);
        assert_eq!(owner(&[PLAIN, SCROLL, PLAIN, EFFECT, PLAIN]), Owner::Effect(3));
        assert_eq!(owner(&[PLAIN, EFFECT]), Owner::Effect(1));
        // Both: its own operations in its effect layer, its children's in
        // its scroll layer.
        let both = Mark { container: true, effect: true };
        assert_eq!(owner(&[PLAIN, both]), Owner::Effect(1));
        assert_eq!(owner(&[PLAIN, both, PLAIN]), Owner::Scroll(1));
    }
}
