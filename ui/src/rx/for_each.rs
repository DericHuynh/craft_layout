//! `for_each`: the one list (`ui/docs/design/REDESIGN.md` 3.3). A row per item of a rule,
//! by position or by key, with an empty state, rows that ease in and out,
//! and virtualization as options of the same builder:
//!
//! ```ignore
//! for_each(move |cx| cx[tasks].clone())
//!     .key(|t| t.id)
//!     .empty(|_| label(Msg::NoTasks).into())
//!     .presence(Motion::Fast)
//!     .row(|Row { cx, item, presence, .. }| text(move |cx| cx[item].title.clone()).into())
//! ```
//!
//! [`for_each_in`] is the same over a keyed collection or a selection of
//! one, its rows getting each entry's cells.

#[allow(unused_imports)]
use super::*;
use crate::motion::Motion;

/// A row per item of `items` (any iterator: a `Vec`, a range, a filtered
/// `iter()`), by position until [`key`](ForEach::key) keys it; finished by
/// [`row`](ForEach::row).
pub fn for_each<'b, T: PartialEq + Clone + 'static, I: IntoIterator<Item = T>>(items: impl Fn(&Ctx<'b>) -> I + 'b) -> ForEach<'b, T, usize> {
    ForEach { items: Box::new(move |cx| items(cx).into_iter().enumerate().collect()), empty: None, presence: None, keep: None }
}

/// A list being built ([`for_each`]).
pub struct ForEach<'b, T, K> {
    /// Each row's key and item, in order: by position until keyed.
    items: Box<dyn Fn(&Ctx<'b>) -> Vec<(K, T)> + 'b>,
    empty: Option<Branch<'b>>,
    presence: Option<Motion>,
    /// Over a collection's entries: rows whose keys leave the list but
    /// are still entries are kept, hidden, to show again.
    keep: Option<regions::KeepIn<'b, K>>,
}

/// A branch's builder.
type Branch<'b> = Box<dyn for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b>;

impl<'b, T: PartialEq + Clone + 'static> ForEach<'b, T, usize> {
    /// Keys rows by `key`: a row keeps its scope and state while its key
    /// stays in the list, wherever it moves.
    pub fn key<K: Ord + Clone + 'static>(self, key: impl Fn(&T) -> K + 'b) -> ForEach<'b, T, K> {
        let items = self.items;
        ForEach { items: Box::new(move |cx| items(cx).into_iter().map(|(_, t)| (key(&t), t)).collect()), empty: self.empty, presence: self.presence, keep: None }
    }
}

impl<'b, K: Ord + Clone + 'static, V: PartialEq + Clone + 'static> ForEach<'b, (K, V), usize> {
    /// Items that are `(key, value)` pairs: rows keyed by the key, each
    /// getting the value as its item.
    pub fn pairs(self) -> ForEach<'b, V, K> {
        let items = self.items;
        ForEach { items: Box::new(move |cx| items(cx).into_iter().map(|(_, pair)| pair).collect()), empty: self.empty, presence: self.presence, keep: None }
    }
}

impl<'b, T: PartialEq + Clone + 'static, K: Ord + Clone + PartialEq + 'static> ForEach<'b, T, K> {
    /// Shown while there are no items (an empty state).
    pub fn empty(mut self, view: impl for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b) -> Self { self.empty = Some(Box::new(view)); self }
    /// Rows ease in when they come and ease out before they go, over
    /// `motion`'s duration (none under reduced motion); a row reads its
    /// progress from [`Row::presence`].
    pub fn presence(mut self, motion: Motion) -> Self { self.presence = Some(motion); self }
    /// Like [`row`](Self::row), returning an element directly.
    #[track_caller]
    pub fn row_element(self, build: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, T>) -> Element<'c> + 'b) -> View<'b> {
        self.row(move |row| build(row).into_view())
    }
    /// The list, each row built by `row`.
    #[track_caller]
    pub fn row(self, row: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, T>) -> View<'c> + 'b) -> View<'b> {
        let ForEach { items, empty, presence, keep } = self;
        // Analysis only (`holes`): whether its first row could be a
        // template's, and if not, why.
        let row: super::regions::RowFn<'b, T> = if super::holes::recording() {
            let at = core::panic::Location::caller();
            let first = core::cell::Cell::new(true);
            Box::new(move |r| {
                let view = row(r);
                if first.replace(false) { super::holes::note(super::template::own_rows(&view, at)); }
                view
            })
        } else {
            Box::new(row)
        };
        match empty {
            None => regions::region_kept(move |cx| regions::counted(items(cx)), row, presence, keep),
            Some(empty) => view(move |cx| {
                // Computed once, read by the rows and the empty state.
                let all = cx.derive(items);
                View(Inner::Many(alloc::vec![
                    regions::region_kept(move |cx| regions::counted(cx[all].iter().cloned()), row, presence, keep),
                    show(move |cx| cx[all].is_empty()).then(move |row| empty(row.cx)).into(),
                ]))
            }),
        }
    }
}

