//! Windowed lists, first class: a list keeps the height of every row it
//! shows in one tree (`craft_planes::host::Measured`, docs/history/FAMILIES_UI.md
//! §4.3), and mounts only the rows meeting its viewport.
//!
//! - **Rows by place, keys from the order.** The tree holds heights by
//!   place: a measured row is a piece with its key, and every run of rows
//!   not measured is one piece, however long. Which key is at a place,
//!   and where a key is, the list's order says (a selection's or a
//!   group's keys are ranked, `Ranked`: O(log n) each). A list of n rows
//!   of which m were measured costs O(m) in the tree, not O(n).
//! - **Keys in, whole areas at once.** A list over a selection or a group
//!   replays the order's changes by place (`Order::splices`), each
//!   O(log pieces): an insert, a removal or a move of one entry. When the
//!   order was built whole instead (a filter flipped, a resort), the tree
//!   is built again from its measured rows alone, each at its new place,
//!   the runs between them estimated (`Measured::rebuild`): O(m log n),
//!   whatever n. A list over plain keys (`for_each(..)`) takes the new
//!   list whole and splices the rows between what stayed at its start and
//!   its end as one area.
//! - **Window out.** Which rows show is the tree's `meeting` (the rows
//!   meeting the viewport widened by half a viewport each way, as
//!   `virtual_window::window`, verified, says over the same tops): O(log n).
//!   Mounting is the difference between the window before and now; a row
//!   comes and goes with its key, so it keeps its state while it shows.
//! - **Heights from layout.** Before each flush round the layout measures
//!   the mounted rows and tells the list the heights that changed in one batch
//!   (`layout::measurer`): no cell or effect per row. A row never mounted
//!   takes the estimate, the measured rows' mean (`Measured::set_estimate`,
//!   O(1)); a row out of the window keeps its last height until it is
//!   mounted again (as `content-visibility: auto` with
//!   `contain-intrinsic-size: auto`), whatever changed meanwhile. No frame
//!   measures rows nobody sees, so no change costs more than the rows it
//!   touches and the window's.
//! - **The reader's place.** When rows above the one the reader sees
//!   change (are measured, inserted, removed), the offset moves by as much
//!   as its top did (`anchored_offset`'s rule), in the same update; a list
//!   following the page scrolls the page by as much when its rows are
//!   measured.
//! - **Out of view, still there.** A row holding focus stays mounted out
//!   of flow at its place when it leaves the window; focusing or scrolling
//!   to a key mounts its row.
//!
//! Rows may be templates (`for_each_in(..).virtualized(cx, h).template(..)`):
//! a mounted row then costs its elements and its key. A template row whose
//! key leaves the window is reused for a key that comes in (its row slot
//! takes the new key, `Cx::rekey_row`, and its members run again): a
//! filter, a sort or a scroll changes what the mounted rows say, and no
//! row ends or is built while the window holds as many rows.

#[allow(unused_imports)]
use super::*;
use super::lists::{Order, Splice};
use super::regions::{Presence, RowFn};
use crate::paint::Bounds;
use crate::style::{Styled, px};
use alloc::collections::BTreeSet;
use core::cell::Cell;
use craft_planes::host::Measured;

/// A change to at least one row in `BULK` of a plain list builds the
/// window's tree again from its measured rows (`Measured::rebuild`)
/// instead of splicing the rows between what stayed.
const BULK: usize = 16;

/// Fixed-point units per pixel.
const UNIT: i64 = 64;

fn units(pixels: f32) -> i64 {
    let v = crate::math::round(pixels * UNIT as f32);
    if v.is_nan() { 0 } else { (v as i64).clamp(0, 1 << 40) }
}

fn pixels(units: i64) -> f32 { units as f32 / UNIT as f32 }

/// What a list shows, in order: a selection or group kept per changed key,
/// or plain keys taken whole.
pub(crate) enum Source<'b, K: 'static> {
    Order(Box<dyn Order<'b, K> + 'b>),
    Keys(Box<dyn Fn(&Ctx<'b>) -> Vec<K> + 'b>),
}

/// Which key is at which place: the order's (O(log n) each), or plain
/// keys' as last taken, their places found through a map built when
/// first asked.
enum Places<'b, K: 'static> {
    Order { order: &'b dyn Order<'b, K>, since: Cell<u64> },
    Plain { keys: RefCell<Vec<K>>, at: RefCell<Option<BTreeMap<K, usize>>> },
}

/// A windowed list's state: the height of every row it shows (by place;
/// which key is at a place is `places`'), its scroll offset and viewport,
/// and what holds rows out of the window.
pub(crate) struct Window<'b, K: 'static> {
    tree: RefCell<Measured<K>>,
    places: core::cell::OnceCell<Places<'b, K>>,
    /// Moves on whenever the tree changes: rules reading the tree read it.
    stamp: Input<'b, u64>,
    offset: Input<'b, (f32, f32)>,
    viewport: Derived<'b, Bounds>,
    anchor_end: Cell<bool>,
    /// A row asked to take focus (`ListHandle::focus`).
    want: Input<'b, Option<K>>,
    /// The row holding focus: kept mounted when it leaves the window.
    pinned: Input<'b, Option<K>>,
    /// The heights of rows it no longer shows.
    kept: Kept<K>,
    /// Following the page (`follow`): no scroll of its own.
    follow: Option<Follow<'b>>,
}

/// A list that follows an enclosing scroller. Without an explicit clip,
/// the viewport is the window itself.
struct Follow<'b> {
    el: Cell<Option<El>>,
    clip: Option<Derived<'b, Bounds>>,
}

/// The heights of rows a list no longer shows (filtered out), kept until
/// their values change or the rows' width does: a row coming back as it
/// left takes its height, and is not measured again unless it shows.
struct Kept<K> {
    /// Rows gone from the list: their measured heights and the width's
    /// generation they were measured at.
    kept: RefCell<BTreeMap<K, (i64, u32)>>,
    /// The rows' width's generation: a kept height from another is stale.
    width: Cell<u32>,
}

