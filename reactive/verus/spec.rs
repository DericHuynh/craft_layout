//! Verus specifications for `craft_reactive`: prove that code has no cycles.
//!
//! Every cell carries a ghost rank. Inputs have rank 0, a rule created at
//! rank `n` receives a [`Reader`] of rank `n`, and a reader may read only
//! cells of lower rank. Ranks strictly decrease along every dependency edge,
//! so a verified program cannot form a cycle. Ranks are ghost: they are
//! erased from compiled code, and the run-time API is unchanged.
//!
//! Include this file as a module of a Verus crate (`#[path] mod spec;`)
//! linked against `craft_reactive`. The `external_body` functions are the
//! trusted boundary: each forwards to one engine call, and its spec states
//! only ranks.
#![allow(unused)]
#[allow(unused_imports)]
use craft_reactive::Chain;
use vstd::prelude::*;

verus! {

// Mirror the bound used by the incremental sum wrapper. Its contract
// concerns dependency ranks, so it needs no arithmetic specifications.
#[verifier::external_trait_specification]
pub trait ExSummable: core::iter::Sum + for<'a> core::ops::AddAssign<&'a Self>
    + for<'a> core::ops::SubAssign<&'a Self> + Clone + PartialEq
{
    type ExternalTraitSpecificationFor: craft_reactive::Summable;
}

#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExCx<'s, 'env: 's>(craft_reactive::Cx<'s, 'env>);

#[verifier::external_type_specification]
#[verifier::external_body]
#[verifier::reject_recursive_types(T)]
pub struct ExInput<'s, T>(craft_reactive::Input<'s, T>);

#[verifier::external_type_specification]
#[verifier::external_body]
#[verifier::reject_recursive_types(T)]
pub struct ExDerived<'s, T>(craft_reactive::Derived<'s, T>);

#[verifier::external_type_specification]
#[verifier::external_body]
#[verifier::reject_recursive_types(K)]
#[verifier::reject_recursive_types(V)]
pub struct ExKeyed<'s, K, V>(craft_reactive::Keyed<'s, K, V>);

#[verifier::external_type_specification]
#[verifier::external_body]
#[verifier::reject_recursive_types(K)]
#[verifier::reject_recursive_types(V)]
pub struct ExFamily<'s, K, V>(craft_reactive::Family<'s, K, V>);

/// A collection. Like an input, its rank is 0.
#[verifier::reject_recursive_types(K)]
#[verifier::reject_recursive_types(V)]
pub struct Keyed<'s, K, V> {
    pub h: &'s craft_reactive::Keyed<'s, K, V>,
}

impl<'s, K, V> Clone for Keyed<'s, K, V> {
    fn clone(&self) -> (c: Self) ensures c == *self { Keyed { h: self.h } }
}
impl<'s, K, V> Copy for Keyed<'s, K, V> {}

#[verifier::external_type_specification]
#[verifier::external_body]
#[verifier::reject_recursive_types(K)]
#[verifier::reject_recursive_types(V)]
pub struct ExProjection<'s, K, V>(craft_reactive::Projection<'s, K, V>);

/// A projection and its rank, chosen like a derive's.
#[verifier::reject_recursive_types(K)]
#[verifier::reject_recursive_types(V)]
pub struct Projection<'s, K, V> {
    pub h: &'s craft_reactive::Projection<'s, K, V>,
    pub rank: Ghost<nat>,
}

impl<'s, K, V> Clone for Projection<'s, K, V> {
    fn clone(&self) -> (c: Self) ensures c == *self { Projection { h: self.h, rank: self.rank } }
}
impl<'s, K, V> Copy for Projection<'s, K, V> {}

/// A family and the rank of each key's cell.
#[verifier::reject_recursive_types(K)]
#[verifier::reject_recursive_types(V)]
pub struct Family<'s, K, V> {
    pub h: &'s craft_reactive::Family<'s, K, V>,
    pub rank: Ghost<spec_fn(K) -> nat>,
}

impl<'s, K, V> Clone for Family<'s, K, V> {
    fn clone(&self) -> (c: Self) ensures c == *self { Family { h: self.h, rank: self.rank } }
}
impl<'s, K, V> Copy for Family<'s, K, V> {}

