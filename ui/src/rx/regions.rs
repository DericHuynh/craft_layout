//! Regions: views that come and go (`keyed`, `each`, `show`, `when`,
//! `presence`), portals and components.

#[allow(unused_imports)]
use super::*;

/// `view` in the overlay layer, above the window's content (a popover's
/// panel, a dialog); it goes with the scope that mounted it.
pub fn portal<'b>(view: impl IntoView<'b>) -> View<'b> { View(Inner::Portal(Box::new(view.into_view()))) }

/// A component as a view: `view(counter)` mounts `counter` in this scope.
pub fn view<'b>(component: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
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
/// `keyed(items, |Row { cx, item, .. }| plain(&cx[item].name).into())`; a rule
/// that should follow the item's changes reads it the same way
/// (`text(move |cx| cx[item].name.clone())`).
/// (One argument, not two: a closure taking the context and the item
/// separately loses the implied bound that the parent outlives the row
/// once it puts a parent value in the row's view, and rustc then asks for
/// `'b: 'static`; named types, split lifetimes and turbofish do not help.)
pub struct Row<'a, 'c, 'b, T: 'static> {
    pub cx: &'a mut Sub<'c, 'b>,
    pub item: &'c Input<'static, T>,
    /// Where the row stands, from 0, as Solid's `For` index: it follows the
    /// list as rows move, and its readers re-run only when this row's place
    /// changes (`text(move |cx| format!("{}.", cx[index] + 1))`).
    pub index: &'c Input<'static, usize>,
}

/// The one region primitive: a row per `(key, item)`, each its own scope,
/// kept while its key is, getting its item as a cell that follows it. A key
/// that repeats keeps a row per occurrence: the first 1 of `[1, 1, 2]` is
/// the first 1 of `[2, 1, 1, 1]`.
pub fn keyed<'b, K: Ord + Clone + 'static, V: PartialEq + Clone + 'static, I: IntoIterator<Item = (K, V)>>(
    items: impl Fn(&Ctx) -> I + 'b,
    row: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, V>) -> View<'c> + 'b,
) -> View<'b> {
    region(move |cx| counted(items(cx)), row)
}

/// `(key, item)` pairs with each key's occurrence: the region's row keys.
fn counted<K: Ord + Clone, V>(pairs: impl IntoIterator<Item = (K, V)>) -> Vec<((K, u32), V)> {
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
    set: craft_reactive::HandlerId<V>,
    /// Moves the row's index cell.
    place: craft_reactive::HandlerId<usize>,
    tops: Vec<El>,
    value: V,
    at: usize,
    seen: u64,
}

/// A region's items rule, erased.
type Items<'b, K, V> = Box<dyn Fn(&Ctx) -> Vec<((K, u32), V)> + 'b>;
/// A region's row builder, erased.
type RowFn<'b, V> = Box<dyn for<'a, 'c> Fn(Row<'a, 'c, 'b, V>) -> View<'c> + 'b>;

/// `keyed`'s region, over items already keyed by occurrence. The closures
/// are boxed here, so the region's code is one per key and item type, not
/// one per call site.
fn region<'b, K: Ord + Clone + 'static, V: PartialEq + Clone + 'static>(
    items: impl Fn(&Ctx) -> Vec<((K, u32), V)> + 'b,
    row: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, V>) -> View<'c> + 'b,
) -> View<'b> {
    region_erased::<K, V>(Box::new(items), Box::new(row))
}

