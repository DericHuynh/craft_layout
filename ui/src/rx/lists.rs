//! Lists of rows over an app's data: a collection (`cx.keyed()`), shown
//! whole or through a [`Selection`] (`cx.filter`, `cx.sort_by`,
//! `cx.select`, each over a collection or another selection, and
//! `cx.first`), a row per entry ([`for_each_in`](super::for_each_in)).
//!
//! Queries compose: `let open = cx.filter(issues, |_, i| i.open);` then
//! `cx.sort_by(open, |_, i| i.prio)` is the open issues by priority. A filter
//! keeps its source's order (over a whole collection, its keys' order); a
//! sort orders by its own key first and its source's order after (a
//! stable sort). However built, a selection is one pick per entry, kept
//! per changed entry.
//!
//! A row's item is the entry itself: `cx[item]` reads it, tracking that key
//! only, and in a handler `cx[item].done = true` writes the collection,
//! through a filter or an order too. An edit re-runs only what reads that
//! entry; an entry coming into view or leaving adds or drops its row. For a
//! list computed from other values (a range, a search result), use
//! [`for_each`](super::for_each), whose rows get a copy of their item.
//!
//! ```ignore
//! let tasks = cx.keyed::<u32, Task>();
//! let open = cx.select(tasks, |_, t| (!t.done).then_some(t.rank));
//! column().child(for_each_in(open).row(|EntryRow { cx, item, .. }| {
//!     row()
//!         .child(text(move |cx| cx[item].title.clone()))
//!         .child(Button::new("Done").on_click(move |cx| cx[item].done = true))
//!         .into()
//! }))
//! ```

#[allow(unused_imports)]
use super::*;
use craft_planes::host::Ranked;

/// A row's item in a collection: the entry itself (the engine's
/// [`Entry`](craft_planes::Entry)). `cx[entry]` reads it (tracking that
/// key only); in a handler, `cx[entry].done = true` writes it, even when the
/// row shows it through a filter or an order ([`Selection`]).
pub type Entry<'b, K, V> = craft_planes::Entry<K, V, Brand<'b>, ()>;

/// A row of a collection: its scope and its entry.
pub struct EntryRow<'a, 'c, 'b, K, V> {
    /// The row's scope, for building its view.
    pub cx: &'a mut Sub<'c, 'b>,
    /// The row's entry.
    pub item: &'c Entry<'b, K, V>,
    /// Where the row stands among those shown, from 0 ([`Row::index`]).
    pub index: super::regions::RowIndex<'c>,
    /// Its coming and going, when the list animates rows ([`Row::presence`]).
    pub presence: Presence<'c>,
}

/// Which entries of a collection to show, in what order ([`Ui::filter`],
/// [`Ui::sort_by`], [`Ui::select`]): those an entry's pick gives a rank
/// (`S`), by rank, ties in key order. It follows the collection per key: an
/// edit that does not change whether an entry is kept, or where it sorts,
/// changes nothing here. Use [`contains_key`](Self::contains_key) for visibility
/// or [`get`](Self::get) for the visible entry. A filter of a collection ranks all alike
/// (`S = ()`).
pub struct Selection<'b, K: 'static, V: 'static, S: 'static = ()> {
    source: Keyed<'b, K, V>,
    /// Each kept entry's rank, as the engine keeps it per entry: what a
    /// query over this one reads (not the pick again).
    ranks: Projection<'b, K, S>,
    /// Each kept entry, its rank aside: a query's work per entry (`map`,
    /// `sum`) follows whether the entry is kept, not its rank (a sort
    /// choice).
    kept: Projection<'b, K, ()>,
    /// The kept keys in order, caught up per changed entry.
    order: RefCell<Tally<K, S, Ranked<(S, K)>>>,
    /// Where keys went out and came in, as the order caught up.
    log: RefCell<Log<Splice<K>>>,
}

