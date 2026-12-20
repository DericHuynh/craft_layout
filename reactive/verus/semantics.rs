//! The engine's contract, proved over a model of its scheduler in which
//! rules read cells dynamically, as closures over `cx` do.
//!
//! A rule is a *reader program*: given the values it has read so far, it
//! either reads one more cell (`Rules::step`) or finishes with a value
//! (`Rules::result`). `if cx[flag] { cx[a] } else { cx[b] }` reads `flag`,
//! then `a` or `b` depending on what it saw. A run records the cells it
//! read (its sources) and their versions.
//!
//! The contract:
//! 1. **Consistent** (`read`, `clean_is_from_scratch`): a read returns what
//!    a from-scratch evaluation of every rule over the current inputs
//!    gives, whatever each rule happens to read.
//! 2. **Minimal** (`run`'s precondition, `lemma_dirty_has_cause`): a rule
//!    runs only on its first read or when a cell it read last time was
//!    written, or recomputed to a different value, since then.
//!
//! Left out: aspects (every read reads the whole value), and the subscriber
//! lists, an index the engine keeps of "who read me" (here readers are found
//! from the sources directly).
use vstd::prelude::*;

verus! {

pub const CLEAN: u8 = 0;
pub const CHECK: u8 = 1;
pub const DIRTY: u8 = 2;

/// The derived cells' rules, as reader programs over cell values.
pub trait Rules {
    /// The next cell rule `n` reads, given the values read so far; `None`
    /// when it is done.
    spec fn step(&self, n: int, got: Seq<i64>) -> Option<int>;
    /// The rule's value, given everything it read.
    spec fn result(&self, n: int, got: Seq<i64>) -> i64;
    /// A bound on how many cells rule `n` reads.
    spec fn bound(&self, n: int) -> nat;

    fn next(&self, n: usize, got: &Vec<i64>) -> (r: Option<usize>)
        ensures r.is_some() == self.step(n as int, got@).is_some(), r.is_some() ==> r.unwrap() as int == self.step(n as int, got@).unwrap();
    fn finish(&self, n: usize, got: &Vec<i64>) -> (r: i64)
        ensures r == self.result(n as int, got@);
}

/// The values of `cells`, in order.
pub open spec fn args(values: Seq<i64>, cells: Seq<int>) -> Seq<i64> {
    Seq::new(cells.len(), |k: int| values[cells[k]])
}

/// What rule `n` reads against `values`, continuing from `cells` read so
/// far: the whole read sequence.
pub open spec fn trace_from<R: Rules>(rules: &R, values: Seq<i64>, n: int, cells: Seq<int>) -> Seq<int>
    decreases rules.bound(n) - cells.len(),
{
    if cells.len() >= rules.bound(n) { cells } else {
        match rules.step(n, args(values, cells)) {
            Some(s) => trace_from(rules, values, n, cells.push(s)),
            None => cells,
        }
    }
}

pub open spec fn trace<R: Rules>(rules: &R, values: Seq<i64>, n: int) -> Seq<int> {
    trace_from(rules, values, n, Seq::empty())
}

/// `cells` is how rule `n` begins reading against `values`.
pub open spec fn is_prefix<R: Rules>(rules: &R, values: Seq<i64>, n: int, cells: Seq<int>) -> bool {
    &&& cells.len() <= rules.bound(n)
    &&& forall|i: int| 0 <= i < cells.len() ==> #[trigger] rules.step(n, args(values, cells.subrange(0, i))) == Some(cells[i])
}

/// What rule `n` computes against `values`.
pub open spec fn outcome<R: Rules>(rules: &R, values: Seq<i64>, n: int) -> i64 {
    rules.result(n, args(values, trace(rules, values, n)))
}

/// A trace is decided by the values of the cells it reads.
pub proof fn lemma_trace_local<R: Rules>(rules: &R, a: Seq<i64>, b: Seq<i64>, n: int, cells: Seq<int>)
    requires
        forall|i: int| 0 <= i < trace_from(rules, a, n, cells).len() ==> {
            let c = #[trigger] trace_from(rules, a, n, cells)[i];
            0 <= c < a.len() && 0 <= c < b.len() && a[c] == b[c]
        },
        forall|i: int| 0 <= i < cells.len() ==> 0 <= #[trigger] cells[i] < a.len(),
    ensures trace_from(rules, b, n, cells) == trace_from(rules, a, n, cells),
    decreases rules.bound(n) - cells.len(),
{
    if cells.len() < rules.bound(n) {
        lemma_trace_extends(rules, a, n, cells);
        assert(args(a, cells) =~= args(b, cells)) by {
            assert forall|k: int| 0 <= k < cells.len() implies a[cells[k]] == b[cells[k]] by {
                assert(trace_from(rules, a, n, cells)[k] == cells[k]);
            };
        };
        match rules.step(n, args(a, cells)) {
            Some(s) => {
                assert forall|i: int| 0 <= i < cells.push(s).len() implies 0 <= #[trigger] cells.push(s)[i] < a.len() by {
                    if i == cells.len() {
                        lemma_trace_extends(rules, a, n, cells.push(s));
                        assert(trace_from(rules, a, n, cells)[i] == s);
                    }
                };
                lemma_trace_local(rules, a, b, n, cells.push(s));
            }
            None => {}
        }
    }
}

/// A trace extends what was read so far.
pub proof fn lemma_trace_extends<R: Rules>(rules: &R, values: Seq<i64>, n: int, cells: Seq<int>)
    ensures
        trace_from(rules, values, n, cells).len() >= cells.len(),
        forall|i: int| 0 <= i < cells.len() ==> #[trigger] trace_from(rules, values, n, cells)[i] == cells[i],
    decreases rules.bound(n) - cells.len(),
{
    if cells.len() < rules.bound(n) {
        match rules.step(n, args(values, cells)) {
            Some(s) => {
                lemma_trace_extends(rules, values, n, cells.push(s));
                assert forall|i: int| 0 <= i < cells.len() implies #[trigger] trace_from(rules, values, n, cells)[i] == cells[i] by {
                    assert(cells.push(s)[i] == cells[i]);
                };
            }
            None => {}
        }
    }
}

pub struct Graph {
    pub marks: Vec<u8>,
    pub values: Vec<i64>,
    pub derived: Vec<bool>,
    /// Per cell, what its last run read, in order.
    pub sources: Vec<Vec<usize>>,
    /// Per cell, bumped when it is written or recomputed to a new value.
    pub version: Ghost<Seq<nat>>,
    /// Per cell, its sources' versions when it last ran.
    pub seen: Ghost<Seq<Seq<nat>>>,
    /// Per cell, whether it has run.
    pub ran: Ghost<Seq<bool>>,
    /// A rank: every cell a rule can read ranks below it.
    pub rank: Ghost<Seq<nat>>,
}

impl Graph {
    pub open spec fn len(&self) -> int { self.marks.len() as int }

    pub open spec fn srcs(&self, n: int) -> Seq<int> { self.sources@[n]@.map_values(|x: usize| x as int) }

    pub open spec fn reads(&self, n: int, s: int) -> bool { self.srcs(n).contains(s) }