impl<'b, K: Ord + Clone + PartialEq + 'static> ForEach<'b, K, K> {
    /// Only the rows in view mount, each `estimate` tall until measured:
    /// for lists of thousands. The items are the rows' keys (ids); a list
    /// by position of `0..n` is keyed by index. Returns the list, with its
    /// scroll offset and a handle to scroll and focus rows.
    pub fn virtualized(self, cx: &mut Ui<'b>, estimate: f32, row: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, K>) -> View<'c> + 'b) -> KeyedVirtualList<'b, K> {
        let items = self.items;
        let keys = virtual_list::Source::Keys(Box::new(move |cx| items(cx).into_iter().map(|(k, _)| k).collect()));
        virtual_list::windowed(cx, keys, estimate, Box::new(row))
    }
}

/// A row per entry a keyed collection or a selection of one shows, in its
/// order, each getting the entry ([`EntryRow`]): an edit of one entry
/// re-runs only what reads that key; an entry coming into view or leaving
/// adds or drops its row.
pub fn for_each_in<'b, K: Ord + Clone + 'static, V: 'static>(shown: impl Shown<'b, K, V> + 'b) -> ForEachIn<'b, K, V> {
    // Twice: one the rows read, one the empty state.
    let order = shown.order().zip(shown.order());
    ForEachIn { source: shown.source(), keys: Box::new(move |cx| shown.keys(cx)), order, empty: None, presence: None }
}

/// A list of entries being built ([`for_each_in`]).
pub struct ForEachIn<'b, K: 'static, V: 'static> {
    source: Keyed<'b, K, V>,
    keys: Box<dyn Fn(&Ctx<'b>) -> Vec<K> + 'b>,
    /// Its order per changed key, when the source keeps one.
    order: Option<(Box<dyn super::lists::Order<'b, K> + 'b>, Box<dyn super::lists::Order<'b, K> + 'b>)>,
    empty: Option<Branch<'b>>,
    presence: Option<Motion>,
}

