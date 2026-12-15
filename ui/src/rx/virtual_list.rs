//! Windowed lists, first class: a list keeps every row it shows as a key
//! and a height in one tree (`craft_planes::Measured`, docs/history/FAMILIES_UI.md
//! §4.3), and mounts only the rows meeting its viewport.
//!
//! - **Keys in.** A list over a selection or a group reads the keys that
//!   changed (`Order::changed`), each put before the key after it: an
//!   insert, a removal, a move or a resort of one entry is O(log n), not a
//!   pass over the list. A list over plain keys (`for_each(..)`) takes the
//!   new list whole, each key keeping its measured height. A change to a
//!   good share of the rows at once (a filter flipped, a resort) builds
//!   the tree again in one linear pass (`Measured::rebuild`) instead.
//! - **Window out.** Which rows show is the tree's `meeting` (the rows
//!   meeting the viewport widened by half a viewport each way, as
//!   `virtual_window::window`, verified, says over the same tops): O(log n).
//!   Mounting is the difference between the window before and now; a row
//!   comes and goes with its key, so it keeps its state while it shows.
//! - **Heights from layout.** Before each flush round the layout measures
//!   the mounted rows and tells the list the heights that changed in one batch
//!   (`layout::measurer`): no cell or effect per row. Unmeasured rows take
//!   the estimate.
//! - **The reader's place.** When rows above the one the reader sees
//!   change (are measured, inserted, removed), the offset moves by as much
//!   as its top did (`anchored_offset`'s rule), in the same update.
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
use super::lists::Order;
use super::regions::{Presence, RowFn};
use crate::paint::Bounds;
use crate::style::{Styled, px};
use crate::virtual_window::UNIT;
use alloc::collections::BTreeSet;
use core::cell::Cell;
use craft_planes::Measured;

/// A change to at least one row in `BULK` rebuilds the window's tree of
/// rows in one pass (`Measured::rebuild`) instead of a split and a merge a
/// row.
const BULK: usize = 16;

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

/// A windowed list's state: every row it shows as a key and a height, its
/// scroll offset and viewport, and what holds rows out of the window.
pub(crate) struct Window<'b, K: 'static> {
    tree: RefCell<Measured<K>>,
    /// Moves on whenever the tree changes: rules reading the tree read it.
    stamp: Input<'b, u64>,
    offset: Input<'b, (f32, f32)>,
    viewport: Derived<'b, Bounds>,
    estimate: i64,
    anchor_end: Cell<bool>,
    /// A row asked to take focus (`ListHandle::focus`).
    want: Input<'b, Option<K>>,
    /// The row holding focus: kept mounted when it leaves the window.
    pinned: Input<'b, Option<K>>,
    /// Following the page (`follow`): no scroll of its own.
    follow: Option<Follow<K>>,
}

/// A list that follows the page: its viewport is the window, its offset
/// how far the window's top is below the list's (`viewport` holds the
/// list's bounds in the window), and every row is measured, so the list
/// is as tall as all its rows mounted: a new row before the frame shows,
/// a row whose value or width changed out of the window over the next
/// frames (it keeps its last height until then).
struct Follow<K> {
    measured: RefCell<BTreeSet<K>>,
    /// Rows whose height is the estimate: mounted a batch a round beside
    /// the window's until measured, before the frame shows.
    unmeasured: RefCell<BTreeSet<K>>,
    /// Rows out of the window holding a height that may no longer be
    /// theirs (their value changed, or the rows' width): they keep it
    /// and are measured again a sweep a frame, so an input's frame does
    /// not wait for rows nobody sees (as `contain-intrinsic-size: auto`
    /// keeps an unseen box's last size).
    stale: RefCell<BTreeSet<K>>,
    /// The stale rows this frame measures, and the frame's clock.
    sweep: RefCell<(Option<f64>, Vec<K>)>,
    /// The measured heights of rows the list no longer shows (filtered
    /// out), kept until their values change: a row coming back as it left
    /// takes its height and is not measured again.
    kept: RefCell<BTreeMap<K, i64>>,
}

/// How many stale rows a frame measures again.
const STALE_SWEEP: usize = 64;

