//! Regions: views that come and go (`show`, and the region under
//! `for_each`), portals and components.

#[allow(unused_imports)]
use super::*;

/// `view` in the overlay layer, above the window's content (a popover's
/// panel, a dialog); it goes with the scope that mounted it.
pub fn portal<'b>(view: impl IntoView<'b>) -> View<'b> { View(Inner::Portal(Box::new(view.into_view()))) }

/// A component as a view: `view(counter)` mounts `counter` in this scope.
pub fn view<'b, V: IntoView<'b>>(component: impl FnOnce(&mut Ui<'b>) -> V + 'b) -> View<'b> {
    let component = move |cx: &mut Ui<'b>| component(cx).into_view();
    View(Inner::Component(Box::new(component)))
}

/// `view` with every id inside it under `key` (`Page::Issues / Issues::Row(42)`):
/// what a page or feature mounts in, so it composes without knowing where.
pub fn id_scope<'b>(key: impl crate::name::Names<crate::name::kind::Id>, view: impl IntoView<'b>) -> View<'b> {
    View(Inner::IdScope(crate::name::intern(&key), Box::new(view.into_view())))
}

/// A row's context: its scope (`cx`), its item (`item`) and where it stands
/// in the list (`index`), one argument.
///
/// `item` is the row's own cell, which the region sets from the list each
/// time the list changes. Writing it changes only the row's copy (the next
/// change to the list puts the list's value back): to edit an item, write
/// the list it came from (`cx[tasks][i].done = true`).
/// Destructure it to read the item as any cell:
/// `keyed(items, |Row { cx, item, .. }| label(Text::data(cx[item].name.clone())).into())`; a rule
/// that should follow the item's changes reads it the same way
/// (`text(move |cx| cx[item].name.clone())`).
/// (One argument, not two: a closure taking the context and the item
/// separately loses the implied bound that the parent outlives the row
/// once it puts a parent value in the row's view, and rustc then asks for
/// `'b: 'static`; named types, split lifetimes and turbofish do not help.)
pub struct Row<'a, 'c, 'b, T: 'static> {
    pub cx: &'a mut Sub<'c, 'b>,
    pub item: Input<'c, T>,
    /// Where the row stands, from 0, as Solid's `For` index: it follows the
    /// list as rows move, and its readers re-run only when this row's place
    /// changes (`text(move |cx| Text::data(format!("{}.", cx[index] + 1)))`).
    pub index: Input<'c, usize>,
    /// Its coming and going: with `.presence(motion)` on the list or
    /// branch, a row on its way out stays mounted while its progress eases
    /// to 0; without, it is always in.
    pub presence: Presence<'c>,
}

/// The one region primitive: a row per `(key, item)`, each its own scope,
/// kept while its key is, getting its item as a cell that follows it. A key
/// that repeats keeps a row per occurrence: the first 1 of `[1, 1, 2]` is
/// the first 1 of `[2, 1, 1, 1]`.
pub(crate) fn keyed<'b, K: Ord + Clone + 'static, V: PartialEq + Clone + 'static, I: IntoIterator<Item = (K, V)>>(
    items: impl Fn(&Ctx<'b>) -> I + 'b,
    row: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, V>) -> View<'c> + 'b,
) -> View<'b> {
    region(move |cx| counted(items(cx)), row, None)
}

/// `(key, item)` pairs with each key's occurrence: the region's row keys.
pub(crate) fn counted<K: Ord + Clone, V>(pairs: impl IntoIterator<Item = (K, V)>) -> Vec<((K, u32), V)> {
    let mut seen: BTreeMap<K, u32> = BTreeMap::new();
    pairs.into_iter().map(|(key, value)| {
        let n = seen.entry(key.clone()).or_insert(0);
        *n += 1;
        ((key, *n - 1), value)
    }).collect()
}

