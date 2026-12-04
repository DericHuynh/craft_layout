//! Lists of rows over an app's data: a collection (`cx.keyed()`), shown
//! whole or through a [`Selection`] (`cx.filter`, `cx.sort_by`,
//! `cx.select`, each over a collection or another selection, and
//! `cx.first`), a row per entry ([`for_each_in`](super::for_each_in)).
//!
//! Queries compose: `let open = cx.filter(issues, |_, i| i.open);` then
//! `cx.sort_by(open, |_, i| i.prio)` is the open issues by priority. A filter keeps its source's order; a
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
use craft_reactive::Keyed;

/// A row's item in a collection: the entry itself (the engine's
/// [`Entry`](craft_reactive::Entry)). `cx[entry]` reads it (tracking that
/// key only); in a handler, `cx[entry].done = true` writes it, even when the
/// row shows it through a filter or an order ([`Selection`]).
pub type Entry<'b, K, V> = craft_reactive::Entry<'b, 'static, K, V>;

/// A row of a collection: its scope and its entry.
pub struct EntryRow<'a, 'c, 'b, K, V> {
    pub cx: &'a mut Sub<'c, 'b>,
    pub item: &'c Entry<'b, K, V>,
    /// Where the row stands among those shown, from 0 ([`Row::index`]).
    pub index: &'c Input<'static, usize>,
    /// Its coming and going, when the list animates rows ([`Row::presence`]).
    pub presence: Presence<'c>,
}

/// Which entries of a collection to show, in what order ([`Ui::filter`],
/// [`Ui::sort_by`], [`Ui::select`]): those an entry's pick gives a rank
/// (`S`), by rank, ties in key order. It follows the collection per key: an
/// edit that does not change whether an entry is kept, or where it sorts,
/// changes nothing here. A filter of a collection ranks all alike
/// (`S = ()`).
pub struct Selection<'b, K, V, S = ()> {
    source: &'b Keyed<'static, K, V>,
    /// An entry's rank, or none when it is left out; what a query over this
    /// one builds on.
    pick: &'b dyn Fn(&Ctx, &V) -> Option<S>,
    /// Its first keys, at most this many.
    keys: Box<dyn Fn(&Ctx, usize) -> Vec<K> + 'b>,
}

impl<K, V, S> Selection<'_, K, V, S> {
    /// Its keys, in its order (following what it reads, in a rule).
    pub fn keys(&self, cx: &Ctx) -> Vec<K> { (self.keys)(cx, usize::MAX) }
}

impl<K, V> First<'_, K, V> {
    /// Its keys, in order.
    pub fn keys(&self, cx: &Ctx) -> Vec<K> { (self.keys)(cx) }
}

/// The first entries of a selection ([`Ui::first`]): shown, not queried
/// further (which entries are first depends on the others).
pub struct First<'b, K, V> {
    source: &'b Keyed<'static, K, V>,
    keys: Box<dyn Fn(&Ctx) -> Vec<K> + 'b>,
}

/// What a query starts from: a collection or a selection of one
/// ([`Ui::filter`], [`Ui::sort_by`], [`Ui::select`]).
pub trait Query<'b>: Copy + 'b {
    type Key: Ord + Clone + 'static;
    type Value: 'static;
    /// An entry's rank here (`()` for a whole collection).
    type Rank: Ord + Clone + 'static;
    /// A new rank `S` put before this one: a sort over this source.
    type Then<S: Ord + Clone + 'static>: Ord + Clone + 'static;
    #[doc(hidden)]
    fn collection(self) -> &'b Keyed<'static, Self::Key, Self::Value>;
    #[doc(hidden)]
    fn rank(self, cx: &Ctx, value: &Self::Value) -> Option<Self::Rank>;
    #[doc(hidden)]
    fn then<S: Ord + Clone + 'static>(self, cx: &Ctx, value: &Self::Value, first: S) -> Option<Self::Then<S>>;
}

impl<'b, K: Ord + Clone + 'static, V: 'static> Query<'b> for &'b Keyed<'static, K, V> {
    type Key = K;
    type Value = V;
    type Rank = ();
    type Then<S: Ord + Clone + 'static> = S;
    fn collection(self) -> &'b Keyed<'static, K, V> { self }
    fn rank(self, _: &Ctx, _: &V) -> Option<()> { Some(()) }
    fn then<S: Ord + Clone + 'static>(self, _: &Ctx, _: &V, first: S) -> Option<S> { Some(first) }
}

impl<'b, K: Ord + Clone + 'static, V: 'static, R: Ord + Clone + 'static> Query<'b> for &'b Selection<'b, K, V, R> {
    type Key = K;
    type Value = V;
    type Rank = R;
    type Then<S: Ord + Clone + 'static> = (S, R);
    fn collection(self) -> &'b Keyed<'static, K, V> { self.source }
    fn rank(self, cx: &Ctx, value: &V) -> Option<R> { (self.pick)(cx, value) }
    fn then<S: Ord + Clone + 'static>(self, cx: &Ctx, value: &V, first: S) -> Option<(S, R)> { (self.pick)(cx, value).map(|rest| (first, rest)) }
}

/// A selection's order, kept per changed entry: each kept key's sort key,
/// and the keys sorted.
struct Order<K, S> {
    since: u64,
    picks: BTreeMap<K, S>,
    sorted: alloc::collections::BTreeSet<(S, K)>,
}