    pub open spec fn wf<R: Rules>(&self, rules: &R) -> bool {
        &&& self.values.len() == self.len() && self.derived.len() == self.len() && self.sources.len() == self.len()
        &&& self.version@.len() == self.len() && self.seen@.len() == self.len() && self.ran@.len() == self.len() && self.rank@.len() == self.len()
        &&& forall|n: int| 0 <= n < self.len() ==> #[trigger] self.marks@[n] <= DIRTY
        &&& forall|n: int, k: int| 0 <= n < self.len() && 0 <= k < self.sources@[n]@.len()
            ==> (#[trigger] self.sources@[n]@[k]) < self.len() && self.rank@[self.sources@[n]@[k] as int] < self.rank@[n]
        &&& forall|n: int| 0 <= n < self.len() ==> #[trigger] self.seen@[n].len() == self.sources@[n]@.len()
        // Inputs read nothing and are always clean.
        &&& forall|n: int| 0 <= n < self.len() && !(#[trigger] self.derived@[n]) ==> self.sources@[n]@.len() == 0 && self.marks@[n] == CLEAN
        // Rules read only cells ranked below them, at most `bound` of them.
        &&& forall|n: int, got: Seq<i64>| 0 <= n < self.len() && #[trigger] rules.step(n, got) is Some
            ==> 0 <= rules.step(n, got).unwrap() < self.len() && self.rank@[rules.step(n, got).unwrap()] < self.rank@[n]
                && got.len() < rules.bound(n)
    }

    /// A cell that is not clean has no clean reader.
    pub open spec fn closed(&self) -> bool {
        forall|n: int, s: int| #![trigger self.reads(n, s)] 0 <= n < self.len() && 0 <= s < self.len()
            && self.marks@[s] != CLEAN && self.reads(n, s) ==> self.marks@[n] != CLEAN
    }

    /// A derived cell that is not dirty has run, its sources are what its
    /// rule reads against the current values, and its value is what the
    /// rule computes from them.
    pub open spec fn consistent<R: Rules>(&self, rules: &R, n: int) -> bool {
        &&& self.ran@[n]
        &&& self.srcs(n) == trace(rules, self.values@, n)
        &&& self.values@[n] == rules.result(n, args(self.values@, self.srcs(n)))
    }

    pub open spec fn con<R: Rules>(&self, rules: &R) -> bool {
        forall|n: int| 0 <= n < self.len() && #[trigger] self.derived@[n] && self.marks@[n] != DIRTY ==> self.consistent(rules, n)
    }

    /// Minimality: a cell that is not dirty saw its sources' current
    /// versions; a dirty one that ran has a source whose version moved.
    pub open spec fn minimal(&self) -> bool {
        &&& forall|n: int, k: int| #![trigger self.seen@[n][k]] 0 <= n < self.len() && self.derived@[n] && self.marks@[n] != DIRTY
            && 0 <= k < self.sources@[n]@.len() ==> self.seen@[n][k] == self.version@[self.sources@[n]@[k] as int]
        &&& forall|n: int| 0 <= n < self.len() && #[trigger] self.derived@[n] && self.marks@[n] == DIRTY && self.ran@[n]
            ==> self.has_cause(n)
        &&& forall|n: int, k: int| #![trigger self.seen@[n][k]] 0 <= n < self.len() && 0 <= k < self.sources@[n]@.len()
            ==> self.seen@[n][k] <= self.version@[self.sources@[n]@[k] as int]
    }

    /// Something `n` read last time has a new version.
    pub open spec fn has_cause(&self, n: int) -> bool {
        exists|k: int| 0 <= k < self.sources@[n]@.len() && #[trigger] self.seen@[n][k] != self.version@[self.sources@[n]@[k] as int]
    }

    pub open spec fn inv<R: Rules>(&self, rules: &R) -> bool { self.wf(rules) && self.closed() && self.con(rules) && self.minimal() }

    /// From-scratch evaluation, level by level: `eval_all(h)` holds, for
    /// every cell ranked below `h`, its rule run against the level below
    /// (an input, its value).
    pub open spec fn eval_all<R: Rules>(&self, rules: &R, h: nat) -> Seq<i64>
        decreases h,
    {
        if h == 0 { self.values@ } else {
            let prev = self.eval_all(rules, (h - 1) as nat);
            Seq::new(self.values@.len(), |m: int|
                if 0 <= m < self.len() && self.derived@[m] && self.rank@[m] < h { outcome(rules, prev, m) } else { self.values@[m] })
        }
    }

    /// The from-scratch evaluation of cell `n`.
    pub open spec fn eval<R: Rules>(&self, rules: &R, n: int) -> i64 {
        self.eval_all(rules, self.rank@[n] + 1)[n]
    }
}

/// A rule reads only cells ranked below it.
proof fn lemma_trace_ranked<R: Rules>(g: &Graph, rules: &R, v: Seq<i64>, n: int, cells: Seq<int>)
    requires
        g.wf(rules), 0 <= n < g.len(),
        forall|i: int| 0 <= i < cells.len() ==> 0 <= #[trigger] cells[i] < g.len() && g.rank@[cells[i]] < g.rank@[n],
    ensures
        forall|i: int| #![trigger trace_from(rules, v, n, cells)[i]] 0 <= i < trace_from(rules, v, n, cells).len()
            ==> 0 <= trace_from(rules, v, n, cells)[i] < g.len() && g.rank@[trace_from(rules, v, n, cells)[i]] < g.rank@[n],
    decreases rules.bound(n) - cells.len(),
{
    if cells.len() < rules.bound(n) {
        match rules.step(n, args(v, cells)) {
            Some(s) => {
                assert(rules.step(n, args(v, cells)) is Some);
                assert forall|i: int| 0 <= i < cells.push(s).len() implies 0 <= #[trigger] cells.push(s)[i] < g.len() && g.rank@[cells.push(s)[i]] < g.rank@[n] by {
                    if i < cells.len() { assert(cells.push(s)[i] == cells[i]); }
                };
                lemma_trace_ranked(g, rules, v, n, cells.push(s));
                assert(trace_from(rules, v, n, cells) == trace_from(rules, v, n, cells.push(s)));
            }
            None => {
                assert(trace_from(rules, v, n, cells) == cells);
                assert forall|i: int| #![trigger trace_from(rules, v, n, cells)[i]] 0 <= i < trace_from(rules, v, n, cells).len()
                    implies 0 <= trace_from(rules, v, n, cells)[i] < g.len() && g.rank@[trace_from(rules, v, n, cells)[i]] < g.rank@[n] by {
                    assert(cells[i] == trace_from(rules, v, n, cells)[i]);
                };
            }
        }
    } else {
        assert(trace_from(rules, v, n, cells) == cells);
        assert forall|i: int| #![trigger trace_from(rules, v, n, cells)[i]] 0 <= i < trace_from(rules, v, n, cells).len()
            implies 0 <= trace_from(rules, v, n, cells)[i] < g.len() && g.rank@[trace_from(rules, v, n, cells)[i]] < g.rank@[n] by {
            assert(cells[i] == trace_from(rules, v, n, cells)[i]);
        };
    }
}

proof fn lemma_eval_all_len<R: Rules>(g: &Graph, rules: &R, h: nat)
    ensures g.eval_all(rules, h).len() == g.values@.len(),
    decreases h,
{
    if h > 0 { lemma_eval_all_len(g, rules, (h - 1) as nat); }
}

/// Levels agree on the cells they have evaluated.
proof fn lemma_levels_agree<R: Rules>(g: &Graph, rules: &R, m: int, h1: nat, h2: nat)
    requires g.wf(rules), 0 <= m < g.len(), g.rank@[m] < h1, h1 <= h2,
    ensures g.eval_all(rules, h1)[m] == g.eval_all(rules, h2)[m],
    decreases g.rank@[m],
{
    lemma_eval_all_len(g, rules, h1);
    lemma_eval_all_len(g, rules, h2);
    if g.derived@[m] {
        let a = g.eval_all(rules, (h1 - 1) as nat);
        let b = g.eval_all(rules, (h2 - 1) as nat);
        lemma_eval_all_len(g, rules, (h1 - 1) as nat);
        lemma_eval_all_len(g, rules, (h2 - 1) as nat);
        lemma_trace_ranked(g, rules, a, m, Seq::empty());
        assert forall|i: int| #![trigger trace_from(rules, a, m, Seq::<int>::empty())[i]] 0 <= i < trace_from(rules, a, m, Seq::<int>::empty()).len() implies
            0 <= trace_from(rules, a, m, Seq::<int>::empty())[i] < a.len() && 0 <= trace_from(rules, a, m, Seq::<int>::empty())[i] < b.len()
            && a[trace_from(rules, a, m, Seq::<int>::empty())[i]] == b[trace_from(rules, a, m, Seq::<int>::empty())[i]] by {
            let c = trace_from(rules, a, m, Seq::<int>::empty())[i];
            lemma_levels_agree(g, rules, c, (h1 - 1) as nat, (h2 - 1) as nat);
        };
        lemma_trace_local(rules, a, b, m, Seq::empty());
        assert(args(a, trace(rules, a, m)) =~= args(b, trace(rules, b, m)));
    }
}

/// Consistent: under the invariant, a clean cell holds its from-scratch
/// evaluation.
pub proof fn clean_is_from_scratch<R: Rules>(g: &Graph, rules: &R, n: int)
    requires g.inv(rules), 0 <= n < g.len(), g.marks@[n] == CLEAN,
    ensures g.values@[n] == g.eval(rules, n),
    decreases g.rank@[n],
{
    lemma_eval_all_len(g, rules, g.rank@[n]);
    lemma_eval_all_len(g, rules, g.rank@[n] + 1);
    if g.derived@[n] {
        let srcs = g.srcs(n);
        let e = g.eval_all(rules, g.rank@[n]);
        assert(g.consistent(rules, n));
        assert(trace(rules, g.values@, n) == srcs);
        // Every cell `n` read is clean, so holds its evaluation, which the
        // level below `n` agrees with.
        assert forall|i: int| #![trigger trace_from(rules, g.values@, n, Seq::<int>::empty())[i]] 0 <= i < trace_from(rules, g.values@, n, Seq::<int>::empty()).len() implies
            0 <= trace_from(rules, g.values@, n, Seq::<int>::empty())[i] < g.values@.len() && 0 <= trace_from(rules, g.values@, n, Seq::<int>::empty())[i] < e.len()
            && g.values@[trace_from(rules, g.values@, n, Seq::<int>::empty())[i]] == e[trace_from(rules, g.values@, n, Seq::<int>::empty())[i]] by {
            let c = srcs[i];
            assert(g.sources@[n]@[i] as int == c);
            assert(g.reads(n, c));
            assert(g.marks@[c] == CLEAN);
            clean_is_from_scratch(g, rules, c);
            lemma_levels_agree(g, rules, c, g.rank@[c] + 1, g.rank@[n]);
        };
        lemma_trace_local(rules, g.values@, e, n, Seq::empty());
        assert(args(g.values@, srcs) =~= args(e, trace(rules, e, n)));
    }
}

use vstd::set_lib::*;

/// The cells that are not clean.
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

impl Graph {
    /// Same cells, rules' sources, versions and runs: only marks or values differ.
    pub open spec fn frame(&self, o: &Graph) -> bool {
        &&& self.marks.len() == o.marks.len() && self.values.len() == o.values.len()
        &&& self.derived@ == o.derived@ && self.sources@ == o.sources@ && self.rank@ == o.rank@
        &&& self.version@ == o.version@ && self.seen@ == o.seen@ && self.ran@ == o.ran@
    }

