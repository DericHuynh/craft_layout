//! Disposal ends a scope's subtree from the leaves up: no live scope is
//! ever under an ended one.
//!
//! The model is `stop_scope` in `src/scope.rs`: take the scope's children,
//! stop each (newest first; a child that already ended is skipped), mark the
//! scope ended, then take it out of its parent's children. Cleanups run
//! after the children's, newest first, and need no model of their own: the
//! loop that runs them is the plain reverse walk of a vector.
//!
//! Proved:
//!
//! - `wf` is kept by `stop`, whatever is stopped: parents rank below their
//!   children (so the recursion ends), each scope's children list names
//!   scopes whose parent it is, and every live scope is in its parent's
//!   list;
//! - `closed` is kept: every live scope's parent is live, also while a
//!   disposal is under way;
//! - `stop(s)` ends `s` and only ends scopes (none comes back).
use vstd::prelude::*;

verus! {

pub const NONE: usize = usize::MAX;

pub struct Scopes {
    pub parent: Vec<usize>,
    pub live: Vec<bool>,
    pub children: Vec<Vec<usize>>,
    /// A rank that rises from parent to child, bounded by `top`.
    pub rank: Ghost<Seq<nat>>,
    pub top: Ghost<nat>,
    /// The scopes whose children are taken: those a disposal under way is
    /// stopping (the ancestors of the one it is in).
    pub taken: Ghost<Seq<bool>>,
}

impl Scopes {
    pub open spec fn n(&self) -> nat { self.parent@.len() }

    /// No live scope under an ended one.
    pub open spec fn closed(&self) -> bool {
        forall|c: int| #![trigger self.live@[c]] 0 <= c < self.n() && self.live@[c] && self.parent@[c] != NONE ==> self.live@[self.parent@[c] as int]
    }

    pub open spec fn wf(&self) -> bool {
        &&& self.n() < NONE as nat
        &&& self.live@.len() == self.n()
        &&& self.children@.len() == self.n()
        &&& self.rank@.len() == self.n()
        &&& self.taken@.len() == self.n()
        &&& forall|c: int| #![trigger self.parent@[c]] 0 <= c < self.n() && self.parent@[c] != NONE ==> {
            &&& (self.parent@[c] as int) < self.n()
            &&& self.rank@[self.parent@[c] as int] < self.rank@[c]
        }
        &&& forall|c: int| 0 <= c < self.n() ==> #[trigger] self.rank@[c] <= self.top@
        &&& forall|p: int, i: int| #![trigger self.children@[p]@[i]] 0 <= p < self.n() && 0 <= i < self.children@[p]@.len() ==>
            0 <= self.children@[p]@[i] < self.n() && self.parent@[self.children@[p]@[i] as int] as int == p
        // A live scope is in its parent's list, unless a disposal took it.
        &&& forall|c: int| #![trigger self.live@[c]] 0 <= c < self.n() && self.live@[c] && self.parent@[c] != NONE ==> {
            let p = self.parent@[c] as int;
            self.taken@[p] || self.children@[p]@.contains(c as usize)
        }
        &&& forall|t: int| #![trigger self.taken@[t]] 0 <= t < self.n() && self.taken@[t] ==> self.live@[t]
    }

    /// Ends `s` and the live scopes under it.
    pub fn stop(&mut self, s: usize)
        requires
            old(self).wf(), old(self).closed(), (s as int) < old(self).n(),
            // Only the disposals under way above `s` have taken children.
            forall|t: int| 0 <= t < old(self).n() && old(self).taken@[t] ==> old(self).rank@[t] < old(self).rank@[s as int],
        ensures
            final(self).wf(), final(self).closed(),
            final(self).n() == old(self).n(),
            final(self).parent@ == old(self).parent@,
            final(self).rank@ == old(self).rank@,
            final(self).top@ == old(self).top@,
            final(self).taken@ == old(self).taken@,
            !final(self).live@[s as int],
            forall|c: int| 0 <= c < final(self).n() && final(self).live@[c] ==> old(self).live@[c],
        decreases old(self).top@ - old(self).rank@[s as int],
    {
        if !self.live[s] {
            return;
        }
        proof {
            // No disposal under way has taken `s`'s children: each ranks
            // below it.
            if old(self).taken@[s as int] { assert(old(self).rank@[s as int] < old(self).rank@[s as int]); }
        }
        let ghost before = self.live@;
        let kids = self.children[s].clone();
        self.children.set(s, Vec::new());
        proof {
            self.taken@ = self.taken@.update(s as int, true);
            assert forall|p: int, i: int| #![trigger self.children@[p]@[i]] 0 <= p < self.n() && 0 <= i < self.children@[p]@.len() implies
                0 <= self.children@[p]@[i] < self.n() && self.parent@[self.children@[p]@[i] as int] as int == p by {
                assert(p != s as int);
                assert(self.children@[p] == old(self).children@[p]);
            }
        }
        let mut i = kids.len();
        while i > 0
            invariant
                old(self).wf(), old(self).closed(), (s as int) < old(self).n(),
                old(self).live@[s as int], !old(self).taken@[s as int],
                forall|t: int| 0 <= t < old(self).n() && old(self).taken@[t] ==> old(self).rank@[t] < old(self).rank@[s as int],
                self.wf(), self.closed(),
                self.n() == old(self).n(),
                self.parent@ == old(self).parent@,
                self.rank@ == old(self).rank@,
                self.top@ == old(self).top@,
                self.taken@ == old(self).taken@.update(s as int, true),
                self.live@[s as int],
                i <= kids@.len(),
                kids@ == old(self).children@[s as int]@,
                forall|c: int| 0 <= c < self.n() && self.live@[c] ==> old(self).live@[c],
                forall|j: int| i <= j < kids@.len() ==> !self.live@[kids@[j] as int],
            decreases i,
        {
            i -= 1;
            let k = kids[i];
            proof {
                assert(old(self).children@[s as int]@[i as int] == k);
                assert(old(self).parent@[old(self).children@[s as int]@[i as int] as int] as int == s as int);
                assert(self.parent@[k as int] == s);
                assert(self.parent@[k as int] != NONE);
                assert forall|t: int| 0 <= t < self.n() && self.taken@[t] implies self.rank@[t] < self.rank@[k as int] by {
                    if t != s as int { assert(old(self).taken@[t]); }
                }
            }
            self.stop(k);
            proof {
                // `s` is taken, and taken scopes are live.
                assert(self.taken@[s as int]);
            }
        }
        proof {
            // No live child of `s` is left: a live one now was live before,
            // so it was in the list just walked.
            assert forall|c: int| 0 <= c < self.n() && self.live@[c] && self.parent@[c] == s implies false by {
                assert(old(self).live@[c]);
                assert(!old(self).taken@[s as int]);
                assert(old(self).children@[s as int]@.contains(c as usize));
                let j = choose|j: int| 0 <= j < kids@.len() && kids@[j] == c as usize;
                assert(!self.live@[kids@[j] as int]);
            }
        }
        self.live.set(s, false);
        proof {
            self.taken@ = self.taken@.update(s as int, false);
            assert(self.taken@ =~= old(self).taken@);
        }
        let p = self.parent[s];
        if p != NONE {
            let old_list = self.children[p].clone();
            let mut kept: Vec<usize> = Vec::new();
            let mut j = 0;
            while j < old_list.len()
                invariant
                    j <= old_list@.len(),
                    old_list@ == self.children@[p as int]@,
                    forall|a: int| 0 <= a < kept@.len() ==> old_list@.contains(#[trigger] kept@[a]) && kept@[a] != s,
                    forall|b: int| 0 <= b < j && old_list@[b] != s ==> kept@.contains(#[trigger] old_list@[b]),
                decreases old_list@.len() - j,
            {
                let ghost prev = kept@;
                if old_list[j] != s {
                    kept.push(old_list[j]);
                    proof {
                        assert(kept@[kept@.len() - 1] == old_list@[j as int]);
                        assert forall|x: usize| prev.contains(x) implies kept@.contains(x) by {
                            let a = choose|a: int| 0 <= a < prev.len() && prev[a] == x;
                            assert(kept@[a] == x);
                        }
                    }
                }
                j += 1;
            }
            assert(j == old_list@.len());
            assert(forall|b: int| 0 <= b < old_list@.len() && old_list@[b] != s ==> kept@.contains(#[trigger] old_list@[b]));
            self.children.set(p, kept);
            proof {
                assert forall|q: int, a: int| #![trigger self.children@[q]@[a]] 0 <= q < self.n() && 0 <= a < self.children@[q]@.len() implies
                    0 <= self.children@[q]@[a] < self.n() && self.parent@[self.children@[q]@[a] as int] as int == q by {
                    if q == p as int {
                        let c = self.children@[q]@[a];
                        assert(old_list@.contains(c));
                        let b = choose|b: int| 0 <= b < old_list@.len() && old_list@[b] == c;
                    }
                }
                assert forall|c: int| #![trigger self.live@[c]] 0 <= c < self.n() && self.live@[c] && self.parent@[c] != NONE implies {
                    let q = self.parent@[c] as int;
                    self.taken@[q] || self.children@[q]@.contains(c as usize)
                } by {
                    let q = self.parent@[c] as int;
                    if q == p as int && !self.taken@[q] {
                        assert(c != s as int);
                        assert(old_list@.contains(c as usize));
                        let b = choose|b: int| 0 <= b < old_list@.len() && old_list@[b] == c as usize;
                        assert(kept@.contains(old_list@[b]));
                    }
                }
            }
        }
    }
}

} // verus!

fn main() {}