impl<K: Ord + Clone> Kept<K> {
    fn new() -> Self { Kept { kept: RefCell::default(), width: Cell::new(0) } }
    /// `key` left the list measured `h` tall.
    fn gone(&self, key: K, h: i64) { self.kept.borrow_mut().insert(key, (h, self.width.get())); }
    /// `key` comes into the list: its kept height, if it has one still.
    fn back(&self, key: &K) -> Option<i64> {
        self.kept.borrow_mut().remove(key).and_then(|(h, w)| (w == self.width.get()).then_some(h))
    }
    /// `key`'s value changed while the list does not show it: its kept
    /// height is no longer its own.
    fn changed_out(&self, key: &K) { self.kept.borrow_mut().remove(key); }
}

/// What keeps the reader's place while rows change.
enum Hold<K> {
    /// Nothing: at the start, it stays there.
    Stay,
    /// At the end of a list anchored there: it stays at the end.
    End,
    /// This measured row's top was here, the offset there.
    Row(K, i64, i64),
    /// The row at this place (not measured) had this top, the offset
    /// that: followed through the changes by place.
    Place(usize, i64, i64),
}

impl<K> Hold<K> {
    /// The held place after `op`.
    fn follow(&mut self, op: &Splice<K>) {
        if let Hold::Place(i, _, _) = self {
            match *op {
                Splice::Out(j) if j < *i => *i -= 1,
                Splice::In(j, _) if j <= *i => *i += 1,
                _ => {}
            }
        }
    }
}