    /// Whether `n` read `s` last run.
    fn reads_exec(&self, n: usize, s: usize) -> (r: bool)
        requires n < self.sources.len(),
        ensures r == self.reads(n as int, s as int),
    {
        let count = self.sources[n].len();
        let mut k = 0;
        while k < count
            invariant n < self.sources.len(), count == self.sources@[n as int]@.len(), k <= count,
                forall|j: int| 0 <= j < k ==> self.sources@[n as int]@[j] != s,
            decreases count - k,
        {
            if self.sources[n][k] == s {
                proof { assert(self.srcs(n as int)[k as int] == s as int); }
                return true;
            }
            k = k + 1;
        }
        proof {
            if self.srcs(n as int).contains(s as int) {
                let j = choose|j: int| 0 <= j < self.srcs(n as int).len() && self.srcs(n as int)[j] == s as int;
                assert(self.sources@[n as int]@[j] == s);
            }
        }
        false
    }

    /// `Graph::raise`: raises a mark; true if it was clean.
    fn raise<R: Rules>(&mut self, rules: &R, id: usize, to: u8) -> (was_clean: bool)
        requires old(self).wf(rules), id < old(self).len(), old(self).derived@[id as int], to == CHECK || to == DIRTY,
        ensures
            final(self).frame(old(self)), final(self).values@ == old(self).values@, final(self).wf(rules),
            was_clean == (old(self).marks@[id as int] == CLEAN),
            final(self).marks@[id as int] != CLEAN,
            to == DIRTY ==> final(self).marks@[id as int] == DIRTY,
            old(self).marks@[id as int] == DIRTY ==> final(self).marks@[id as int] == DIRTY,
            old(self).marks@[id as int] != CLEAN && to == CHECK ==> final(self).marks@[id as int] == old(self).marks@[id as int],
            old(self).marks@[id as int] == CLEAN ==> final(self).marks@[id as int] == to,
            forall|j: int| 0 <= j < final(self).len() && j != id ==> final(self).marks@[j] == old(self).marks@[j],
    {
        let was = self.marks[id];
        if was == CLEAN { self.marks.set(id, to); }
        else if was == CHECK && to == DIRTY { self.marks.set(id, DIRTY); }
        was == CLEAN
    }

    /// Marks every cell reading anything in `work` at least check.
    fn propagate<R: Rules>(&mut self, rules: &R, work: &mut Vec<usize>)
        requires
            old(self).wf(rules), old(self).con(rules), old(self).minimal(),
            forall|k: int| 0 <= k < old(work).len() ==> #[trigger] old(work)@[k] < old(self).len() && old(self).marks@[old(work)@[k] as int] != CLEAN,
            forall|n: int, s: int| #![trigger old(self).reads(n, s)] 0 <= n < old(self).len() && 0 <= s < old(self).len() && old(self).marks@[s] != CLEAN
                && !old(work)@.contains(s as usize) && old(self).reads(n, s) ==> old(self).marks@[n] != CLEAN,
        ensures
            final(self).inv(rules), final(self).frame(old(self)), final(self).values@ == old(self).values@,
            forall|n: int| 0 <= n < old(self).len() && old(self).marks@[n] != CLEAN ==> #[trigger] final(self).marks@[n] != CLEAN,
            forall|n: int| 0 <= n < old(self).len() && old(self).marks@[n] == DIRTY ==> #[trigger] final(self).marks@[n] == DIRTY,
            forall|n: int| 0 <= n < old(self).len() && old(self).marks@[n] != DIRTY ==> #[trigger] final(self).marks@[n] != DIRTY,
    {
        let ghost start = *self;
        while work.len() > 0
            invariant
                self.wf(rules), self.frame(&start), self.values@ == start.values@,
                forall|k: int| 0 <= k < work.len() ==> #[trigger] work@[k] < self.len() && self.marks@[work@[k] as int] != CLEAN,
                forall|n: int, s: int| #![trigger self.reads(n, s)] 0 <= n < self.len() && 0 <= s < self.len() && self.marks@[s] != CLEAN
                    && !work@.contains(s as usize) && self.reads(n, s) ==> self.marks@[n] != CLEAN,
                forall|n: int| 0 <= n < start.len() && start.marks@[n] != CLEAN ==> #[trigger] self.marks@[n] != CLEAN,
                forall|n: int| 0 <= n < start.len() && start.marks@[n] == DIRTY ==> #[trigger] self.marks@[n] == DIRTY,
                forall|n: int| 0 <= n < start.len() && start.marks@[n] != DIRTY ==> #[trigger] self.marks@[n] != DIRTY,
            decreases self.len() - marked(self.marks@).len(), work.len(),
        {
            proof { lemma_marked_bounded(self.marks@); }
            let ghost before_iter = *self;
            let ghost queued = work@;
            let node = work.pop().unwrap();
            let ghost rest = work@;
            assert(queued == rest.push(node));
            let len = self.marks.len();
            let mut n = 0;
            while n < len
                invariant
                    self.wf(rules), self.frame(&start), self.values@ == start.values@, len == self.len(),
                    node < self.len(), n <= len, self.marks@[node as int] != CLEAN,
                    forall|j: int| 0 <= j < n && self.reads(j, node as int) ==> #[trigger] self.marks@[j] != CLEAN,
                    forall|q: int| 0 <= q < work.len() ==> #[trigger] work@[q] < self.len() && self.marks@[work@[q] as int] != CLEAN,
                    forall|m: int, s: int| #![trigger self.reads(m, s)] 0 <= m < self.len() && 0 <= s < self.len() && self.marks@[s] != CLEAN
                        && !work@.contains(s as usize) && s != node as int && self.reads(m, s) ==> self.marks@[m] != CLEAN,
                    forall|m: int| 0 <= m < start.len() && start.marks@[m] != CLEAN ==> #[trigger] self.marks@[m] != CLEAN,
                    forall|m: int| 0 <= m < start.len() && start.marks@[m] == DIRTY ==> #[trigger] self.marks@[m] == DIRTY,
                    forall|m: int| 0 <= m < start.len() && start.marks@[m] != DIRTY ==> #[trigger] self.marks@[m] != DIRTY,
                    forall|m: int| 0 <= m < self.len() && before_iter.marks@[m] != CLEAN ==> #[trigger] self.marks@[m] != CLEAN,
                    work.len() >= rest.len(), work@.subrange(0, rest.len() as int) == rest,
                    marked(before_iter.marks@).subset_of(marked(self.marks@)),
                    work.len() - rest.len() <= marked(self.marks@).len() - marked(before_iter.marks@).len(),
                decreases len - n,
            {
                if self.reads_exec(n, node) {
                    let ghost before = *self;
                    let ghost work_before = work@;
                    proof {
                        // A reader reads something: it is derived.
                        if !self.derived@[n as int] {
                            let j = choose|j: int| 0 <= j < self.srcs(n as int).len() && self.srcs(n as int)[j] == node as int;
                        }
                    }
                    let raised = self.raise(rules, n, CHECK);
                    proof {
                        lemma_marked_bounded(before.marks@);
                        lemma_marked_bounded(self.marks@);
                        if raised {
                            assert(marked(self.marks@) =~= marked(before.marks@).insert(n as int));
                            assert(!marked(before.marks@).contains(n as int));
                        } else {
                            assert(marked(self.marks@) =~= marked(before.marks@));
                        }
                    }
                    if raised { work.push(n); }
                    proof {
                        assert(work@.subrange(0, rest.len() as int) =~= work_before.subrange(0, rest.len() as int)) by {
                            if raised { assert(work@.subrange(0, rest.len() as int) =~= work_before.subrange(0, rest.len() as int)); }
                        };
                        assert forall|q: int| 0 <= q < work.len() implies #[trigger] work@[q] < self.len() && self.marks@[work@[q] as int] != CLEAN by {
                            if q < work_before.len() { assert(work@[q] == work_before[q]); }
                        };
                        assert forall|m: int, s: int| #![trigger self.reads(m, s)] 0 <= m < self.len() && 0 <= s < self.len() && self.marks@[s] != CLEAN
                            && !work@.contains(s as usize) && s != node as int && self.reads(m, s) implies self.marks@[m] != CLEAN by {
                            if s == n as int && raised { assert(work@[work_before.len() as int] == n); }
                            assert(self.sources@ == before.sources@);
                            assert(before.reads(m, s));
                            if s == n as int && !raised { assert(before.marks@[s] != CLEAN); }
                            if m != n as int { assert(self.marks@[m] == before.marks@[m]); }
                            assert(!work_before.contains(s as usize)) by {
                                if work_before.contains(s as usize) {
                                    let q = choose|q: int| 0 <= q < work_before.len() && work_before[q] == s as usize;
                                    assert(work@[q] == s as usize);
                                }
                            };
                        };
                    }
                }
                n = n + 1;
            }
            proof {
                assert forall|m: int, s: int| #![trigger self.reads(m, s)] 0 <= m < self.len() && 0 <= s < self.len() && self.marks@[s] != CLEAN
                    && !work@.contains(s as usize) && self.reads(m, s) implies self.marks@[m] != CLEAN by {
                    if s != node as int {
                        assert(!rest.contains(s as usize)) by {
                            if rest.contains(s as usize) {
                                let q = choose|q: int| 0 <= q < rest.len() && rest[q] == s as usize;
                                assert(work@.subrange(0, rest.len() as int)[q] == s as usize);
                            }
                        };
                    }
                };
                lemma_marked_bounded(self.marks@);
                lemma_len_subset(marked(before_iter.marks@), marked(self.marks@));
            }
        }
        proof {
            assert forall|m: int, s: int| #![trigger self.reads(m, s)] 0 <= m < self.len() && 0 <= s < self.len() && self.marks@[s] != CLEAN
                && self.reads(m, s) implies self.marks@[m] != CLEAN by {
                assert(!work@.contains(s as usize));
            };
            // Rising to check keeps consistency and versions: nothing new is dirty.
            assert forall|m: int| 0 <= m < self.len() && #[trigger] self.derived@[m] && self.marks@[m] != DIRTY implies self.consistent(rules, m) by {
                assert(start.consistent(rules, m));
            };
        }
    }
}