impl<K: Ord + Clone> Follow<K> {
    fn new() -> Self {
        Follow { measured: RefCell::default(), unmeasured: RefCell::default(), stale: RefCell::default(), sweep: RefCell::default(), kept: RefCell::default() }
    }
    /// `key` came in with no height: measured before the frame shows.
    fn fresh(&self, key: &K) { self.measured.borrow_mut().remove(key); self.stale.borrow_mut().remove(key); self.unmeasured.borrow_mut().insert(key.clone()); }
    /// `key`'s value changed out of the window: measured again, in a
    /// sweep (an unmeasured row stays unmeasured).
    fn stale(&self, key: &K) { if self.measured.borrow_mut().remove(key) { self.stale.borrow_mut().insert(key.clone()); } }
    /// The layout measured `key`.
    fn measured(&self, key: &K) {
        self.unmeasured.borrow_mut().remove(key);
        self.stale.borrow_mut().remove(key);
        self.measured.borrow_mut().insert(key.clone());
    }
    /// `key` left the list, `h` its height: kept if measured.
    fn gone(&self, key: &K, h: Option<i64>) {
        self.unmeasured.borrow_mut().remove(key);
        self.stale.borrow_mut().remove(key);
        if self.measured.borrow_mut().remove(key) && let Some(h) = h { self.kept.borrow_mut().insert(key.clone(), h); }
    }
    /// `key` comes into the list: its kept height (it is measured), or
    /// none (it is measured from now on).
    fn back(&self, key: &K) -> Option<i64> {
        let h = self.kept.borrow_mut().remove(key);
        match h {
            Some(_) => { self.measured.borrow_mut().insert(key.clone()); }
            None => self.fresh(key),
        }
        h
    }
    /// `key`'s value changed while the list does not show it: its kept
    /// height is no longer its own.
    fn changed_out(&self, key: &K) { self.kept.borrow_mut().remove(key); }
    /// The rows' width changed: every measured row not mounted is stale
    /// (the mounted ones are as the layout lays them out).
    fn widened(&self, mounted: &dyn Fn(&K) -> bool) {
        self.kept.borrow_mut().clear();
        let mut measured = self.measured.borrow_mut();
        let mut stale = self.stale.borrow_mut();
        measured.retain(|k| mounted(k) || { stale.insert(k.clone()); false });
    }
    /// Before the tree is built again: every measured row's height, kept
    /// for the rows the new tree drops (`all`).
    fn keep_all(&self, t: &Measured<K>) {
        let mut kept = self.kept.borrow_mut();
        for k in self.measured.borrow().iter() { if let Some(h) = t.height(k) { kept.insert(k.clone(), h); } }
    }
    /// After the tree is built again: rows that came back take their kept
    /// heights; the rest of the new rows are measured.
    fn all(&self, t: &mut Measured<K>) {
        let (mut measured, mut stale, mut kept) = (self.measured.borrow_mut(), self.stale.borrow_mut(), self.kept.borrow_mut());
        measured.retain(|k| t.contains(k));
        stale.retain(|k| t.contains(k));
        let mut unmeasured = BTreeSet::new();
        for k in t.all() {
            if measured.contains(&k) || stale.contains(&k) { kept.remove(&k); continue; }
            match kept.remove(&k) {
                Some(h) => { t.set(&k, h); measured.insert(k); }
                None => { unmeasured.insert(k); }
            }
        }
        *self.unmeasured.borrow_mut() = unmeasured;
    }
    /// `keys`, the window's rows from `a` to `b`, with the next batch of
    /// unmeasured rows, else this frame's sweep of stale rows (`now`
    /// reads the clock: the sweeps go on a frame each while any is stale),
    /// in list order.
    fn batch(&self, t: &Measured<K>, a: usize, b: usize, keys: &mut Vec<K>, now: &dyn Fn() -> f64) {
        let outside = |set: &BTreeSet<K>, size: usize| -> Vec<(usize, K)> {
            set.iter().filter_map(|k| { let i = t.index_of(k)?; (i < a || i >= b).then(|| (i, k.clone())) }).take(size).collect()
        };
        let mut extra = outside(&self.unmeasured.borrow(), t.len().div_ceil(8).max(256));
        if extra.is_empty() && !self.stale.borrow().is_empty() {
            let now = now();
            let stale = self.stale.borrow();
            let mut sweep = self.sweep.borrow_mut();
            // A row stays in the sweep until the layout reports it (a
            // reused row's height comes rounds after its new key): a new
            // frame tops the sweep up, not over.
            sweep.1.retain(|k| stale.contains(k));
            if sweep.0 != Some(now) {
                sweep.0 = Some(now);
                let more = STALE_SWEEP.saturating_sub(sweep.1.len());
                let have: BTreeSet<K> = sweep.1.iter().cloned().collect();
                let next: Vec<K> = stale.iter().filter(|k| !have.contains(k) && t.index_of(k).is_some_and(|i| i < a || i >= b)).take(more).cloned().collect();
                sweep.1.extend(next);
            }
            extra = sweep.1.iter().filter_map(|k| { let i = t.index_of(k)?; (i < a || i >= b).then(|| (i, k.clone())) }).collect();
        }
        if extra.is_empty() { return; }
        let mut all: Vec<(usize, K)> = keys.drain(..).enumerate().map(|(j, k)| (a + j, k)).collect();
        all.append(&mut extra);
        all.sort_by_key(|(i, _)| *i);
        *keys = all.into_iter().map(|(_, k)| k).collect();
    }
}

