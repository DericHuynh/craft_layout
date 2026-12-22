//! A collection's items as a list shows them, flattened: each group's
//! header, then its items, with a separator between groups, an empty slot
//! when there are no items and a loader slot at the end while more are
//! loading (React Aria's node kinds, as plain data).
//!
//! An [`Outline`] keeps two orders, each ranked (`Ranked`: O(log n) to
//! place a key or find the key at a place): its slots, as a windowed list
//! lays out rows, and its items alone, as keyboard moves, a Shift extend
//! and set positions count them. A group's header and separator are there
//! only while the group has an item, so a group left with none after a
//! filter goes whole.
//!
//! It changes per item ([`Outline::set`]: one comes in, goes, or moves to
//! another group or rank), each change O(log n), and logs where its slots
//! went out and came in ([`Outline::splices`]) for a windowed list to
//! replay. It follows a [`Groups`] or a [`Selection`] per changed entry
//! ([`Outline::follow`]), or a caller's own changes.

use super::selection::OrderOf;
use crate::rx::{Ctx, Groups, Projection, Selection, Splice};
use alloc::collections::{BTreeMap, VecDeque};
use alloc::vec::Vec;
use core::ops::Bound;
use craft_planes::host::Ranked;

/// A row of an outline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slot<K, G> {
    /// A group's header, first in the group.
    Header(G),
    /// An item.
    Item(K),
    /// Before a group's header, when it is not the first group shown.
    Separator(G),
    /// Where the items would be, when there are none (and none loading):
    /// "No results".
    Empty,
    /// After every item, while more are loading.
    Loader,
}

/// Where a slot sorts: by group, and in a group its separator, its header,
/// then its items by rank and key; the empty and loader slots last.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum At<G, R, K> {
    In(G, Part<R, K>),
    Empty,
    Loader,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part<R, K> {
    Separator,
    Header,
    Item(R, K),
}

impl<G: Clone, R, K: Clone> At<G, R, K> {
    fn slot(&self) -> Slot<K, G> {
        match self {
            At::In(g, Part::Separator) => Slot::Separator(g.clone()),
            At::In(g, Part::Header) => Slot::Header(g.clone()),
            At::In(_, Part::Item(_, k)) => Slot::Item(k.clone()),
            At::Empty => Slot::Empty,
            At::Loader => Slot::Loader,
        }
    }
}

/// The splices of an outline's last changes, each with the stamp of the
/// change it was part of: none from before `floor` (a reader that far
/// behind reads the slots whole).
#[derive(Clone, Debug)]
struct Log<T> {
    ops: VecDeque<(u64, Splice<T>)>,
    floor: u64,
}

impl<T> Log<T> {
    /// Keeps at most a share of an order `len` long: past that, a reader
    /// rebuilding its rows costs less than replaying.
    fn trim(&mut self, len: usize) {
        let keep = 64 + len / 4;
        while self.ops.len() > keep {
            let (stamp, _) = self.ops.pop_front().expect("over the share kept");
            self.floor = stamp;
        }
        // The rest of a change partly dropped serves no reader.
        while self.ops.front().is_some_and(|(s, _)| *s <= self.floor) { self.ops.pop_front(); }
    }
}

/// A collection's items flattened with their groups' headers, separators,
/// and the empty and loader slots (see the [module](self)): items by key
/// `K`, in groups `G` (in `G`'s order), each group's items by rank `R`
/// then key. A list with no groups has `G = ()`.
#[derive(Clone, Debug)]
pub struct Outline<K, G = (), R = ()> {
    slots: Ranked<At<G, R, K>>,
    items: Ranked<(G, R, K)>,
    /// Each item's group and rank.
    of: BTreeMap<K, (G, R)>,
    /// The groups shown, each with its count of items.
    groups: BTreeMap<G, usize>,
    headers: bool,
    separators: bool,
    empty: bool,
    loading: bool,
    /// One more for each change.
    stamp: u64,
    log: Log<Slot<K, G>>,
    /// The count of the entries it follows, as far as it caught up
    /// ([`follow`](Self::follow)).
    seen: u64,
}