impl<'b, K: Ord + Clone + 'static, V: 'static, S: Ord + Clone + 'static> Selection<'b, K, V, S> {
    /// Its order, caught up with the entries whose rank changed.
    fn sorted<'c, R>(&self, cx: &Ctx<'c>, read: impl FnOnce(&Ranked<(S, K)>) -> R) -> R where 'b: 'c {
        self.catch_up(cx, false);
        read(&self.order.borrow().state)
    }
    /// Its order caught up; with `defer`, a change to many entries only
    /// marks it to build again when next read whole.
    fn catch_up<'c>(&self, cx: &Ctx<'c>, defer: bool) where 'b: 'c {
        let mut order = self.order.borrow_mut();
        let mut log = self.log.borrow_mut();
        let from = order.since;
        log.begin(from);
        let per_key = order.catch_up_or(cx, self.ranks, |sorted, key, old, new| {
            log.extend(place(sorted, key, old, new));
        }, Some(|last: &BTreeMap<K, S>| last.iter().map(|(k, s)| (s.clone(), k.clone())).collect::<Ranked<_>>()), defer);
        let len = order.state.len();
        log.end(order.since, per_key, len);
    }
    /// Whether its order is its keys' (a rank with one value: a type of
    /// no size has one value, and so every rank is equal).
    fn by_key() -> bool { core::mem::size_of::<S>() == 0 }
    /// Its keys, in its order (following what it reads, in a rule).
    pub fn keys<'c>(&self, cx: &Ctx<'c>) -> Vec<K> where 'b: 'c {
        if Self::by_key() {
            // In key order: read from its entries, no order kept.
            self.catch_up(cx, true);
            return cx.keys_in_order(self.ranks);
        }
        self.sorted(cx, |s| s.iter().map(|(_, k)| k.clone()).collect())
    }
    /// Whether this key is in the selection. A rule tracks only this key's
    /// membership, including when it is currently absent. Moving the entry
    /// in the sort order leaves a membership-only reader alone.
    pub fn contains_key<'c>(&self, cx: &Ctx<'c>, key: &K) -> bool where 'b: 'c {
        cx.get(self.kept, key).is_some()
    }
    /// Borrow the source value if this selection includes it. A rule follows
    /// the value only while it is visible. Neither lookup builds a key list
    /// or repeats the predicate for a selection that's already up to date.
    ///
    /// `let details = cx.derive(move |cx| shown.get(cx, &cx[selected]?).cloned());`
    pub fn get<'a, 'c>(&self, cx: &'a Ctx<'c>, key: &K) -> Option<&'a V> where 'b: 'c {
        if self.contains_key(cx, key) { cx.get(self.source, key) } else { None }
    }
    /// How many entries it keeps.
    pub fn len<'c>(&self, cx: &Ctx<'c>) -> usize where 'b: 'c { self.sorted(cx, |s| s.len()) }
    /// Whether it keeps none.
    pub fn is_empty<'c>(&self, cx: &Ctx<'c>) -> bool where 'b: 'c { self.len(cx) == 0 }
    /// Each kept entry's rank, per entry: what an outline follows
    /// (`collection::Outline::follow_selection`).
    pub(crate) fn ranks(&self) -> Projection<'b, K, S> { self.ranks }
    /// `n` of its keys from the `start`th, in order.
    pub fn range<'c>(&self, cx: &Ctx<'c>, start: usize, n: usize) -> Vec<K> where 'b: 'c { self.sorted(cx, |s| s.iter_from(start).take(n).map(|(_, k)| k.clone()).collect()) }
}

/// Some entries of a selection by place ([`Ui::window`], [`Ui::first`]):
/// a page of it. Shown, not queried further (which entries are in it
/// depends on the others).
pub struct Slice<'b, K, V> {
    source: Keyed<'b, K, V>,
    keys: Box<dyn Fn(&Ctx<'b>) -> Vec<K> + 'b>,
}

impl<'b, K, V> Slice<'b, K, V> {
    /// Its keys, in order.
    pub fn keys<'c>(&self, cx: &Ctx<'c>) -> Vec<K> where 'b: 'c {
        // SAFETY: reading only, through the handles of `'b` the closure
        // holds, which scope `'c` (inside `'b`) reads already.
        (self.keys)(unsafe { &*(cx as *const Ctx<'c> as *const Ctx<'b>) })
    }
}

/// A change to one entry in `WHOLE` or more builds a tally's state anew
/// ([`Tally::catch_up_or`]).
const WHOLE: usize = 8;

/// Per-entry contributions to a whole (a sorted order, a count, a sum,
/// groups), caught up per changed entry: each changed key's old and new
/// contribution, applied to `state`.
struct Tally<K, C, St> {
    since: u64,
    last: BTreeMap<K, C>,
    state: St,
    /// `last` and `state` behind: built whole when next read.
    stale: bool,
}

impl<K: Ord + Clone + 'static, C: Clone + 'static, St: Default> Tally<K, C, St> {
    fn new() -> Self { Tally { since: 0, last: BTreeMap::new(), state: St::default(), stale: false } }
    fn catch_up<'b, 'c>(&mut self, cx: &Ctx<'c>, contributions: Projection<'b, K, C>, apply: impl FnMut(&mut St, &K, Option<&C>, Option<&C>)) where 'b: 'c {
        self.catch_up_or(cx, contributions, apply, None::<fn(&BTreeMap<K, C>) -> St>, false);
    }