/// After a write to input `id`, with every reader of `id` dirty, the
/// invariant's consistency and minimality hold again.
proof fn lemma_after_write<R: Rules>(o: &Graph, g: &Graph, rules: &R, id: int)
    requires
        o.inv(rules), g.wf(rules), 0 <= id < o.len(), !o.derived@[id],
        g.marks.len() == o.marks.len(), g.derived@ == o.derived@, g.sources@ == o.sources@, g.rank@ == o.rank@,
        g.seen@ == o.seen@, g.ran@ == o.ran@,
        g.values@ == o.values@.update(id, g.values@[id]), g.version@ == o.version@.update(id, o.version@[id] + 1),
        forall|n: int| 0 <= n < o.len() && o.marks@[n] == DIRTY ==> #[trigger] g.marks@[n] == DIRTY,
        forall|n: int| 0 <= n < o.len() && o.reads(n, id) ==> #[trigger] g.marks@[n] == DIRTY,
        forall|n: int| 0 <= n < o.len() && g.marks@[n] != DIRTY ==> #[trigger] o.marks@[n] != DIRTY,
        forall|n: int| 0 <= n < o.len() && g.marks@[n] == DIRTY && o.marks@[n] != DIRTY ==> #[trigger] o.reads(n, id),
    ensures g.con(rules), g.minimal(),
{
    assert forall|n: int| 0 <= n < g.len() && #[trigger] g.derived@[n] && g.marks@[n] != DIRTY implies g.consistent(rules, n) by {
        assert(o.consistent(rules, n));
        assert(!o.reads(n, id));
        assert forall|i: int| 0 <= i < trace_from(rules, o.values@, n, Seq::empty()).len() implies {
            let c = #[trigger] trace_from(rules, o.values@, n, Seq::empty())[i];
            0 <= c < o.values@.len() && 0 <= c < g.values@.len() && o.values@[c] == g.values@[c]
        } by {
            let c = o.srcs(n)[i];
            assert(o.sources@[n]@[i] as int == c);
            if c == id { assert(o.reads(n, id)); }
        };
        lemma_trace_local(rules, o.values@, g.values@, n, Seq::empty());
        assert(args(g.values@, g.srcs(n)) =~= args(o.values@, o.srcs(n))) by {
            assert forall|i: int| 0 <= i < o.srcs(n).len() implies o.srcs(n)[i] != id by {
                if o.srcs(n)[i] == id { assert(o.reads(n, id)); }
            };
        };
        assert(n != id);
    };
    assert forall|n: int, k: int| #![trigger g.seen@[n][k]] 0 <= n < g.len() && g.derived@[n] && g.marks@[n] != DIRTY
        && 0 <= k < g.sources@[n]@.len() implies g.seen@[n][k] == g.version@[g.sources@[n]@[k] as int] by {
        assert(o.seen@[n][k] == o.version@[o.sources@[n]@[k] as int]);
        if o.sources@[n]@[k] as int == id { assert(o.srcs(n)[k] == id); assert(o.reads(n, id)); }
    };
    assert forall|n: int| 0 <= n < g.len() && #[trigger] g.derived@[n] && g.marks@[n] == DIRTY && g.ran@[n] implies g.has_cause(n) by {
        if o.marks@[n] == DIRTY {
            let k = choose|k: int| 0 <= k < o.sources@[n]@.len() && #[trigger] o.seen@[n][k] != o.version@[o.sources@[n]@[k] as int];
            assert(o.seen@[n][k] <= o.version@[o.sources@[n]@[k] as int]);
            assert(g.seen@[n][k] != g.version@[g.sources@[n]@[k] as int]);
        } else {
            assert(o.reads(n, id));
            let k = choose|k: int| 0 <= k < o.srcs(n).len() && o.srcs(n)[k] == id;
            assert(o.sources@[n]@[k] as int == id);
            assert(o.seen@[n][k] == o.version@[id]);
            assert(g.seen@[n][k] != g.version@[g.sources@[n]@[k] as int]);
        }
    };
    assert forall|n: int, k: int| #![trigger g.seen@[n][k]] 0 <= n < g.len() && 0 <= k < g.sources@[n]@.len()
        implies g.seen@[n][k] <= g.version@[g.sources@[n]@[k] as int] by {
        assert(o.seen@[n][k] <= o.version@[o.sources@[n]@[k] as int]);
    };
}

impl Graph {
    /// `cx[input] = value`: sets the input, marks its readers dirty and
    /// everything downstream at least check. Always counts as a change.
    pub fn write<R: Rules>(&mut self, rules: &R, id: usize, value: i64)
        requires old(self).inv(rules), id < old(self).len(), !old(self).derived@[id as int],
        ensures
            final(self).inv(rules),
            final(self).values@ == old(self).values@.update(id as int, value),
            final(self).sources@ == old(self).sources@, final(self).derived@ == old(self).derived@, final(self).rank@ == old(self).rank@,
    {
        let ghost start = *self;
        self.values.set(id, value);
        proof { self.version@ = self.version@.update(id as int, self.version@[id as int] + 1); }
        let mut work: Vec<usize> = Vec::new();
        let len = self.marks.len();
        let mut n = 0;
        proof {
            assert forall|m: int, s: int| #![trigger self.reads(m, s)] 0 <= m < self.len() && 0 <= s < self.len() && self.marks@[s] != CLEAN
                && !work@.contains(s as usize) && self.reads(m, s) implies self.marks@[m] != CLEAN by {
                assert(start.reads(m, s));
            };
        }
        while n < len
            invariant
                self.wf(rules), len == self.len(), id < self.len(), n <= len,
                self.marks.len() == start.marks.len(), self.derived@ == start.derived@, self.sources@ == start.sources@, self.rank@ == start.rank@,
                self.seen@ == start.seen@, self.ran@ == start.ran@,
                self.values@ == start.values@.update(id as int, value), self.version@ == start.version@.update(id as int, start.version@[id as int] + 1),
                start.inv(rules), !start.derived@[id as int],
                forall|j: int| 0 <= j < n && start.reads(j, id as int) ==> #[trigger] self.marks@[j] == DIRTY,
                forall|j: int| 0 <= j < start.len() && start.marks@[j] == DIRTY ==> #[trigger] self.marks@[j] == DIRTY,
                forall|j: int| 0 <= j < start.len() && start.marks@[j] != CLEAN ==> #[trigger] self.marks@[j] != CLEAN,
                forall|j: int| 0 <= j < start.len() && self.marks@[j] != DIRTY ==> #[trigger] start.marks@[j] != DIRTY,
                forall|j: int| 0 <= j < start.len() && self.marks@[j] == DIRTY && start.marks@[j] != DIRTY ==> #[trigger] start.reads(j, id as int),
                forall|k: int| 0 <= k < work.len() ==> #[trigger] work@[k] < self.len() && self.marks@[work@[k] as int] != CLEAN,
                forall|m: int, s: int| #![trigger self.reads(m, s)] 0 <= m < self.len() && 0 <= s < self.len() && self.marks@[s] != CLEAN
                    && !work@.contains(s as usize) && self.reads(m, s) ==> self.marks@[m] != CLEAN,
            decreases len - n,
        {
            if self.reads_exec(n, id) {
                let ghost before = *self;
                let ghost work_before = work@;
                proof {
                    if !self.derived@[n as int] {
                        let j = choose|j: int| 0 <= j < self.srcs(n as int).len() && self.srcs(n as int)[j] == id as int;
                    }
                }
                let raised = self.raise(rules, n, DIRTY);
                if raised { work.push(n); }
                proof {
                    assert forall|j: int| 0 <= j < n + 1 && start.reads(j, id as int) implies #[trigger] self.marks@[j] == DIRTY by {
                        if j < n { assert(before.marks@[j] == DIRTY); }
                    };
                    assert forall|q: int| 0 <= q < work.len() implies #[trigger] work@[q] < self.len() && self.marks@[work@[q] as int] != CLEAN by {
                        if q < work_before.len() { assert(work@[q] == work_before[q]); }
                    };
                    assert forall|m: int, s: int| #![trigger self.reads(m, s)] 0 <= m < self.len() && 0 <= s < self.len() && self.marks@[s] != CLEAN
                        && !work@.contains(s as usize) && self.reads(m, s) implies self.marks@[m] != CLEAN by {
                        if s == n as int && raised { assert(work@[work_before.len() as int] == n); }
                        assert(before.reads(m, s));
                        if s == n as int && !raised { assert(before.marks@[s] != CLEAN); }
                        if m != n as int { assert(self.marks@[m] == before.marks@[m]); }
                        assert(!work_before.contains(s as usize)) by {
                            if work_before.contains(s as usize) {
                                let q = choose|q: int| 0 <= q < work_before.len() && work_before[q] == s as usize;
                                assert(work@[q] == s as usize);
                            }
                        };
                    };
                }
            } else {
                proof { assert(!start.reads(n as int, id as int)); }
            }
            n = n + 1;
        }
        proof { lemma_after_write(&start, self, rules, id as int); }
        self.propagate(rules, &mut work);
    }
}