impl<K: Ord + Clone, G: Ord + Clone, R: Ord + Clone> Default for Outline<K, G, R> {
    fn default() -> Self {
        Outline {
            slots: Ranked::new(),
            items: Ranked::new(),
            of: BTreeMap::new(),
            groups: BTreeMap::new(),
            headers: false,
            separators: false,
            empty: false,
            loading: false,
            stamp: 0,
            log: Log { ops: VecDeque::new(), floor: 0 },
            seen: 0,
        }
    }
}

impl<K: Ord + Clone, G: Ord + Clone, R: Ord + Clone> Outline<K, G, R> {
    /// Items alone: no headers, separators or empty slot.
    pub fn new() -> Self { Self::default() }

    /// With a header slot first in each group.
    pub fn with_headers(mut self) -> Self {
        debug_assert!(self.of.is_empty(), "shaped before its first item");
        self.headers = true;
        self
    }

    /// With a separator slot before each group but the first.
    pub fn with_separators(mut self) -> Self {
        debug_assert!(self.of.is_empty(), "shaped before its first item");
        self.separators = true;
        self
    }

    /// With an empty slot while there are no items, and none loading.
    pub fn with_empty(mut self) -> Self {
        debug_assert!(self.of.is_empty(), "shaped before its first item");
        self.empty = true;
        self.stamp += 1;
        self.settle();
        self
    }

    // Changes.

    /// Places `key` in group `G` at rank `R`, or takes it out (`None`): an
    /// item coming in, going, or moving. Its group's header and separator
    /// come with its first item and go with its last. O(log n).
    pub fn set(&mut self, key: K, to: Option<(G, R)>) {
        let from = self.of.get(&key).cloned();
        if from == to { return; }
        self.stamp += 1;
        // A move within a group keeps the group's header, even when the
        // group has no other item.
        let stays = matches!((&from, &to), (Some((a, _)), Some((b, _))) if a == b);
        if let Some((g, r)) = from {
            self.of.remove(&key);
            self.items.remove(&(g.clone(), r.clone(), key.clone()));
            self.take(At::In(g.clone(), Part::Item(r, key.clone())));
            let n = self.groups.get_mut(&g).expect("a group for each item's");
            *n -= 1;
            if *n == 0 && !stays { self.vanish(&g); }
        }
        if let Some((g, r)) = to {
            if !self.groups.contains_key(&g) { self.appear(&g); }
            *self.groups.get_mut(&g).expect("shown") += 1;
            self.put(At::In(g.clone(), Part::Item(r.clone(), key.clone())));
            self.items.insert((g.clone(), r.clone(), key.clone()));
            self.of.insert(key, (g, r));
        }
        self.settle();
        self.log.trim(self.slots.len());
    }

    /// Places `key` in `group` at `rank`.
    pub fn insert(&mut self, key: K, group: G, rank: R) { self.set(key, Some((group, rank))); }

    /// Takes `key` out.
    pub fn remove(&mut self, key: &K) {
        if self.of.contains_key(key) { self.set(key.clone(), None); }
    }

    /// Shows the loader slot, or not.
    pub fn set_loading(&mut self, loading: bool) {
        if self.loading == loading { return; }
        self.stamp += 1;
        self.loading = loading;
        if loading { self.put(At::Loader) } else { self.take(At::Loader) }
        self.settle();
        self.log.trim(self.slots.len());
    }

    /// Its items to be `entries` alone, built whole: a reader behind it
    /// reads the slots whole too ([`splices`](Self::splices) gives `None`).
    pub fn rebuild(&mut self, entries: impl IntoIterator<Item = (K, (G, R))>) {
        let mut built = Outline { headers: self.headers, separators: self.separators, empty: self.empty, ..Self::new() };
        built.settle();
        for (k, at) in entries { built.set(k, Some(at)); }
        built.set_loading(self.loading);
        built.stamp = self.stamp + 1;
        built.log = Log { ops: VecDeque::new(), floor: built.stamp };
        built.seen = self.seen;
        *self = built;
    }