    /// As `catch_up`; with `whole`, a change to many entries (one in
    /// `WHOLE` or more) builds the state from every contribution at once
    /// instead of applying each, or with `defer` leaves it stale, to build
    /// when next caught up without.
    /// Whether it was caught up per changed entry (`apply` for each, in
    /// turn), not built whole or left stale.
    fn catch_up_or<'b, 'c>(&mut self, cx: &Ctx<'c>, contributions: Projection<'b, K, C>, mut apply: impl FnMut(&mut St, &K, Option<&C>, Option<&C>), whole: Option<impl FnOnce(&BTreeMap<K, C>) -> St>, defer: bool) -> bool where 'b: 'c {
        let (changed, now) = cx.changed_since(contributions, self.since);
        self.since = now;
        let changed = match (changed, whole) {
            (changed, Some(whole)) if self.stale || changed.as_ref().is_some_and(|keys| keys.len() * WHOLE >= self.last.len().max(1)) => {
                if defer { self.stale = true; return false; }
                self.stale = false;
                self.last = cx.iter(contributions).map(|(k, c)| (k.clone(), c.clone())).collect();
                self.state = whole(&self.last);
                return false;
            }
            (changed, _) => changed,
        };
        match changed {
            Some(keys) => {
                for key in keys {
                    let old = self.last.remove(&key);
                    let new = cx.get(contributions, &key).cloned();
                    apply(&mut self.state, &key, old.as_ref(), new.as_ref());
                    if let Some(new) = new { self.last.insert(key, new); }
                }
                true
            }
            None => {
                self.state = St::default();
                self.last = cx.iter(contributions).map(|(k, c)| (k.clone(), c.clone())).collect();
                for (k, c) in &self.last { apply(&mut self.state, k, None, Some(c)); }
                false
            }
        }
    }
}

/// A change to a list's order by place, as a windowed list replays it on
/// its rows' heights (craft_planes' shared shape).
#[doc(hidden)]
pub use craft_planes::host::Splice;

/// `key`'s entry in `sorted` moved from rank `old` to rank `new` (either
/// none): the splices that does.
fn place<S: Ord + Clone, K: Ord + Clone>(sorted: &mut Ranked<(S, K)>, key: &K, old: Option<&S>, new: Option<&S>) -> impl Iterator<Item = Splice<K>> {
    let out = old.and_then(|old| {
        let item = (old.clone(), key.clone());
        let i = sorted.rank_of(&item)?;
        sorted.remove(&item);
        Some(Splice::Out(i))
    });
    let put = new.map(|new| {
        let item = (new.clone(), key.clone());
        let i = sorted.rank_before(&item);
        sorted.insert(item);
        Splice::In(i, key.clone())
    });
    out.into_iter().chain(put)
}

/// The splices of an order's last catch-ups (craft_planes' `SpliceLog`).
type Log<T> = craft_planes::host::SpliceLog<T>;

/// A collection's entries in groups ([`Ui::group_by`]): each group's
/// entries in the source's order, the groups in their own. A group is
/// shown like a selection (`for_each_in(groups.group(g))`).
pub struct Groups<'b, K: 'static, V: 'static, G: 'static, R: 'static> {
    source: Keyed<'b, K, V>,
    of: Projection<'b, K, (G, R)>,
    tally: RefCell<Tally<K, (G, R), BTreeMap<G, Ranked<(R, K)>>>>,
    /// Where keys went out of a group and came in, as the groups caught up.
    log: RefCell<Log<(G, Splice<K>)>>,
}

