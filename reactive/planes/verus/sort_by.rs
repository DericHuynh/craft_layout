//! craft_planes' `SortedBy` (`src/sort_by.rs`): a B-tree whose keys each
//! hold a raw pointer to the comparator, which the `SortedBy` owns, boxed.
//! Its one `unsafe` read (`ByCmp::cmp`, `&*self.cmp`) is sound if every
//! key's pointer is the box's address and the box is alive whenever the
//! map compares. Modelled over an abstract heap: the box's address and
//! whether it is alive, each key's pointer, whether the map is alive.
//!
//! Each operation is the wrapper's: `new` (the box allocated), `insert`
//! and `remove` (a key made by `at`, pointing at `&*self.compare`),
//! `clear`, a move of the `SortedBy` (or a send to another thread: the
//! same move; a `Box`'s contents stay put), and the drop (fields in
//! declaration order: the map, comparing nothing as it drops, then the
//! box).
//!
//! Proved: `inv` (while the map is alive, the box is, and every key
//! points at it) holds after each, so every comparison the map makes
//! dereferences the live comparator (`lemma_compare_is_sound`). And the
//! design it rules out: the comparator kept inline (not boxed), a move
//! changes its address and the keys dangle (`lemma_inline_dangles`).
use vstd::prelude::*;

verus! {

pub struct S {
    /// Where the boxed comparator is, and whether it is allocated.
    pub addr: int,
    pub box_live: bool,
    /// Each key's comparator pointer.
    pub keys: Seq<int>,
    pub map_live: bool,
}

pub open spec fn inv(s: S) -> bool {
    &&& s.map_live ==> s.box_live
    &&& forall|i: int| 0 <= i < s.keys.len() ==> #[trigger] s.keys[i] == s.addr
    &&& !s.map_live ==> s.keys.len() == 0
}

/// `SortedBy::new`: the comparator boxed at `addr`, an empty map.
pub open spec fn new(addr: int) -> S { S { addr, box_live: true, keys: Seq::empty(), map_live: true } }
/// `insert`: a key from `at` (its pointer `&*self.compare`).
pub open spec fn insert(s: S, at: int) -> S { S { keys: s.keys.insert(at, s.addr), ..s } }
/// `remove`: the key at `at` taken off.
pub open spec fn remove(s: S, at: int) -> S { S { keys: s.keys.remove(at), ..s } }
pub open spec fn clear(s: S) -> S { S { keys: Seq::empty(), ..s } }
/// A move of the `SortedBy` (or a send): the box's contents stay put.
pub open spec fn moved(s: S) -> S { s }
/// The drop: the map first (comparing nothing), then the box.
pub open spec fn drop_map(s: S) -> S { S { keys: Seq::empty(), map_live: false, ..s } }
pub open spec fn drop_box(s: S) -> S { S { box_live: false, ..s } }

pub proof fn lemma_new(addr: int) ensures inv(new(addr)) {}
pub proof fn lemma_insert(s: S, at: int) requires inv(s), s.map_live, 0 <= at <= s.keys.len() ensures inv(insert(s, at)) {
    assert forall|i: int| 0 <= i < insert(s, at).keys.len() implies #[trigger] insert(s, at).keys[i] == s.addr by {
        if i < at { assert(insert(s, at).keys[i] == s.keys[i]); } else if i > at { assert(insert(s, at).keys[i] == s.keys[i - 1]); }
    }
}
pub proof fn lemma_remove(s: S, at: int) requires inv(s), 0 <= at < s.keys.len() ensures inv(remove(s, at)) {
    assert forall|i: int| 0 <= i < remove(s, at).keys.len() implies #[trigger] remove(s, at).keys[i] == s.addr by {
        if i < at { assert(remove(s, at).keys[i] == s.keys[i]); } else { assert(remove(s, at).keys[i] == s.keys[i + 1]); }
    }
}
pub proof fn lemma_clear(s: S) requires inv(s) ensures inv(clear(s)) {}
pub proof fn lemma_moved(s: S) requires inv(s) ensures inv(moved(s)) {}
pub proof fn lemma_drop(s: S) requires inv(s) ensures inv(drop_map(s)), inv(drop_box(drop_map(s))) {}

/// A comparison (`ByCmp::cmp` of keys `i` and `j`, made by the map while it
/// is alive) dereferences the live comparator.
pub proof fn lemma_compare_is_sound(s: S, i: int, j: int)
    requires inv(s), s.map_live, 0 <= i < s.keys.len(), 0 <= j < s.keys.len(),
    ensures s.box_live, s.keys[i] == s.addr, s.keys[j] == s.addr,
{}

/// The design ruled out: the comparator inline in the struct, at the
/// struct's address. A move to `to` changes it; the keys still point at
/// the old place.
pub open spec fn moved_inline(s: S, to: int) -> S { S { addr: to, ..s } }

pub proof fn lemma_inline_dangles(addr: int, to: int)
    requires addr != to,
    ensures ({
        let s = insert(new(addr), 0);
        inv(s) && !inv(moved_inline(s, to))
    }),
{
    let s = insert(new(addr), 0);
    lemma_insert(new(addr), 0);
    assert(moved_inline(s, to).keys[0] == addr);
}

} // verus!