    /// Catches up with `groups`, per entry changed since it last did
    /// (whole the first time, or when the engine has no list of changes).
    /// In a rule or effect, it follows the groups. Follow one source for
    /// the outline's life.
    pub fn follow<'b, V: 'static>(&mut self, cx: &Ctx<'b>, groups: &Groups<'b, K, V, G, R>)
    where K: 'static, G: 'static, R: 'static {
        self.follow_by(cx, groups.placed(), |at| at.clone());
    }

    /// Catches up with the entries of `source`, each placed by `at`.
    fn follow_by<'b, C: 'static>(&mut self, cx: &Ctx<'b>, source: Projection<'b, K, C>, at: impl Fn(&C) -> (G, R))
    where K: 'static {
        let (changed, now) = cx.changed_since(source, self.seen);
        match changed {
            Some(keys) => for key in keys {
                let to = cx.get(source, &key).map(&at);
                self.set(key, to);
            },
            None => self.rebuild(cx.iter(source).map(|(k, c)| (k.clone(), at(c)))),
        }
        self.seen = now;
    }

    /// The slot `at` in, and where it went in, logged.
    fn put(&mut self, at: At<G, R, K>) {
        let i = self.slots.rank_before(&at);
        self.log.ops.push_back((self.stamp, Splice::In(i, at.slot())));
        self.slots.insert(at);
    }

    /// The slot `at` out, and where it was, logged.
    fn take(&mut self, at: At<G, R, K>) {
        let i = self.slots.rank_of(&at).expect("a slot shown");
        self.slots.remove(&at);
        self.log.ops.push_back((self.stamp, Splice::Out(i)));
    }

    /// The group after `g` shown, if any.
    fn after(&self, g: &G) -> Option<G> {
        self.groups.range((Bound::Excluded(g), Bound::Unbounded)).next().map(|(h, _)| h.clone())
    }

    /// Group `g` comes to be shown (with no items yet): its header, and a
    /// separator before it, or before the group that was first.
    fn appear(&mut self, g: &G) {
        let first = self.groups.range(..g).next().is_none();
        let after = self.after(g);
        self.groups.insert(g.clone(), 0);
        if self.separators && !first { self.put(At::In(g.clone(), Part::Separator)); }
        if self.headers { self.put(At::In(g.clone(), Part::Header)); }
        if self.separators && first && let Some(h) = after { self.put(At::In(h, Part::Separator)); }
    }

    /// Group `g`, with no items left, goes: its header and separator, and
    /// the separator of the group after it when it was first.
    fn vanish(&mut self, g: &G) {
        let first = self.groups.range(..g).next().is_none();
        let after = self.after(g);
        if self.headers { self.take(At::In(g.clone(), Part::Header)); }
        if self.separators && !first { self.take(At::In(g.clone(), Part::Separator)); }
        self.groups.remove(g);
        if self.separators && first && let Some(h) = after { self.take(At::In(h, Part::Separator)); }
    }

    /// The empty slot in while there are no items and none loading, out
    /// otherwise.
    fn settle(&mut self) {
        let want = self.empty && self.items.is_empty() && !self.loading;
        if want != self.slots.contains(&At::Empty) {
            if want { self.put(At::Empty) } else { self.take(At::Empty) }
        }
    }

    // Items.

    /// How many items.
    pub fn len(&self) -> usize { self.items.len() }

    /// Whether it has no items (it may still have slots: empty, loader).
    pub fn is_empty(&self) -> bool { self.items.is_empty() }

    /// Whether `key` is an item.
    pub fn contains(&self, key: &K) -> bool { self.of.contains_key(key) }

    /// The group of item `key`.
    pub fn group_of(&self, key: &K) -> Option<&G> { self.of.get(key).map(|(g, _)| g) }

    /// Where item `key` stands among the items alone, from 0: its set
    /// position less one. O(log n).
    pub fn place(&self, key: &K) -> Option<usize> {
        let (g, r) = self.of.get(key)?;
        self.items.rank_of(&(g.clone(), r.clone(), key.clone()))
    }

    /// The item at place `i`. O(log n).
    pub fn key_at(&self, i: usize) -> Option<&K> { self.items.nth(i).map(|(_, _, k)| k) }

    /// The items at places `a..b`.
    pub fn keys_at(&self, a: usize, b: usize) -> Vec<K> {
        self.items.iter_from(a).take(b.saturating_sub(a)).map(|(_, _, k)| k.clone()).collect()
    }

    /// The item after `key`, across groups.
    pub fn next(&self, key: &K) -> Option<&K> { self.key_at(self.place(key)? + 1) }

    /// The item before `key`, across groups.
    pub fn prev(&self, key: &K) -> Option<&K> { self.key_at(self.place(key)?.checked_sub(1)?) }

    /// The first item.
    pub fn first(&self) -> Option<&K> { self.key_at(0) }

    /// The last item.
    pub fn last(&self) -> Option<&K> { self.key_at(self.len().checked_sub(1)?) }

    // Groups.

    /// The groups shown (those with an item), in order.
    pub fn groups(&self) -> impl Iterator<Item = &G> + '_ { self.groups.keys() }

    /// How many items group `g` has.
    pub fn group_len(&self, g: &G) -> usize { self.groups.get(g).copied().unwrap_or(0) }

    // Slots.

    /// How many slots: items, headers, separators, the empty and loader
    /// slots.
    pub fn slot_len(&self) -> usize { self.slots.len() }

    /// The slot at row `i`. O(log n).
    pub fn slot_at(&self, i: usize) -> Option<Slot<K, G>> { self.slots.nth(i).map(At::slot) }

    /// The slots at rows `a..b`.
    pub fn slots_at(&self, a: usize, b: usize) -> Vec<Slot<K, G>> {
        self.slots.iter_from(a).take(b.saturating_sub(a)).map(At::slot).collect()
    }

    /// The row of item `key`. O(log n).
    pub fn slot_place(&self, key: &K) -> Option<usize> {
        let (g, r) = self.of.get(key)?;
        self.slots.rank_of(&At::In(g.clone(), Part::Item(r.clone(), key.clone())))
    }

    /// The row of group `g`'s header, when shown.
    pub fn header_place(&self, g: &G) -> Option<usize> { self.slots.rank_of(&At::In(g.clone(), Part::Header)) }

    // Changes by row.

    /// The count of its changes: where a reader of [`splices`](Self::splices)
    /// is.
    pub fn stamp(&self) -> u64 { self.stamp }

    /// Where slots went out and came in since stamp `since`, in turn, each
    /// row as it is just then: replayed on the slots as they were at
    /// `since`, they give the slots now. `None` when not kept (too far
    /// behind, or built whole since): read the slots whole.
    pub fn splices(&self, since: u64) -> Option<Vec<Splice<Slot<K, G>>>> {
        if since < self.log.floor || since > self.stamp { return None; }
        let from = self.log.ops.partition_point(|(s, _)| *s <= since);
        Some(self.log.ops.range(from..).map(|(_, op)| op.clone()).collect())
    }
}