pub open spec fn ints(v: Seq<usize>) -> Seq<int> { v.map_values(|x: usize| x as int) }

/// A read sequence that follows the rule step by step is how its trace
/// begins.
proof fn lemma_prefix_trace<R: Rules>(rules: &R, v: Seq<i64>, n: int, cells: Seq<int>, i: int)
    requires is_prefix(rules, v, n, cells), 0 <= i <= cells.len(),
    ensures trace_from(rules, v, n, cells.subrange(0, i)) == trace_from(rules, v, n, cells),
    decreases cells.len() - i,
{
    if i < cells.len() {
        lemma_prefix_trace(rules, v, n, cells, i + 1);
        assert(rules.step(n, args(v, cells.subrange(0, i))) == Some(cells[i]));
        assert(cells.subrange(0, i).push(cells[i]) =~= cells.subrange(0, i + 1));
    } else {
        assert(cells.subrange(0, i) =~= cells);
    }
}

impl Graph {
    /// What a refresh step keeps: the invariant, the cells and rules, and
    /// clean cells clean with their values and versions.
    pub open spec fn keeps<R: Rules>(&self, o: &Graph, rules: &R) -> bool {
        &&& self.inv(rules) && self.marks.len() == o.marks.len() && self.derived@ == o.derived@ && self.rank@ == o.rank@
        &&& forall|n: int| #![trigger self.marks@[n]] #![trigger self.values@[n]] 0 <= n < o.len() && o.marks@[n] == CLEAN
            ==> self.marks@[n] == CLEAN && self.values@[n] == o.values@[n] && self.version@[n] == o.version@[n]
    }

    /// Cells ranked above `r` keep their runs; one not clean stays so, and
    /// one dirty stays dirty.
    pub open spec fn above(&self, o: &Graph, r: nat) -> bool { self.above_eq(o, r + 1) }

    /// Like `above`, for cells ranked at or above `r`.
    pub open spec fn above_eq(&self, o: &Graph, r: nat) -> bool {
        forall|n: int| #![trigger self.marks@[n]] #![trigger self.sources@[n]] 0 <= n < o.len() && o.rank@[n] >= r ==>
            self.sources@[n] == o.sources@[n] && self.seen@[n] == o.seen@[n] && self.ran@[n] == o.ran@[n] && self.values@[n] == o.values@[n]
            && (o.marks@[n] != CLEAN ==> self.marks@[n] != CLEAN) && (o.marks@[n] == DIRTY ==> self.marks@[n] == DIRTY)
    }

    /// `Cx::refresh`: brings `id` up to date.
    pub fn refresh<R: Rules>(&mut self, rules: &R, id: usize)
        requires old(self).inv(rules), id < old(self).len(),
        ensures
            final(self).keeps(old(self), rules), final(self).marks@[id as int] == CLEAN,
            final(self).above(old(self), old(self).rank@[id as int]),
        decreases old(self).rank@[id as int], 2nat,
    {
        if self.marks[id] == CLEAN { return; }
        let ghost start = *self;
        if self.marks[id] == CHECK {
            self.refresh_sources(rules, id);
            if self.marks[id] == CHECK {
                let ghost mid = *self;
                self.clean_checked(rules, id);
                proof { lemma_keeps_trans(&start, &mid, self, rules); lemma_above_weaken(&start, &mid, start.rank@[id as int]); lemma_above_trans(&start, &mid, self, start.rank@[id as int]); }
                return;
            }
            let ghost mid = *self;
            proof { assert(self.derived@[id as int]); assert(self.marks@[id as int] == DIRTY); }
            self.run(rules, id);
            proof { lemma_keeps_trans(&start, &mid, self, rules); lemma_above_weaken(&start, &mid, start.rank@[id as int]); lemma_above_trans(&start, &mid, self, start.rank@[id as int]); }
            return;
        }
        proof { assert(self.derived@[id as int]); }
        self.run(rules, id);
    }

