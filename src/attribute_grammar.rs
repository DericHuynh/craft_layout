//! Sequential sibling dependencies as an attribute grammar (`docs/history/STYLING.md`
//! §5 H). Layout is attribute evaluation (Knuth, "Semantics of context-free
//! languages", 1968): each node has *inherited* attributes, given by its
//! parent and siblings, and *synthesized* ones, computed from its own data
//! and what it inherits. A run of siblings whose inherited attribute depends
//! only on the siblings before it is *L-attributed*: masonry lanes (the lane
//! an item goes to depends on the earlier items' heights; its height on the
//! width of that lane), and line breaking.
//!
//! For one such run of `n` items the semantic rules are
//!
//! ```text
//! inh[0]   = init
//! syn[i]   = local(i, inh[i])           what item i makes of what it inherits
//! inh[i+1] = step(i, inh[i], syn[i])    what the next item inherits
//! ```
//!
//! and this module proves, for every `init`, `local` and `step`:
//! - **noncircularity**: every dependency edge goes to a higher rank, so the
//!   attribute graph is acyclic and has a topological order (`edges_rise`);
//!   the solver's scheduler needs nothing else to order these slots;
//! - **well-definedness**: the equations have exactly one solution
//!   (`solutions_agree`), and left-to-right evaluation computes it
//!   (`evaluation_solves`), so a from-scratch solve and any order the
//!   scheduler picks agree;
//! - **incremental locality** (Reps, "Optimal-time incremental semantic
//!   analysis", 1983): changing item `k` changes no attribute before it
//!   (`edit_keeps_prefix`), and re-evaluation may stop at the first
//!   attribute that comes out unchanged (`early_cutoff`).
//!
//! The lanes fold that sizes a lanes grid is an instance (`lanes_are_evaluation`
//! in `sizing_finish::intrinsic`).
#![allow(unexpected_cfgs)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {

/// The semantic rules of one L-attributed sibling run.
#[verifier::reject_recursive_types(S)]
#[verifier::reject_recursive_types(H)]
pub struct Rules<S, H> {
    pub init: S,
    pub local: spec_fn(int, S) -> H,
    pub step: spec_fn(int, S, H) -> S,
}

/// The inherited attribute of item `k` (for `k == n`, what the run leaves),
/// by left-to-right evaluation.
pub open spec fn inherited<S, H>(r: Rules<S, H>, k: nat) -> S
    decreases k,
{
    if k == 0 { r.init } else {
        let i = (k - 1) as nat;
        let before = inherited(r, i);
        (r.step)(i as int, before, (r.local)(i as int, before))
    }
}

/// The synthesized attribute of item `k`, by left-to-right evaluation.
pub open spec fn synthesized<S, H>(r: Rules<S, H>, k: nat) -> H {
    (r.local)(k as int, inherited(r, k))
}

/// `inh` and `syn` satisfy every semantic rule of a run of `n` items.
pub open spec fn solves<S, H>(r: Rules<S, H>, n: nat, inh: Seq<S>, syn: Seq<H>) -> bool {
    &&& inh.len() == n + 1 && syn.len() == n
    &&& inh[0] == r.init
    &&& forall |i: int| 0 <= i < n ==> #[trigger] syn[i] == (r.local)(i, inh[i])
    &&& forall |i: int| 0 <= i < n ==> #[trigger] inh[i + 1] == (r.step)(i, inh[i], syn[i])
}

/// An attribute instance: item `i`'s inherited (`true`) or synthesized one.
pub struct Attribute {
    pub item: nat,
    pub inherited: bool,
}

/// The dependency graph of the rules: `from` is an argument of the rule that
/// defines `to`. Item `i`'s synthesized attribute reads its inherited one;
/// item `i + 1`'s inherited attribute reads item `i`'s two.
pub open spec fn depends(from: Attribute, to: Attribute) -> bool {
    ||| from.inherited && !to.inherited && from.item == to.item
    ||| from.item + 1 == to.item && to.inherited
}

/// Where an attribute sits in a topological order: inherited before
/// synthesized, each item after the one before it.
pub open spec fn rank(a: Attribute) -> nat {
    2 * a.item + if a.inherited { 0nat } else { 1nat }
}