/// What keeps the reader's place while rows change.
enum Hold<K> {
    /// Nothing: at the start, it stays there.
    Stay,
    /// At the end of a list anchored there: it stays at the end.
    End,
    /// This row's top was here, the offset there.
    Row(K, i64, i64),
}

impl<'b, K: Ord + Clone + 'static> Window<'b, K> {
    fn new(cx: &mut Ui<'b>, estimate: f32) -> &'b Self { Self::make(cx, estimate, None) }

    /// A window following the page (`follow`).
    fn following(cx: &mut Ui<'b>, estimate: f32) -> &'b Self {
        Self::make(cx, estimate, Some(Follow::new()))
    }

    fn make(cx: &mut Ui<'b>, estimate: f32, follow: Option<Follow<K>>) -> &'b Self {
        let window = Window {
            tree: RefCell::new(Measured::new()),
            stamp: cx.input(0),
            offset: cx.input((0.0f32, 0.0f32)),
            viewport: cx.bounds_cell(),
            estimate: units(estimate),
            anchor_end: Cell::new(false),
            want: cx.input(None),
            pinned: cx.input(None),
            follow,
        };
        cx.alloc(window)
    }

    /// `f` of the tree, following its changes in a rule.
    fn read<'c, R>(&self, cx: &Ctx<'c>, f: impl FnOnce(&Measured<K>) -> R) -> R where 'b: 'c {
        let _ = cx[self.stamp];
        f(&self.tree.borrow())
    }

    /// The offset and the viewport's height, in units.
    fn view<'c>(&self, cx: &Ctx<'c>) -> (i64, i64) where 'b: 'c {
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

    /// Before the rows change: the row the reader sees and where.
    fn hold(&self, cx: &Ctx<'b>) -> Hold<K> {
        // The page keeps its own place.
        if self.follow.is_some() { return Hold::Stay; }
        let (at, height) = self.view(cx);
        let t = self.tree.borrow();
        let end = self.anchor_end.get();
        if !end && at == 0 { return Hold::Stay; }
        if end && at + height >= t.total() { return Hold::End; }
        let (first, last) = t.meeting(at, at + height);
        let i = if end { last.saturating_sub(1).max(first) } else { first };
        match t.key_at(i) {
            Some(key) => Hold::Row(key.clone(), t.top_at(i), at),
            None => Hold::Stay,
        }
    }

    /// After: the offset moved by as much as the held row's top did
    /// (`virtual_window::anchored_offset`), and the tree's readers told.
    fn restore(&self, cx: &mut Ctx<'b>, hold: Hold<K>) {
        let (at, height) = self.view(cx);
        let next = {
            let t = self.tree.borrow();
            let max = (t.total() - height).max(0);
            match hold {
                Hold::Stay => None,
                Hold::End => Some(max),
                Hold::Row(key, old, was) => t.top_of(&key).map(|new| (was + (new - old)).clamp(0, max)),
            }
        };
        if let Some(next) = next && next != at { cx[self.offset].1 = pixels(next); }
        cx[self.stamp] += 1;
    }

    /// The list is now `keys`: each keeps its height, a new one takes the
    /// estimate. What it shares with the list before at its start and its
    /// end stays; only the rows between are taken out and put in (an
    /// append, a prepend or an edit in place touches the rows it changed).
    fn take_keys(&self, cx: &mut Ctx<'b>, keys: &[K]) {
        let hold = self.hold(cx);
        {
            let mut t = self.tree.borrow_mut();
            let old = t.all();
            let same = |a: &[K], b: &[K]| a.iter().zip(b).take_while(|(x, y)| x == y).count();
            let start = same(&old, keys);
            let end = old[start..].iter().rev().zip(keys[start..].iter().rev()).take_while(|(x, y)| x == y).count();
            // Much between them changed: one pass over the whole order.
            if (old.len().max(keys.len()) - start - end) * BULK >= old.len() {
                if let Some(f) = &self.follow { f.keep_all(&t); }
                t.rebuild(keys, self.estimate);
                if let Some(f) = &self.follow { f.all(&mut t); }
                drop(t);
                return self.restore(cx, hold);
            }
            let heights: BTreeMap<K, i64> = old[start..old.len() - end].iter().map(|k| (k.clone(), t.height(k).unwrap_or(self.estimate))).collect();
            let kept: BTreeSet<&K> = if self.follow.is_some() { keys[start..keys.len() - end].iter().collect() } else { BTreeSet::new() };
            for key in &old[start..old.len() - end] {
                t.remove(key);
                if let Some(f) = &self.follow && !kept.contains(key) { f.gone(key, heights.get(key).copied()); }
            }
            let before = keys.get(keys.len() - end);
            for key in &keys[start..keys.len() - end] {
                let h = heights.get(key).copied().or_else(|| t.height(key));
                let h = match (&self.follow, h) { (Some(f), None) => f.back(key), (_, h) => h };
                t.insert(key.clone(), h.unwrap_or(self.estimate), before);
            }
        }
        self.restore(cx, hold);
    }

    /// The keys `order` changed since `since`, each put before the key
    /// after it (or taken out).
    fn take_changes(&self, cx: &mut Ctx<'b>, order: &dyn Order<'b, K>, since: &Cell<u64>) {
        let (changed, count) = order.changed(cx, since.get());
        since.set(count);
        let Some(changed) = changed else {
            let keys = order.keys(cx);
            return self.take_keys(cx, &keys);
        };
        if changed.is_empty() { return; }
        // Many changed (a filter flipped, a sort reversed): the whole
        // order, built in one pass, costs less than a split and a merge
        // for each.
        if changed.len() * BULK >= self.tree.borrow().len() {
            let keys = order.keys(cx);
            let hold = self.hold(cx);
            {
                let mut t = self.tree.borrow_mut();
                if let Some(f) = &self.follow { f.keep_all(&t); }
                t.rebuild(&keys, self.estimate);
                if let Some(f) = &self.follow { f.all(&mut t); }
            }
            return self.restore(cx, hold);
        }
        let hold = self.hold(cx);
        {
            let mut t = self.tree.borrow_mut();
            let mut shown = Vec::new();
            let mut next: BTreeMap<K, Option<K>> = BTreeMap::new();
            for key in changed {
                match order.next(cx, &key) {
                    Some(after) => { next.insert(key.clone(), after); shown.push(key); }
                    None => { let h = t.height(&key); t.remove(&key); if let Some(f) = &self.follow { f.gone(&key, h); } }
                }
            }
            // Last first: the key after each is in place when it is placed.
            order.sort(cx, &mut shown);
            for key in shown.iter().rev() {
                let h = match (&self.follow, t.height(key)) { (Some(f), None) => f.back(key), (_, h) => h };
                t.insert(key.clone(), h.unwrap_or(self.estimate), next.get(key).and_then(|k| k.as_ref()));
            }
        }
        self.restore(cx, hold);
    }

    /// Heights the layout measured, by key.
    fn take_heights(&self, cx: &mut Ctx<'b>, heights: impl IntoIterator<Item = (K, f32)>) {
        let hold = self.hold(cx);
        {
            let mut t = self.tree.borrow_mut();
            for (key, h) in heights {
                t.set(&key, units(h));
                if let Some(f) = &self.follow && t.contains(&key) { f.measured(&key); }
            }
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
            let heights: Vec<(K, f32)> = { let by_id = by_id.borrow(); batch.iter().filter_map(|(id, h)| Some((by_id.get(id)?.clone(), *h))).collect() };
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
            let gone: Vec<K> = { let t = window.tree.borrow(); rows.borrow().keys().filter(|k| !t.contains(k)).cloned().collect() };
            let gone = if gone.is_empty() || rekey.is_none() { gone } else {
                let (a, b) = window.shown(cx);
                let wanted = window.read(cx, |t| t.keys(a, b));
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
                let since: &'b Cell<u64> = cx.alloc(Cell::new(0));
                cx.rule_effect(move |cx| order.stamp(cx), move |cx, _| { window.take_changes(cx, order, since); drop_gone(cx); });
                // Following the page: a row out of the window whose value
                // changed is measured again (its height may have), in a
                // sweep over the next frames.
                if let Some(f) = &window.follow {
                    let seen: &'b Cell<Option<u64>> = cx.alloc(Cell::new(None));
                    cx.rule_effect(move |cx| order.source_stamp(cx), move |cx, _| {
                        let Some(was) = seen.get() else { seen.set(Some(order.source_changed(cx, u64::MAX).1)); return };
                        let (changed, now) = order.source_changed(cx, was);
                        seen.set(Some(now));
                        let out: Vec<K> = {
                            let (t, mounted) = (window.tree.borrow(), rows.borrow());
                            match changed {
                                // A key that left in this flush too forgets its
                                // height (`take_changes` ran first).
                                Some(keys) => keys.into_iter().filter(|k| { f.changed_out(k); t.contains(k) && !mounted.contains_key(k) }).collect(),
                                None => { f.kept.borrow_mut().clear(); t.all().into_iter().filter(|k| !mounted.contains_key(k)).collect() }
                            }
                        };
                        if out.is_empty() { return; }
                        for key in &out { f.stale(key); }
                        cx[window.stamp] += 1;
                    });
                    // A row's height depends on its width: a list that
                    // narrows or widens measures every row again.
                    let width: &'b Cell<Option<f32>> = cx.alloc(Cell::new(None));
                    cx.rule_effect(move |cx| cx[window.viewport].width, move |cx, w| {
                        let was = width.replace(Some(w));
                        if was.is_none_or(|was| was == w || was == 0.0) { return; }
                        { let mounted = rows.borrow(); f.widened(&|k| mounted.contains_key(k)); }
                        cx[window.stamp] += 1;
                    });
                }
            }
            Source::Keys(keys) => {
                let keys = cx.alloc(keys);
                cx.rule_effect(move |cx| keys(cx), move |cx, keys| { window.take_keys(cx, &keys); drop_gone(cx); });
            }
        }
        // Where the focused row goes while out of the window: its top.
        let pinned_place: Derived<'b, Option<(K, f32)>> = cx.derive(move |cx| {
            let key = cx[window.pinned].clone()?;
            let (a, b) = window.shown(cx);
            let i = window.read(cx, |t| t.index_of(&key))?;
            (i < a || i >= b).then(|| (key, pixels(window.read(cx, |t| t.top_at(i)))))
        });
        // The rows out.
        cx.rule_effect(move |cx| {
            let (a, b) = window.shown(cx);
            let mut keys = window.read(cx, |t| t.keys(a, b));
            if let Some(f) = &window.follow { window.read(cx, |t| f.batch(t, a, b, &mut keys, &|| super::root::time(cx))); }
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
                        let at = window.tree.borrow().index_of(key).unwrap_or(0);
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
                let t = window.tree.borrow();
                rows.borrow_mut().iter_mut().filter_map(|(key, row)| {
                    let i = t.index_of(key)?;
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
    let room = move |cx: &Ctx<'b>| {
        let (a, b) = window.shown(cx);
        window.read(cx, |t| (t.top_at(a), t.total() - t.top_at(b)))
    };
    let container = div().scroll_offset(window.offset).bounds(window.viewport)
        .child(div().style_with(move |cx, s| s.h(px(pixels(room(cx).0)))))
        .child(region)
        .child(div().style_with(move |cx, s| s.h(px(pixels(room(cx).1)))));
    KeyedVirtualList { container, offset: window.offset, window }
}

/// A list of a template's rows over `order` that follows the page: when it
/// has at least `holes::rows_shown_from` rows at mount and its parent
/// stacks its children in a plain column (no gap, wrap or reversal,
/// stretched across, from the start), only the rows meeting the window
/// (widened by half of it each way) are mounted, with room above and below
/// for the rest, each row measured (a batch a round, reusing the rows):
/// the list is as tall, and its rows where, they would be all mounted,
/// once rows changed out of the window are measured again (a sweep a
/// frame, `Follow::stale`). Else every row is mounted (`delta_region`).
pub(crate) fn follow<'b, K: Ord + Clone + 'static>(order: Box<dyn Order<'b, K> + 'b>, row: RowFn<'b, K>, rekey: &'b dyn super::template::Rekey<'b, K>, presence: Option<crate::motion::Motion>) -> View<'b> {
    View(Inner::Keyed(Box::new(move |cx: &mut Ui<'b>, parent: El, anchor: El| {
        let on = presence.is_none() && super::holes::shown_from().is_some_and(|from| order.keys(cx).len() >= from) && stacks(parent);
        if !on {
            let View(Inner::Keyed(mount)) = super::regions::delta_region(order, row, presence) else { unreachable!("a region") };
            return mount(cx, parent, anchor);
        }
        let window = Window::following(cx, FOLLOW_ESTIMATE);
        let room = move |cx: &Ctx<'b>| {
            let (a, b) = window.shown(cx);
            window.read(cx, |t| (t.top_at(a), t.total() - t.top_at(b)))
        };
        // As tall as the tree says, whatever is mounted: while the rows
        // and the room around them change over a round, what follows the
        // list (and the page's scroll range) stays where it is.
        let view: View<'b> = div().bounds(window.viewport)
            .style_with(move |cx, s| s.h(px(pixels(window.read(cx, |t| t.total())))))
            .child(div().style_with(move |cx, s| s.h(px(pixels(room(cx).0)))))
            .child(region(window, Source::Order(order), row, Some(rekey)))
            .child(div().style_with(move |cx, s| s.h(px(pixels(room(cx).1)))))
            .into();
        with_insert(Some((parent, anchor)), || mount_view(cx, view, parent));
    })))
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

impl<K: 'static> Styled for KeyedVirtualList<'_, K> {
    fn style_mut(&mut self) -> &mut crate::style::StyleRefinement { self.container.style_mut() }
}

impl<'b, K: 'static> From<KeyedVirtualList<'b, K>> for View<'b> {
    fn from(list: KeyedVirtualList<'b, K>) -> View<'b> { list.container.into() }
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
        self.window.read(cx, |t| t.keys(v.start, v.end))
    }
    /// How many rows the list has.
    pub fn len(&self, cx: &Ctx<'b>) -> usize { self.window.read(cx, |t| t.len()) }
    /// Whether it has none.
    pub fn is_empty(&self, cx: &Ctx<'b>) -> bool { self.len(cx) == 0 }
    /// Where `key`'s row is in the list order, if it is in the list.
    pub fn index_of(&self, cx: &Ctx<'b>, key: &K) -> Option<usize> { self.window.read(cx, |t| t.index_of(key)) }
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
        let Some((top, h, end)) = self.window.read(cx, |t| Some((t.top_of(key)?, t.height(key)?, t.total()))) else { return false };
        let bottom = top + h;
        let (at, height) = self.window.view(cx);
        let next = match align {
            Align::Start => top,
            Align::End => bottom - height,
            Align::Nearest => if top < at { top } else if bottom > at + height { bottom - height } else { at },
        }.clamp(0, (end - height).max(0));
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
    /// Scrolls to the end: the newest row of a timeline.
    pub fn scroll_to_end(&self, cx: &mut Ctx<'b>) {
        let (at, height) = self.window.view(cx);
        let next = (self.window.read(cx, |t| t.total()) - height).max(0);
        if next != at { cx[self.window.offset].1 = pixels(next); }
    }
}

use super::IntoView;
impl<'b, K: 'static> IntoView<'b> for KeyedVirtualList<'b, K> { fn into_view(self) -> View<'b> { self.into() } }