impl<'b, K: Ord + Clone + 'static> Window<'b, K> {
    fn new(cx: &mut Ui<'b>, estimate: f32) -> &'b Self { Self::make(cx, estimate, None) }

    /// A window following the page (`follow`).
    fn following(cx: &mut Ui<'b>, estimate: f32) -> &'b Self {
        Self::make(cx, estimate, Some(Follow { el: Cell::new(None), clip: None }))
    }

    fn make(cx: &mut Ui<'b>, estimate: f32, follow: Option<Follow<'b>>) -> &'b Self {
        let mut tree = Measured::new();
        tree.set_estimate(units(estimate));
        let window = Window {
            tree: RefCell::new(tree),
            places: core::cell::OnceCell::new(),
            stamp: cx.input(0),
            offset: cx.input((0.0f32, 0.0f32)),
            viewport: cx.bounds_cell(),
            anchor_end: Cell::new(false),
            want: cx.input(None),
            pinned: cx.input(None),
            kept: Kept::new(),
            follow,
        };
        // SAFETY: its keys are `'static`, the rest handles and references.
        unsafe { cx.alloc_state(window) }
    }

    /// Its keys come from `source`'s order (or plain keys): set once, as
    /// its region mounts.
    fn places_from(&self, order: Option<&'b dyn Order<'b, K>>) {
        let places = match order {
            Some(order) => Places::Order { order, since: Cell::new(0) },
            None => Places::Plain { keys: RefCell::default(), at: RefCell::default() },
        };
        let _ = self.places.set(places);
    }

    fn places(&self) -> &Places<'b, K> { self.places.get().expect("a window's region sets its places") }

    /// `f` of the tree, following its changes in a rule.
    fn read<'c, R>(&self, cx: &Ctx<'c>, f: impl FnOnce(&Measured<K>) -> R) -> R where 'b: 'c {
        let _ = cx[self.stamp];
        f(&self.tree.borrow())
    }

    /// The keys at places `a..b`, following the tree's changes (not the
    /// order's: the tree follows it).
    fn keys(&self, cx: &Ctx<'b>, a: usize, b: usize) -> Vec<K> {
        let _ = cx[self.stamp];
        match self.places() {
            Places::Order { order, .. } => cx.untrack(|cx| order.keys_at(cx, a, b)),
            Places::Plain { keys, .. } => { let keys = keys.borrow(); keys[a.min(keys.len())..b.min(keys.len())].to_vec() }
        }
    }

    /// Where `key` is in the list: O(log n).
    fn place(&self, cx: &Ctx<'b>, key: &K) -> Option<usize> {
        if let Some(i) = self.tree.borrow().index_of(key) { return Some(i); }
        match self.places() {
            Places::Order { order, .. } => cx.untrack(|cx| order.place(cx, key)),
            Places::Plain { .. } => self.plain_place(key),
        }
    }

    /// Where `key` is among plain keys, through a map built when first
    /// asked after they change.
    fn plain_place(&self, key: &K) -> Option<usize> {
        let Places::Plain { keys, at } = self.places() else { return None };
        let mut at = at.borrow_mut();
        let at = at.get_or_insert_with(|| keys.borrow().iter().enumerate().map(|(i, k)| (k.clone(), i)).collect());
        at.get(key).copied()
    }

    /// The offset and the viewport's height, in units.
    fn view<'c>(&self, cx: &Ctx<'c>) -> (i64, i64) where 'b: 'c {
        if let Some(clip) = self.follow.as_ref().and_then(|follow| follow.clip) {
            let clip = cx[clip];
            let at = clip.y - cx[self.viewport].y;
            return (if at < 0.0 { -units(-at) } else { units(at) }, units(clip.height));
        }
        if self.follow.is_some() {
            // The window, from the list's top (negative while the list
            // starts below it).
            let top = cx[self.viewport].y;
            let _ = super::env::track(cx, super::env::Env::Window);
            return (units(-top), units(graph::window_size().y));
        }
        (units(cx[self.offset].1), units(cx[self.viewport].height))
    }

    /// The rows to mount: those meeting the viewport widened by half of it
    /// each way.
    fn shown<'c>(&self, cx: &Ctx<'c>) -> (usize, usize) where 'b: 'c {
        let (at, height) = self.view(cx);
        self.read(cx, |t| t.meeting(at - height / 2, at + height + height / 2))
    }

    fn room(&self, cx: &Ctx<'b>) -> (i64, i64) {
        let (a, b) = self.shown(cx);
        self.read(cx, |tree| (tree.top_at(a), tree.total() - tree.top_at(b)))
    }

    /// Before the rows change: the row the reader sees and where. A list
    /// following the page holds it only while rows are measured (the page
    /// keeps its own place as rows come and go, as when all are mounted).
    fn hold(&self, cx: &Ctx<'b>, measuring: bool) -> Hold<K> {
        let (at, height) = self.view(cx);
        let t = self.tree.borrow();
        let i = if self.follow.is_some() {
            if !measuring || at <= 0 { return Hold::Stay; }
            // The first row wholly in the window: rows above it, the row
            // the window's top cuts included, may be measured.
            t.first_starting_at(at).min(t.len().saturating_sub(1))
        } else {
            let end = self.anchor_end.get();
            if !end && at == 0 { return Hold::Stay; }
            if end && at + height >= t.total() { return Hold::End; }
            let (first, last) = t.meeting(at, at + height);
            if end { last.saturating_sub(1).max(first) } else { first }
        };
        if i >= t.len() { return Hold::Stay; }
        match t.key_at(i) {
            Some(key) => Hold::Row(key.clone(), t.top_at(i), at),
            None => Hold::Place(i, t.top_at(i), at),
        }
    }

    /// After: the offset moved by as much as the held row's top did
    /// (`virtual_window::anchored_offset`), and the tree's readers told.
    fn restore(&self, cx: &mut Ctx<'b>, hold: Hold<K>) {
        let moved = {
            let t = self.tree.borrow();
            match &hold {
                Hold::Row(key, old, _) => t.top_of(key).map(|new| new - old),
                Hold::Place(i, old, _) => (*i < t.len()).then(|| t.top_at(*i) - old),
                _ => None,
            }
        };
        if let Some(f) = &self.follow {
            if let (Some(dy), Some(el)) = (moved, f.el.get()) && dy != 0 { scroll_page(el, pixels(dy)); }
            cx[self.stamp] += 1;
            return;
        }
        let (at, height) = self.view(cx);
        let max = (self.tree.borrow().total() - height).max(0);
        let next = match hold {
            Hold::Stay => None,
            Hold::End => Some(max),
            Hold::Row(_, _, was) | Hold::Place(_, _, was) => moved.map(|dy| (was + dy).clamp(0, max)),
        };
        if let Some(next) = next && next != at { cx[self.offset].1 = pixels(next); }
        cx[self.stamp] += 1;
    }

    /// The tree built again for `n` rows from its measured rows and the
    /// kept rows that came back, each at its place now (`place`), the rest
    /// estimated: O(measured · log n), whatever `n`. Measured rows no
    /// longer shown are kept (`Kept`).
    fn rebuild(&self, n: usize, place: impl Fn(&K) -> Option<usize>) {
        let mut t = self.tree.borrow_mut();
        let mut rows: Vec<(usize, K, i64)> = Vec::with_capacity(t.measured_len());
        let mut gone = Vec::new();
        for (k, h) in t.measured_rows() {
            match place(k) {
                Some(i) => rows.push((i, k.clone(), h)),
                None => gone.push((k.clone(), h)),
            }
        }
        let back: Vec<K> = self.kept.kept.borrow().keys().filter(|k| t.measured(k).is_none() && place(k).is_some()).cloned().collect();
        for k in back {
            if let Some(h) = self.kept.back(&k) && let Some(i) = place(&k) { rows.push((i, k, h)); }
        }
        for (k, h) in gone { self.kept.gone(k, h); }
        rows.sort_unstable_by_key(|r| r.0);
        t.rebuild(n, rows);
    }

    /// `ops` replayed on the tree, each O(log pieces): a measured row that
    /// goes out and comes back in (a move) keeps its height, as does a
    /// kept row that comes back; the rest come in estimated.
    fn replay(&self, ops: Vec<Splice<K>>, hold: &mut Hold<K>) {
        let mut t = self.tree.borrow_mut();
        let mut out: BTreeMap<K, i64> = BTreeMap::new();
        for op in ops {
            hold.follow(&op);
            match op {
                Splice::Out(i) => if let Some((k, h)) = t.remove(i) { out.insert(k, h); },
                Splice::In(i, k) => {
                    let h = out.remove(&k).or_else(|| self.kept.back(&k));
                    t.insert(i, h.map(|h| (k, h)));
                }
            }
        }
        for (k, h) in out { self.kept.gone(k, h); }
    }

    /// The order's changes since the tree last followed it: replayed by
    /// place, or the tree built again from its measured rows when the
    /// order kept none (it was built whole: a filter flipped, a resort).
    fn take_changes(&self, cx: &mut Ctx<'b>) {
        let Places::Order { order, since } = self.places() else { return };
        let (ops, now) = order.splices(cx, since.get());
        since.set(now);
        if ops.as_ref().is_some_and(|ops| ops.is_empty()) { return; }
        let mut hold = self.hold(cx, false);
        match ops {
            Some(ops) => self.replay(ops, &mut hold),
            None => {
                if let Hold::Place(..) = hold { hold = Hold::Stay; }
                let n = order.len(cx);
                self.rebuild(n, |k| order.place(cx, k));
            }
        }
        self.restore(cx, hold);
    }

    /// The list is now `keys`: what it shares with the list before at its
    /// start and its end stays; the rows between are taken out and put in
    /// as one area (an append, a prepend or an edit in place touches the
    /// rows it changed), or, when much changed, the tree is built again.
    fn take_keys(&self, cx: &mut Ctx<'b>, keys: Vec<K>) {
        let Places::Plain { keys: was, at } = self.places() else { return };
        let mut hold = self.hold(cx, false);
        let old = core::mem::replace(&mut *was.borrow_mut(), keys);
        let keys = was.borrow();
        let same = |a: &[K], b: &[K]| a.iter().zip(b).take_while(|(x, y)| x == y).count();
        let start = same(&old, &keys);
        let end = old[start..].iter().rev().zip(keys[start..].iter().rev()).take_while(|(x, y)| x == y).count();
        let (out, put) = (old.len() - start - end, keys.len() - start - end);
        if out.max(put) * BULK >= old.len().max(1) {
            *at.borrow_mut() = None;
            if let Hold::Place(..) = hold { hold = Hold::Stay; }
            drop(keys);
            self.rebuild(was.borrow().len(), |k| self.plain_place(k));
            return self.restore(cx, hold);
        }
        *at.borrow_mut() = None;
        let mut ops: Vec<Splice<K>> = (0..out).map(|_| Splice::Out(start)).collect();
        ops.extend(keys[start..start + put].iter().enumerate().map(|(j, k)| Splice::In(start + j, k.clone())));
        drop(keys);
        self.replay(ops, &mut hold);
        self.restore(cx, hold);
    }

    /// Heights the layout measured, by key: the rows not yet measured
    /// are estimated at the measured rows' mean.
    fn take_heights(&self, cx: &mut Ctx<'b>, heights: Vec<(K, i64)>) {
        // The tree follows the order first: a key's place is the order's.
        self.take_changes(cx);
        let hold = self.hold(cx, true);
        // Share changed paths before inserting newly measured rows.
        // Release the tree borrow before looking up their ranks.
        let new_rows = self.tree.borrow_mut().set_measured_batch(heights);
        for (key, h) in new_rows {
            let Some(i) = self.place(cx, &key) else { continue };
            self.tree.borrow_mut().set(i, key, h);
        }
        {
            let mut t = self.tree.borrow_mut();
            if let Some(mean) = t.mean() { t.set_estimate(mean); }
        }
        self.restore(cx, hold);
    }
}