/// Noncircularity: every edge rises in rank, so no path returns to where it
/// started, and evaluating in rank order reads only what is evaluated.
pub proof fn edges_rise(from: Attribute, to: Attribute)
    requires depends(from, to),
    ensures rank(from) < rank(to),
{}

/// A path of `steps` edges from `a` ends strictly above `a` in rank: the graph
/// has no cycle of any length.
pub open spec fn path(attrs: Seq<Attribute>) -> bool {
    forall |i: int| 0 <= i < attrs.len() - 1 ==> #[trigger] depends(attrs[i], attrs[i + 1])
}

pub proof fn paths_rise(attrs: Seq<Attribute>)
    requires attrs.len() >= 2, path(attrs),
    ensures rank(attrs[0]) < rank(attrs[attrs.len() - 1]),
    decreases attrs.len(),
{
    edges_rise(attrs[0], attrs[1]);
    if attrs.len() > 2 {
        let rest = attrs.subrange(1, attrs.len() as int);
        assert forall |i: int| 0 <= i < rest.len() - 1 implies #[trigger] depends(rest[i], rest[i + 1]) by {
            assert(rest[i] == attrs[i + 1] && rest[i + 1] == attrs[i + 2]);
            assert(depends(attrs[i + 1], attrs[i + 2]));
        }
        paths_rise(rest);
        assert(rest[rest.len() - 1] == attrs[attrs.len() - 1]);
    }
}

/// No cycle: a path never ends where it began.
pub proof fn noncircular(attrs: Seq<Attribute>)
    requires attrs.len() >= 2, path(attrs),
    ensures attrs[0] != attrs[attrs.len() - 1],
{
    paths_rise(attrs);
}

/// Left-to-right evaluation satisfies every rule.
pub proof fn evaluation_solves<S, H>(r: Rules<S, H>, n: nat)
    ensures solves(r, n,
        Seq::new(n + 1, |i: int| inherited(r, i as nat)),
        Seq::new(n, |i: int| synthesized(r, i as nat))),
{
    let inh = Seq::new(n + 1, |i: int| inherited(r, i as nat));
    let syn = Seq::new(n, |i: int| synthesized(r, i as nat));
    assert forall |i: int| 0 <= i < n implies #[trigger] inh[i + 1] == (r.step)(i, inh[i], syn[i]) by {
        assert(inherited(r, (i + 1) as nat) == (r.step)(i, inherited(r, i as nat), (r.local)(i, inherited(r, i as nat))));
    }
}

/// Every solution is the evaluation: the rules define the attributes.
pub proof fn solution_is_evaluation<S, H>(r: Rules<S, H>, n: nat, inh: Seq<S>, syn: Seq<H>, k: nat)
    requires solves(r, n, inh, syn), k <= n,
    ensures inh[k as int] == inherited(r, k), k < n ==> syn[k as int] == synthesized(r, k),
    decreases k,
{
    if k > 0 {
        let i = (k - 1) as nat;
        solution_is_evaluation(r, n, inh, syn, i);
        let at = i as int;
        assert(inh[at + 1] == (r.step)(at, inh[at], syn[at]));
        assert(syn[at] == (r.local)(at, inh[at]));
    }
}

/// Well-definedness: two solutions of the same rules are equal.
pub proof fn solutions_agree<S, H>(r: Rules<S, H>, n: nat, a: (Seq<S>, Seq<H>), b: (Seq<S>, Seq<H>))
    requires solves(r, n, a.0, a.1), solves(r, n, b.0, b.1),
    ensures a.0 == b.0, a.1 == b.1,
{
    assert forall |k: int| 0 <= k <= n implies a.0[k] == b.0[k] by {
        solution_is_evaluation(r, n, a.0, a.1, k as nat);
        solution_is_evaluation(r, n, b.0, b.1, k as nat);
    }
    assert forall |k: int| 0 <= k < n implies a.1[k] == b.1[k] by {
        solution_is_evaluation(r, n, a.0, a.1, k as nat);
        solution_is_evaluation(r, n, b.0, b.1, k as nat);
    }
    assert(a.0 =~= b.0);
    assert(a.1 =~= b.1);
}

