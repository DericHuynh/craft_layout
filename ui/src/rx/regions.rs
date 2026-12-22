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

/// One child scope keyed by a reactive value. Equal keys keep the child,
/// including local state and focus. Changing the key disposes the old
/// child and runs `build` in a fresh scope. Keep persistent state above
/// this call. For changes to a property alone use a rule like `style_with`.
///
/// ```
/// use craft_ui::prelude::*;
/// #[view]
/// fn panel(cx: &mut Ui) {
///     let page = cx.input(1u32);
///     dynamic_element(move |cx| cx[page], |_, n| label(Text::data(n.to_string())))
/// }
/// ```
pub fn dynamic<'b, K: Ord + Clone + 'static>(
    key: impl Fn(&Ctx<'b>) -> K + 'b,
    build: impl for<'c> Fn(&mut Sub<'c, 'b>, K) -> View<'c> + 'b,
) -> View<'b> {
    #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
    let (key, build) = {
        let site = craft_planes::hot::Boundary::default();
        let probe = site.clone();
        (move |cx: &Ctx<'b>| (craft_planes::hot::call(|| key(cx)), probe.key()), (site, build))
    };
    region(move |cx| {
        let k = key(cx);
        vec![((k.clone(), 0), k)]
    }, move |Row { cx, item, .. }| {
        let key = cx.untracked(item).clone();
        #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
        return build.0.build(|| (build.1)(cx, key.0));
        #[cfg(not(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm"))))]
        build(cx, key)
    }, None)
}

/// A replayable child for structural edits. Keep state you want to preserve
/// in the parent. In native debug builds with `hot-reload`, changing the
/// builder replaces its child scope on the next settle. Other builds keep
/// the child for the lifetime of this region.
pub fn live_view<'b>(
    build: impl for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b,
) -> View<'b> {
    dynamic(|_| (), move |cx, ()| build(cx))
}

/// [`dynamic`] for builders that return an [`Element`] directly.
pub fn dynamic_element<'b, K: Ord + Clone + 'static>(
    key: impl Fn(&Ctx<'b>) -> K + 'b,
    build: impl for<'c> Fn(&mut Sub<'c, 'b>, K) -> Element<'c> + 'b,
) -> View<'b> {
    dynamic(key, move |cx, k| build(cx, k).into_view())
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
    /// The row's scope, for building its view.
    pub cx: &'a mut Sub<'c, 'b>,
    /// The row's item, read as a cell.
    pub item: Input<'c, T>,
    /// Where the row stands, from 0, as Solid's `For` index: it follows the
    /// list as rows move, and its readers re-run only when this row's place
    /// changes (`text(move |cx| Text::data(format!("{}.", cx[index] + 1)))`).
    pub index: RowIndex<'c>,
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
    /// Its key left the items but still names an entry (`KeepIn`): kept,
    /// hidden, to show again.
    kept: bool,
    tops: Vec<El>,
    value: V,
    at: usize,
    seen: u64,
}

/// Whether a key that left a region's items still names an entry of the
/// collection behind them (a page of a selection, a whole collection):
/// its row is then kept, hidden, as a delta region keeps its rows
/// (`KEEP`), and goes when the entry does.
pub(crate) struct KeepIn<'b, K> {
    has: Box<dyn Fn(&Ctx<'b>, &K) -> bool + 'b>,
    changed: Box<dyn Fn(&Ctx<'b>, u64) -> (Option<Vec<K>>, u64) + 'b>,
}

impl<'b, K: Ord + Clone + 'static> KeepIn<'b, K> {
    /// The entries of `source`.
    pub(crate) fn entries<V: 'static>(source: Keyed<'b, K, V>) -> Self {
        KeepIn { has: Box::new(move |cx, k| cx.get(source, k).is_some()), changed: Box::new(move |cx, since| cx.changed_since(source, since)) }
    }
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
    region_erased::<K, V>(Box::new(items), Box::new(row), leave, None)
}