impl<K: Ord + Clone, R: Ord + Clone> Outline<K, (), R> {
    /// Catches up with `selection` as [`follow`](Self::follow) with groups:
    /// its entries by their rank there, in no groups.
    pub fn follow_selection<'b, V: 'static>(&mut self, cx: &Ctx<'b>, selection: &Selection<'b, K, V, R>)
    where K: 'static, R: 'static {
        self.follow_by(cx, selection.ranks(), |r| ((), r.clone()));
    }
}

/// Two outlines are equal when they show the same slots with their items
/// in the same groups at the same ranks: how they got there (their logs,
/// their stamps) does not count.
impl<K: Ord + Clone, G: Ord + Clone, R: Ord + Clone> PartialEq for Outline<K, G, R> {
    fn eq(&self, other: &Self) -> bool {
        self.of == other.of && self.slots.len() == other.slots.len() && self.slots.iter_from(0).eq(other.slots.iter_from(0))
    }
}

impl<K: Ord + Clone, G: Ord + Clone, R: Ord + Clone> OrderOf<K> for Outline<K, G, R> {
    fn place(&self, key: &K) -> Option<usize> { Outline::place(self, key) }
    fn keys_at(&self, a: usize, b: usize) -> Vec<K> { Outline::keys_at(self, a, b) }
    fn len(&self) -> usize { Outline::len(self) }
}