/// Which of `standing` (where each item's row stands now, distinct) form
/// the longest run already in order: those rows need not move.
fn in_order(standing: &[usize]) -> Vec<bool> {
    // Patience sorting: `tails[l]` ends the best run of length l + 1.
    let mut tails: Vec<usize> = Vec::new();
    let mut before: Vec<usize> = vec![usize::MAX; standing.len()];
    for (i, &at) in standing.iter().enumerate() {
        let l = tails.partition_point(|&t| standing[t] < at);
        if l > 0 { before[i] = tails[l - 1]; }
        if l == tails.len() { tails.push(i) } else { tails[l] = i }
    }
    let mut stays = vec![false; standing.len()];
    let mut at = tails.last().copied();
    while let Some(i) = at {
        stays[i] = true;
        at = (before[i] != usize::MAX).then_some(before[i]);
    }
    stays
}

/// A live row of a region.
struct RowState<V> {
    child: Child<'static>,
    set: crate::rx::HandlerId<V>,
    /// Opens and closes its presence, when the region animates rows.
    open: Option<crate::rx::HandlerId<bool>>,
    /// On its way out: gone from the items, kept until its exit lands.
    leaving: bool,
    /// Its exit has landed (its progress reached 0 while leaving): the
    /// region removes it on its next update.
    landed: bool,
    /// Moves the row's index cell.
    place: crate::rx::HandlerId<usize>,
    tops: Vec<El>,
    value: V,
    at: usize,
    seen: u64,
}

/// A region's items rule, erased.
type Items<'b, K, V> = Box<dyn Fn(&Ctx<'b>) -> Vec<((K, u32), V)> + 'b>;
/// A region's row builder, erased.
pub(crate) type RowFn<'b, V> = Box<dyn for<'a, 'c> Fn(Row<'a, 'c, 'b, V>) -> View<'c> + 'b>;

/// `keyed`'s region, over items already keyed by occurrence. The closures
/// are boxed here, so the region's code is one per key and item type, not
/// one per call site.
pub(crate) fn region<'b, K: Ord + Clone + 'static, V: PartialEq + Clone + 'static>(
    items: impl Fn(&Ctx<'b>) -> Vec<((K, u32), V)> + 'b,
    row: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, V>) -> View<'c> + 'b,
    leave: Option<crate::motion::Motion>,
) -> View<'b> {
    region_erased::<K, V>(Box::new(items), Box::new(row), leave)
}