/// `edited` differs from `r` only in item `k`'s own rules.
pub open spec fn edited_at<S, H>(r: Rules<S, H>, edited: Rules<S, H>, k: nat) -> bool {
    &&& edited.init == r.init
    &&& forall |i: int, s: S| i != k ==> #[trigger] (edited.local)(i, s) == (r.local)(i, s)
    &&& forall |i: int, s: S, h: H| i != k ==> #[trigger] (edited.step)(i, s, h) == (r.step)(i, s, h)
}

/// Incremental locality: an edit at item `k` leaves every item up to it
/// inheriting what it did.
pub proof fn edit_keeps_prefix<S, H>(r: Rules<S, H>, edited: Rules<S, H>, k: nat, j: nat)
    requires edited_at(r, edited, k), j <= k,
    ensures inherited(edited, j) == inherited(r, j),
    decreases j,
{
    if j > 0 {
        let i = (j - 1) as nat;
        edit_keeps_prefix(r, edited, k, i);
        let s = inherited(r, i);
        assert((edited.local)(i as int, s) == (r.local)(i as int, s));
        assert((edited.step)(i as int, s, (r.local)(i as int, s)) == (r.step)(i as int, s, (r.local)(i as int, s)));
    }
}

/// Early cutoff: once an inherited attribute after the edit comes out as it
/// was, every later one does too, so re-evaluation stops there.
pub proof fn early_cutoff<S, H>(r: Rules<S, H>, edited: Rules<S, H>, k: nat, j: nat, later: nat)
    requires edited_at(r, edited, k), k < j <= later, inherited(edited, j) == inherited(r, j),
    ensures inherited(edited, later) == inherited(r, later),
    decreases later - j,
{
    if later > j {
        let i = (later - 1) as nat;
        early_cutoff(r, edited, k, j, i);
        let s = inherited(r, i);
        assert((edited.local)(i as int, s) == (r.local)(i as int, s));
        assert((edited.step)(i as int, s, (r.local)(i as int, s)) == (r.step)(i as int, s, (r.local)(i as int, s)));
    }
}


// Why a summary cannot stand in for the inherited attribute. Early cutoff
// (`early_cutoff`) needs the attribute that comes out unchanged to be the
// whole inherited attribute. Two lanes in integers (each item goes to the
// lane whose top is lower, lane 0 on a tie): an item's lane and top, all a
// placement needs, come out unchanged for items 1 and 2 after item 0 grows,
// yet item 3 lands elsewhere. A solver keying cutoff on (lane, top) would
// stop at item 1 and leave item 3 overlapping item 0.

/// Two lane tops; the lane an item takes.
pub open spec fn lower_lane(tops: (int, int)) -> int { if tops.1 < tops.0 { 1 } else { 0 } }

pub open spec fn lane_top(tops: (int, int)) -> int { if lower_lane(tops) == 1 { tops.1 } else { tops.0 } }

/// Items 1 to 3 are 5, 3 and 1 high; item 0 is `first` high.
pub open spec fn two_lanes(first: int) -> Rules<(int, int), int> {
    Rules {
        init: (0, 0),
        local: |i: int, _tops: (int, int)| if i == 0 { first } else { seq![0int, 5, 3, 1][i] },
        step: |i: int, tops: (int, int), h: int| if lower_lane(tops) == 1 { (tops.0, tops.1 + h) } else { (tops.0 + h, tops.1) },
    }
}

/// What a placement keeps of item `k`: its lane and its top.
pub open spec fn placement_key(r: Rules<(int, int), int>, k: nat) -> (int, int) {
    (lower_lane(inherited(r, k)), lane_top(inherited(r, k)))
}