/// A writable cell. Its rank is 0.
#[verifier::reject_recursive_types(T)]
pub struct Input<'s, T> {
    pub h: &'s craft_reactive::Input<'s, T>,
}

impl<'s, T> Clone for Input<'s, T> {
    fn clone(&self) -> (c: Self) ensures c == *self { Input { h: self.h } }
}
impl<'s, T> Copy for Input<'s, T> {}

/// A derived cell and its rank.
#[verifier::reject_recursive_types(T)]
pub struct Derived<'s, T> {
    pub h: &'s craft_reactive::Derived<'s, T>,
    pub rank: Ghost<nat>,
}

impl<'s, T> Clone for Derived<'s, T> {
    fn clone(&self) -> (c: Self) ensures c == *self { Derived { h: self.h, rank: self.rank } }
}
impl<'s, T> Copy for Derived<'s, T> {}

/// What a rule of rank `rank` reads through.
pub struct Reader<'a, 's, 'env> {
    pub cx: &'a craft_reactive::Cx<'s, 'env>,
    pub rank: Ghost<nat>,
}

impl<'a, 's, 'env> Reader<'a, 's, 'env> {
    /// Reads an input; any rule may.
    #[verifier::external_body]
    pub fn input<T>(&self, c: Input<'s, T>) -> &'a T
        requires 0 < self.rank@,
    { &self.cx[c.h] }

    /// Reads one key of a collection; any rule may.
    #[verifier::external_body]
    pub fn entry<K: Ord + Clone + 's, V: 's>(&self, c: Keyed<'s, K, V>, key: &K) -> Option<&'a V>
        requires 0 < self.rank@,
    { self.cx.get(c.h, key) }

    /// Reads one key of a projection of lower rank.
    #[verifier::external_body]
    pub fn projected<K: Ord + Clone + 's, V: 's>(&self, c: Projection<'s, K, V>, key: &K) -> Option<&'a V>
        requires c.rank@ < self.rank@,
    { self.cx.get(c.h, key) }

    /// Reads a family's key whose cell has lower rank.
    #[verifier::external_body]
    pub fn at<K: Ord + Clone, V: PartialEq>(&self, f: Family<'s, K, V>, key: &K) -> &'a V
        requires (f.rank@)(*key) < self.rank@,
    { self.cx.at(f.h, key) }

    /// Reads a derived cell of lower rank.
    #[verifier::external_body]
    pub fn get<T>(&self, c: Derived<'s, T>) -> &'a T
        requires c.rank@ < self.rank@,
    { &self.cx[c.h] }
}

/// The setup and event-handler context.
pub struct Cx<'a, 's, 'env> {
    pub cx: &'a mut craft_reactive::Cx<'s, 'env>,
}

impl<'a, 's, 'env> Cx<'a, 's, 'env> {
    #[verifier::external_body]
    pub fn input<T: 's>(&mut self, value: T) -> Input<'s, T> {
        Input { h: self.cx.input(value) }
    }

    /// Creates a derived cell of rank `rank`. Its rule must be callable with
    /// any reader of that rank, so every read it makes is of a lower rank.
    #[verifier::external_body]
    pub fn derive<T: PartialEq + 's, F: Fn(&Reader<'_, 's, 'env>) -> T + 's>(&mut self, rank: Ghost<nat>, rule: F) -> (c: Derived<'s, T>)
        requires
            0 < rank@,
            forall|r: &Reader<'_, 's, 'env>| r.rank@ == rank@ ==> call_requires(rule, (r,)),
        ensures c.rank@ == rank@,
    {
        Derived { h: self.cx.derive(move |cx| rule(&Reader { cx, rank: Ghost::assume_new() })), rank }
    }

    #[verifier::external_body]
    pub fn keyed<K: Ord + Clone + 's, V: 's>(&mut self) -> Keyed<'s, K, V> {
        Keyed { h: self.cx.keyed() }
    }

    #[verifier::external_body]
    pub fn insert<K: Ord + Clone, V>(&mut self, c: Keyed<'s, K, V>, key: K, value: V) -> Option<V> {
        self.cx.insert(c.h, key, value)
    }

    #[verifier::external_body]
    pub fn remove<K: Ord, V>(&mut self, c: Keyed<'s, K, V>, key: &K) -> Option<V> {
        self.cx.remove(c.h, key)
    }

    /// An incremental sum, `c.incremental().map(..).sum(cx)`. `map` reads no
    /// cells, so the sum has rank 1.
    /// (`Summable` is only a bound here; its methods are not specified.)
    #[verifier::external_body]
    pub fn sum<K: Ord + Clone + 's, V: 's, A: craft_reactive::Summable + 's, F: Fn(&K, &V) -> A + 's>(&mut self, c: Keyed<'s, K, V>, map: F) -> (d: Derived<'s, A>)
        requires forall|k: &K, v: &V| call_requires(map, (k, v)),
        ensures d.rank@ == 1,
    {
        Derived { h: c.h.incremental().map(move |_, k, v| map(k, v)).sum(&mut *self.cx), rank: Ghost::assume_new() }
    }

    /// A collection mapped entry by entry, `c.incremental().filter_map(..).collect(cx)`,
    /// of rank `rank`: each entry's map reads like a derive's of that rank.
    #[verifier::external_body]
    pub fn collect<K: Ord + Clone + 's, V: 's, W: Clone + PartialEq + 's, F: Fn(&Reader<'_, 's, 'env>, &K, &V) -> Option<W> + 's>(&mut self, rank: Ghost<nat>, c: Keyed<'s, K, V>, map: F) -> (p: Projection<'s, K, W>)
        requires
            0 < rank@,
            forall|r: &Reader<'_, 's, 'env>, k: &K, v: &V| r.rank@ == rank@ ==> call_requires(map, (r, k, v)),
        ensures p.rank@ == rank@,
    {
        Projection { h: c.h.incremental().filter_map(move |cx, k, v| map(&Reader { cx, rank: Ghost::assume_new() }, k, v)).collect(&mut *self.cx), rank }
    }

    /// A projection of rank `rank`: its rule reads like a derive's.
    #[verifier::external_body]
    pub fn project<K: Ord + Clone + 's, V: PartialEq + 's, F: Fn(&Reader<'_, 's, 'env>) -> Vec<(K, V)> + 's>(&mut self, rank: Ghost<nat>, rule: F) -> (p: Projection<'s, K, V>)
        requires
            0 < rank@,
            forall|r: &Reader<'_, 's, 'env>| r.rank@ == rank@ ==> call_requires(rule, (r,)),
        ensures p.rank@ == rank@,
    {
        Projection { h: self.cx.project(move |cx, out| out.reconcile(rule(&Reader { cx, rank: Ghost::assume_new() }))), rank }
    }

    /// A family whose key `k` has rank `rank(k)`. The rule for `k` receives
    /// a reader of that rank, so it may read other keys only of lower rank:
    /// a recursion over a structure is acyclic when `rank` decreases along it.
    #[verifier::external_body]
    pub fn recursive_family<K: Ord + Clone + 's, V: PartialEq + 's, F: Fn(&Reader<'_, 's, 'env>, Family<'s, K, V>, &K) -> V + 's>(&mut self, rank: Ghost<spec_fn(K) -> nat>, rule: F) -> (f: Family<'s, K, V>)
        requires
            forall|k: K| 0 < #[trigger] (rank@)(k),
            forall|r: &Reader<'_, 's, 'env>, f: Family<'s, K, V>, k: &K| r.rank@ == (rank@)(*k) && f.rank@ == rank@ ==> call_requires(rule, (r, f, k)),
        ensures f.rank@ == rank@,
    {
        Family {
            h: self.cx.recursive_family(move |cx, h, key| rule(&Reader { cx, rank: Ghost::assume_new() }, Family { h, rank: Ghost::assume_new() }, key)),
            rank,
        }
    }

    /// Reads untracked, outside rules: no rank needed.
    #[verifier::external_body]
    pub fn read<T>(&self, c: Derived<'s, T>) -> &T { &self.cx[c.h] }

    #[verifier::external_body]
    pub fn read_input<T>(&self, c: Input<'s, T>) -> &T { &self.cx[c.h] }

    #[verifier::external_body]
    pub fn at<K: Ord + Clone, V: PartialEq>(&self, f: Family<'s, K, V>, key: &K) -> &V { self.cx.at(f.h, key) }

    #[verifier::external_body]
    pub fn set<T: PartialEq>(&mut self, c: Input<'s, T>, value: T) { self.cx.set(c.h, value) }
}

} // verus!