impl<'b, K: Ord + Clone + 'static, V: 'static, G: Ord + Clone + 'static, R: Ord + Clone + 'static> Groups<'b, K, V, G, R> {
    fn read<T>(&self, cx: &Ctx<'b>, read: impl FnOnce(&BTreeMap<G, Ranked<(R, K)>>) -> T) -> T {
        let mut tally = self.tally.borrow_mut();
        let mut log = self.log.borrow_mut();
        log.begin(tally.since);
        let per_key = tally.catch_up_or(cx, self.of, |groups, key, old, new| {
            if let Some((g, r)) = old && let Some(set) = groups.get_mut(g) {
                log.extend(place(set, key, Some(r), None).map(|op| (g.clone(), op)));
                if set.is_empty() { groups.remove(g); }
            }
            if let Some((g, r)) = new {
                log.extend(place(groups.entry(g.clone()).or_default(), key, None, Some(r)).map(|op| (g.clone(), op)));
            }
        }, None::<fn(&BTreeMap<K, (G, R)>) -> BTreeMap<G, Ranked<(R, K)>>>, false);
        let len = tally.last.len();
        log.end(tally.since, per_key, len);
        read(&tally.state)
    }
    #[doc(hidden)]
    /// The groups with an entry, in order.
    pub fn groups(&self, cx: &Ctx<'b>) -> Vec<G> { self.read(cx, |g| g.keys().cloned().collect()) }
    /// The keys in `group`, in the source's order.
    pub fn keys_in(&self, cx: &Ctx<'b>, group: &G) -> Vec<K> { self.read(cx, |g| g.get(group).map(|s| s.iter().map(|(_, k)| k.clone()).collect()).unwrap_or_default()) }
    /// How many entries `group` has.
    pub fn len_in(&self, cx: &Ctx<'b>, group: &G) -> usize { self.read(cx, |g| g.get(group).map_or(0, |s| s.len())) }
    /// Each kept entry's group and rank, per entry: what an outline
    /// follows (`collection::Outline::follow`).
    pub(crate) fn placed(&self) -> Projection<'b, K, (G, R)> { self.of }
    /// One group, to show ([`for_each_in`](super::for_each_in), [`Table`](super::components::Table)).
    pub fn group(&'b self, group: G) -> Group<'b, K, V, G, R> { Group { groups: self, group } }
}

/// One group of a [`Groups`], shown like a selection.
pub struct Group<'b, K: 'static, V: 'static, G: 'static, R: 'static> {
    groups: &'b Groups<'b, K, V, G, R>,
    group: G,
}

/// What a query starts from: a collection or a selection of one
/// ([`Ui::filter`], [`Ui::sort_by`], [`Ui::select`], [`Ui::count`], ..).
pub trait Query<'b>: Copy + 'b {
    /// The collection's key type.
    type Key: Ord + Clone + 'static;
    /// The collection's value type.
    type Value: 'static;
    /// An entry's rank here (`()` for a whole collection).
    type Rank: Ord + Clone + 'static;
    /// A new rank `S` put before this one: a sort over this source.
    type Then<S: Ord + Clone + 'static>: Ord + Clone + 'static;
    #[doc(hidden)]
    fn collection(self) -> Keyed<'b, Self::Key, Self::Value>;
    #[doc(hidden)]
    fn rank(self, cx: &Ctx<'b>, key: &Self::Key) -> Option<Self::Rank>;
    /// Whether the entry is kept, followed apart from its rank.
    #[doc(hidden)]
    fn kept(self, cx: &Ctx<'b>, key: &Self::Key) -> bool;
    /// The entry's rank with `first` put before it; `first` runs only for
    /// a kept entry.
    #[doc(hidden)]
    fn then<S: Ord + Clone + 'static>(self, cx: &Ctx<'b>, key: &Self::Key, first: impl FnOnce() -> Option<S>) -> Option<Self::Then<S>>;
    #[doc(hidden)]
    fn len(self, cx: &Ctx<'b>) -> usize;
}

impl<'s: 'b, 'b, K: Ord + Clone + 'static, V: 'static> Query<'b> for Keyed<'s, K, V> {
    type Key = K;
    type Value = V;
    type Rank = ();
    type Then<S: Ord + Clone + 'static> = S;
    fn collection(self) -> Keyed<'b, K, V> { self.within() }
    fn rank(self, _: &Ctx<'b>, _: &K) -> Option<()> { Some(()) }
    fn kept(self, _: &Ctx<'b>, _: &K) -> bool { true }
    fn then<S: Ord + Clone + 'static>(self, _: &Ctx<'b>, _: &K, first: impl FnOnce() -> Option<S>) -> Option<S> { first() }
    fn len(self, cx: &Ctx<'b>) -> usize { cx.len(self.within()) }
}

impl<'s: 'b, 'b, K: Ord + Clone + 'static, V: 'static, R: Ord + Clone + 'static> Query<'b> for &'s Selection<'s, K, V, R> {
    type Key = K;
    type Value = V;
    type Rank = R;
    type Then<S: Ord + Clone + 'static> = (S, R);
    fn collection(self) -> Keyed<'b, K, V> { self.source.within() }
    fn rank(self, cx: &Ctx<'b>, key: &K) -> Option<R> { cx.get(self.ranks, key).cloned() }
    fn kept(self, cx: &Ctx<'b>, key: &K) -> bool { self.contains_key(cx, key) }
    fn then<S: Ord + Clone + 'static>(self, cx: &Ctx<'b>, key: &K, first: impl FnOnce() -> Option<S>) -> Option<(S, R)> {
        let rest = cx.get(self.ranks, key)?.clone();
        first().map(|first| (first, rest))
    }
    fn len(self, cx: &Ctx<'b>) -> usize { Selection::len(self, cx) }
}

/// What [`for_each_in`](super::for_each_in) shows: a whole collection, in the order its
/// entries were added, or a [`Selection`] of it.
pub trait Shown<'b, K, V> {
    #[doc(hidden)]
    fn source(&self) -> Keyed<'b, K, V>;
    #[doc(hidden)]
    fn keys(&self, cx: &Ctx<'b>) -> Vec<K>;
    /// Its order kept per changed key, when it keeps one: a region then
    /// reads the keys that changed, not the whole list (docs/history/FAMILIES_UI.md
    /// §4.2).
    #[doc(hidden)]
    fn order(&self) -> Option<Box<dyn Order<'b, K> + 'b>> { None }
}

/// What a delta region reads of a list kept per changed key: which keys
/// changed since a count, and where a key now stands. craft_planes'
/// [`Order`](craft_planes::host::Order) in this view's context: implement that
/// one (for `Brand<'b>`); every implementation is one of these.
#[doc(hidden)]
pub trait Order<'b, K>: craft_planes::host::Order<K, Brand<'b>> {}
impl<'b, K, T: craft_planes::host::Order<K, Brand<'b>> + ?Sized> Order<'b, K> for T {}

impl<'s: 'b, 'b, K: Ord + Clone + 'static, V: 'static, S: Ord + Clone + 'static> craft_planes::host::Order<K, Brand<'b>> for &'s Selection<'s, K, V, S> {
    fn stamp(&self, cx: &Ctx<'b>) -> u64 { cx.changed_since(self.ranks, u64::MAX).1 }
    fn changed(&self, cx: &Ctx<'b>, since: u64) -> (Option<Vec<K>>, u64) {
        self.catch_up(cx, true);
        cx.changed_since(self.ranks, since)
    }
    fn next(&self, cx: &Ctx<'b>, key: &K) -> Option<Option<K>> {
        let i = craft_planes::host::Order::place(self, cx, key)?;
        Some(self.sorted(cx, |s| s.nth(i + 1).map(|(_, k)| k.clone())))
    }
    fn keys(&self, cx: &Ctx<'b>) -> Vec<K> { Selection::keys(self, cx) }
    fn is_empty(&self, cx: &Ctx<'b>) -> bool { Selection::is_empty(self, cx) }
    fn sort(&self, cx: &Ctx<'b>, keys: &mut Vec<K>) {
        keys.sort_by_cached_key(|k| (cx.get(self.ranks, k).cloned(), k.clone()));
    }
    fn source_stamp(&self, cx: &Ctx<'b>) -> u64 { cx.changed_since(self.source, u64::MAX).1 }
    fn source_changed(&self, cx: &Ctx<'b>, since: u64) -> (Option<Vec<K>>, u64) { cx.changed_since(self.source, since) }
    fn in_source(&self, cx: &Ctx<'b>, key: &K) -> bool { cx.get(self.source, key).is_some() }
    fn len(&self, cx: &Ctx<'b>) -> usize { Selection::len(self, cx) }
    fn keys_at(&self, cx: &Ctx<'b>, a: usize, b: usize) -> Vec<K> { self.range(cx, a, b.saturating_sub(a)) }
    fn place(&self, cx: &Ctx<'b>, key: &K) -> Option<usize> {
        let rank = cx.get(self.ranks, key)?.clone();
        self.sorted(cx, |s| s.rank_of(&(rank, key.clone())))
    }
    fn splices(&self, cx: &Ctx<'b>, since: u64) -> (Option<Vec<Splice<K>>>, u64) {
        self.catch_up(cx, false);
        let log = self.log.borrow();
        (log.since(since), log.to())
    }
}

impl<'b, K: Ord + Clone + 'static, V: 'static, G: Ord + Clone + 'static, R: Ord + Clone + 'static> craft_planes::host::Order<K, Brand<'b>> for Group<'b, K, V, G, R> {
    fn stamp(&self, cx: &Ctx<'b>) -> u64 { cx.changed_since(self.groups.of, u64::MAX).1 }
    fn changed(&self, cx: &Ctx<'b>, since: u64) -> (Option<Vec<K>>, u64) {
        self.groups.read(cx, |_| ());
        cx.changed_since(self.groups.of, since)
    }
    fn next(&self, cx: &Ctx<'b>, key: &K) -> Option<Option<K>> {
        let (group, rank) = cx.get(self.groups.of, key)?.clone();
        if group != self.group { return None; }
        Some(self.groups.read(cx, |g| g.get(&group).and_then(|s| s.nth(s.rank_of(&(rank, key.clone()))? + 1).map(|(_, k)| k.clone()))))
    }
    fn keys(&self, cx: &Ctx<'b>) -> Vec<K> { self.groups.keys_in(cx, &self.group) }
    fn is_empty(&self, cx: &Ctx<'b>) -> bool { self.groups.len_in(cx, &self.group) == 0 }
    fn sort(&self, cx: &Ctx<'b>, keys: &mut Vec<K>) {
        keys.sort_by_cached_key(|k| (cx.get(self.groups.of, k).map(|(_, r)| r.clone()), k.clone()));
    }
    fn source_stamp(&self, cx: &Ctx<'b>) -> u64 { cx.changed_since(self.groups.source, u64::MAX).1 }
    fn source_changed(&self, cx: &Ctx<'b>, since: u64) -> (Option<Vec<K>>, u64) { cx.changed_since(self.groups.source, since) }
    fn in_source(&self, cx: &Ctx<'b>, key: &K) -> bool { cx.get(self.groups.source, key).is_some() }
    fn len(&self, cx: &Ctx<'b>) -> usize { self.groups.len_in(cx, &self.group) }
    fn keys_at(&self, cx: &Ctx<'b>, a: usize, b: usize) -> Vec<K> {
        self.groups.read(cx, |g| g.get(&self.group).map(|s| s.iter_from(a).take(b.saturating_sub(a)).map(|(_, k)| k.clone()).collect()).unwrap_or_default())
    }
    fn place(&self, cx: &Ctx<'b>, key: &K) -> Option<usize> {
        let (group, rank) = cx.get(self.groups.of, key)?.clone();
        if group != self.group { return None; }
        self.groups.read(cx, |g| g.get(&group)?.rank_of(&(rank, key.clone())))
    }
    fn splices(&self, cx: &Ctx<'b>, since: u64) -> (Option<Vec<Splice<K>>>, u64) {
        self.groups.read(cx, |_| ());
        let log = self.groups.log.borrow();
        (log.since(since).map(|ops| ops.into_iter().filter(|(g, _)| *g == self.group).map(|(_, op)| op).collect()), log.to())
    }
}

impl<'s: 'b, 'b, K: Ord + Clone + 'static, V: 'static> Shown<'b, K, V> for Keyed<'s, K, V> {
    fn source(&self) -> Keyed<'b, K, V> { self.within() }
    fn keys(&self, cx: &Ctx<'b>) -> Vec<K> { cx.keys(self.within()).cloned().collect() }
}

impl<'s: 'b, 'b, K: Ord + Clone + 'static, V: 'static, S: Ord + Clone + 'static> Shown<'b, K, V> for &'s Selection<'s, K, V, S> {
    fn source(&self) -> Keyed<'b, K, V> { self.source.within() }
    fn keys(&self, cx: &Ctx<'b>) -> Vec<K> { Selection::keys(self, cx) }
    fn order(&self) -> Option<Box<dyn Order<'b, K> + 'b>> { Some(Box::new(*self)) }
}

impl<'s: 'b, 'b, K, V> Shown<'b, K, V> for &'s Slice<'s, K, V> {
    fn source(&self) -> Keyed<'b, K, V> { self.source.within() }
    fn keys(&self, cx: &Ctx<'b>) -> Vec<K> { Slice::keys(self, cx) }
}

impl<'b, K: Ord + Clone + 'static, V: 'static, G: Ord + Clone + 'static, R: Ord + Clone + 'static> Shown<'b, K, V> for Group<'b, K, V, G, R> {
    fn source(&self) -> Keyed<'b, K, V> { self.groups.source }
    fn keys(&self, cx: &Ctx<'b>) -> Vec<K> { self.groups.keys_in(cx, &self.group) }
    fn order(&self) -> Option<Box<dyn Order<'b, K> + 'b>> { Some(Box::new(Group { groups: self.groups, group: self.group.clone() })) }
}

/// A collection or a selection's values, in its order, as a rule a chart
/// (or anything taking rows) reads: `Chart::bar(rows(open), ..)`. It
/// reads each shown key, so the chart follows the entries shown.
pub fn rows<'b, K: Ord + Clone + 'static, V: Clone + 'static>(shown: impl Shown<'b, K, V> + 'b) -> impl Fn(&Ctx<'b>) -> Vec<V> + 'b {
    move |cx| {
        let source = shown.source();
        shown.keys(cx).iter().filter_map(|key| cx.get(source, key).cloned()).collect()
    }
}

impl<'b> Ui<'b> {
    /// A collection this scope owns: a cell per key ([`for_each_in`]).
    pub fn keyed<K: Ord + Clone + 'b, V: 'b>(&mut self) -> Keyed<'b, K, V> { self.0.keyed() }
    /// The entries of `source` (a collection or a selection) that `keep`
    /// keeps, in `source`'s order. `keep` gets the context too, so it can
    /// follow cells (a search box, a filter select):
    /// `cx.filter(tasks, move |cx, t| t.title.contains(&cx[query]))`.
    pub fn filter<Q: Query<'b>>(&mut self, source: Q, keep: impl Fn(&Ctx<'b>, &Q::Value) -> bool + 'b) -> &'b Selection<'b, Q::Key, Q::Value, Q::Rank> {
        self.ranked(source.collection(), move |cx, k, v| { let rank = source.rank(cx, k)?; keep(cx, v).then_some(rank) })
    }
    /// [`filter`](Self::filter) by a query that usually narrows, as a
    /// search box's text does while it is typed: `query` reads the cells
    /// the query is made of, `keep` tests an entry against it, and
    /// `narrows(old, new)` says that every entry `new` keeps, `old` kept
    /// too (for a text search, `new` contains `old`). While the query
    /// only narrows, an entry already left out is not tested again: a
    /// keystroke re-tests the entries still kept, not every entry. A
    /// query that does not narrow (a character deleted) tests every entry
    /// once more. `narrows` must be transitive, and true only when it
    /// holds: the result is then always `filter`'s.
    /// While a quarter of the entries or more are still kept, a change
    /// runs the whole filter again all the same (it costs less than
    /// noting each), so the saving starts once the query is selective.
    /// `cx.filter_narrowing(files, move |cx| cx[search].to_lowercase(),
    /// |old, new| new.contains(old.as_str()), |q, f| f.name.to_lowercase().contains(q.as_str()))`
    pub fn filter_narrowing<Q: Query<'b>, T: Clone + PartialEq + 'b>(&mut self, source: Q, query: impl Fn(&Ctx<'b>) -> T + 'b, narrows: impl Fn(&T, &T) -> bool + 'b, keep: impl Fn(&T, &Q::Value) -> bool + 'b) -> &'b Selection<'b, Q::Key, Q::Value, Q::Rank> {
        let query = self.derive(query);
        // How many times the query has widened: the entries left out read
        // this, not the query, and so are tested again only when it moves.
        // Read before the query by every entry, so its last query is never
        // older than the one an entry was left out under.
        let last: RefCell<Option<(T, u64)>> = RefCell::new(None);
        let widened = self.derive(move |cx| {
            let now = cx[query].clone();
            let mut last = last.borrow_mut();
            let epoch = match &*last { Some((old, n)) if narrows(old, &now) => *n, Some((_, n)) => n + 1, None => 0 };
            *last = Some((now, epoch));
            epoch
        });
        self.ranked(source.collection(), move |cx, k, v| {
            let rank = source.rank(cx, k)?;
            let _ = cx[widened];
            if !keep(cx.untracked(query), v) { return None; }
            // Kept: a narrower query may leave it out, so follow every change.
            let _ = &cx[query];
            Some(rank)
        })
    }
    /// The entries `keep` keeps and those it does not, each in `source`'s
    /// order: `let (open, closed) = cx.partition(issues, |_, i| i.open);`.
    pub fn partition<Q: Query<'b>>(&mut self, source: Q, keep: impl Fn(&Ctx<'b>, &Q::Value) -> bool + 'b) -> (&'b Selection<'b, Q::Key, Q::Value, Q::Rank>, &'b Selection<'b, Q::Key, Q::Value, Q::Rank>) {
        let keep: &'b dyn Fn(&Ctx<'b>, &Q::Value) -> bool = self.alloc(keep);
        (self.filter(source, move |cx, v| keep(cx, v)), self.filter(source, move |cx, v| !keep(cx, v)))
    }
    /// Every entry of `source`, ordered by `by` (which may follow cells: a
    /// sort choice), ties in `source`'s order.
    pub fn sort_by<Q: Query<'b>, S: Ord + Clone + 'static>(&mut self, source: Q, by: impl Fn(&Ctx<'b>, &Q::Value) -> S + 'b) -> &'b Selection<'b, Q::Key, Q::Value, Q::Then<S>> {
        self.ranked(source.collection(), move |cx, k, v| source.then(cx, k, || Some(by(cx, v))))
    }
    /// The entries of `source` that `pick` gives a sort key, ordered by it,
    /// ties in `source`'s order: a filter and an order in one
    /// (`|_, t| (!t.done).then_some(t.rank)`). An entry's pick re-runs when
    /// the entry changes or a cell the pick read changes; an edit that
    /// keeps its pick changes nothing here.
    pub fn select<Q: Query<'b>, S: Ord + Clone + 'static>(&mut self, source: Q, pick: impl Fn(&Ctx<'b>, &Q::Value) -> Option<S> + 'b) -> &'b Selection<'b, Q::Key, Q::Value, Q::Then<S>> {
        self.ranked(source.collection(), move |cx, k, v| source.then(cx, k, || pick(cx, v)))
    }
    /// `n` entries of `selection` from the one `start` gives (a page:
    /// `cx.window(sorted, move |cx| cx[page] * 20, 20)`), in its order.
    pub fn window<K: Ord + Clone + 'static, V: 'static, S: Ord + Clone + 'static>(&mut self, selection: &'b Selection<'b, K, V, S>, start: impl Fn(&Ctx<'b>) -> usize + 'b, n: usize) -> &'b Slice<'b, K, V> {
        let start = rule(start);
        self.alloc(Slice { source: selection.source, keys: Box::new(move |cx| selection.range(cx, start(cx), n)) })
    }
    /// The first `n` entries of `selection`, in its order (the 8 most
    /// recent: `cx.first(by_recency, 8)`).
    pub fn first<K: Ord + Clone + 'static, V: 'static, S: Ord + Clone + 'static>(&mut self, selection: &'b Selection<'b, K, V, S>, n: usize) -> &'b Slice<'b, K, V> {
        self.window(selection, |_| 0, n)
    }
    /// How many entries `source` keeps, kept per changed entry (not
    /// counted again on each change).
    pub fn count<Q: Query<'b>>(&mut self, source: Q) -> Derived<'b, usize> {
        self.derive(move |cx| source.len(cx))
    }
    /// The sum of `of` over the entries `source` keeps, kept per changed
    /// entry: each change takes out the entry's old part and adds its new.
    pub fn sum<Q: Query<'b>, T: Copy + Default + PartialEq + core::ops::AddAssign + core::ops::SubAssign + 'static>(&mut self, source: Q, of: impl Fn(&Ctx<'b>, &Q::Value) -> T + 'b) -> Derived<'b, T> {
        let made = Made::here();
        let parts = source.collection().incremental_iter().filter_map(move |cx, k, v| source.kept(cx, k).then(|| made.run(cx, || of(cx, v)))).collect(&mut self.0);
        let tally = RefCell::new(Tally::<Q::Key, T, T>::new());
        self.derive(move |cx| {
            let mut tally = tally.borrow_mut();
            tally.catch_up(cx, parts, |total, _, old, new| {
                if let Some(old) = old { *total -= *old; }
                if let Some(new) = new { *total += *new; }
            });
            tally.state
        })
    }
    /// The values `of` gives the entries `source` keeps, each once, in
    /// order: the labels in use, the authors of open issues.
    pub fn distinct<Q: Query<'b>, D: Ord + Clone + 'static>(&mut self, source: Q, of: impl Fn(&Ctx<'b>, &Q::Value) -> D + 'b) -> Derived<'b, Vec<D>> {
        let made = Made::here();
        let parts = source.collection().incremental_iter().filter_map(move |cx, k, v| source.kept(cx, k).then(|| made.run(cx, || of(cx, v)))).collect(&mut self.0);
        let tally = RefCell::new(Tally::<Q::Key, D, BTreeMap<D, usize>>::new());
        self.derive(move |cx| {
            let mut tally = tally.borrow_mut();
            tally.catch_up(cx, parts, |counts, _, old, new| {
                if let Some(old) = old && let Some(n) = counts.get_mut(old) { *n -= 1; if *n == 0 { counts.remove(old); } }
                if let Some(new) = new { *counts.entry(new.clone()).or_default() += 1; }
            });
            tally.state.keys().cloned().collect::<Vec<_>>()
        })
    }
    /// The entries `source` keeps, in groups by what `by` gives them (a
    /// board's columns by status), each group in `source`'s order.
    pub fn group_by<Q: Query<'b>, G: Ord + Clone + 'static>(&mut self, source: Q, by: impl Fn(&Ctx<'b>, &Q::Value) -> G + 'b) -> &'b Groups<'b, Q::Key, Q::Value, G, Q::Rank> {
        let made = Made::here();
        let of = source.collection().incremental_iter().filter_map(move |cx, k, v| source.rank(cx, k).map(|r| (made.run(cx, || by(cx, v)), r))).collect(&mut self.0);
        self.alloc(Groups { source: source.collection(), of, tally: RefCell::new(Tally::new()), log: RefCell::new(Log::new()) })
    }
    /// What `f` makes of each entry `source` keeps, per key, made again
    /// only for an entry that changed (or whose cells `f` read did):
    /// `cx.get(made, &key)`, `cx.iter(made)`.
    pub fn map<Q: Query<'b>, W: Clone + PartialEq + 'static>(&mut self, source: Q, f: impl Fn(&Ctx<'b>, &Q::Value) -> W + 'b) -> Projection<'b, Q::Key, W> {
        let made = Made::here();
        source.collection().incremental_iter().filter_map(move |cx, k, v| source.kept(cx, k).then(|| made.run(cx, || f(cx, v)))).collect(&mut self.0)
    }
    /// Each entry `source` keeps with the entry of `other` that `key_of`
    /// names (an issue's assignee), per key: it follows that one entry of
    /// `other` alone. An entry whose key `other` lacks is left out.
    pub fn join<Q: Query<'b>, K2: Ord + Clone + 'static, W: Clone + PartialEq + 'static>(&mut self, source: Q, other: Keyed<'b, K2, W>, key_of: impl Fn(&Q::Value) -> K2 + 'b) -> Projection<'b, Q::Key, W> {
        source.collection().incremental_iter().filter_map(move |cx, k, v| if source.kept(cx, k) { cx.get(other, &key_of(v)).cloned() } else { None }).collect(&mut self.0)
    }
    /// A selection of `source` by one pick per entry, kept per changed
    /// entry: what every query comes to.
    fn ranked<K: Ord + Clone + 'static, V: 'static, S: Ord + Clone + 'static>(&mut self, source: Keyed<'b, K, V>, pick: impl Fn(&Ctx<'b>, &K, &V) -> Option<S> + 'b) -> &'b Selection<'b, K, V, S> {
        let made = Made::here();
        let ranks = source.incremental_iter().filter_map(move |cx, k, v| made.run(cx, || pick(cx, k, v))).collect(&mut self.0);
        let kept = ranks.incremental_iter().filter_map(|_, _, _| Some(())).collect(&mut self.0);
        self.alloc(Selection { source, ranks, kept, order: RefCell::new(Tally::new()), log: RefCell::new(Log::new()) })
    }
}