/// Item 0 grows from 6 to 30: items 1 and 2 keep their lane and top, item 3
/// does not, and the inherited attribute itself changed at item 1.
pub proof fn placement_is_not_a_cutoff_key()
    ensures ({
        let before = two_lanes(6);
        let after = two_lanes(30);
        &&& edited_at(before, after, 0)
        &&& placement_key(after, 1) == placement_key(before, 1)
        &&& placement_key(after, 2) == placement_key(before, 2)
        &&& placement_key(after, 3) != placement_key(before, 3)
        &&& inherited(after, 1) != inherited(before, 1)
    }),
{
    let before = two_lanes(6);
    let after = two_lanes(30);
    reveal_with_fuel(inherited, 5);
    assert(seq![0int, 5, 3, 1][1] == 5 && seq![0int, 5, 3, 1][2] == 3);
    assert(inherited(before, 1) == (6int, 0int));
    assert(inherited(after, 1) == (30int, 0int));
    assert(inherited(before, 2) == (6int, 5int));
    assert(inherited(after, 2) == (30int, 5int));
    assert(inherited(before, 3) == (6int, 8int));
    assert(inherited(after, 3) == (30int, 8int));
}


// ---------------------------------------------------------------------------
// The general case (docs/history/FRAMEWORK.md §3, §4, §15.1): any attribute grammar's
// instance on a tree. The runs above are one shape of it.
// ---------------------------------------------------------------------------

/// An attribute grammar instantiated on one document (`docs/history/FRAMEWORK.md` §4.1):
/// attribute instances `0..n`, each defined by an equation over the values
/// of the instances it reads, with a rank for each instance. Values are
/// given as a function from instance to value.
#[verifier::reject_recursive_types(V)]
pub struct Grammar<V> {
    pub n: nat,
    /// `reads(a, b)`: the equation of `a` reads `b`.
    pub reads: spec_fn(nat, nat) -> bool,
    pub rank: spec_fn(nat) -> nat,
    /// The value the equation of `a` gives under an assignment.
    pub equation: spec_fn(nat, spec_fn(nat) -> V) -> V,
}

/// Every read goes to an instance of the document of lower rank: the
/// grammar is noncircular on this document (Knuth's condition, decided by
/// ranks as Kastens's ordered grammars and `ordered_plan` certify).
pub open spec fn ranked<V>(g: Grammar<V>) -> bool {
    forall |a: nat, b: nat| a < g.n && #[trigger] (g.reads)(a, b) ==> b < g.n && (g.rank)(b) < (g.rank)(a)
}

/// Each equation reads only what it declares (`docs/history/FRAMEWORK.md` §3.4,
/// locality): assignments that agree on its reads give it the same value.
pub open spec fn local<V>(g: Grammar<V>) -> bool {
    forall |a: nat, x: spec_fn(nat) -> V, y: spec_fn(nat) -> V|
        #![trigger (g.equation)(a, x), (g.equation)(a, y)]
        a < g.n && (forall |b: nat| #[trigger] (g.reads)(a, b) ==> x(b) == y(b)) ==> (g.equation)(a, x) == (g.equation)(a, y)
}

/// Every rank lies below `bound`.
pub open spec fn bounded<V>(g: Grammar<V>, bound: nat) -> bool {
    forall |a: nat| a < g.n ==> #[trigger] (g.rank)(a) < bound
}

/// `x` satisfies every equation: an attribution of the document.
pub open spec fn attribution<V>(g: Grammar<V>, x: spec_fn(nat) -> V) -> bool {
    forall |a: nat| a < g.n ==> #[trigger] x(a) == (g.equation)(a, x)
}

/// Two attributions agree on every instance of rank below `k`.
proof fn agree_below<V>(g: Grammar<V>, x: spec_fn(nat) -> V, y: spec_fn(nat) -> V, k: nat)
    requires ranked(g), local(g), attribution(g, x), attribution(g, y),
    ensures forall |a: nat| a < g.n && (g.rank)(a) < k ==> #[trigger] x(a) == y(a),
    decreases k,
{
    if k > 0 {
        agree_below(g, x, y, (k - 1) as nat);
        assert forall |a: nat| a < g.n && (g.rank)(a) < k implies #[trigger] x(a) == y(a) by {
            assert forall |b: nat| #[trigger] (g.reads)(a, b) implies x(b) == y(b) by {
                assert((g.rank)(b) < (g.rank)(a));
            }
            assert((g.equation)(a, x) == (g.equation)(a, y));
        }
    }
}