/// A mounted row: its scope, its index's handler, its top elements, where
/// it stands and its measuring id.
struct Mounted<K: 'static> {
    child: Child<'static>,
    place: crate::rx::HandlerId<usize>,
    /// Its key, as its row reads it: set when the row is reused for
    /// another key.
    item: Input<'static, K>,
    tops: Vec<El>,
    at: usize,
    id: u64,
}

/// The region of a windowed list: the rows `window` says show, mounted by
/// `row` (wrapped in an element the layout measures), in order. With
/// `rekey` (a template's rows), a row whose key leaves the window is
/// reused for a key that comes into it: its elements stay and its values
/// follow the new key, instead of one row ending and another being built.
fn region<'b, K: Ord + Clone + 'static>(window: &'b Window<'b, K>, source: Source<'b, K>, row: RowFn<'b, K>, rekey: Option<&'b dyn super::template::Rekey<'b, K>>) -> View<'b> {
    View(Inner::Keyed(Box::new(move |cx: &mut Ui<'b>, parent: El, anchor: El| {
        let this = cx.this();
        let here = Here::capture();
        let row = cx.alloc(row);
        let rows: &'b RefCell<BTreeMap<K, Mounted<K>>> = cx.alloc(RefCell::new(BTreeMap::new()));
        let by_id: &'b RefCell<BTreeMap<u64, K>> = cx.alloc(RefCell::new(BTreeMap::new()));
        let next_id: &'b Cell<u64> = cx.alloc(Cell::new(0));
        // The heights in, a batch a round.
        let measure = super::layout::measurer(cx, move |cx, batch: &Vec<(u64, f32)>| {
            let heights = { let by_id = by_id.borrow(); batch.iter().filter_map(|(id, h)| Some((by_id.get(id)?.clone(), units(*h)))).collect() };
            window.take_heights(cx, heights);
        });
        // Rows of keys `gone` taken for keys of `wanted` not mounted, as
        // far as they go (not the focused row); the keys of the rest.
        let reuse = move |cx: &mut Ctx<'b>, gone: Vec<K>, wanted: &[K]| -> Vec<K> {
            let Some(rekey) = rekey else { return gone };
            if gone.is_empty() { return gone; }
            let pinned = cx[window.pinned].clone();
            let fresh: Vec<K> = { let r = rows.borrow(); wanted.iter().filter(|k| !r.contains_key(k)).cloned().collect() };
            let mut fresh = fresh.into_iter();
            let mut left = Vec::new();
            for old in gone {
                if pinned.as_ref() == Some(&old) { left.push(old); continue; }
                let Some(new) = fresh.next() else { left.push(old); continue };
                if !rekey.rekey(cx, &old, new.clone()) { left.push(old); continue; }
                let Some(row) = ({ let r = rows.borrow_mut().remove(&old); r }) else { continue };
                // SAFETY: the row's scope, and the input, are alive.
                let item: Input<'b, K> = unsafe { erase(row.item) };
                cx[item] = new.clone();
                by_id.borrow_mut().insert(row.id, new.clone());
                // Measured again: its height is the new key's.
                if let Some(&el) = row.tops.first() { super::layout::remeasure_row(measure, row.id, el); }
                rows.borrow_mut().insert(new, row);
            }
            left
        };
        // Rows whose keys left the list go with the change, before any of
        // their rules runs again (they may read an entry that went): reused
        // for the keys the window now shows, else ended.
        let drop_gone = move |cx: &mut Ctx<'b>| {
            let gone: Vec<K> = { let r = rows.borrow(); r.keys().filter(|k| window.place(cx, k).is_none()).cloned().collect() };
            let gone = if gone.is_empty() || rekey.is_none() { gone } else {
                let (a, b) = window.shown(cx);
                let wanted = window.keys(cx, a, b);
                reuse(cx, gone, &wanted)
            };
            for key in gone {
                let Some(row) = ({ let r = rows.borrow_mut().remove(&key); r }) else { continue };
                by_id.borrow_mut().remove(&row.id);
                super::layout::unmeasure_row(measure, row.id);
                cx.dispose(unsafe { erase::<_, Child<'b>>(row.child) });
            }
        };
        // The keys in.
        match source {
            Source::Order(order) => {
                let order: &'b dyn Order<'b, K> = &**cx.alloc(order);
                window.places_from(Some(order));
                cx.rule_effect(move |cx| order.stamp(cx), move |cx, _| { window.take_changes(cx); drop_gone(cx); });
                // A row filtered out whose value changed forgets its
                // height; one whose width changed too.
                {
                    let f = &window.kept;
                    let seen: &'b Cell<Option<u64>> = cx.alloc(Cell::new(None));
                    cx.rule_effect(move |cx| order.source_stamp(cx), move |cx, _| {
                        let Some(was) = seen.get() else { seen.set(Some(order.source_changed(cx, u64::MAX).1)); return };
                        let (changed, now) = order.source_changed(cx, was);
                        seen.set(Some(now));
                        match changed {
                            Some(keys) => for k in &keys { f.changed_out(k) },
                            None => f.kept.borrow_mut().clear(),
                        }
                    });
                    let width: &'b Cell<Option<f32>> = cx.alloc(Cell::new(None));
                    cx.rule_effect(move |cx| cx[window.viewport].width, move |_, w| {
                        if width.replace(Some(w)).is_some_and(|was| was != w) { f.width.set(f.width.get() + 1); }
                    });
                }
            }
            Source::Keys(keys) => {
                let keys = cx.alloc(keys);
                window.places_from(None);
                cx.rule_effect(move |cx| keys(cx), move |cx, keys| { window.take_keys(cx, keys); drop_gone(cx); });
            }
        }
        // Where the focused row goes while out of the window: its top.
        let pinned_place: Derived<'b, Option<(K, f32)>> = cx.derive(move |cx| {
            let key = cx[window.pinned].clone()?;
            let (a, b) = window.shown(cx);
            let i = { let _ = cx[window.stamp]; window.place(cx, &key)? };
            (i < a || i >= b).then(|| (key, pixels(window.read(cx, |t| t.top_at(i)))))
        });
        // The rows out.
        cx.rule_effect(move |cx| {
            let (a, b) = window.shown(cx);
            let keys = window.keys(cx, a, b);
            (keys, cx[pinned_place].as_ref().map(|(k, _)| k.clone()), cx[window.stamp], cx[window.want].clone())
        }, move |cx, (mut keys, pinned, _, want)| {
            if let Some(pinned) = pinned { keys.push(pinned); }
            let gone: Vec<K> = { let wanted: BTreeSet<&K> = keys.iter().collect(); rows.borrow().keys().filter(|k| !wanted.contains(k)).cloned().collect() };
            let gone = reuse(cx, gone, &keys);
            for key in gone {
                let Some(row) = ({ let r = rows.borrow_mut().remove(&key); r }) else { continue };
                by_id.borrow_mut().remove(&row.id);
                super::layout::unmeasure_row(measure, row.id);
                cx.dispose(unsafe { erase::<_, Child<'b>>(row.child) });
            }
            // Last first: each row goes before the next one's first top.
            let mut before_el = anchor;
            for key in keys.iter().rev() {
                let existing = rows.borrow().get(key).map(|row| row.tops.clone());
                match existing {
                    Some(tops) => {
                        let Some(&last) = tops.last() else { continue };
                        if graph::with(|g| g.next_sibling(last)).flatten() != Some(before_el) {
                            graph::with(|g| { let mut next = Some(before_el); for &el in tops.iter().rev() { g.move_before(el, next); next = Some(el); } });
                        }
                        before_el = tops[0];
                    }
                    None => {
                        let at = window.place(cx, key).unwrap_or(0);
                        let before = graph::with(|g| g.prev_sibling(before_el)).flatten();
                        let (child, (place, row_item)) = scope_raw(cx, this, |scoped| {
                            // SAFETY: as in `Sub::deref`.
                            let sub = unsafe { &mut *(scoped as *mut _ as *mut Sub<'_, 'b>) };
                            let item = sub.input(key.clone());
                            let index = sub.input(at);
                            let place = sub.handler(move |cx, at: &usize| cx.set(index, *at));

                            here.within(|| {
                                let view = row(Row { cx: &mut *sub, item, index: index.into(), presence: Presence::IN });
                                // The element the layout measures; it keeps the
                                // row mounted while it holds focus.
                                let view: View<'_> = div()
                                    .on(crate::rx::FocusWithin, move |cx, &on| {
                                        let cx = cx;
                                        let key = cx[item].clone();
                                        if on { if cx[window.pinned].as_ref() != Some(&key) { cx[window.pinned] = Some(key); } }
                                        else if cx[window.pinned].as_ref() == Some(&key) { cx[window.pinned] = None; }
                                    })
                                    .style_with(move |cx, s| match &cx[pinned_place] {
                                        Some((k, top)) if *k == cx[item] => {
                                            use crate::view::arrange::{ItemBuilder, OverlayItem};
                                            let mut s = s;
                                            s.refine(&OverlayItem::out_of_flow().left(px(0.0)).right(px(0.0)).top(px(*top)).into_spec().base);
                                            s
                                        }
                                        _ => s,
                                    })
                                    .child(view).into();
                                with_insert(Some((parent, before_el)), || mount_view(sub, here.styled(view), parent));
                            });
                            // SAFETY: kept with the row's scope.
                            unsafe { (erase::<_, crate::rx::HandlerId<usize>>(place), erase::<_, Input<'static, K>>(item)) }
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
                        let id = next_id.get();
                        next_id.set(id + 1);
                        if let Some(&el) = tops.first() {
                            super::layout::measure_row(measure, id, el);
                            before_el = el;
                        }
                        by_id.borrow_mut().insert(id, key.clone());
                        rows.borrow_mut().insert(key.clone(), Mounted { child, place, item: row_item, tops, at, id });
                    }
                }
            }
            // Each mounted row's place in the whole list.
            let calls: Vec<(crate::rx::HandlerId<usize>, usize)> = {
                rows.borrow_mut().iter_mut().filter_map(|(key, row)| {
                    let i = window.place(cx, key)?;
                    (row.at != i).then(|| { row.at = i; (row.place, i) })
                }).collect()
            };
            for (place, i) in calls { cx.call(local(place), &i); }
            // A row asked to take focus, once it is mounted.
            if let Some(key) = want && let Some(el) = rows.borrow().get(&key).and_then(|row| row.tops.first().copied()) {
                crate::view::ElementRef(el).focus_within();
                cx[window.want] = None;
            }
        });
    })))
}

/// The list's scrolling container around `region`: room for the rows
/// before and after the window, so the content is the whole list's height.
fn container<'b, K: Ord + Clone + 'static>(window: &'b Window<'b, K>, region: View<'b>) -> KeyedVirtualList<'b, K> {
    let container = div().scroll_offset(window.offset).bounds(window.viewport)
        .child(div().style_with(move |cx, s| s.h(px(pixels(window.room(cx).0)))))
        .child(region)
        .child(div().style_with(move |cx, s| s.h(px(pixels(window.room(cx).1)))));
    KeyedVirtualList { container, offset: window.offset, window }
}

/// A list of a template's rows over `order` that follows the page: when it
/// has at least `holes::rows_shown_from` rows at mount and its parent
/// stacks its children in a plain column (no gap, wrap or reversal,
/// stretched across, from the start), only the rows meeting the window
/// (widened by half of it each way) are mounted, with room above and below
/// for the rest at their last heights or the estimate (reusing the rows).
/// The rows in the window are where they would be all mounted, below the
/// first row the reader sees; the rest of the page moves as the rows'
/// heights become known. Else every row is mounted (`delta_region`).
pub(super) fn follow<'b, K: Ord + Clone + 'static>(order: Box<dyn Order<'b, K> + 'b>, row: RowFn<'b, K>, rekey: &'b dyn super::template::Rekey<'b, K>, presence: Option<crate::motion::Motion>) -> View<'b> {
    View(Inner::Keyed(Box::new(move |cx: &mut Ui<'b>, parent: El, anchor: El| {
        let on = presence.is_none() && super::holes::shown_from().is_some_and(|from| order.len(cx) >= from) && stacks(parent);
        if !on {
            let View(Inner::Keyed(mount)) = super::regions::delta_region(order, row, presence) else { unreachable!("a region") };
            return mount(cx, parent, anchor);
        }
        let window = Window::following(cx, FOLLOW_ESTIMATE);
        // As tall as the tree says, whatever is mounted: while the rows
        // and the room around them change over a round, what follows the
        // list (and the page's scroll range) stays where it is.
        let view: View<'b> = div().bounds(window.viewport)
            .style_with(move |cx, s| s.h(px(pixels(window.read(cx, |t| t.total())))))
            .child(div().style_with(move |cx, s| s.h(px(pixels(window.room(cx).0)))))
            .child(region(window, Source::Order(order), row, Some(rekey)))
            .child(div().style_with(move |cx, s| s.h(px(pixels(window.room(cx).1)))))
            .into();
        with_insert(Some((parent, anchor)), || mount_view(cx, view, parent));
        if let Some(f) = &window.follow { f.el.set(graph::with(|g| g.prev_sibling(anchor)).flatten()); }
    })))
}

/// Scrolls the page around `el` (its nearest ancestor scrolling down) by
/// `dy`: rows above the reader's grew or shrank by as much.
fn scroll_page(el: El, dy: f32) {
    graph::with(|g| {
        let mut at = g.parent(el);
        while let Some(p) = at {
            if g.data(p).and_then(|d| d.scroll()).is_some_and(|s| s.y) {
                crate::events::scroll_by(g, p, (0.0, dy));
                return;
            }
            at = g.parent(p);
        }
    });
}

/// A row's height until it is measured, in a list following the page.
const FOLLOW_ESTIMATE: f32 = 24.0;

/// Whether `parent` lays its children out one under the other, each as
/// wide as it, from its top with nothing between: rows in a box of their
/// own there are where they would be as its children.
fn stacks(parent: El) -> bool {
    use crate::style::{Align, Direction, Display, Justify};
    graph::with(|g| g.data(parent).map(|d| {
        let s: &crate::style::Style = &d.style;
        matches!(s.display, Display::Block | Display::Flex) && s.direction == Direction::Column && !s.reverse && !s.wrap
            && s.gap[1] == 0.0 && s.items == Align::Stretch && s.justify == Justify::Start
            && s.align_x.is_none_or(|a| a == Align::Stretch) && s.align_y.is_none_or(|a| a == Align::Start)
    })).flatten().unwrap_or(false)
}

/// A windowed list over `source`, each row built by `row`.
pub(crate) fn windowed<'b, K: Ord + Clone + 'static>(cx: &mut Ui<'b>, source: Source<'b, K>, estimate: f32, row: RowFn<'b, K>) -> KeyedVirtualList<'b, K> {
    let window = Window::new(cx, estimate);
    container(window, region(window, source, row, None))
}

/// A window of rows within another element's scroll viewport. Several
/// blocks can share the viewport and keep their own layout and semantics.
pub(crate) fn windowed_in<'b, K: Ord + Clone + 'static>(cx: &mut Ui<'b>, viewport: Derived<'b, Bounds>, source: Source<'b, K>, estimate: f32, row: RowFn<'b, K>) -> KeyedVirtualList<'b, K> {
    let window = Window::make(cx, estimate, Some(Follow { el: Cell::new(None), clip: Some(viewport) }));
    let node = cx.node_ref();
    let follow = window.follow.as_ref().unwrap();
    cx.effect(move |cx| cx[node], move |_, node| follow.el.set(node.map(|node| node.0)));
    let container = div().node_ref(node).bounds(window.viewport).flex_shrink_0()
        .style_with(move |cx, s| s.h(px(pixels(window.read(cx, |tree| tree.total())))))
        .child(div().style_with(move |cx, s| s.h(px(pixels(window.room(cx).0)))))
        .child(region(window, source, row, None))
        .child(div().style_with(move |cx, s| s.h(px(pixels(window.room(cx).1)))));
    KeyedVirtualList { container, offset: window.offset, window }
}

/// A windowed list over `source`, its rows a template's.
pub(crate) fn windowed_template<'b, K: Ord + Clone + 'static, V: 'static>(cx: &mut Ui<'b>, source: Source<'b, K>, entries: Keyed<'b, K, V>, estimate: f32, build: super::template::Build<'b, K, V>) -> KeyedVirtualList<'b, K> {
    let window = Window::new(cx, estimate);
    container(window, super::template::rows(entries, build, move |row, rekey| region(window, source, row, rekey)))
}

/// Row `index`'s top in pixels in a list's content, from its
/// [`KeyedVirtualList::tops`]: `cx[list.offset] = (0.0, top(cx, tops, 600))`
/// scrolls to it (sheet row 35).
pub fn top<'b, 'c>(cx: &Ctx<'c>, tops: Tops<'b>, index: usize) -> f32 where 'b: 'c {
    pixels(tops.0.top_at(outer(cx), index))
}

/// A list's rows' tops, to read in rules and handlers ([`top`]).
#[derive(Clone, Copy)]
pub struct Tops<'b>(&'b dyn TopAt<'b>);

trait TopAt<'b> {
    fn top_at(&self, cx: &Ctx<'b>, index: usize) -> i64;
}

impl<'b, K: Ord + Clone + 'static> TopAt<'b> for Window<'b, K> {
    fn top_at(&self, cx: &Ctx<'b>, index: usize) -> i64 { self.read(cx, |t| t.top_at(index)) }
}

/// A windowed list ([`ForEach::virtualized`](super::ForEach::virtualized),
/// [`ForEachIn::virtualized`](super::ForEachIn::virtualized)): its
/// container, to style and give an id, and the queries and moves a
/// timeline or a grid needs (sheet row 35): which rows show, where a row
/// is, and scrolling to one.
pub struct KeyedVirtualList<'b, K: 'static> {
    container: Element<'b>,
    /// Its scroll offset: written as it scrolls; write it to scroll.
    pub offset: Input<'b, (f32, f32)>,
    window: &'b Window<'b, K>,
}

/// Where a scrolled-to row lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// At the viewport's top.
    Start,
    /// At its bottom (the newest message of a timeline).
    End,
    /// Wherever it moves least to show whole (`block: "nearest"`).
    Nearest,
}

impl<'b, K: Ord + Clone + 'static> KeyedVirtualList<'b, K> {
    /// Its id: `key` under the id scope it mounts in.
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.container = self.container.id(key); self }
    /// Gives the scroll container its role in a composite widget.
    pub(crate) fn role(mut self, role: crate::a11y::Role) -> Self { self.container = self.container.role(role); self }
    /// Keeps the last row showing in place instead of the first (a chat
    /// timeline): content growing or arriving above it pushes what is
    /// above up, and a list scrolled to its end stays at its end.
    pub fn anchor_end(self) -> Self { self.window.anchor_end.set(true); self }
    /// Row `index`'s top in the list's content, from measured heights and
    /// the estimate: `cx[list.offset] = (0.0, list.top_of(cx, 600))` scrolls
    /// to it (sheet row 35).
    pub fn top_of(&self, cx: &Ctx<'b>, index: usize) -> f32 { pixels(self.window.top_at(cx, index)) }
    /// The rows' tops, to read positions from handlers after the list is built.
    pub fn tops(&self) -> Tops<'b> { Tops(self.window) }
    /// A handle to query and move the list from handlers after it is built.
    pub fn handle(&self) -> ListHandle<'b, K> { ListHandle { window: self.window } }
}

impl<'b, K: 'static> super::Accessible<'b> for KeyedVirtualList<'b, K> {
    fn accessibility_label(mut self, text: impl Into<super::Text>) -> Self {
        self.container = self.container.accessibility_label(text);
        self
    }
    fn accessibility_description(mut self, text: impl Into<super::Text>) -> Self {
        self.container = self.container.accessibility_description(text);
        self
    }
}

impl<'b, K: 'static> super::Scrollable<'b> for KeyedVirtualList<'b, K> {
    fn scroll_handle(mut self, handle: super::ScrollHandle<'b>) -> Self {
        self.container = self.container.scroll_handle(handle);
        self
    }
}

impl<K: 'static> Styled for KeyedVirtualList<'_, K> {
    fn style_mut(&mut self) -> &mut crate::style::StyleRefinement { self.container.style_mut() }
}

impl<'b, K: 'static> crate::rx::Component<'b> for KeyedVirtualList<'b, K> {
    fn view(self, _: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> { self.container }
    fn into_component_view(self) -> View<'b> { self.container.into() }
}

/// A windowed list's queries and moves, usable from any handler or rule.
pub struct ListHandle<'b, K: 'static> {
    window: &'b Window<'b, K>,
}

impl<K> Clone for ListHandle<'_, K> {
    fn clone(&self) -> Self { *self }
}
impl<K> Copy for ListHandle<'_, K> {}

impl<'b, K: Ord + Clone + 'static> ListHandle<'b, K> {
    /// The rows that show, wholly or in part: `start..end` in list order.
    /// Reactive: a rule reading it follows scrolling and new rows.
    pub fn visible(&self, cx: &Ctx<'b>) -> core::ops::Range<usize> {
        let (at, height) = self.window.view(cx);
        let (a, b) = self.window.read(cx, |t| t.meeting(at, at + height));
        a..b
    }
    /// The keys of the rows that show.
    pub fn visible_keys(&self, cx: &Ctx<'b>) -> Vec<K> {
        let v = self.visible(cx);
        self.window.keys(cx, v.start, v.end)
    }
    /// How many rows the list has.
    pub fn len(&self, cx: &Ctx<'b>) -> usize { self.window.read(cx, |t| t.len()) }
    /// Whether it has none.
    pub fn is_empty(&self, cx: &Ctx<'b>) -> bool { self.len(cx) == 0 }
    /// Where `key`'s row is in the list order, if it is in the list.
    pub fn index_of(&self, cx: &Ctx<'b>, key: &K) -> Option<usize> { let _ = cx[self.window.stamp]; self.window.place(cx, key) }
    /// Where `key`'s row starts in the list's content and how tall it is,
    /// in pixels: measured, or the estimate. What paging reads
    /// ([`collection::Extents`](super::collection::Extents)).
    pub fn extent(&self, cx: &Ctx<'b>, key: &K) -> Option<(f32, f32)> {
        let i = self.window.place(cx, key)?;
        self.window.read(cx, |t| Some((pixels(t.top_at(i)), pixels(t.height_at(i)?))))
    }
    /// The viewport's height in pixels.
    pub fn viewport_height(&self, cx: &Ctx<'b>) -> f32 { pixels(self.window.view(cx).1) }
    /// The content's height in pixels: every row, measured or estimated.
    pub fn content_height(&self, cx: &Ctx<'b>) -> f32 { pixels(self.window.read(cx, |t| t.total())) }
    /// Whether the viewport is at the end of the list (a timeline following
    /// its newest message).
    pub fn at_end(&self, cx: &Ctx<'b>) -> bool {
        let (at, height) = self.window.view(cx);
        at + height >= self.window.read(cx, |t| t.total())
    }
    /// Scrolls so that `key`'s row shows, placed by `align`; whether it is
    /// in the list. Rows not yet measured take the estimate, and anchoring
    /// keeps the row in place as they are.
    pub fn scroll_to(&self, cx: &mut Ctx<'b>, key: &K, align: Align) -> bool {
        let Some(i) = self.window.place(cx, key) else { return false };
        let Some((top, h, end)) = self.window.read(cx, |t| Some((t.top_at(i), t.height_at(i)?, t.total()))) else { return false };
        let bottom = top + h;
        let (at, height) = self.window.view(cx);
        let next = match align {
            Align::Start => top,
            Align::End => bottom - height,
            Align::Nearest => if top < at { top } else if bottom > at + height { bottom - height } else { at },
        };
        if let Some(follow) = self.window.follow.as_ref().filter(|follow| follow.clip.is_some()) {
            if let Some(el) = follow.el.get() && next != at { scroll_page(el, pixels(next - at)); }
            return true;
        }
        let next = next.clamp(0, (end - height).max(0));
        if next != at { cx[self.window.offset].1 = pixels(next); }
        true
    }
    /// Moves focus to `key`'s row (its first focusable element), scrolling
    /// it into view and mounting it if it was not: arrow keys through a
    /// virtual list (sheet rows 47 and 48). Whether it is in the list.
    pub fn focus(&self, cx: &mut Ctx<'b>, key: &K) -> bool {
        if !self.scroll_to(cx, key, Align::Nearest) { return false; }
        cx[self.window.want] = Some(key.clone());
        true
    }
    /// Scrolls by `dy` pixels, within the content: a drag held near an
    /// edge scrolls on. Whether it moved.
    pub fn scroll_by(&self, cx: &mut Ctx<'b>, dy: f32) -> bool {
        let (at, height) = self.window.view(cx);
        let end = (self.window.read(cx, |t| t.total()) - height).max(0);
        let next = (pixels(at) + dy).max(0.0).min(pixels(end));
        let was = pixels(at);
        if (next - was).abs() < 0.01 { return false; }
        cx[self.window.offset].1 = next;
        true
    }
    /// Scrolls to the end: the newest row of a timeline.
    pub fn scroll_to_end(&self, cx: &mut Ctx<'b>) {
        let (at, height) = self.window.view(cx);
        let next = (self.window.read(cx, |t| t.total()) - height).max(0);
        if next != at { cx[self.window.offset].1 = pixels(next); }
    }
}

#[test]
fn measured_windows_and_anchor_restores_match_the_verified_flat_model() {
    use crate::virtual_window::{anchored_offset, window};
    let _app = crate::app::Harness::rx(200., 100., |cx| {
        let list = Window::new(cx, 1.);
        let tops = [0, 3, 3, 8, 10, 11];
        let heights = tops.windows(2).enumerate().map(|(i, pair)| (i, i, pair[1] - pair[0]));
        list.tree.borrow_mut().rebuild(tops.len() - 1, heights);
        for at in -3..14 {
            for height in 0..8 {
                let extra = height / 2;
                assert_eq!(
                    list.tree.borrow().meeting(at - extra, at + height + extra),
                    window(&tops, at, height, extra)
                );
            }
        }

        // Move the anchor one row down. Check both the measured-key and
        // estimated-place restore paths, including clamping at the end.
        let old = [0, 2, 4, 15];
        let max = list.tree.borrow().total() - list.view(cx).1;
        for offset in 0..=15 {
            for hold in [Hold::Row(3, old[2], offset), Hold::Place(3, old[2], offset)] {
                cx[list.offset].1 = pixels(offset);
                list.restore(cx, hold);
                assert_eq!(units(cx[list.offset].1), anchored_offset(&old, &tops, 2, 3, offset, max));
            }
        }
        super::div().into()
    });
}