    /// Refreshes the cells a check-marked `id` read last run, in order,
    /// until one of them changes (and `id` is dirty).
    fn refresh_sources<R: Rules>(&mut self, rules: &R, id: usize)
        requires old(self).inv(rules), id < old(self).len(), old(self).marks@[id as int] == CHECK,
        ensures
            final(self).keeps(old(self), rules), final(self).marks@[id as int] != CLEAN,
            final(self).above_eq(old(self), old(self).rank@[id as int]),
            final(self).sources@[id as int] == old(self).sources@[id as int],
            final(self).marks@[id as int] == CHECK ==> forall|j: int| 0 <= j < final(self).sources@[id as int]@.len()
                ==> final(self).marks@[#[trigger] final(self).sources@[id as int]@[j] as int] == CLEAN,
            final(self).marks@[id as int] == CHECK || final(self).marks@[id as int] == DIRTY,
        decreases old(self).rank@[id as int], 1nat,
    {
        let ghost start = *self;
        let count = self.sources[id].len();
        let mut k = 0;
        while k < count && self.marks[id] == CHECK
            invariant
                self.keeps(&start, rules), start.inv(rules), *old(self) == start,
                forall|n: int| #![trigger self.marks@[n]] #![trigger self.sources@[n]] 0 <= n < start.len() && start.rank@[n] >= start.rank@[id as int] ==>
                    self.sources@[n] == start.sources@[n] && self.seen@[n] == start.seen@[n] && self.ran@[n] == start.ran@[n] && self.values@[n] == start.values@[n]
                    && (start.marks@[n] != CLEAN ==> self.marks@[n] != CLEAN) && (start.marks@[n] == DIRTY ==> self.marks@[n] == DIRTY),
                id < self.len(), count == self.sources@[id as int]@.len(), k <= count,
                self.marks@[id as int] == CHECK || self.marks@[id as int] == DIRTY,
                forall|j: int| 0 <= j < k ==> self.marks@[#[trigger] self.sources@[id as int]@[j] as int] == CLEAN,
            decreases count - k,
        {
            let s = self.sources[id][k];
            let ghost before = *self;
            proof { assert(self.rank@[s as int] < self.rank@[id as int]); }
            self.refresh(rules, s);
            proof {
                lemma_keeps_trans(&start, &before, self, rules);
                assert forall|n: int| #![trigger self.marks@[n]] #![trigger self.sources@[n]] 0 <= n < start.len() && start.rank@[n] >= start.rank@[id as int] implies
                    self.sources@[n] == start.sources@[n] && self.seen@[n] == start.seen@[n] && self.ran@[n] == start.ran@[n] && self.values@[n] == start.values@[n]
                    && (start.marks@[n] != CLEAN ==> self.marks@[n] != CLEAN) && (start.marks@[n] == DIRTY ==> self.marks@[n] == DIRTY) by {
                    assert(before.rank@[n] > before.rank@[s as int]);
                    assert(before.sources@[n] == start.sources@[n]);
                };
                assert forall|j: int| 0 <= j < k + 1 implies self.marks@[#[trigger] self.sources@[id as int]@[j] as int] == CLEAN by {
                    if j < k { assert(before.marks@[before.sources@[id as int]@[j] as int] == CLEAN); }
                };
                if self.marks@[id as int] != CHECK {
                    assert(before.marks@[id as int] != CLEAN);
                }
            }
            k = k + 1;
        }
    }
}

proof fn lemma_keeps_trans<R: Rules>(a: &Graph, b: &Graph, c: &Graph, rules: &R)
    requires b.keeps(a, rules), c.keeps(b, rules),
    ensures c.keeps(a, rules),
{
    assert forall|n: int| #![trigger c.marks@[n]] #![trigger c.values@[n]] 0 <= n < a.len() && a.marks@[n] == CLEAN
        implies c.marks@[n] == CLEAN && c.values@[n] == a.values@[n] && c.version@[n] == a.version@[n] by {
        assert(b.marks@[n] == CLEAN && b.values@[n] == a.values@[n] && b.version@[n] == a.version@[n]);
        assert(0 <= n < b.len());
        assert(c.marks@[n] == CLEAN && c.values@[n] == b.values@[n] && c.version@[n] == b.version@[n]);
    };
}

proof fn lemma_above_weaken(a: &Graph, b: &Graph, r: nat)
    requires b.above_eq(a, r),
    ensures b.above(a, r),
{
    assert forall|n: int| #![trigger b.marks@[n]] #![trigger b.sources@[n]] 0 <= n < a.len() && a.rank@[n] >= r + 1 implies
        b.sources@[n] == a.sources@[n] && b.seen@[n] == a.seen@[n] && b.ran@[n] == a.ran@[n] && b.values@[n] == a.values@[n]
        && (a.marks@[n] != CLEAN ==> b.marks@[n] != CLEAN) && (a.marks@[n] == DIRTY ==> b.marks@[n] == DIRTY) by {
        assert(b.sources@[n] == a.sources@[n]);
    };
}

proof fn lemma_above_trans(a: &Graph, b: &Graph, c: &Graph, r: nat)
    requires
        b.above(a, r), c.above(b, r), a.rank@ == b.rank@, a.marks.len() == b.marks.len(),
    ensures c.above(a, r),
{
    assert forall|n: int| #![trigger c.marks@[n]] #![trigger c.sources@[n]] 0 <= n < a.len() && a.rank@[n] >= r + 1 implies
        c.sources@[n] == a.sources@[n] && c.seen@[n] == a.seen@[n] && c.ran@[n] == a.ran@[n] && c.values@[n] == a.values@[n]
        && (a.marks@[n] != CLEAN ==> c.marks@[n] != CLEAN) && (a.marks@[n] == DIRTY ==> c.marks@[n] == DIRTY) by {
        assert(b.sources@[n] == a.sources@[n]);
        assert(c.sources@[n] == b.sources@[n]);
    };
}

impl Graph {
    /// A check-marked cell whose last sources are all clean, unchanged, is
    /// clean without running.
    fn clean_checked<R: Rules>(&mut self, rules: &R, id: usize)
        requires
            old(self).inv(rules), id < old(self).len(), old(self).marks@[id as int] == CHECK,
            forall|j: int| 0 <= j < old(self).sources@[id as int]@.len() ==> old(self).marks@[#[trigger] old(self).sources@[id as int]@[j] as int] == CLEAN,
        ensures
            final(self).keeps(old(self), rules), final(self).marks@[id as int] == CLEAN,
            final(self).above(old(self), old(self).rank@[id as int]),
            final(self).frame(old(self)), final(self).values@ == old(self).values@,
    {
        let ghost o = *self;
        self.marks.set(id, CLEAN);
        proof {
            assert(o.derived@[id as int]);
            assert forall|n: int, s: int| #![trigger self.reads(n, s)] 0 <= n < self.len() && 0 <= s < self.len() && self.marks@[s] != CLEAN
                && self.reads(n, s) implies self.marks@[n] != CLEAN by {
                assert(o.reads(n, s));
                if n == id as int {
                    let q = choose|q: int| 0 <= q < self.srcs(id as int).len() && self.srcs(id as int)[q] == s;
                    assert(self.sources@[id as int]@[q] as int == s);
                }
            };
            assert forall|n: int| 0 <= n < self.len() && #[trigger] self.derived@[n] && self.marks@[n] != DIRTY implies self.consistent(rules, n) by {
                assert(o.consistent(rules, n));
            };
            assert forall|n: int, k: int| #![trigger self.seen@[n][k]] 0 <= n < self.len() && self.derived@[n] && self.marks@[n] != DIRTY
                && 0 <= k < self.sources@[n]@.len() implies self.seen@[n][k] == self.version@[self.sources@[n]@[k] as int] by {
                assert(o.marks@[n] != DIRTY);
            };
            assert forall|n: int| 0 <= n < self.len() && #[trigger] self.derived@[n] && self.marks@[n] == DIRTY && self.ran@[n] implies self.has_cause(n) by {
                assert(o.marks@[n] == DIRTY);
                assert(o.has_cause(n));
                let k = choose|k: int| 0 <= k < o.sources@[n]@.len() && #[trigger] o.seen@[n][k] != o.version@[o.sources@[n]@[k] as int];
                assert(self.seen@[n][k] != self.version@[self.sources@[n]@[k] as int]);
            };
        }
    }

    /// Runs `id`'s rule: reads cell by cell, refreshing each before reading
    /// it, records what it read and their versions, and stores the result.
    /// A new value bumps its version and marks its readers dirty.
    ///
    /// Minimality: `run` is entered only for a dirty cell, and a dirty cell
    /// that ran before has a cell it read whose version moved
    /// (`lemma_dirty_has_cause`).
    fn run<R: Rules>(&mut self, rules: &R, id: usize)
        requires
            old(self).inv(rules), id < old(self).len(), old(self).marks@[id as int] == DIRTY,
            // Minimal: the first run, or something it read last time moved.
            !old(self).ran@[id as int] || old(self).has_cause(id as int),
        ensures
            final(self).keeps(old(self), rules), final(self).marks@[id as int] == CLEAN,
            final(self).above(old(self), old(self).rank@[id as int]),
        decreases old(self).rank@[id as int], 0nat,
    {
        let ghost start = *self;
        proof { assert(self.derived@[id as int]); }
        let mut cells: Vec<usize> = Vec::new();
        let mut got: Vec<i64> = Vec::new();
        loop
            invariant
                self.keeps(&start, rules), start.inv(rules), id < self.len(), *old(self) == start,
                self.marks@[id as int] == DIRTY, self.sources@[id as int] == start.sources@[id as int],
                forall|n: int| #![trigger self.marks@[n]] #![trigger self.sources@[n]] 0 <= n < start.len() && start.rank@[n] >= start.rank@[id as int] ==>
                    self.sources@[n] == start.sources@[n] && self.seen@[n] == start.seen@[n] && self.ran@[n] == start.ran@[n] && self.values@[n] == start.values@[n]
                    && (start.marks@[n] != CLEAN ==> self.marks@[n] != CLEAN) && (start.marks@[n] == DIRTY ==> self.marks@[n] == DIRTY),
                got@ == args(self.values@, ints(cells@)),
                is_prefix(rules, self.values@, id as int, ints(cells@)),
                forall|j: int| 0 <= j < cells.len() ==> (#[trigger] cells@[j]) < self.len() && self.marks@[cells@[j] as int] == CLEAN
                    && self.rank@[cells@[j] as int] < self.rank@[id as int],
            ensures
                self.keeps(&start, rules), id < self.len(),
                self.marks@[id as int] == DIRTY, self.sources@[id as int] == start.sources@[id as int],
                forall|n: int| #![trigger self.marks@[n]] #![trigger self.sources@[n]] 0 <= n < start.len() && start.rank@[n] >= start.rank@[id as int] ==>
                    self.sources@[n] == start.sources@[n] && self.seen@[n] == start.seen@[n] && self.ran@[n] == start.ran@[n] && self.values@[n] == start.values@[n]
                    && (start.marks@[n] != CLEAN ==> self.marks@[n] != CLEAN) && (start.marks@[n] == DIRTY ==> self.marks@[n] == DIRTY),
                got@ == args(self.values@, ints(cells@)),
                is_prefix(rules, self.values@, id as int, ints(cells@)),
                forall|j: int| 0 <= j < cells.len() ==> (#[trigger] cells@[j]) < self.len() && self.marks@[cells@[j] as int] == CLEAN
                    && self.rank@[cells@[j] as int] < self.rank@[id as int],
                rules.step(id as int, got@) is None,
            decreases rules.bound(id as int) - cells.len(),
        {
            let next = rules.next(id, &got);
            if next.is_none() { break; }
            let s = next.unwrap();
            let ghost before = *self;
            let ghost cells_before = ints(cells@);
            proof {
                assert(rules.step(id as int, got@) is Some);
                assert(self.rank@[s as int] < self.rank@[id as int]);
                assert(cells.len() < rules.bound(id as int));
            }
            self.refresh(rules, s);
            proof {
                lemma_keeps_trans(&start, &before, self, rules);
                assert forall|n: int| #![trigger self.marks@[n]] #![trigger self.sources@[n]] 0 <= n < start.len() && start.rank@[n] >= start.rank@[id as int] implies
                    self.sources@[n] == start.sources@[n] && self.seen@[n] == start.seen@[n] && self.ran@[n] == start.ran@[n] && self.values@[n] == start.values@[n]
                    && (start.marks@[n] != CLEAN ==> self.marks@[n] != CLEAN) && (start.marks@[n] == DIRTY ==> self.marks@[n] == DIRTY) by {
                    assert(before.rank@[n] > before.rank@[s as int]);
                    assert(before.sources@[n] == start.sources@[n]);
                };
                // What was read stays clean, with its values.
                assert forall|j: int| 0 <= j < cells.len() implies self.values@[#[trigger] cells@[j] as int] == before.values@[cells@[j] as int]
                    && self.marks@[cells@[j] as int] == CLEAN by {
                    assert(before.marks@[cells@[j] as int] == CLEAN);
                };
                assert(args(self.values@, cells_before) =~= args(before.values@, cells_before));
                assert forall|i: int| 0 <= i < cells_before.len() implies #[trigger] rules.step(id as int, args(self.values@, cells_before.subrange(0, i))) == Some(cells_before[i]) by {
                    assert(args(self.values@, cells_before.subrange(0, i)) =~= args(before.values@, cells_before.subrange(0, i)));
                    assert(rules.step(id as int, args(before.values@, cells_before.subrange(0, i))) == Some(cells_before[i]));
                };
            }
            got.push(self.values[s]);
            cells.push(s);
            proof {
                assert(ints(cells@) =~= cells_before.push(s as int));
                assert(got@ =~= args(self.values@, ints(cells@)));
                assert forall|i: int| 0 <= i < ints(cells@).len() implies #[trigger] rules.step(id as int, args(self.values@, ints(cells@).subrange(0, i))) == Some(ints(cells@)[i]) by {
                    assert(ints(cells@).subrange(0, i) =~= if i < cells_before.len() { cells_before.subrange(0, i) } else { cells_before });
                    if i < cells_before.len() {
                        assert(rules.step(id as int, args(self.values@, cells_before.subrange(0, i))) == Some(cells_before[i]));
                    }
                };
                assert forall|j: int| 0 <= j < cells.len() implies (#[trigger] cells@[j]) < self.len() && self.marks@[cells@[j] as int] == CLEAN
                    && self.rank@[cells@[j] as int] < self.rank@[id as int] by {
                    if j < cells.len() - 1 { assert(cells@[j] as int == cells_before[j]); }
                };
            }
        }
        // Done reading: what it read is its whole trace.
        proof {
            lemma_prefix_trace(rules, self.values@, id as int, ints(cells@), 0);
            assert(ints(cells@).subrange(0, 0) =~= Seq::<int>::empty());
            assert(trace_from(rules, self.values@, id as int, ints(cells@)) == ints(cells@)) by {
                if ints(cells@).len() < rules.bound(id as int) {
                    assert(args(self.values@, ints(cells@)) == got@);
                }
            };
        }
        let value = rules.finish(id, &got);
        let ghost loop_end = *self;
        let changed = value != self.values[id];
        // Record the run.
        let ghost read_versions = Seq::new(cells.len() as nat, |j: int| self.version@[cells@[j] as int]);
        let ghost read = ints(cells@);
        let ghost cells_view = cells@;
        self.sources.set(id, cells);
        proof {
            self.seen@ = self.seen@.update(id as int, read_versions);
            self.ran@ = self.ran@.update(id as int, true);
        }
        self.values.set(id, value);
        if changed {
            proof { self.version@ = self.version@.update(id as int, self.version@[id as int] + 1); }
        }
        // `Graph::changed`: a new value marks its readers dirty. They were
        // not clean, so nothing clean is touched.
        let ghost recorded = *self;
        if changed {
            let len = self.marks.len();
            let mut n = 0;
            while n < len
                invariant
                    self.wf(rules), len == self.len(), id < self.len(), n <= len, self.frame(&recorded), self.values@ == recorded.values@,
                    loop_end.inv(rules), loop_end.marks@[id as int] == DIRTY,
                    recorded.sources@ == loop_end.sources@.update(id as int, recorded.sources@[id as int]),
                    forall|j: int| 0 <= j < n && loop_end.reads(j, id as int) ==> #[trigger] self.marks@[j] == DIRTY,
                    forall|j: int| 0 <= j < self.len() ==> (#[trigger] self.marks@[j] != CLEAN) == (loop_end.marks@[j] != CLEAN),
                    forall|j: int| 0 <= j < self.len() && loop_end.marks@[j] == DIRTY ==> #[trigger] self.marks@[j] == DIRTY,
                    forall|j: int| 0 <= j < self.len() && self.marks@[j] == DIRTY && loop_end.marks@[j] != DIRTY ==> #[trigger] loop_end.reads(j, id as int),
                decreases len - n,
            {
                if n != id && self.reads_exec(n, id) {
                    let ghost b = *self;
                    proof {
                        assert(loop_end.reads(n as int, id as int)) by {
                            assert(self.sources@[n as int] == loop_end.sources@[n as int]);
                        };
                        assert(loop_end.marks@[n as int] != CLEAN);
                        if !self.derived@[n as int] {
                            let j = choose|j: int| 0 <= j < self.srcs(n as int).len() && self.srcs(n as int)[j] == id as int;
                        }
                    }
                    self.raise(rules, n, DIRTY);
                    proof {
                        assert forall|j: int| 0 <= j < n + 1 && loop_end.reads(j, id as int) implies #[trigger] self.marks@[j] == DIRTY by {
                            if j < n { assert(b.marks@[j] == DIRTY); }
                        };
                    }
                } else {
                    proof {
                        if n != id { assert(self.sources@[n as int] == loop_end.sources@[n as int]); assert(!loop_end.reads(n as int, id as int)); }
                        else {
                            // `id` does not read itself (ranks).
                            if loop_end.reads(id as int, id as int) {
                                let q = choose|q: int| 0 <= q < loop_end.srcs(id as int).len() && loop_end.srcs(id as int)[q] == id as int;
                                assert(loop_end.rank@[loop_end.sources@[id as int]@[q] as int] < loop_end.rank@[id as int]);
                            }
                        }
                    }
                }
                n = n + 1;
            }
        }
        let ghost marked = *self;
        self.marks.set(id, CLEAN);
        proof { lemma_ran(rules, &start, &loop_end, &recorded, &marked, self, id as int, changed, read, read_versions, value); }
    }
}

/// The end of `run`: the recorded run, its readers marked, `id` clean.
proof fn lemma_ran<R: Rules>(rules: &R, start: &Graph, le: &Graph, rec: &Graph, mk: &Graph, g: &Graph,
    id: int, changed: bool, read: Seq<int>, versions: Seq<nat>, value: i64)
    requires
        start.inv(rules), 0 <= id < start.len(), start.marks@[id] == DIRTY,
        le.keeps(start, rules), le.marks@[id] == DIRTY,
        forall|n: int| #![trigger le.marks@[n]] #![trigger le.sources@[n]] 0 <= n < start.len() && start.rank@[n] >= start.rank@[id] ==>
            le.sources@[n] == start.sources@[n] && le.seen@[n] == start.seen@[n] && le.ran@[n] == start.ran@[n] && le.values@[n] == start.values@[n]
            && (start.marks@[n] != CLEAN ==> le.marks@[n] != CLEAN) && (start.marks@[n] == DIRTY ==> le.marks@[n] == DIRTY),
        trace(rules, le.values@, id) == read,
        forall|j: int| 0 <= j < read.len() ==> 0 <= #[trigger] read[j] < le.len() && le.marks@[read[j]] == CLEAN && le.rank@[read[j]] < le.rank@[id],
        value == rules.result(id, args(le.values@, read)),
        changed == (value != le.values@[id]),
        versions.len() == read.len(), forall|j: int| 0 <= j < read.len() ==> #[trigger] versions[j] == le.version@[read[j]],
        // The record.
        rec.marks@ == le.marks@, rec.derived@ == le.derived@, rec.rank@ == le.rank@,
        rec.marks.len() == le.marks.len(), rec.values.len() == le.values.len(),
        rec.sources.len() == le.sources.len(), ints(rec.sources@[id]@) == read,
        forall|n: int| 0 <= n < le.len() && n != id ==> #[trigger] rec.sources@[n] == le.sources@[n],
        rec.seen@ == le.seen@.update(id, versions), rec.ran@ == le.ran@.update(id, true),
        rec.values@ == le.values@.update(id, value),
        rec.version@ == (if changed { le.version@.update(id, le.version@[id] + 1) } else { le.version@ }),
        // Readers marked.
        mk.frame(rec), mk.values@ == rec.values@,
        forall|j: int| 0 <= j < le.len() ==> (#[trigger] mk.marks@[j] != CLEAN) == (le.marks@[j] != CLEAN),
        forall|j: int| 0 <= j < le.len() && le.marks@[j] == DIRTY ==> #[trigger] mk.marks@[j] == DIRTY,
        forall|j: int| 0 <= j < le.len() && mk.marks@[j] == DIRTY && le.marks@[j] != DIRTY ==> #[trigger] le.reads(j, id),
        changed ==> forall|j: int| 0 <= j < le.len() && le.reads(j, id) ==> #[trigger] mk.marks@[j] == DIRTY,
        mk.wf(rules) || !changed, !changed ==> mk.marks@ == rec.marks@,
        // Clean.
        g.frame(mk), g.values@ == mk.values@, g.marks@ == mk.marks@.update(id, CLEAN),
    ensures g.keeps(start, rules), g.marks@[id] == CLEAN, g.above(start, start.rank@[id]),
{
    assert(le.inv(rules));
    // `id` reads only cells ranked below it, so not itself.
    assert forall|j: int| 0 <= j < read.len() implies #[trigger] read[j] != id by {
        assert(le.rank@[read[j]] < le.rank@[id]);
    };
    assert forall|k: int| 0 <= k < g.sources@[id]@.len() implies #[trigger] g.sources@[id]@[k] as int == read[k] by {
        assert(ints(rec.sources@[id]@)[k] == read[k]);
    };
    // Who reads what, and which marks.
    assert forall|n: int| 0 <= n < g.len() && n != id implies #[trigger] g.sources@[n] == le.sources@[n] by {
        assert(rec.sources@[n] == le.sources@[n]);
    };
    assert forall|n: int| 0 <= n < g.len() && n != id implies (#[trigger] g.marks@[n] != CLEAN) == (le.marks@[n] != CLEAN) by {
        assert(g.marks@[n] == mk.marks@[n]);
    };
    assert forall|n: int| 0 <= n < g.len() && n != id && le.marks@[n] == DIRTY implies #[trigger] g.marks@[n] == DIRTY by {
        assert(g.marks@[n] == mk.marks@[n]);
    };
    assert forall|n: int| 0 <= n < g.len() && n != id && g.marks@[n] != DIRTY implies #[trigger] le.marks@[n] != DIRTY by {
        assert(g.marks@[n] == mk.marks@[n]);
    };
    assert forall|n: int| 0 <= n < g.len() && n != id && g.marks@[n] == DIRTY && le.marks@[n] != DIRTY implies #[trigger] le.reads(n, id) && changed by {
        assert(g.marks@[n] == mk.marks@[n]);
        if !changed { assert(mk.marks@[n] == le.marks@[n]); }
    };
    assert forall|n: int, s: int| 0 <= n < g.len() && n != id implies #[trigger] g.reads(n, s) == le.reads(n, s) by {
        assert(g.sources@[n] == le.sources@[n]);
        assert(g.srcs(n) == le.srcs(n));
    };
    assert(g.srcs(id) =~= read);
    // Shape.
    assert forall|n: int| 0 <= n < g.len() implies #[trigger] g.marks@[n] <= DIRTY by {
        if n != id { assert(g.marks@[n] == mk.marks@[n]); if changed { assert(mk.wf(rules)); } else { assert(mk.marks@[n] == le.marks@[n]); } }
    };
    assert forall|n: int, k: int| 0 <= n < g.len() && 0 <= k < g.sources@[n]@.len()
        implies (#[trigger] g.sources@[n]@[k]) < g.len() && g.rank@[g.sources@[n]@[k] as int] < g.rank@[n] by {
        if n == id { assert(g.sources@[id]@[k] as int == read[k]); } else { assert(g.sources@[n] == le.sources@[n]); }
    };
    assert forall|n: int| 0 <= n < g.len() implies #[trigger] g.seen@[n].len() == g.sources@[n]@.len() by {
        if n != id { assert(g.sources@[n] == le.sources@[n]); }
    };
    assert forall|n: int| 0 <= n < g.len() && !(#[trigger] g.derived@[n]) implies g.sources@[n]@.len() == 0 && g.marks@[n] == CLEAN by {
        assert(n != id);
        assert(g.sources@[n] == le.sources@[n]);
        assert(g.marks@[n] == mk.marks@[n]);
        if changed { assert(mk.marks@[n] != CLEAN == (le.marks@[n] != CLEAN)); } else { assert(mk.marks@[n] == le.marks@[n]); }
    };
    assert(g.wf(rules));
    // Closed.
    assert forall|n: int, s: int| #![trigger g.reads(n, s)] 0 <= n < g.len() && 0 <= s < g.len() && g.marks@[s] != CLEAN && g.reads(n, s)
        implies g.marks@[n] != CLEAN by {
        assert(s != id);
        if n == id {
            let k = choose|k: int| 0 <= k < g.srcs(id).len() && g.srcs(id)[k] == s;
            assert(read[k] == s);
            assert(le.marks@[s] == CLEAN);
        } else {
            assert(le.reads(n, s));
            assert(le.marks@[s] != CLEAN);
        }
    };
    // Consistent.
    lemma_trace_local(rules, le.values@, g.values@, id, Seq::empty());
    assert(args(g.values@, read) =~= args(le.values@, read));
    assert(g.consistent(rules, id));
    assert forall|n: int| 0 <= n < g.len() && #[trigger] g.derived@[n] && g.marks@[n] != DIRTY implies g.consistent(rules, n) by {
        if n != id {
            assert(le.marks@[n] != DIRTY);
            assert(le.consistent(rules, n));
            assert(g.srcs(n) == le.srcs(n));
            if le.reads(n, id) {
                if changed { assert(mk.marks@[n] == DIRTY); assert(g.marks@[n] == mk.marks@[n]); }
                assert(g.values@ =~= le.values@);
            } else {
                assert forall|i: int| 0 <= i < trace_from(rules, le.values@, n, Seq::empty()).len() implies {
                    let c = #[trigger] trace_from(rules, le.values@, n, Seq::empty())[i];
                    0 <= c < le.values@.len() && 0 <= c < g.values@.len() && le.values@[c] == g.values@[c]
                } by {
                    let c = le.srcs(n)[i];
                    assert(le.sources@[n]@[i] as int == c);
                    if c == id { assert(le.reads(n, id)); }
                };
                lemma_trace_local(rules, le.values@, g.values@, n, Seq::empty());
                assert(args(g.values@, g.srcs(n)) =~= args(le.values@, le.srcs(n))) by {
                    assert forall|i: int| 0 <= i < le.srcs(n).len() implies le.srcs(n)[i] != id by {
                        if le.srcs(n)[i] == id { assert(le.reads(n, id)); }
                    };
                };
            }
        }
    };
    // Minimal.
    assert forall|n: int, k: int| #![trigger g.seen@[n][k]] 0 <= n < g.len() && g.derived@[n] && g.marks@[n] != DIRTY
        && 0 <= k < g.sources@[n]@.len() implies g.seen@[n][k] == g.version@[g.sources@[n]@[k] as int] by {
        if n == id {
            assert(g.sources@[id]@[k] as int == read[k]);
            assert(read[k] != id);
        } else {
            assert(le.marks@[n] != DIRTY);
            assert(le.seen@[n][k] == le.version@[le.sources@[n]@[k] as int]);
            if le.sources@[n]@[k] as int == id && changed {
                assert(le.srcs(n)[k] == id);
                assert(le.reads(n, id));
                assert(mk.marks@[n] == DIRTY);
                assert(g.marks@[n] == mk.marks@[n]);
            }
        }
    };
    assert forall|n: int| 0 <= n < g.len() && #[trigger] g.derived@[n] && g.marks@[n] == DIRTY && g.ran@[n] implies g.has_cause(n) by {
        assert(n != id);
        assert(g.ran@[n] == le.ran@[n]);
        if le.marks@[n] == DIRTY {
            assert(le.has_cause(n));
            let k = choose|k: int| 0 <= k < le.sources@[n]@.len() && #[trigger] le.seen@[n][k] != le.version@[le.sources@[n]@[k] as int];
            assert(le.seen@[n][k] <= le.version@[le.sources@[n]@[k] as int]);
            assert(g.seen@[n][k] != g.version@[g.sources@[n]@[k] as int]);
        } else {
            assert(le.reads(n, id) && changed);
            let k = choose|k: int| 0 <= k < le.srcs(n).len() && le.srcs(n)[k] == id;
            assert(le.sources@[n]@[k] as int == id);
            assert(le.seen@[n][k] == le.version@[id]);
            assert(g.seen@[n][k] != g.version@[g.sources@[n]@[k] as int]);
        }
    };
    assert forall|n: int, k: int| #![trigger g.seen@[n][k]] 0 <= n < g.len() && 0 <= k < g.sources@[n]@.len()
        implies g.seen@[n][k] <= g.version@[g.sources@[n]@[k] as int] by {
        if n == id {
            assert(g.sources@[id]@[k] as int == read[k]);
            assert(read[k] != id);
        } else {
            assert(le.seen@[n][k] <= le.version@[le.sources@[n]@[k] as int]);
        }
    };
    assert(g.inv(rules));
    // What the caller relies on.
    assert forall|n: int| #![trigger g.marks@[n]] #![trigger g.values@[n]] 0 <= n < start.len() && start.marks@[n] == CLEAN
        implies g.marks@[n] == CLEAN && g.values@[n] == start.values@[n] && g.version@[n] == start.version@[n] by {
        assert(le.marks@[n] == CLEAN && le.values@[n] == start.values@[n] && le.version@[n] == start.version@[n]);
        assert(n != id);
    };
    assert forall|n: int| #![trigger g.marks@[n]] #![trigger g.sources@[n]] 0 <= n < start.len() && start.rank@[n] >= start.rank@[id] + 1 implies
        g.sources@[n] == start.sources@[n] && g.seen@[n] == start.seen@[n] && g.ran@[n] == start.ran@[n] && g.values@[n] == start.values@[n]
        && (start.marks@[n] != CLEAN ==> g.marks@[n] != CLEAN) && (start.marks@[n] == DIRTY ==> g.marks@[n] == DIRTY) by {
        assert(n != id);
        assert(le.sources@[n] == start.sources@[n]);
    };
}

