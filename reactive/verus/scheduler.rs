//! The engine's marking step, `Graph::write_compared` without the `is`
//! readers, as a Verus model over plain vectors: marks and subscriber
//! lists. Each edge carries the aspects its reader read, a range of leaves
//! `(start, end)`; the engine keeps
//! them with the reader (`Graph::read_by`), the model with the subscriber,
//! which is the same function of the edge. It proves the invariant the scheduler relies on:
//!
//! > a node that is not clean has no clean subscriber
//!
//! is kept by a write, that marks only rise, and that every reader of the
//! written aspects ends dirty. With it, refreshing raises only nodes
//! already marked, never a clean one, so a value is written only while its
//! node is not clean (S4).
use vstd::prelude::*;
use vstd::set_lib::*;

verus! {

pub const CLEAN: u8 = 0;
pub const CHECK: u8 = 1;
pub const DIRTY: u8 = 2;
pub const COMPUTING: u8 = 3;

pub type Subs = Seq<Vec<(usize, (u32, u32))>>;

pub open spec fn wf(marks: Seq<u8>, subs: Subs) -> bool {
    &&& marks.len() == subs.len()
    &&& forall|n: int| 0 <= n < marks.len() ==> #[trigger] marks[n] <= COMPUTING
    &&& forall|n: int, i: int| 0 <= n < subs.len() && 0 <= i < subs[n].len() ==> #[trigger] subs[n][i].0 < marks.len()
}

/// Every node that is not clean, and not in `work`, has no clean subscriber.
pub open spec fn closed_except(marks: Seq<u8>, subs: Subs, work: Seq<usize>) -> bool {
    forall|n: int, i: int| 0 <= n < subs.len() && 0 <= i < subs[n].len() && marks[n] != CLEAN && !work.contains(n as usize)
        ==> marks[#[trigger] subs[n][i].0 as int] != CLEAN
}

pub open spec fn closed(marks: Seq<u8>, subs: Subs) -> bool { closed_except(marks, subs, Seq::empty()) }

/// Marks only rise: not clean stays not clean, dirty stays dirty, and no
/// node becomes computing.
pub open spec fn rises(before: Seq<u8>, after: Seq<u8>) -> bool {
    &&& before.len() == after.len()
    &&& forall|n: int| 0 <= n < before.len() && before[n] != CLEAN ==> #[trigger] after[n] != CLEAN
    &&& forall|n: int| 0 <= n < before.len() && before[n] == DIRTY ==> #[trigger] after[n] == DIRTY
    &&& forall|n: int| 0 <= n < before.len() && before[n] != COMPUTING ==> #[trigger] after[n] != COMPUTING
}

/// The nodes that are not clean.
pub open spec fn marked(marks: Seq<u8>) -> Set<int> {
    set_int_range(0, marks.len() as int).filter(|n: int| marks[n] != CLEAN)
}

proof fn lemma_marked_bounded(marks: Seq<u8>)
    ensures
        marked(marks).len() <= marks.len(),
        forall|n: int| #[trigger] marked(marks).contains(n) <==> 0 <= n < marks.len() && marks[n] != CLEAN,
{
    let all = set_int_range(0, marks.len() as int);
    lemma_int_range(0, marks.len() as int);
    assert(marked(marks).subset_of(all));
    lemma_len_subset(marked(marks), all);
}

/// Whether two leaf ranges share a leaf (`Aspects::meets`).
pub open spec fn meets(a: (u32, u32), b: (u32, u32)) -> bool {
    a.0 < b.1 && b.0 < a.1 && a.0 < a.1 && b.0 < b.1
}

/// `Aspects::meets`, as the engine computes it.
fn meets_exec(a: (u32, u32), b: (u32, u32)) -> (r: bool)
    ensures r == meets(a, b),
{
    a.0 < b.1 && b.0 < a.1 && a.0 < a.1 && b.0 < b.1
}

pub struct Graph {
    pub marks: Vec<u8>,
    /// Per node, its subscribers and the aspects each reads.
    pub subscribers: Vec<Vec<(usize, (u32, u32))>>,
}

impl Graph {
    /// `Graph::raise`: true if the node was clean.
    fn raise(&mut self, id: usize, to: u8) -> (was_clean: bool)
        requires wf(old(self).marks@, old(self).subscribers@), id < old(self).marks.len(), to == CHECK || to == DIRTY,
        ensures
            final(self).subscribers@ == old(self).subscribers@,
            wf(final(self).marks@, final(self).subscribers@),
            rises(old(self).marks@, final(self).marks@),
            was_clean == (old(self).marks[id as int] == CLEAN),
            final(self).marks[id as int] != CLEAN,
            to == DIRTY && old(self).marks[id as int] != COMPUTING ==> final(self).marks[id as int] == DIRTY,
            forall|j: int| 0 <= j < final(self).marks.len() && j != id ==> final(self).marks[j] == old(self).marks[j],
            marked(final(self).marks@) == marked(old(self).marks@).insert(id as int),
    {
        let was = self.marks[id];
        if was == CLEAN { self.marks.set(id, to); }
        else if was == CHECK && to == DIRTY { self.marks.set(id, DIRTY); }
        proof { lemma_marked_bounded(self.marks@); lemma_marked_bounded(old(self).marks@); }
        assert(marked(self.marks@) =~= marked(old(self).marks@).insert(id as int));
        was == CLEAN
    }

    /// `Graph::write`: marks the readers of `aspects` dirty and everything
    /// downstream at least check.
    pub fn write(&mut self, id: usize, aspects: (u32, u32))
        requires wf(old(self).marks@, old(self).subscribers@), closed(old(self).marks@, old(self).subscribers@), id < old(self).marks.len(),
        ensures
            final(self).subscribers@ == old(self).subscribers@,
            closed(final(self).marks@, final(self).subscribers@),
            rises(old(self).marks@, final(self).marks@),
            forall|i: int| 0 <= i < old(self).subscribers[id as int].len() && meets(#[trigger] old(self).subscribers[id as int][i].1, aspects)
                && old(self).marks[old(self).subscribers[id as int][i].0 as int] != COMPUTING
                ==> final(self).marks[old(self).subscribers[id as int][i].0 as int] == DIRTY,
    {
        let ghost subs = self.subscribers@;
        let ghost start = self.marks@;
        let mut work: Vec<usize> = Vec::new();
        let count = self.subscribers[id].len();
        let mut i = 0;
        while i < count
            invariant
                self.subscribers@ == subs, wf(self.marks@, subs), id < self.marks.len(), count == subs[id as int].len(), i <= count,
                closed_except(self.marks@, subs, work@),
                rises(start, self.marks@),
                forall|k: int| 0 <= k < work.len() ==> #[trigger] work[k] < self.marks.len() && self.marks[work[k] as int] != CLEAN,
                forall|j: int| 0 <= j < i && meets(#[trigger] subs[id as int][j].1, aspects) && start[subs[id as int][j].0 as int] != COMPUTING
                    ==> self.marks[subs[id as int][j].0 as int] == DIRTY,
            decreases count - i,
        {
            let (sub, read) = self.subscribers[id][i];
            if meets_exec(read, aspects) {
                let ghost before = self.marks@;
                let ghost work_before = work@;
                let raised = self.raise(sub, DIRTY);
                if raised { work.push(sub); }
                assert(closed_except(self.marks@, subs, work@)) by {
                    assert forall|n: int, k: int| 0 <= n < subs.len() && 0 <= k < subs[n].len() && self.marks[n] != CLEAN && !work@.contains(n as usize)
                        implies self.marks[#[trigger] subs[n][k].0 as int] != CLEAN by {
                        if raised { assert(work@ == work_before.push(sub)); assert(work@[work_before.len() as int] == sub); }
                        if n == sub as int { assert(work@.contains(sub) || before[n] != CLEAN); }
                        assert(before[n] != CLEAN);
                        if raised { assert(!work_before.contains(n as usize)) by { if work_before.contains(n as usize) { let q = choose|q: int| 0 <= q < work_before.len() && work_before[q] == n as usize; assert(work@[q] == n as usize); } } }
                        assert(before[subs[n][k].0 as int] != CLEAN);
                    };
                };
            }
            i = i + 1;
        }
        while work.len() > 0
            invariant
                self.subscribers@ == subs, wf(self.marks@, subs), id < self.marks.len(),
                closed_except(self.marks@, subs, work@),
                rises(start, self.marks@),
                forall|k: int| 0 <= k < work.len() ==> #[trigger] work[k] < self.marks.len() && self.marks[work[k] as int] != CLEAN,
                forall|j: int| 0 <= j < count && meets(#[trigger] subs[id as int][j].1, aspects) && start[subs[id as int][j].0 as int] != COMPUTING
                    ==> self.marks[subs[id as int][j].0 as int] == DIRTY,
                count == subs[id as int].len(),
            decreases self.marks.len() - marked(self.marks@).len(), work.len(),
        {
            proof { lemma_marked_bounded(self.marks@); }
            let ghost before_iter = self.marks@;
            let ghost queued = work@;
            let node = work.pop().unwrap();
            let ghost rest = work@;
            assert(queued == rest.push(node));
            let n_subs = self.subscribers[node].len();
            let mut k = 0;
            while k < n_subs
                invariant
                    self.subscribers@ == subs, wf(self.marks@, subs), id < self.marks.len(),
                    node < self.marks.len(), n_subs == subs[node as int].len(), k <= n_subs,
                    self.marks[node as int] != CLEAN,
                    forall|j: int| 0 <= j < k ==> self.marks[#[trigger] subs[node as int][j].0 as int] != CLEAN,
                    // Closed, except the queue and `node`.
                    forall|n: int, j: int| 0 <= n < subs.len() && 0 <= j < subs[n].len() && self.marks[n] != CLEAN
                        && !work@.contains(n as usize) && n != node as int
                        ==> self.marks[#[trigger] subs[n][j].0 as int] != CLEAN,
                    rises(start, self.marks@),
                    rises(before_iter, self.marks@),
                    forall|q: int| 0 <= q < work.len() ==> #[trigger] work[q] < self.marks.len() && self.marks[work[q] as int] != CLEAN,
                    forall|j: int| 0 <= j < count && meets(#[trigger] subs[id as int][j].1, aspects) && start[subs[id as int][j].0 as int] != COMPUTING
                        ==> self.marks[subs[id as int][j].0 as int] == DIRTY,
                    count == subs[id as int].len(),
                    // Termination: the queue grows only when a node is marked.
                    work.len() >= rest.len(),
                    work@.subrange(0, rest.len() as int) == rest,
                    marked(before_iter).subset_of(marked(self.marks@)),
                    work.len() - rest.len() <= marked(self.marks@).len() - marked(before_iter).len(),
                decreases n_subs - k,
            {
                let (sub, _) = self.subscribers[node][k];
                let ghost before = self.marks@;
                let ghost work_before = work@;
                let raised = self.raise(sub, CHECK);
                proof {
                    lemma_marked_bounded(before);
                    lemma_marked_bounded(self.marks@);
                    if raised {
                        assert(!marked(before).contains(sub as int));
                        assert(marked(self.marks@).len() == marked(before).len() + 1);
                    } else {
                        assert(marked(self.marks@) =~= marked(before));
                    }
                }
                if raised { work.push(sub); }
                assert(work@.subrange(0, rest.len() as int) == rest) by {
                    if raised { assert(work@.subrange(0, rest.len() as int) =~= work_before.subrange(0, rest.len() as int)); }
                };
                assert forall|j: int| 0 <= j < k + 1 implies self.marks[#[trigger] subs[node as int][j].0 as int] != CLEAN by {
                    if j < k { assert(before[subs[node as int][j].0 as int] != CLEAN); }
                };
                assert forall|n: int, j: int| 0 <= n < subs.len() && 0 <= j < subs[n].len() && self.marks[n] != CLEAN
                    && !work@.contains(n as usize) && n != node as int
                    implies self.marks[#[trigger] subs[n][j].0 as int] != CLEAN by {
                    if raised { assert(work@ == work_before.push(sub)); }
                    if n == sub as int && raised { assert(work@[work_before.len() as int] == sub); }
                    assert(before[n] != CLEAN);
                    assert(!work_before.contains(n as usize)) by {
                        if work_before.contains(n as usize) {
                            let q = choose|q: int| 0 <= q < work_before.len() && work_before[q] == n as usize;
                            if raised { assert(work@[q] == n as usize); } else { assert(work@[q] == n as usize); }
                        }
                    };
                    assert(before[subs[n][j].0 as int] != CLEAN);
                };
                k = k + 1;
            }
            assert(closed_except(self.marks@, subs, work@)) by {
                assert forall|n: int, j: int| 0 <= n < subs.len() && 0 <= j < subs[n].len() && self.marks[n] != CLEAN && !work@.contains(n as usize)
                    implies self.marks[#[trigger] subs[n][j].0 as int] != CLEAN by {
                    if n != node as int {
                        assert(!rest.contains(n as usize)) by {
                            if rest.contains(n as usize) {
                                let q = choose|q: int| 0 <= q < rest.len() && rest[q] == n as usize;
                                assert(work@.subrange(0, rest.len() as int)[q] == n as usize);
                            }
                        };
                    }
                };
            };
            proof {
                lemma_marked_bounded(self.marks@);
                lemma_len_subset(marked(before_iter), marked(self.marks@));
            }
        }
        assert(closed(self.marks@, subs)) by {
            assert forall|n: int, i: int| 0 <= n < subs.len() && 0 <= i < subs[n].len() && self.marks[n] != CLEAN && !Seq::<usize>::empty().contains(n as usize)
                implies self.marks[#[trigger] subs[n][i].0 as int] != CLEAN by {
                assert(!work@.contains(n as usize));
            };
        };
    }
}

} // verus!