/// Well-definedness: a ranked, local grammar has at most one attribution of
/// a document.
pub proof fn attributions_agree<V>(g: Grammar<V>, x: spec_fn(nat) -> V, y: spec_fn(nat) -> V, bound: nat)
    requires ranked(g), local(g), bounded(g, bound), attribution(g, x), attribution(g, y),
    ensures forall |a: nat| a < g.n ==> #[trigger] x(a) == y(a),
{
    agree_below(g, x, y, bound);
}

/// The equations applied `k` times to an arbitrary start.
pub open spec fn iterate<V>(g: Grammar<V>, k: nat) -> spec_fn(nat) -> V
    decreases k,
{
    if k == 0 { |a: nat| arbitrary() } else {
        let before = iterate(g, (k - 1) as nat);
        |a: nat| (g.equation)(a, before)
    }
}

/// After `k` rounds every instance of rank below `k` has its value.
proof fn iterate_settles<V>(g: Grammar<V>, k: nat)
    requires ranked(g), local(g),
    ensures forall |a: nat| a < g.n && (g.rank)(a) < k ==> #[trigger] iterate(g, k)(a) == iterate(g, k + 1)(a),
    decreases k,
{
    if k > 0 {
        let km = (k - 1) as nat;
        iterate_settles(g, km);
        assert forall |a: nat| a < g.n && (g.rank)(a) < k implies #[trigger] iterate(g, k)(a) == iterate(g, k + 1)(a) by {
            let (x, y) = (iterate(g, km), iterate(g, k));
            assert forall |b: nat| #[trigger] (g.reads)(a, b) implies x(b) == y(b) by {
                assert((g.rank)(b) < (g.rank)(a));
            }
            assert((g.equation)(a, x) == (g.equation)(a, y));
        }
    }
}

/// Existence: iterating the equations as many times as there are ranks
/// gives an attribution.
pub proof fn iteration_is_attribution<V>(g: Grammar<V>, bound: nat)
    requires ranked(g), local(g), bounded(g, bound),
    ensures attribution(g, iterate(g, bound)),
{
    iterate_settles(g, bound);
    let x = iterate(g, bound);
    assert forall |a: nat| a < g.n implies #[trigger] x(a) == (g.equation)(a, x) by {
        assert(iterate(g, bound + 1)(a) == (g.equation)(a, x));
    }
}

/// An evaluation order: each instance once, after everything it reads.
pub open spec fn evaluation_order<V>(g: Grammar<V>, order: Seq<nat>) -> bool {
    &&& order.len() == g.n
    &&& forall |i: int, j: int| 0 <= i < j < order.len() ==> order[i] != order[j]
    &&& forall |i: int| 0 <= i < order.len() ==> #[trigger] order[i] < g.n
    &&& forall |a: nat| a < g.n ==> #[trigger] listed(order, a)
    &&& forall |i: int, b: nat| 0 <= i < order.len() && #[trigger] (g.reads)(order[i], b)
        ==> exists |j: int| 0 <= j < i && #[trigger] order[j] == b
}

/// `a` is somewhere in `order`.
pub open spec fn listed(order: Seq<nat>, a: nat) -> bool {
    exists |i: int| 0 <= i < order.len() && #[trigger] order[i] == a
}

/// The state after evaluating the first `k` instances of `order` in turn,
/// each by its equation over the state so far.
pub open spec fn evaluate<V>(g: Grammar<V>, order: Seq<nat>, start: spec_fn(nat) -> V, k: nat) -> spec_fn(nat) -> V
    decreases k,
{
    if k == 0 { start } else {
        let before = evaluate(g, order, start, (k - 1) as nat);
        let at = order[k - 1];
        |a: nat| if a == at { (g.equation)(at, before) } else { before(a) }
    }
}