/// A read, `cx[h]`: refresh, then the value. It is exactly what a
/// from-scratch evaluation of every rule over the current inputs gives.
pub fn read<R: Rules>(g: &mut Graph, rules: &R, id: usize) -> (v: i64)
    requires old(g).inv(rules), id < old(g).len(),
    ensures final(g).inv(rules), v == final(g).eval(rules, id as int),
{
    g.refresh(rules, id);
    proof { clean_is_from_scratch(g, rules, id as int); }
    g.values[id]
}

/// A graph whose derived cells are all dirty and have never run satisfies
/// the invariant: the state when cells are created, before any read.
pub proof fn lemma_created<R: Rules>(g: &Graph, rules: &R)
    requires
        g.wf(rules),
        forall|n: int| 0 <= n < g.len() && #[trigger] g.derived@[n] ==> g.marks@[n] == DIRTY && !g.ran@[n] && g.sources@[n]@.len() == 0,
    ensures g.inv(rules),
{
    assert forall|n: int| 0 <= n < g.len() implies #[trigger] g.sources@[n]@.len() == 0 by {
        if g.derived@[n] {} else {}
    };
    assert forall|n: int, s: int| #![trigger g.reads(n, s)] 0 <= n < g.len() && 0 <= s < g.len() && g.marks@[s] != CLEAN && g.reads(n, s)
        implies g.marks@[n] != CLEAN by {
        assert(g.sources@[n]@.len() == 0);
        assert(g.srcs(n).len() == 0);
    };
    assert forall|n: int| 0 <= n < g.len() && #[trigger] g.derived@[n] && g.marks@[n] != DIRTY implies g.consistent(rules, n) by {};
    assert forall|n: int, k: int| #![trigger g.seen@[n][k]] 0 <= n < g.len() && 0 <= k < g.sources@[n]@.len()
        implies g.seen@[n][k] <= g.version@[g.sources@[n]@[k] as int] by {
        assert(g.sources@[n]@.len() == 0);
    };
    assert forall|n: int, k: int| #![trigger g.seen@[n][k]] 0 <= n < g.len() && g.derived@[n] && g.marks@[n] != DIRTY
        && 0 <= k < g.sources@[n]@.len() implies g.seen@[n][k] == g.version@[g.sources@[n]@[k] as int] by {};
}

} // verus!