/// `region`, its rows kept while their keys name entries (`KeepIn`).
pub(crate) fn region_kept<'b, K: Ord + Clone + 'static, V: PartialEq + Clone + 'static>(
    items: impl Fn(&Ctx<'b>) -> Vec<((K, u32), V)> + 'b,
    row: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, V>) -> View<'c> + 'b,
    leave: Option<crate::motion::Motion>,
    keep: Option<KeepIn<'b, K>>,
) -> View<'b> {
    region_erased::<K, V>(Box::new(items), Box::new(row), leave, keep)
}

fn region_erased<'b, K: Ord + Clone + 'static, V: PartialEq + Clone + 'static>(items: Items<'b, K, V>, row: RowFn<'b, V>, leave: Option<crate::motion::Motion>, keep: Option<KeepIn<'b, K>>) -> View<'b> {
    View(Inner::Keyed(Box::new(move |cx: &mut Ui<'b>, parent: El, anchor: El| {
        let this = cx.this();
        // Rows mount later, from the effect: under the id scope and the
        // theme here.
        let here = Here::capture();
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
        let keep: Option<&'b KeepIn<'b, K>> = keep.map(|k| &*cx.alloc(k));
        // Kept rows' keys, the longest kept first (some may be shown again
        // since), how many are kept, the most rows shown at once, and the
        // source's count when kept rows were last checked against it.
        let kept: &'b RefCell<(alloc::collections::VecDeque<(K, u32)>, usize)> = cx.alloc(RefCell::new((alloc::collections::VecDeque::new(), 0)));
        let peak: &'b core::cell::Cell<usize> = cx.alloc(core::cell::Cell::new(0));
        let source_since: &'b core::cell::Cell<u64> = cx.alloc(core::cell::Cell::new(0));
        // A row that left: kept, hidden, while its key names an entry; else
        // it goes.
        let retire = move |cx: &mut Ctx<'b>, key: (K, u32)| {
            if let Some(keep) = keep && (keep.has)(cx, &key.0) {
                let tops = {
                    let mut rows = rows.borrow_mut();
                    let Some(row) = rows.get_mut(&key) else { return };
                    row.kept = true;
                    row.leaving = false;
                    row.landed = false;
                    row.tops.clone()
                };
                graph::with(|g| for &el in &tops { g.set_kept(el, true) });
                let mut kept = kept.borrow_mut();
                kept.0.push_back(key);
                kept.1 += 1;
                return;
            }
            if let Some(row) = { let r = rows.borrow_mut().remove(&key); r } { cx.dispose(unsafe { erase::<_, Child<'b>>(row.child) }); }
        };
        // Follows the source too: a kept row whose entry goes goes before
        // its rules read the entry gone (this rule, its owner, runs first).
        cx.rule_effect(move |cx| (items(cx), cx[landed], keep.map(|k| (k.changed)(cx, u64::MAX).1)), move |cx, (items, _, _)| {
            let now = update.get() + 1;
            update.set(now);
            if let Some(keep) = keep {
                let (changed, count) = (keep.changed)(cx, source_since.get());
                source_since.set(count);
                if kept.borrow().1 > 0 {
                    let candidates: Vec<(K, u32)> = match changed {
                        Some(keys) => { let rows = rows.borrow(); keys.into_iter().flat_map(|k| rows.range((k.clone(), 0)..=(k, u32::MAX)).filter(|(_, row)| row.kept).map(|(k, _)| k.clone()).collect::<Vec<_>>()).collect() }
                        None => rows.borrow().iter().filter(|(_, row)| row.kept).map(|(k, _)| k.clone()).collect(),
                    };
                    for key in candidates {
                        if (keep.has)(cx, &key.0) { continue; }
                        if let Some(row) = { let r = rows.borrow_mut().remove(&key); r } {
                            kept.borrow_mut().1 -= 1;
                            cx.dispose(unsafe { erase::<_, Child<'b>>(row.child) });
                        }
                    }
                }
            }
            let done: Vec<(K, u32)> = rows.borrow().iter().filter(|(_, row)| row.leaving && row.landed).map(|(k, _)| k.clone()).collect();
            for key in done { retire(cx, key); }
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
            let gone: Vec<(K, u32)> = rows.borrow().iter().filter(|(_, row)| row.seen != now && !row.leaving && !row.kept).map(|(k, _)| k.clone()).collect();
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
                    None => retire(cx, key),
                }
            }
            // Past what is kept, the longest kept rows go.
            loop {
                let key = {
                    let mut kept = kept.borrow_mut();
                    peak.set(peak.get().max(rows.borrow().len() - kept.1));
                    if kept.1 <= KEEP.max(peak.get()) { break; }
                    let Some(key) = kept.0.pop_front() else { break };
                    key
                };
                if !rows.borrow().get(&key).is_some_and(|row| row.kept) { continue; }
                kept.borrow_mut().1 -= 1;
                if let Some(row) = { let r = rows.borrow_mut().remove(&key); r } { cx.dispose(unsafe { erase::<_, Child<'b>>(row.child) }); }
            }
            for (at, (key, value)) in items.iter().enumerate() {
                let existing = rows.borrow_mut().get_mut(key).map(|row| {
                    // Back while leaving: it stays, easing back in.
                    if row.leaving {
                        row.leaving = false;
                        row.landed = false;
                    }
                    // Back from kept: shown again where the items put it.
                    if row.kept {
                        row.kept = false;
                        kept.borrow_mut().1 -= 1;
                        graph::with(|g| for &el in &row.tops { g.set_kept(el, false) });
                        new_seen = true;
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
                            here.within(|| {
                                let view = row(Row { cx: &mut *sub, item, index: index.into(), presence });
                                with_insert(Some((parent, anchor)), || mount_view(sub, here.styled(view), parent));
                            });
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
                        rows.borrow_mut().insert(key.clone(), RowState { child, set, open, leaving: false, landed: false, place, kept: false, tops, value: value.clone(), at, seen: now });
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
    /// Its key left and it is kept, hidden, to show again if the key
    /// comes back (`KEEP`).
    kept: bool,
    /// Its place among the region's rows (`RowPlaces`).
    slot: u32,
    tops: Vec<El>,
}

/// A region over a list kept per changed key (`Order`: a selection, a
/// group): each update reads the keys that changed since the last
/// (`changed_since`), mounts those that came in before the row of the key
/// after them, drops those that went, and moves only a key whose place
/// changed. `rows(S ⊕ δS) = rows(S) ⊕ map(row, δS)` (docs/history/FAMILIES_UI.md §4.2):
/// the rows that stay are not visited. Each row's item is its key.
/// Where a row stands, read as a cell (`cx[index]`): the input its region
/// writes, or, in a region over a list kept per changed key, a cell its
/// region's runs of rows compute when read (a row inserted above a long
/// list moves the rest at once, `RowPlaces`).
#[derive(Clone, Copy)]
pub struct RowIndex<'c>(IndexCell<'c>);

#[derive(Clone, Copy)]
enum IndexCell<'c> {
    Kept(Input<'c, usize>),
    Ran(Derived<'c, usize>),
}

impl<'c> From<Input<'c, usize>> for RowIndex<'c> {
    fn from(h: Input<'c, usize>) -> Self { RowIndex(IndexCell::Kept(h)) }
}

impl<'c> core::ops::Index<RowIndex<'c>> for Ctx<'c> {
    type Output = usize;
    fn index(&self, i: RowIndex<'c>) -> &usize {
        match i.0 { IndexCell::Kept(h) => &self[h], IndexCell::Ran(h) => &self[h] }
    }
}

/// The places of a delta region's rows, in runs (`craft_planes::host::runs`):
/// each row has a slot, and its place is its base plus its run's shift.
/// A row placed or taken out moves those after it by their runs. Each
/// row's index cell reads its run's version (`versions`), bumped when the
/// run's shift, members or bases change: an index nobody reads costs
/// nothing, and one that is read is computed again only with its run.
#[derive(Default)]
struct RowPlaces {
    runs: craft_planes::host::runs::SlotRuns<i64>,
    base: Vec<i64>,
    free: Vec<u32>,
    slots: u32,
    /// Each run's stamp and shift at the last bump.
    seen: Vec<(u32, i64)>,
    /// Runs a row left or joined since the last bump.
    touched: Vec<u32>,
}

impl RowPlaces {
    fn slot(&mut self) -> u32 {
        let s = self.free.pop().unwrap_or_else(|| { self.slots += 1; self.slots - 1 });
        if self.base.len() <= s as usize { self.base.resize(s as usize + 1, 0); }
        s
    }

    fn value(&self, slot: u32) -> i64 { self.base[slot as usize] + self.runs.shift_of(slot) }

    fn placed(&self, slot: u32) -> bool { self.runs.run_of(slot).is_some() }

    /// Places `slot` before `next` (last if `None`).
    fn insert(&mut self, slot: u32, next: Option<u32>) {
        let p = match next { Some(n) => self.value(n), None => self.runs.count(0) as i64 };
        let next = next.filter(|&n| self.placed(n));
        assert!(self.runs.insert_before(0, slot, next), "a row goes before a placed row");
        self.base[slot as usize] = p - self.runs.shift_of(slot);
        if let Some(r) = self.runs.run_of(slot) { self.touched.push(r); }
        if let Some(n) = next {
            let base = &mut self.base;
            self.runs.shift_from(n, 1, |c, by| base[c as usize] += by);
        }
    }

    /// Takes `slot` out of the places.
    fn remove(&mut self, slot: u32) {
        let Some(r) = self.runs.run_of(slot) else { return };
        self.touched.push(r);
        let after = self.runs.next_of(slot);
        let base = &mut self.base;
        self.runs.remove(slot, |c, by| base[c as usize] += by);
        if let Some(a) = after {
            let base = &mut self.base;
            self.runs.shift_from(a, -1, |c, by| base[c as usize] += by);
        }
    }

    /// The runs whose rows' places may have changed since the last call.
    fn bump(&mut self) -> Vec<u32> {
        let mut out = core::mem::take(&mut self.touched);
        if let Some(runs) = self.runs.runs_of(0) {
            for (r, stamp, shift, _) in runs {
                let r = r as usize;
                if self.seen.len() <= r { self.seen.resize(r + 1, (0, 0)); }
                if self.seen[r] != (stamp, shift) { self.seen[r] = (stamp, shift); out.push(r as u32); }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// How many rows whose keys left a keyed list keeps, at least: a key that
/// comes back (a filter undone, a row moved out and in) shows its row
/// again instead of building it anew. Past this, as many as the list
/// ever showed at once (its rows never take more than they took then);
/// the longest kept go first.
const KEEP: usize = 256;

/// The version a kept row's index reads while it has no run.
const UNPLACED: u32 = u32::MAX;

pub(crate) fn delta_region<'b, K: Ord + Clone + 'static>(order: Box<dyn lists::Order<'b, K> + 'b>, row: RowFn<'b, K>, leave: Option<crate::motion::Motion>) -> View<'b> {
    View(Inner::Keyed(Box::new(move |cx: &mut Ui<'b>, parent: El, anchor: El| {
        let this = cx.this();
        let here = Here::capture();
        let row = cx.alloc(row);
        let order: &'b dyn lists::Order<'b, K> = &**cx.alloc(order);
        let rows: &'b RefCell<BTreeMap<K, DeltaRow>> = cx.alloc(RefCell::new(BTreeMap::new()));
        let since: &'b core::cell::Cell<u64> = cx.alloc(core::cell::Cell::new(0));
        let update: &'b core::cell::Cell<u64> = cx.alloc(core::cell::Cell::new(0));
        let spots: &'b RefCell<RowPlaces> = cx.alloc(RefCell::new(RowPlaces::default()));
        let versions: Keyed<'b, u32, u64> = cx.keyed();
        let bumps: &'b core::cell::Cell<u64> = cx.alloc(core::cell::Cell::new(0));
        // The rows that finished leaving since the last update.
        let gone_out: &'b RefCell<Vec<K>> = cx.alloc(RefCell::new(Vec::new()));
        // Kept rows' keys, the longest kept first (some may be shown again
        // since), and how many are kept.
        let kept: &'b RefCell<(alloc::collections::VecDeque<K>, usize)> = cx.alloc(RefCell::new((alloc::collections::VecDeque::new(), 0)));
        // The most rows shown at once.
        let peak: &'b core::cell::Cell<usize> = cx.alloc(core::cell::Cell::new(0));
        let landed: Input<'b, u64> = cx.input(0);
        // The source's count when kept rows were last checked against it.
        let source_since: &'b core::cell::Cell<u64> = cx.alloc(core::cell::Cell::new(0));
        // Follows the source too: a kept row whose key leaves it goes
        // before its rules read the entry gone (this rule, its owner, runs
        // first).
        cx.rule_effect(move |cx| (order.stamp(cx), cx[landed], order.source_stamp(cx)), move |cx, _| {
            let now = update.get() + 1;
            update.set(now);
            // Kept rows whose keys left the source go.
            if kept.borrow().1 > 0 {
                let (changed, count) = order.source_changed(cx, source_since.get());
                source_since.set(count);
                let candidates: Vec<K> = match changed {
                    Some(keys) => keys.into_iter().filter(|k| rows.borrow().get(k).is_some_and(|row| row.kept)).collect(),
                    None => rows.borrow().iter().filter(|(_, row)| row.kept).map(|(k, _)| k.clone()).collect(),
                };
                for key in candidates {
                    if order.in_source(cx, &key) { continue; }
                    if let Some(row) = { let r = rows.borrow_mut().remove(&key); r } {
                        kept.borrow_mut().1 -= 1;
                        spots.borrow_mut().free.push(row.slot);
                        cx.dispose(unsafe { erase::<_, Child<'b>>(row.child) });
                    }
                }
            } else {
                source_since.set(order.source_changed(cx, u64::MAX).1);
            }
            // Rows done leaving: kept, hidden, as rows without motion are,
            // while their keys are in the source (a key shown again eases
            // its row back in); else they go.
            let done: Vec<K> = core::mem::take(&mut *gone_out.borrow_mut()).into_iter().filter(|k| rows.borrow().get(k).is_some_and(|row| row.leaving && row.landed)).collect();
            for key in done {
                if order.in_source(cx, &key) {
                    let tops = {
                        let mut rows = rows.borrow_mut();
                        let row = rows.get_mut(&key).expect("a row done leaving is a row");
                        row.leaving = false;
                        row.landed = false;
                        row.kept = true;
                        row.tops.clone()
                    };
                    graph::with(|g| for &el in &tops { g.set_kept(el, true) });
                    let mut kept = kept.borrow_mut();
                    kept.0.push_back(key);
                    kept.1 += 1;
                    continue;
                }
                if let Some(row) = { let r = rows.borrow_mut().remove(&key); r } {
                    { let mut spots = spots.borrow_mut(); spots.remove(row.slot); spots.free.push(row.slot); }
                    cx.dispose(unsafe { erase::<_, Child<'b>>(row.child) });
                }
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
            // A kept row came back: indices read while out of the places
            // are computed again.
            let mut returned = false;
            for key in changed {
                match order.next(cx, &key) {
                    Some(next) => { places.insert(key.clone(), next); shown.push(key); }
                    None => {
                        let gone = rows.borrow().get(&key).is_some_and(|row| !row.leaving && !row.kept);
                        if !gone { continue; }
                        structural = true;
                        let in_source = order.in_source(cx, &key);
                        match leave {
                            // Gone from the source too: it goes.
                            None if !in_source => if let Some(row) = { let r = rows.borrow_mut().remove(&key); r } {
                                { let mut spots = spots.borrow_mut(); spots.remove(row.slot); spots.free.push(row.slot); }
                                cx.dispose(unsafe { erase::<_, Child<'b>>(row.child) });
                            },
                            // Kept: hidden where it stands, out of the places.
                            None => {
                                let tops = {
                                    let mut rows = rows.borrow_mut();
                                    let row = rows.get_mut(&key).expect("a gone row is a row");
                                    row.kept = true;
                                    spots.borrow_mut().remove(row.slot);
                                    row.tops.clone()
                                };
                                graph::with(|g| for &el in &tops { g.set_kept(el, true) });
                                let mut kept = kept.borrow_mut();
                                kept.0.push_back(key);
                                kept.1 += 1;
                            }
                            Some(_) => {
                                let open = {
                                    let mut rows = rows.borrow_mut();
                                    let row = rows.get_mut(&key).expect("a gone row is a row");
                                    row.leaving = true;
                                    // Out of the places while it leaves.
                                    spots.borrow_mut().remove(row.slot);
                                    row.open
                                };
                                if let Some(open) = open { cx.call(local(open), &false); }
                            }
                        }
                    }
                }
            }
            // Past what is kept, the longest kept rows go.
            loop {
                let key = {
                    let mut kept = kept.borrow_mut();
                    let shown = rows.borrow().len() - kept.1;
                    peak.set(peak.get().max(shown));
                    if kept.1 <= KEEP.max(peak.get()) { break; }
                    let Some(key) = kept.0.pop_front() else { break };
                    key
                };
                let is_kept = rows.borrow().get(&key).is_some_and(|row| row.kept);
                if !is_kept { continue; }
                kept.borrow_mut().1 -= 1;
                if let Some(row) = { let r = rows.borrow_mut().remove(&key); r } {
                    spots.borrow_mut().free.push(row.slot);
                    cx.dispose(unsafe { erase::<_, Child<'b>>(row.child) });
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
                // The row after it, placed: it goes before that one's place.
                let next_slot = places.get(key).cloned().flatten().and_then(|n| rows.borrow().get(&n).map(|row| row.slot));
                let existing = rows.borrow_mut().get_mut(key).map(|row| {
                    if row.leaving { row.leaving = false; row.landed = false; }
                    (row.open, row.tops.clone(), row.slot, core::mem::replace(&mut row.kept, false))
                });
                match existing {
                    Some((open, tops, slot, was_kept)) => {
                        if was_kept {
                            structural = true;
                            returned = true;
                            kept.borrow_mut().1 -= 1;
                            graph::with(|g| for &el in &tops { g.set_kept(el, false) });
                        }
                        {
                            let mut spots = spots.borrow_mut();
                            let next_slot = next_slot.filter(|&n| spots.placed(n));
                            if !spots.placed(slot) || spots.runs.next_of(slot) != next_slot {
                                spots.remove(slot);
                                spots.insert(slot, next_slot);
                            }
                        }
                        // Its run may be one no row has read yet: its index
                        // follows that run's version from now on.
                        if let Some(r) = spots.borrow().runs.run_of(slot) && cx.get(versions, &r).is_none() { cx.insert(versions, r, 0); }
                        if let Some(open) = open { cx.call(local(open), &true); }
                        // Moved only where it no longer stands just before.
                        let Some(&last) = tops.last() else { continue };
                        // (Kept rows between are hidden: where it stands
                        // among them shows nowhere.)
                        let after = graph::with(|g| {
                            let mut at = g.next_sibling(last);
                            while let Some(el) = at && el != before_el && g.is_kept(el) { at = g.next_sibling(el); }
                            at
                        }).flatten();
                        if after != Some(before_el) {
                            structural = true;
                            graph::with(|g| { let mut next = Some(before_el); for &el in tops.iter().rev() { g.move_before(el, next); next = Some(el); } });
                        }
                    }
                    None => {
                        structural = true;
                        // Its place first: its index reads it as it mounts.
                        let slot = {
                            let mut spots = spots.borrow_mut();
                            let slot = spots.slot();
                            let next_slot = next_slot.filter(|&n| spots.placed(n));
                            spots.insert(slot, next_slot);
                            slot
                        };
                        if let Some(r) = spots.borrow().runs.run_of(slot) && cx.get(versions, &r).is_none() { cx.insert(versions, r, 0); }
                        let before = graph::with(|g| g.prev_sibling(before_el)).flatten();
                        let (child, open) = scope_raw(cx, this, |scoped| {
                            // SAFETY: as in `Sub::deref`.
                            let sub = unsafe { &mut *(scoped as *mut _ as *mut Sub<'_, 'b>) };
                            let item = sub.input(key.clone());
                            // Computed when read, again with its run.
                            let index = RowIndex(IndexCell::Ran(sub.derive(move |cx| {
                                let spots = spots.borrow();
                                // Out of the places (kept): computed again
                                // when kept rows come back.
                                match spots.runs.run_of(slot) { Some(r) => { let _ = cx.get(versions, &r); } None => { let _ = cx.get(versions, &UNPLACED); } }
                                spots.value(slot).max(0) as usize
                            })));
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
                                        gone_out.borrow_mut().push(key.clone());
                                        cx[landed] += 1;
                                    });
                                    Presence(Some((open, progress)))
                                }
                                _ => Presence(None),
                            };
                            here.within(|| {
                                let view = row(Row { cx: &mut *sub, item, index: index.into(), presence });
                                with_insert(Some((parent, before_el)), || mount_view(sub, here.styled(view), parent));
                            });
                            // SAFETY: as in `region`: kept with the row's scope.
                            unsafe { open.map(|o| erase::<_, crate::rx::HandlerId<bool>>(o)) }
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
                        rows.borrow_mut().insert(key.clone(), DeltaRow { child, open, leaving: false, landed: false, kept: false, slot, tops });
                    }
                }
            }
            { let shown = rows.borrow().len() - kept.borrow().1; peak.set(peak.get().max(shown)); }
            // Places: the runs whose rows' places changed, their versions
            // bumped (an index read is computed again; one not read costs
            // nothing).
            let _ = structural;
            for r in spots.borrow_mut().bump() {
                bumps.set(bumps.get() + 1);
                cx.insert(versions, r, bumps.get());
            }
            if returned {
                bumps.set(bumps.get() + 1);
                cx.insert(versions, UNPLACED, bumps.get());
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
    Show { when: Box::new(when), then: None, otherwise: None, presence: None, style: StyleRefinement::default() }
}

/// A branch being built ([`show`]).
pub struct Show<'b, C: Branch> {
    when: Box<dyn Fn(&Ctx<'b>) -> C + 'b>,
    then: Option<RowFn<'b, C::Then>>,
    otherwise: Option<RowFn<'b, C::Else>>,
    presence: Option<crate::motion::Motion>,
    /// For whichever branch shows ([`View`]'s style).
    style: StyleRefinement,
}

impl<C: Branch> Styled for Show<'_, C> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, C: Branch> Show<'b, C> {
    /// A branch returning an element directly, e.g. `.then_element(|_| row())`.
    pub fn then_element(self, build: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, C::Then>) -> Element<'c> + 'b) -> Self {
        self.then(move |row| build(row).into_view())
    }
    /// The alternative branch returning an element directly.
    pub fn otherwise_element(self, build: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, C::Else>) -> Element<'c> + 'b) -> Self {
        self.otherwise(move |row| build(row).into_view())
    }
    /// Shown while `when` holds, its row's item the payload.
    pub fn then(mut self, row: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, C::Then>) -> View<'c> + 'b) -> Self { self.then = Some(Box::new(row)); self }
    /// Shown while it does not, its row's item the error for a `Result`.
    pub fn otherwise(mut self, row: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, C::Else>) -> View<'c> + 'b) -> Self { self.otherwise = Some(Box::new(row)); self }
    /// Each branch eases in when it comes and stays while it eases out,
    /// over `motion`'s duration (none under reduced motion).
    pub fn presence(mut self, motion: crate::motion::Motion) -> Self { self.presence = Some(motion); self }
}

impl<'b, C: Branch> crate::rx::Component<'b> for Show<'b, C> {
    fn view(self, _: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> { self.into_component_view() }

    fn into_component_view(self) -> View<'b> {
        // Apply the style to the branch as a whole. An unstyled branch
        // can then defer just its rules without capturing an empty style.
        let Show { when, then, otherwise, presence, style } = self;
        let branch = view(move |cx| {
            // Computed once, read by both branches.
            let now = cx.derive(when);
            let mut branches = Vec::new();
            if let Some(then) = then {
                branches.push(region_erased::<(), C::Then>(Box::new(move |cx| cx[now].branch().ok().map(|t| (((), 0), t)).into_iter().collect()), then, presence, None));
            }
            if let Some(otherwise) = otherwise {
                branches.push(region_erased::<(), C::Else>(Box::new(move |cx| cx[now].branch().err().map(|e| (((), 0), e)).into_iter().collect()), otherwise, presence, None));
            }
            View(Inner::Many(branches))
        });
        if style.is_empty() { branch } else { branch.styled_tops(&style) }
    }
}