fn region_erased<'b, K: Ord + Clone + 'static, V: PartialEq + Clone + 'static>(items: Items<'b, K, V>, row: RowFn<'b, V>, leave: Option<crate::motion::Motion>) -> View<'b> {
    View(Inner::Keyed(Box::new(move |cx: &mut Ui<'b>, parent: El, anchor: El| {
        let this = cx.this();
        // Rows mount later, from the effect: under the id scope and the
        // theme here.
        let ids = ID_SCOPE.with(|s| s.get());
        let owner = PART_OWNER.with(|o| o.get());
        let contexts = CONTEXTS.with(|c| c.borrow().clone());
        let row = cx.alloc(row);
        // Each live row: its scope, the handler that updates its item cell
        // (stale once the row has gone), its top elements in order, the item
        // it last had, where it stood, and the update that last saw it.
        let rows: &'b RefCell<BTreeMap<(K, u32), RowState<V>>> = cx.alloc(RefCell::new(BTreeMap::new()));
        let update: &'b core::cell::Cell<u64> = cx.alloc(core::cell::Cell::new(0));
        // Bumped by a row whose exit landed, so the region runs and removes
        // it: removal follows the row's own progress, on the animation
        // clock (at once under reduced motion), not a timer of its own.
        let landed: Input<'b, u64> = cx.input(0);
        cx.rule_effect(move |cx| (items(cx), cx[landed]), move |cx, (items, _)| {
            let now = update.get() + 1;
            update.set(now);
            let done: Vec<(K, u32)> = rows.borrow().iter().filter(|(_, row)| row.leaving && row.landed).map(|(k, _)| k.clone()).collect();
            for key in done {
                if let Some(row) = { let r = rows.borrow_mut().remove(&key); r } { cx.dispose(unsafe { erase::<_, Child<'b>>(row.child) }); }
            }
            // Whether rows must move: an existing row out of its old order,
            // or after a new one (new rows mount last, before the anchor).
            let (mut moved, mut last_at, mut new_seen) = (false, 0usize, false);
            // Where each item's row stands now: an existing row where it
            // stood (removals keep the order), a new row after them all, in
            // the order it mounted.
            let mut standing: Vec<usize> = Vec::with_capacity(items.len());
            let mut mounted = 0usize;
            // Rows whose items have gone go first, before new rows mount: a
            // row that replaces one (a selection's panel) never stands
            // beside it, sharing its ids, and the gone row's effects never
            // run again (they may read a record that went with it).
            for (key, _) in items.iter() {
                if let Some(row) = rows.borrow_mut().get_mut(key) { row.seen = now; }
            }
            let gone: Vec<(K, u32)> = rows.borrow().iter().filter(|(_, row)| row.seen != now && !row.leaving).map(|(k, _)| k.clone()).collect();
            for key in gone {
                match leave {
                    // Animated: it eases out, then goes (when it lands),
                    // unless it came back.
                    Some(_) => {
                        let open = {
                            let mut rows = rows.borrow_mut();
                            let row = rows.get_mut(&key).expect("a gone row is a row");
                            row.leaving = true;
                            row.open
                        };
                        if let Some(open) = open { cx.call(local(open), &false); }
                    }
                    None => if let Some(row) = { let r = rows.borrow_mut().remove(&key); r } { cx.dispose(unsafe { erase::<_, Child<'b>>(row.child) }); },
                }
            }
            for (at, (key, value)) in items.iter().enumerate() {
                let existing = rows.borrow_mut().get_mut(key).map(|row| {
                    // Back while leaving: it stays, easing back in.
                    if row.leaving {
                        row.leaving = false;
                        row.landed = false;
                    }
                    let (was_at, changed) = (row.at, row.value != *value);
                    row.at = at;
                    if changed { row.value = value.clone(); }
                    (row.set, row.place, was_at, changed, row.open)
                });
                match existing {
                    Some((set, place, was_at, changed, open)) => {
                        if let Some(open) = open { cx.call(local(open), &true); }
                        standing.push(was_at);
                        if new_seen || was_at < last_at { moved = true; }
                        last_at = was_at;
                        // Only a row whose item changed hears of it, and
                        // only one whose place changed, of that.
                        if changed { cx.call(local(set), value); }
                        if was_at != at { cx.call(local(place), &at); }
                    }
                    None => {
                        new_seen = true;
                        standing.push(usize::MAX / 2 + mounted);
                        mounted += 1;
                        // What was just before the anchor: the row's top
                        // elements will be what comes between it and the
                        // anchor.
                        let before = graph::with(|g| g.prev_sibling(anchor)).flatten();
                        let (child, (set, place, open)) = scope_raw(cx, this, |scoped| {
                            // SAFETY: as in `Sub::deref`.
                            let sub = unsafe { &mut *(scoped as *mut _ as *mut Sub<'_, 'b>) };
                            let item = sub.input(value.clone());
                            let index = sub.input(at);
                            let set = sub.handler(move |cx, v: &V| if cx[item] != *v { cx[item] = v.clone() });
                            let place = sub.handler(move |cx, at: &usize| cx.set(index, *at));
                            let shown = leave.map(|_| sub.input(true));
                            let open = shown.map(|shown| sub.handler(move |cx, on: &bool| if cx[shown] != *on { cx[shown] = *on }));
                            // Rows that come after the first build ease in.
                            let presence = match (leave, shown) {
                                (Some(motion), Some(shown)) => {
                                    let open = sub.derive(move |cx| cx[shown]);
                                    let start = (now > 1).then_some(0.0);
                                    let progress = sub.animated_from(start, move |cx| if cx[shown] { 1.0 } else { 0.0 }, move |_| motion.ms());
                                    let key = key.clone();
                                    sub.effect(move |cx| !cx[shown] && cx[progress] <= 0.0, move |cx, out| if out {
                                        if let Some(row) = rows.borrow_mut().get_mut(&key) { row.landed = true; }
                                        cx[landed] += 1;
                                    });
                                    Presence(Some((open, progress)))
                                }
                                _ => Presence(None),
                            };
                            with_contexts(contexts.clone(), || with_part_owner(owner, || with_id_scope(ids, || {
                                let view = row(Row { cx: &mut *sub, item, index, presence });
                                with_insert(Some((parent, anchor)), || mount_view(sub, view, parent));
                            })));
                            // SAFETY: the row's handlers are kept with its scope
                            // (`RowState`) and called only while it stands.
                            unsafe { (erase::<_, crate::rx::HandlerId<V>>(set), erase::<_, crate::rx::HandlerId<usize>>(place), open.map(|o| erase::<_, crate::rx::HandlerId<bool>>(o))) }
                        });
                        // SAFETY: the row's scope is disposed with the region.
                        let child: Child<'static> = unsafe { erase(child) };
                        // The row's top elements: the run it mounted just
                        // before the anchor, walked back from it (as long as
                        // the row, not the list).
                        let tops: Vec<El> = graph::with(|g| {
                            let mut tops = Vec::new();
                            let mut at = g.prev_sibling(anchor);
                            while let Some(el) = at && Some(el) != before {
                                tops.push(el);
                                at = g.prev_sibling(el);
                            }
                            tops.reverse();
                            tops
                        }).unwrap_or_default();
                        rows.borrow_mut().insert(key.clone(), RowState { child, set, open, leaving: false, landed: false, place, tops, value: value.clone(), at, seen: now });
                    }
                }
            }
            // The rows' elements in the items' order, when something moved:
            // the longest run already in order stays, the rest move (one
            // row moved is one move, not a move per row).
            if moved {
                let stays = in_order(&standing);
                let rows = rows.borrow();
                graph::with(|g| {
                    let mut next = Some(anchor);
                    for (i, (key, _)) in items.iter().enumerate().rev() {
                        let Some(row) = rows.get(key) else { continue };
                        if !stays[i] {
                            for &el in row.tops.iter().rev() { g.move_before(el, next); next = Some(el); }
                        } else if let Some(&first) = row.tops.first() {
                            next = Some(first);
                        }
                    }
                });
            }
        });
    })))
}

/// A row of a delta region: its scope, its handlers and its top elements.
struct DeltaRow {
    child: Child<'static>,
    open: Option<crate::rx::HandlerId<bool>>,
    leaving: bool,
    landed: bool,
    place: crate::rx::HandlerId<usize>,
    tops: Vec<El>,
    at: usize,
}

/// A region over a list kept per changed key (`Order`: a selection, a
/// group): each update reads the keys that changed since the last
/// (`changed_since`), mounts those that came in before the row of the key
/// after them, drops those that went, and moves only a key whose place
/// changed. `rows(S ⊕ δS) = rows(S) ⊕ map(row, δS)` (FAMILIES_UI.md §4.2):
/// the rows that stay are not visited. Each row's item is its key.
pub(crate) fn delta_region<'b, K: Ord + Clone + 'static>(order: Box<dyn lists::Order<'b, K> + 'b>, row: RowFn<'b, K>, leave: Option<crate::motion::Motion>) -> View<'b> {
    View(Inner::Keyed(Box::new(move |cx: &mut Ui<'b>, parent: El, anchor: El| {
        let this = cx.this();
        let ids = ID_SCOPE.with(|s| s.get());
        let owner = PART_OWNER.with(|o| o.get());
        let contexts = CONTEXTS.with(|c| c.borrow().clone());
        let row = cx.alloc(row);
        let order: &'b dyn lists::Order<'b, K> = &**cx.alloc(order);
        let rows: &'b RefCell<BTreeMap<K, DeltaRow>> = cx.alloc(RefCell::new(BTreeMap::new()));
        let since: &'b core::cell::Cell<u64> = cx.alloc(core::cell::Cell::new(0));
        let update: &'b core::cell::Cell<u64> = cx.alloc(core::cell::Cell::new(0));
        let landed: Input<'b, u64> = cx.input(0);
        cx.rule_effect(move |cx| (order.stamp(cx), cx[landed]), move |cx, _| {
            let now = update.get() + 1;
            update.set(now);
            let done: Vec<K> = rows.borrow().iter().filter(|(_, row)| row.leaving && row.landed).map(|(k, _)| k.clone()).collect();
            for key in done {
                if let Some(row) = { let r = rows.borrow_mut().remove(&key); r } { cx.dispose(unsafe { erase::<_, Child<'b>>(row.child) }); }
            }
            let (changed, count) = order.changed(cx, since.get());
            since.set(count);
            let changed: Vec<K> = match changed {
                Some(keys) => keys,
                // Not known: every row and every key shown.
                None => {
                    let mut all = order.keys(cx);
                    all.extend(rows.borrow().keys().cloned());
                    all.sort();
                    all.dedup();
                    all
                }
            };
            // Where each changed key stands now; those gone go first, before
            // new rows mount (as in `region`).
            let mut shown: Vec<K> = Vec::new();
            let mut places: BTreeMap<K, Option<K>> = BTreeMap::new();
            let mut structural = false;
            for key in changed {
                match order.next(cx, &key) {
                    Some(next) => { places.insert(key.clone(), next); shown.push(key); }
                    None => {
                        let gone = rows.borrow().get(&key).is_some_and(|row| !row.leaving);
                        if !gone { continue; }
                        structural = true;
                        match leave {
                            Some(_) => {
                                let open = {
                                    let mut rows = rows.borrow_mut();
                                    let row = rows.get_mut(&key).expect("a gone row is a row");
                                    row.leaving = true;
                                    row.open
                                };
                                if let Some(open) = open { cx.call(local(open), &false); }
                            }
                            None => if let Some(row) = { let r = rows.borrow_mut().remove(&key); r } { cx.dispose(unsafe { erase::<_, Child<'b>>(row.child) }); },
                        }
                    }
                }
            }
            // Last first: each key's next row is in place when it is placed.
            order.sort(cx, &mut shown);
            for key in shown.iter().rev() {
                // The element the row goes before: the first top of the next
                // row that has one, else the region's end.
                let before_el = {
                    let rows = rows.borrow();
                    let mut next = places.get(key).cloned().flatten();
                    loop {
                        match next {
                            None => break anchor,
                            Some(n) => match rows.get(&n).and_then(|row| row.tops.first().copied()) {
                                Some(el) => break el,
                                None => next = match places.get(&n) { Some(p) => p.clone(), None => order.next(cx, &n).flatten() },
                            },
                        }
                    }
                };
                let existing = rows.borrow_mut().get_mut(key).map(|row| {
                    if row.leaving { row.leaving = false; row.landed = false; }
                    (row.open, row.tops.clone())
                });
                match existing {
                    Some((open, tops)) => {
                        if let Some(open) = open { cx.call(local(open), &true); }
                        // Moved only where it no longer stands just before.
                        let Some(&last) = tops.last() else { continue };
                        let after = graph::with(|g| g.next_sibling(last)).flatten();
                        if after != Some(before_el) {
                            structural = true;
                            graph::with(|g| { let mut next = Some(before_el); for &el in tops.iter().rev() { g.move_before(el, next); next = Some(el); } });
                        }
                    }
                    None => {
                        structural = true;
                        let before = graph::with(|g| g.prev_sibling(before_el)).flatten();
                        let (child, (place, open)) = scope_raw(cx, this, |scoped| {
                            // SAFETY: as in `Sub::deref`.
                            let sub = unsafe { &mut *(scoped as *mut _ as *mut Sub<'_, 'b>) };
                            let item = sub.input(key.clone());
                            let index = sub.input(0usize);
                            let place = sub.handler(move |cx, at: &usize| cx.set(index, *at));
                            let shown = leave.map(|_| sub.input(true));
                            let open = shown.map(|shown| sub.handler(move |cx, on: &bool| if cx[shown] != *on { cx[shown] = *on }));
                            let presence = match (leave, shown) {
                                (Some(motion), Some(shown)) => {
                                    let open = sub.derive(move |cx| cx[shown]);
                                    let start = (now > 1).then_some(0.0);
                                    let progress = sub.animated_from(start, move |cx| if cx[shown] { 1.0 } else { 0.0 }, move |_| motion.ms());
                                    let key = key.clone();
                                    sub.effect(move |cx| !cx[shown] && cx[progress] <= 0.0, move |cx, out| if out {
                                        if let Some(row) = rows.borrow_mut().get_mut(&key) { row.landed = true; }
                                        cx[landed] += 1;
                                    });
                                    Presence(Some((open, progress)))
                                }
                                _ => Presence(None),
                            };
                            with_contexts(contexts.clone(), || with_part_owner(owner, || with_id_scope(ids, || {
                                let view = row(Row { cx: &mut *sub, item, index, presence });
                                with_insert(Some((parent, before_el)), || mount_view(sub, view, parent));
                            })));
                            // SAFETY: as in `region`: kept with the row's scope.
                            unsafe { (erase::<_, crate::rx::HandlerId<usize>>(place), open.map(|o| erase::<_, crate::rx::HandlerId<bool>>(o))) }
                        });
                        let child: Child<'static> = unsafe { erase(child) };
                        let tops: Vec<El> = graph::with(|g| {
                            let mut tops = Vec::new();
                            let mut at = g.prev_sibling(before_el);
                            while let Some(el) = at && Some(el) != before {
                                tops.push(el);
                                at = g.prev_sibling(el);
                            }
                            tops.reverse();
                            tops
                        }).unwrap_or_default();
                        rows.borrow_mut().insert(key.clone(), DeltaRow { child, open, leaving: false, landed: false, place, tops, at: usize::MAX });
                    }
                }
            }
            // Places: a change of rows moves those after it (a write only
            // where a row's place changed, so only its readers re-run).
            if structural {
                for (i, key) in order.keys(cx).iter().enumerate() {
                    let call = rows.borrow_mut().get_mut(key).and_then(|row| (row.at != i).then(|| { row.at = i; row.place }));
                    if let Some(place) = call { cx.call(local(place), &i); }
                }
            }
        });
    })))
}

/// What a [`Row::presence`] knows of a row's coming and going: whether it
/// is in, and its progress, from the region's `.presence(motion)`. A row of
/// a region without one is always in.
#[derive(Clone, Copy)]
pub struct Presence<'b>(Option<(Derived<'b, bool>, Derived<'b, f32>)>);

impl<'b> Presence<'b> {
    /// Always in: a row of a region that does not animate its rows.
    pub(crate) const IN: Presence<'b> = Presence(None);
    /// 0 when out, 1 when in; eases between them over the motion token's
    /// duration.
    pub fn progress<'c>(&self, cx: &Ctx<'c>) -> f32 where 'b: 'c { self.0.map_or(1.0, |(_, progress)| cx[progress]) }
    /// Whether it is on its way out: still shown, but to be inert (no
    /// pointer, focus or reading).
    pub fn leaving<'c>(&self, cx: &Ctx<'c>) -> bool where 'b: 'c { self.0.is_some_and(|(open, _)| !cx[open]) }
}

/// What [`show`] branches on: a `bool` (no payload), an `Option<T>` (the
/// payload is `then`'s item) or a `Result<T, E>` (`then` gets the value,
/// `otherwise` the error: an error boundary, errors as values).
pub trait Branch: PartialEq + Clone + 'static {
    /// `then`'s item.
    type Then: PartialEq + Clone + 'static;
    /// `otherwise`'s item.
    type Else: PartialEq + Clone + 'static;
    /// Which branch, with its item.
    fn branch(&self) -> Result<Self::Then, Self::Else>;
}

impl Branch for bool {
    type Then = ();
    type Else = ();
    fn branch(&self) -> Result<(), ()> { if *self { Ok(()) } else { Err(()) } }
}

impl<T: PartialEq + Clone + 'static> Branch for Option<T> {
    type Then = T;
    type Else = ();
    fn branch(&self) -> Result<T, ()> { self.clone().ok_or(()) }
}

impl<T: PartialEq + Clone + 'static, E: PartialEq + Clone + 'static> Branch for Result<T, E> {
    type Then = T;
    type Else = E;
    fn branch(&self) -> Result<T, E> { self.clone() }
}

/// A branch shown while `when` says so ([`Branch`]): `.then(row)` while it
/// holds (is `Some`, is `Ok`), `.otherwise(row)` while it does not. A
/// branch is built when it comes and its state goes when it hides; a new
/// payload within a branch updates its row's item. With
/// `.presence(motion)` a branch eases in and stays while it eases out
/// ([`Row::presence`]).
///
/// ```ignore
/// show(move |cx| cx[open]).then(|Row { cx, .. }| panel(cx))
/// show(move |cx| cx[selected]).then(|Row { cx, item, .. }| details(cx, item))
/// show(move |cx| cx[profile].clone()).then(ok_view).otherwise(|Row { item, .. }| error_view(item))
/// ```
pub fn show<'b, C: Branch>(when: impl Fn(&Ctx<'b>) -> C + 'b) -> Show<'b, C> {
    Show { when: Box::new(when), then: None, otherwise: None, presence: None }
}

/// A branch being built ([`show`]).
pub struct Show<'b, C: Branch> {
    when: Box<dyn Fn(&Ctx<'b>) -> C + 'b>,
    then: Option<RowFn<'b, C::Then>>,
    otherwise: Option<RowFn<'b, C::Else>>,
    presence: Option<crate::motion::Motion>,
}

impl<'b, C: Branch> Show<'b, C> {
    /// Shown while `when` holds, its row's item the payload.
    pub fn then(mut self, row: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, C::Then>) -> View<'c> + 'b) -> Self { self.then = Some(Box::new(row)); self }
    /// Shown while it does not, its row's item the error for a `Result`.
    pub fn otherwise(mut self, row: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, C::Else>) -> View<'c> + 'b) -> Self { self.otherwise = Some(Box::new(row)); self }
    /// Each branch eases in when it comes and stays while it eases out,
    /// over `motion`'s duration (none under reduced motion).
    pub fn presence(mut self, motion: crate::motion::Motion) -> Self { self.presence = Some(motion); self }
}

impl<'b, C: Branch> From<Show<'b, C>> for View<'b> {
    fn from(s: Show<'b, C>) -> View<'b> {
        let Show { when, then, otherwise, presence } = s;
        view(move |cx| {
            // Computed once, read by both branches.
            let now = cx.derive(when);
            let mut branches = Vec::new();
            if let Some(then) = then {
                branches.push(region_erased::<(), C::Then>(Box::new(move |cx| cx[now].branch().ok().map(|t| (((), 0), t)).into_iter().collect()), then, presence));
            }
            if let Some(otherwise) = otherwise {
                branches.push(region_erased::<(), C::Else>(Box::new(move |cx| cx[now].branch().err().map(|e| (((), 0), e)).into_iter().collect()), otherwise, presence));
            }
            View(Inner::Many(branches))
        })
    }
}

impl<'b, C: Branch> IntoView<'b> for Show<'b, C> { fn into_view(self) -> View<'b> { self.into() } }

