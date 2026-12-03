//! Lists of rows over an app's data: a collection (`cx.keyed()`), shown
//! whole or through a [`Selection`] (`cx.filter`, `cx.sort_by`,
//! `cx.select`), a row per entry ([`each_of`]).
//!
//! A row's item is the entry itself: `cx[item]` reads it, tracking that key
//! only, and in a handler `cx[item].done = true` writes the collection,
//! through a filter or an order too. An edit re-runs only what reads that
//! entry; an entry coming into view or leaving adds or drops its row. For a
//! list computed from other values (a range, a search result), use
//! [`each`](super::each), whose rows get a copy of their item.
//!
//! ```ignore
//! let tasks = cx.keyed::<u32, Task>();
//! let open = cx.select(tasks, |_, t| (!t.done).then_some(t.rank));
//! column().each_of(open, |EntryRow { cx, item, .. }| {
//!     row()
//!         .child(text(move |cx| cx[item].title.clone()))
//!         .child(Button::new("Done").on_click(move |cx| cx[item].done = true))
//!         .into()
//! })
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
}

/// Which entries of a collection to show, in what order ([`Ui::filter`],
/// [`Ui::sort_by`], [`Ui::select`]). It follows the collection per key: an
/// edit that does not change whether an entry is kept, or where it sorts,
/// changes nothing here.
pub struct Selection<'b, K, V> {
    source: &'b Keyed<'static, K, V>,
    /// Its first keys, at most this many.
    keys: Box<dyn Fn(&Ctx, usize) -> Vec<K> + 'b>,
}

/// A selection's order, kept per changed entry: each kept key's sort key,
/// and the keys sorted.
struct Order<K, S> {
    since: u64,
    picks: BTreeMap<K, S>,
    sorted: alloc::collections::BTreeSet<(S, K)>,
}

/// What [`each_of`] shows: a whole collection, in key order, or a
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

impl<'b, K, V> Shown<'b, K, V> for &'b Selection<'b, K, V> {
    fn source(&self) -> &'b Keyed<'static, K, V> { self.source }
    fn keys(&self, cx: &Ctx) -> Vec<K> { (self.keys)(cx, usize::MAX) }
}

/// A row per entry `shown` shows, in its order. An edit of one entry re-runs only
/// what reads that key; an entry coming into view or leaving adds or drops
/// its row.
pub fn each_of<'b, K: Ord + Clone + 'static, V: 'static>(
    shown: impl Shown<'b, K, V> + 'b,
    row: impl for<'a, 'c> Fn(EntryRow<'a, 'c, 'b, K, V>) -> View<'c> + 'b,
) -> View<'b> {
    let source = shown.source();
    each(move |cx| shown.keys(cx), |k| k.clone(), move |Row { cx, item, index }| {
        let key = cx.ctx().untracked(item).clone();
        let entry: &Entry<'b, K, V> = cx.alloc(Entry::new(source, key));
        row(EntryRow { cx, item: entry, index })
    })
}

impl<'b> Ui<'b> {
    /// A collection this scope owns: a cell per key ([`each_of`]).
    pub fn keyed<K: Ord + Clone + 'static, V: 'static>(&mut self) -> &'b Keyed<'static, K, V> { self.0.keyed() }
    /// The entries of `source` that `keep` keeps, in key order. `keep` gets
    /// the context too, so it can follow cells (a search box, a filter
    /// select): `cx.filter(tasks, move |cx, t| t.title.contains(&cx[query]))`.
    pub fn filter<K: Ord + Clone + 'static, V: 'static>(&mut self, source: &'b Keyed<'static, K, V>, keep: impl Fn(&Ctx, &V) -> bool + 'b) -> &'b Selection<'b, K, V> {
        self.select(source, move |cx, v| keep(cx, v).then_some(()))
    }
    /// Every entry of `source`, ordered by `by` (ties in key order), which
    /// may follow cells (a sort choice).
    pub fn sort_by<K: Ord + Clone + 'static, V: 'static, S: Ord + Clone + 'static>(&mut self, source: &'b Keyed<'static, K, V>, by: impl Fn(&Ctx, &V) -> S + 'b) -> &'b Selection<'b, K, V> {
        self.select(source, move |cx, v| Some(by(cx, v)))
    }
    /// The first `n` entries of `selection`, in its order (the 8 most
    /// recent: `cx.first(cx.sort_by(..), 8)`).
    pub fn first<K: Ord + Clone + 'static, V: 'static>(&mut self, selection: &'b Selection<'b, K, V>, n: usize) -> &'b Selection<'b, K, V> {
        self.alloc(Selection { source: selection.source, keys: Box::new(move |cx, most| (selection.keys)(cx, n.min(most))) })
    }
    /// The entries `pick` gives a sort key, ordered by it (ties in key
    /// order): a filter and an order in one
    /// (`|_, t| (!t.done).then_some(t.rank)`). An entry's pick re-runs when
    /// the entry changes or a cell the pick read changes; an edit that
    /// keeps its pick changes nothing here.
    pub fn select<K: Ord + Clone + 'static, V: 'static, S: Ord + Clone + 'static>(&mut self, source: &'b Keyed<'static, K, V>, pick: impl Fn(&Ctx, &V) -> Option<S> + 'b) -> &'b Selection<'b, K, V> {
        let picks = self.0.filter_map(source, move |cx, _, v| pick(cx, v));
        let order = RefCell::new(Order { since: 0, picks: BTreeMap::new(), sorted: Default::default() });
        self.alloc(Selection { source, keys: Box::new(move |cx, most| {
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

impl<'b> Element<'b> {
    /// A child row per entry `shown` shows ([`each_of`]).
    pub fn each_of<K: Ord + Clone + 'static, V: 'static>(self, shown: impl Shown<'b, K, V> + 'b, row: impl for<'a, 'c> Fn(EntryRow<'a, 'c, 'b, K, V>) -> View<'c> + 'b) -> Self {
        self.child(each_of(shown, row))
    }
}