/// What [`for_each_in`](super::for_each_in) shows: a whole collection, in key order, or a
/// [`Selection`] of it.
pub trait Shown<'b, K, V> {
    #[doc(hidden)]
    fn source(&self) -> &'b Keyed<'static, K, V>;
    #[doc(hidden)]
    fn keys(&self, cx: &Ctx) -> Vec<K>;
}

impl<'b, K: Ord + Clone + 'static, V: 'static> Shown<'b, K, V> for &'b Keyed<'static, K, V> {
    fn source(&self) -> &'b Keyed<'static, K, V> { self }
    fn keys(&self, cx: &Ctx) -> Vec<K> { cx.keys(*self).cloned().collect() }
}

impl<'b, K, V, S> Shown<'b, K, V> for &'b Selection<'b, K, V, S> {
    fn source(&self) -> &'b Keyed<'static, K, V> { self.source }
    fn keys(&self, cx: &Ctx) -> Vec<K> { (self.keys)(cx, usize::MAX) }
}

impl<'b, K, V> Shown<'b, K, V> for &'b First<'b, K, V> {
    fn source(&self) -> &'b Keyed<'static, K, V> { self.source }
    fn keys(&self, cx: &Ctx) -> Vec<K> { (self.keys)(cx) }
}


impl<'b> Ui<'b> {
    /// A collection this scope owns: a cell per key ([`for_each_in`](super::for_each_in)).
    pub fn keyed<K: Ord + Clone + 'static, V: 'static>(&mut self) -> &'b Keyed<'static, K, V> { self.0.keyed() }
    /// The entries of `source` (a collection or a selection) that `keep`
    /// keeps, in `source`'s order. `keep` gets the context too, so it can
    /// follow cells (a search box, a filter select):
    /// `cx.filter(tasks, move |cx, t| t.title.contains(&cx[query]))`.
    pub fn filter<Q: Query<'b>>(&mut self, source: Q, keep: impl Fn(&Ctx, &Q::Value) -> bool + 'b) -> &'b Selection<'b, Q::Key, Q::Value, Q::Rank> {
        self.ranked(source.collection(), move |cx, v| if keep(cx, v) { source.rank(cx, v) } else { None })
    }
    /// Every entry of `source`, ordered by `by` (which may follow cells: a
    /// sort choice), ties in `source`'s order.
    pub fn sort_by<Q: Query<'b>, S: Ord + Clone + 'static>(&mut self, source: Q, by: impl Fn(&Ctx, &Q::Value) -> S + 'b) -> &'b Selection<'b, Q::Key, Q::Value, Q::Then<S>> {
        self.ranked(source.collection(), move |cx, v| source.then(cx, v, by(cx, v)))
    }
    /// The entries of `source` that `pick` gives a sort key, ordered by it,
    /// ties in `source`'s order: a filter and an order in one
    /// (`|_, t| (!t.done).then_some(t.rank)`). An entry's pick re-runs when
    /// the entry changes or a cell the pick read changes; an edit that
    /// keeps its pick changes nothing here.
    pub fn select<Q: Query<'b>, S: Ord + Clone + 'static>(&mut self, source: Q, pick: impl Fn(&Ctx, &Q::Value) -> Option<S> + 'b) -> &'b Selection<'b, Q::Key, Q::Value, Q::Then<S>> {
        self.ranked(source.collection(), move |cx, v| pick(cx, v).and_then(|s| source.then(cx, v, s)))
    }
    /// The first `n` entries of `selection`, in its order (the 8 most
    /// recent: `cx.first(cx.sort_by(..), 8)`).
    pub fn first<K: Ord + Clone + 'static, V: 'static, S: 'static>(&mut self, selection: &'b Selection<'b, K, V, S>, n: usize) -> &'b First<'b, K, V> {
        self.alloc(First { source: selection.source, keys: Box::new(move |cx| (selection.keys)(cx, n)) })
    }
    /// A selection of `source` by one pick per entry, kept per changed
    /// entry: what every query comes to.
    fn ranked<K: Ord + Clone + 'static, V: 'static, S: Ord + Clone + 'static>(&mut self, source: &'b Keyed<'static, K, V>, pick: impl Fn(&Ctx, &V) -> Option<S> + 'b) -> &'b Selection<'b, K, V, S> {
        let pick: &'b dyn Fn(&Ctx, &V) -> Option<S> = self.alloc(pick);
        let picks = self.0.filter_map(source, move |cx, _, v| pick(cx, v));
        let order = RefCell::new(Order { since: 0, picks: BTreeMap::new(), sorted: Default::default() });
        self.alloc(Selection { source, pick, keys: Box::new(move |cx, most| {
            let mut order = order.borrow_mut();
            let order = &mut *order;
            // Re-sort only the entries whose pick changed.
            let (changed, now) = cx.changed_since(picks, order.since);
            order.since = now;
            match changed {
                Some(keys) => for key in keys {
                    if let Some(old) = order.picks.remove(&key) { order.sorted.remove(&(old, key.clone())); }
                    if let Some(pick) = cx.get(picks, &key) {
                        order.picks.insert(key.clone(), pick.clone());
                        order.sorted.insert((pick.clone(), key));
                    }
                },
                None => {
                    order.picks = cx.iter(picks).map(|(k, s)| (k.clone(), s.clone())).collect();
                    order.sorted = order.picks.iter().map(|(k, s)| (s.clone(), k.clone())).collect();
                }
            }
            order.sorted.iter().take(most).map(|(_, k)| k.clone()).collect()
        }) })
    }
}