/// Each evaluated instance holds the attribution's value, and keeps it.
proof fn evaluate_matches<V>(g: Grammar<V>, order: Seq<nat>, start: spec_fn(nat) -> V, x: spec_fn(nat) -> V, k: nat)
    requires ranked(g), local(g), attribution(g, x), evaluation_order(g, order), k <= order.len(),
    ensures forall |i: int| 0 <= i < k ==> #[trigger] evaluate(g, order, start, k)(order[i]) == x(order[i]),
    decreases k,
{
    if k > 0 {
        let km = (k - 1) as nat;
        evaluate_matches(g, order, start, x, km);
        let before = evaluate(g, order, start, km);
        let at = order[km as int];
        assert forall |b: nat| #[trigger] (g.reads)(at, b) implies before(b) == x(b) by {
            let j = choose |j: int| 0 <= j < km && #[trigger] order[j] == b;
            assert(before(order[j]) == x(order[j]));
        }
        assert((g.equation)(at, before) == (g.equation)(at, x));
        assert forall |i: int| 0 <= i < k implies #[trigger] evaluate(g, order, start, k)(order[i]) == x(order[i]) by {
            if i < km { assert(order[i] != at); }
        }
    }
}

/// Order independence: evaluating in any order that respects the reads
/// gives the attribution, whatever the start. So the static visit sequence
/// and the scheduler's dynamic order compute the same layout.
pub proof fn any_order_attributes<V>(g: Grammar<V>, order: Seq<nat>, start: spec_fn(nat) -> V, x: spec_fn(nat) -> V)
    requires ranked(g), local(g), attribution(g, x), evaluation_order(g, order),
    ensures forall |a: nat| a < g.n ==> #[trigger] evaluate(g, order, start, order.len())(a) == x(a),
{
    evaluate_matches(g, order, start, x, order.len());
    assert forall |a: nat| a < g.n implies #[trigger] evaluate(g, order, start, order.len())(a) == x(a) by {
        assert(listed(order, a));
        let i = choose |i: int| 0 <= i < order.len() && #[trigger] order[i] == a;
        assert(evaluate(g, order, start, order.len())(order[i]) == x(order[i]));
    }
}

/// Two grammars on the same document differing only in the equations of
/// the instances in `edited`.
pub open spec fn edited_in<V>(g: Grammar<V>, h: Grammar<V>, edited: spec_fn(nat) -> bool) -> bool {
    &&& h.n == g.n && h.reads == g.reads && h.rank == g.rank
    &&& forall |a: nat, x: spec_fn(nat) -> V| !edited(a) ==> #[trigger] (h.equation)(a, x) == (g.equation)(a, x)
}

/// Change propagation is complete (Reps, Teitelbaum & Demers): after an
/// edit, an instance whose value changed was edited or reads an instance
/// whose value changed. A sweep that recomputes the edited instances and,
/// in rank order, the readers of every changed one reaches every change;
/// one that comes out unchanged wakes nothing (early cutoff).
pub proof fn changes_propagate<V>(g: Grammar<V>, h: Grammar<V>, edited: spec_fn(nat) -> bool,
    x: spec_fn(nat) -> V, y: spec_fn(nat) -> V, a: nat)
    requires local(g), edited_in(g, h, edited), attribution(g, x), attribution(h, y), a < g.n, x(a) != y(a),
    ensures edited(a) || exists |b: nat| #[trigger] (g.reads)(a, b) && x(b) != y(b),
{
    if !edited(a) && !(exists |b: nat| #[trigger] (g.reads)(a, b) && x(b) != y(b)) {
        assert forall |b: nat| #[trigger] (g.reads)(a, b) implies x(b) == y(b) by {}
        assert((g.equation)(a, x) == (g.equation)(a, y));
        assert((h.equation)(a, y) == (g.equation)(a, y));
    }
}

// Boundaries (`docs/history/FRAMEWORK.md` §12.2): a region nothing outside it reads
// into keeps its edits to itself. A relayout boundary is such a region, the
// layout attributes of a subtree whose root's size its parent and siblings
// do not read (`proofs/grammar_locality.rs`, `reads_into_subtrees`).

/// No instance outside `region` reads one inside it.
pub open spec fn closed<V>(g: Grammar<V>, region: spec_fn(nat) -> bool) -> bool {
    forall |a: nat, b: nat| a < g.n && !region(a) && #[trigger] (g.reads)(a, b) ==> !region(b)
}