impl<'b, K: Ord + Clone + 'static, V: 'static> ForEachIn<'b, K, V> {
    /// Shown while there are no entries.
    pub fn empty(mut self, view: impl for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b) -> Self { self.empty = Some(Box::new(view)); self }
    /// Rows ease in and out ([`ForEach::presence`]).
    pub fn presence(mut self, motion: Motion) -> Self { self.presence = Some(motion); self }
    /// The list, its rows one template over each entry: `build` runs once,
    /// and every row shares its rules (one per element of it, each reading
    /// `cx[item]` as the row it runs for; its handlers too, bound once), so
    /// a row costs its elements and its key. A template with what a row
    /// must hold of its own (ids, transitions, components, regions, cells
    /// it writes) is built for each row instead.
    pub fn template(self, build: impl for<'c> Fn(super::template::Template<'c, 'b, K, V>) -> View<'c> + 'b) -> View<'b> {
        let ForEachIn { source, keys, order, empty, presence } = self;
        let build: super::template::Build<'b, K, V> = Box::new(build);
        match order {
            Some((order, other)) => {
                // Rows sharing one template follow the page when the list
                // is long (`virtual_list::follow`).
                let rows = super::template::rows(source, build, move |row, rekey| match rekey {
                    Some(rekey) => virtual_list::follow(order, row, rekey, presence),
                    None => super::regions::delta_region(order, row, presence),
                });
                match empty {
                    None => rows,
                    Some(empty) => View(Inner::Many(alloc::vec![rows, show(move |cx| other.is_empty(cx)).then(move |row| empty(row.cx)).into()])),
                }
            }
            None => {
                let mut list = for_each(keys).key(|k: &K| k.clone());
                list.empty = empty;
                list.presence = presence;
                list.keep = Some(regions::KeepIn::entries(source));
                super::template::rows(source, build, move |row, _| list.row(row))
            }
        }
    }

    /// A windowed list ([`KeyedVirtualList`]): only the rows near its
    /// viewport mount, each `estimate` tall until measured. Over a
    /// selection or a group it follows the keys that changed: an entry
    /// coming, going or moving is O(log n) in the list's length. Give the
    /// list a height. (`empty` and `presence` do not apply.)
    pub fn virtualized(self, estimate: f32) -> VirtualIn<'b, K, V> { VirtualIn { list: self, estimate } }

    /// The keys it shows, as a windowed list reads them.
    fn window_source(order: Option<(Box<dyn super::lists::Order<'b, K> + 'b>, Box<dyn super::lists::Order<'b, K> + 'b>)>, keys: Box<dyn Fn(&Ctx<'b>) -> Vec<K> + 'b>) -> virtual_list::Source<'b, K> {
        match order {
            Some((order, _)) => virtual_list::Source::Order(order),
            None => virtual_list::Source::Keys(keys),
        }
    }

    /// Like [`row`](Self::row), returning an element directly.
    #[track_caller]
    pub fn row_element(self, build: impl for<'a, 'c> Fn(EntryRow<'a, 'c, 'b, K, V>) -> Element<'c> + 'b) -> View<'b> {
        self.row(move |row| build(row).into_view())
    }
    /// The list, each row built by `row`.
    pub fn row(self, row: impl for<'a, 'c> Fn(EntryRow<'a, 'c, 'b, K, V>) -> View<'c> + 'b) -> View<'b> {
        let ForEachIn { source, keys, order, empty, presence } = self;
        if let Some((order, other)) = order {
            let entry_row: super::regions::RowFn<'b, K> = Box::new(move |Row { cx, item, index, presence }| {
                let key = cx.untracked(item).clone();
                let entry: &Entry<'b, K, V> = cx.alloc(Entry::new(source, key));
                row(EntryRow { cx, item: entry, index, presence })
            });
            let rows = super::regions::delta_region(order, entry_row, presence);
            return match empty {
                None => rows,
                Some(empty) => View(Inner::Many(alloc::vec![rows, show(move |cx| other.is_empty(cx)).then(move |row| empty(row.cx)).into()])),
            };
        }
        let mut list = for_each(keys).key(|k: &K| k.clone());
        list.empty = empty;
        list.presence = presence;
        list.keep = Some(regions::KeepIn::entries(source));
        list.row(move |Row { cx, item, index, presence }| {
            let key = cx.untracked(item).clone();
            let entry: &Entry<'b, K, V> = cx.alloc(Entry::new(source, key));
            row(EntryRow { cx, item: entry, index, presence })
        })
    }
}

/// A windowed list of entries being built ([`ForEachIn::virtualized`]).
pub struct VirtualIn<'b, K: 'static, V: 'static> {
    list: ForEachIn<'b, K, V>,
    estimate: f32,
}

impl<'b, K: Ord + Clone + 'static, V: 'static> VirtualIn<'b, K, V> {
    /// Each mounted row built by `row`.
    pub fn row(self, cx: &mut Ui<'b>, row: impl for<'a, 'c> Fn(EntryRow<'a, 'c, 'b, K, V>) -> View<'c> + 'b) -> KeyedVirtualList<'b, K> {
        let ForEachIn { source, keys, order, .. } = self.list;
        let entry_row: super::regions::RowFn<'b, K> = Box::new(move |Row { cx, item, index, presence }| {
            let key = cx.untracked(item).clone();
            let entry: &Entry<'b, K, V> = cx.alloc(Entry::new(source, key));
            row(EntryRow { cx, item: entry, index, presence })
        });
        virtual_list::windowed(cx, ForEachIn::<K, V>::window_source(order, keys), self.estimate, entry_row)
    }
    /// Each mounted row one template's ([`ForEachIn::template`]): `build`
    /// runs once, and a mounted row costs its elements and its key.
    pub fn template(self, cx: &mut Ui<'b>, build: impl for<'c> Fn(super::template::Template<'c, 'b, K, V>) -> View<'c> + 'b) -> KeyedVirtualList<'b, K> {
        let ForEachIn { source, keys, order, .. } = self.list;
        virtual_list::windowed_template(cx, ForEachIn::<K, V>::window_source(order, keys), source, self.estimate, Box::new(build))
    }
}