fn region_erased<'b, K: Ord + Clone + 'static, V: PartialEq + Clone + 'static>(items: Items<'b, K, V>, row: RowFn<'b, V>) -> View<'b> {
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
        cx.rule_effect(move |cx| items(cx), move |cx, items| {
            let now = update.get() + 1;
            update.set(now);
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
            let gone: Vec<(K, u32)> = rows.borrow().iter().filter(|(_, row)| row.seen != now).map(|(k, _)| k.clone()).collect();
            for key in gone {
                if let Some(row) = rows.borrow_mut().remove(&key) { cx.dispose_scope(row.child); }
            }
            for (at, (key, value)) in items.iter().enumerate() {
                let existing = rows.borrow_mut().get_mut(key).map(|row| {
                    let (was_at, changed) = (row.at, row.value != *value);
                    row.at = at;
                    if changed { row.value = value.clone(); }
                    (row.set, row.place, was_at, changed)
                });
                match existing {
                    Some((set, place, was_at, changed)) => {
                        standing.push(was_at);
                        if new_seen || was_at < last_at { moved = true; }
                        last_at = was_at;
                        // Only a row whose item changed hears of it, and
                        // only one whose place changed, of that.
                        if changed { cx.call(set, value); }
                        if was_at != at { cx.call(place, &at); }
                    }
                    None => {
                        new_seen = true;
                        standing.push(usize::MAX / 2 + mounted);
                        mounted += 1;
                        // What was just before the anchor: the row's top
                        // elements will be what comes between it and the
                        // anchor.
                        let before = graph::with(|g| g.prev_sibling(anchor)).flatten();
                        let (child, (set, place)) = cx.scope_in(this, |scoped| {
                            let item = scoped.input(value.clone());
                            let index = scoped.input(at);
                            let set = scoped.handler(move |cx, v: &V| if cx[item] != *v { cx[item] = v.clone() });
                            let place = scoped.handler(move |cx, at: &usize| cx.set(index, *at));
                            // SAFETY: as in `Sub::deref`.
                            let sub = unsafe { &mut *(scoped as *mut _ as *mut Sub<'_, 'b>) };
                            with_contexts(contexts.clone(), || with_part_owner(owner, || with_id_scope(ids, || {
                                let view = row(Row { cx: &mut *sub, item, index });
                                with_insert(Some((parent, anchor)), || mount_view(sub, view, parent));
                            })));
                            (set, place)
                        });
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
                        rows.borrow_mut().insert(key.clone(), RowState { child, set, place, tops, value: value.clone(), at, seen: now });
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

/// A branch while `f` gives `Some`, with its payload as the row's item; it
/// is rebuilt only when it comes and goes.
pub fn when<'b, T: PartialEq + Clone + 'static>(f: impl Fn(&Ctx) -> Option<T> + 'b, then: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, T>) -> View<'c> + 'b) -> View<'b> {
    keyed(move |cx| f(cx).map(|t| ((), t)), then)
}

/// What a [`presence`] branch knows of its coming and going.
pub struct Presence<'b> {
    open: &'b Derived<'static, bool>,
    progress: &'b Derived<'static, f32>,
}

impl Presence<'_> {
    /// 0 when out, 1 when in; eases between them over the motion token's
    /// duration.
    pub fn progress(&self, cx: &Ctx) -> f32 { cx[self.progress] }
    /// Whether it is on its way out: still shown, but to be inert (no
    /// pointer, focus or reading).
    pub fn leaving(&self, cx: &Ctx) -> bool { !cx[self.open] }
}

/// Shows `children` while `when` holds, as [`show`], but keeps them mounted
/// while they leave: their [`Presence`] eases from 1 to 0 over `motion`'s
/// duration (none under reduced motion), and they unmount when it lands.
/// Showing again while leaving keeps them, easing back in.
pub fn presence<'b>(when: impl Fn(&Ctx) -> bool + 'b, motion: crate::motion::Motion, children: impl for<'c> Fn(&mut Sub<'c, 'b>, &'b Presence<'b>) -> View<'c> + 'b) -> View<'b> {
    view(move |cx| {
        let open = cx.derive(when);
        let progress = cx.animated_with(move |cx| if cx[open] { 1.0 } else { 0.0 }, move || motion.ms());
        let mounted = cx.derive(move |cx| cx[open] || cx[progress] > 0.0);
        let presence: &'b Presence<'b> = cx.alloc(Presence { open, progress });
        let children = cx.alloc(children);
        show(move |cx| cx[mounted], move |cx| children(cx, presence))
    })
}

/// An error boundary (Solid's `Errored`, with errors as values): `ok`'s view
/// while `f` gives `Ok`, `failed`'s while it gives `Err`, each with the
/// value as its row's item. Switching branch builds the other afresh, as a
/// retry shows the content again; a new value within a branch updates its
/// item. Rules pass an error up with `?`.
///
/// ```ignore
/// errored(move |cx| cx[profile.value].clone().unwrap_or(Ok(Profile::default())),
///     |Row { cx, item, .. }| text(move |cx| cx[item].name.clone()).into(),
///     |Row { cx, item, .. }| row().child(text(move |cx| cx[item].to_string()))
///         .child(Button::new("Retry").on_click(move |cx| profile.reload(cx.ctx()))).into())
/// ```
pub fn errored<'b, T: PartialEq + Clone + 'static, E: PartialEq + Clone + 'static>(
    f: impl Fn(&Ctx) -> Result<T, E> + 'b,
    ok: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, T>) -> View<'c> + 'b,
    failed: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, E>) -> View<'c> + 'b,
) -> View<'b> {
    view(move |cx| {
        // Computed once, read by both branches.
        let result = cx.derive(f);
        View(Inner::Many(alloc::vec![
            when(move |cx| cx[result].clone().ok(), ok),
            when(move |cx| cx[result].clone().err(), failed),
        ]))
    })
}

/// `count` rows, the `i`-th built by `row(cx, i)` (Solid 2.0's `Repeat`):
/// rows are by position, with no keys or diffing; a smaller count drops
/// the last rows, a larger one adds rows after them (a skeleton list, a
/// row of stars).
pub fn repeat<'b>(count: impl Fn(&Ctx) -> usize + 'b, row: impl for<'c> Fn(&mut Sub<'c, 'b>, usize) -> View<'c> + 'b) -> View<'b> {
    keyed(move |cx| (0..count(cx)).map(|i| (i, i)), move |Row { cx, item, .. }| {
        let i = *cx.ctx().untracked(item);
        row(cx, i)
    })
}

/// `then` while `when` holds; its state goes when it hides.
pub fn show<'b>(when_: impl Fn(&Ctx) -> bool + 'b, then: impl for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b) -> View<'b> {
    when(move |cx| when_(cx).then_some(()), move |row| then(row.cx))
}

/// A row per element of `items` (any iterator: a `Vec`, a range, a
/// filtered `iter()`), keyed by `key`: a row keeps its scope and state
/// while its key stays in the list. See [`Row`] for reading and editing
/// the item.
///
/// ```ignore
/// column().each(move |cx| cx[tasks].clone(), |t| t.id, |Row { cx, item, .. }| {
///     text(move |cx| cx[item].title.clone()).into()
/// })
/// ```
pub fn each<'b, K: Ord + Clone + 'static, V: PartialEq + Clone + 'static, I: IntoIterator<Item = V>>(
    items: impl Fn(&Ctx) -> I + 'b,
    key: impl Fn(&V) -> K + 'b,
    row: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, V>) -> View<'c> + 'b,
) -> View<'b> {
    region(move |cx| counted(items(cx).into_iter().map(|v| (key(&v), v))), row)
}