proof fn outside_agree_below<V>(g: Grammar<V>, h: Grammar<V>, edited: spec_fn(nat) -> bool, region: spec_fn(nat) -> bool,
    x: spec_fn(nat) -> V, y: spec_fn(nat) -> V, k: nat)
    requires
        ranked(g), local(g), edited_in(g, h, edited), attribution(g, x), attribution(h, y),
        forall |a: nat| #[trigger] edited(a) ==> region(a),
        closed(g, region),
    ensures forall |a: nat| a < g.n && (g.rank)(a) < k && !region(a) ==> #[trigger] x(a) == y(a),
    decreases k,
{
    if k > 0 {
        outside_agree_below(g, h, edited, region, x, y, (k - 1) as nat);
        assert forall |a: nat| a < g.n && (g.rank)(a) < k && !region(a) implies #[trigger] x(a) == y(a) by {
            assert forall |b: nat| #[trigger] (g.reads)(a, b) implies x(b) == y(b) by {
                assert((g.rank)(b) < (g.rank)(a));
                assert(!region(b));
            }
            assert((g.equation)(a, x) == (g.equation)(a, y));
            assert(!edited(a));
            assert((h.equation)(a, y) == (g.equation)(a, y));
        }
    }
}

/// Edits stay inside a closed region: when every edited instance lies in a
/// region no outside instance reads into, every value outside it is the
/// same after the edit. So a sweep need not look past a relayout boundary,
/// and the boundary's subtree can be laid out alone.
pub proof fn closed_regions_keep_edits<V>(g: Grammar<V>, h: Grammar<V>, edited: spec_fn(nat) -> bool, region: spec_fn(nat) -> bool,
    x: spec_fn(nat) -> V, y: spec_fn(nat) -> V, bound: nat)
    requires
        ranked(g), local(g), bounded(g, bound), edited_in(g, h, edited), attribution(g, x), attribution(h, y),
        forall |a: nat| #[trigger] edited(a) ==> region(a),
        closed(g, region),
    ensures forall |a: nat| a < g.n && !region(a) ==> #[trigger] x(a) == y(a),
{
    outside_agree_below(g, h, edited, region, x, y, bound);
}

// Aggregates (`docs/history/FRAMEWORK.md` §4.2, §5): a parent's read of its children is
// one fold in a monoid. Any bracketing of the fold gives the same value, so
// a sum tree may keep partial folds (§15.2).

/// A monoid: an associative operation with an identity.
#[verifier::reject_recursive_types(M)]
pub struct Monoid<M> {
    pub zero: M,
    pub op: spec_fn(M, M) -> M,
}

pub open spec fn is_monoid<M>(m: Monoid<M>) -> bool {
    &&& forall |a: M| #[trigger] (m.op)(m.zero, a) == a
    &&& forall |a: M| #[trigger] (m.op)(a, m.zero) == a
    &&& forall |a: M, b: M, c: M| #[trigger] (m.op)((m.op)(a, b), c) == (m.op)(a, (m.op)(b, c))
}

/// The left fold of `s`.
pub open spec fn fold<M>(m: Monoid<M>, s: Seq<M>) -> M
    decreases s.len(),
{
    if s.len() == 0 { m.zero } else { (m.op)(fold(m, s.drop_last()), s.last()) }
}

/// The fold of a concatenation is the operation of the folds: a node's
/// summary is its parts' summaries combined, wherever the tree splits.
pub proof fn fold_splits<M>(m: Monoid<M>, s: Seq<M>, t: Seq<M>)
    requires is_monoid(m),
    ensures fold(m, s + t) == (m.op)(fold(m, s), fold(m, t)),
    decreases t.len(),
{
    if t.len() == 0 {
        assert(s + t =~= s);
        assert((m.op)(fold(m, s), m.zero) == fold(m, s));
    } else {
        fold_splits(m, s, t.drop_last());
        assert((s + t).drop_last() =~= s + t.drop_last());
        assert((s + t).last() == t.last());
        assert((m.op)((m.op)(fold(m, s), fold(m, t.drop_last())), t.last())
            == (m.op)(fold(m, s), (m.op)(fold(m, t.drop_last()), t.last())));
    }
}

}
