//! A scrolling list that mounts only the rows near its viewport, on the
//! new API: its offset, its viewport's height and its rows' measured
//! heights are cells, and the window and the anchoring are rules over them.
//!
//! The rows to mount come from `virtual_window::window` (verified: exactly
//! the rows meeting the viewport widened by half a viewport each way).
//! Unmeasured rows take the estimate; each mounted row's height is a bounds
//! cell. When measured heights move the rows above the viewport,
//! `virtual_window::anchored_offset` (verified) moves the offset by as
//! much, so the first visible row stays where the reader sees it.

use super::{Ctx, Element, Row, Ui, View, div, keyed};
use crate::style::{Styled, px};
use crate::virtual_window::{UNIT, anchored_offset, window};
use alloc::vec::Vec;
use craft_reactive::Input;

fn units(pixels: f32) -> i64 {
    let v = crate::math::round(pixels * UNIT as f32);
    if v.is_nan() { 0 } else { (v as i64).clamp(0, 1 << 40) }
}

fn tops_of(heights: &[f32]) -> Vec<i64> {
    let mut tops = Vec::with_capacity(heights.len() + 1);
    let mut at = 0i64;
    tops.push(0);
    for &h in heights {
        at = (at + units(h)).min(1 << 50);
        tops.push(at);
    }
    tops
}

/// A vertical list of `count` rows drawn by `row` (its item is the row's
/// index), each about `estimate` pixels tall, mounting only the rows near
/// its viewport. Its scroll offset is `offset`, a cell: write it to scroll
/// (to a row: its top, from [`VirtualList::top_of`]). Give it a height.
pub fn virtual_list<'b>(
    cx: &mut Ui<'b>,
    count: impl Fn(&Ctx) -> usize + 'b,
    estimate: f32,
    row: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, usize>) -> View<'c> + 'b,
) -> VirtualList<'b> {
    let offset = cx.input((0.0f32, 0.0f32));
    let viewport = cx.bounds_cell();
    let heights: &'b Input<'static, Vec<f32>> = cx.input(Vec::new());
    // Heights for the current count: measured, else the estimate; and the
    // rows' tops in fixed-point units.
    let tops = cx.derive(move |cx| {
        let mut h = cx[heights].clone();
        h.resize(count(cx), estimate);
        tops_of(&h)
    });
    let shown = cx.derive(move |cx| {
        let height = units(cx[viewport].height);
        window(&cx[tops], units(cx[offset].1), height, height / 2)
    });
    // Anchoring: keep the first visible row in place when heights above it
    // change.
    let previous = cx.alloc(core::cell::RefCell::new(None::<Vec<i64>>));
    cx.effect(move |cx| cx[tops].clone(), move |cx, new| {
        let old = previous.borrow_mut().replace(new.clone());
        let Some(old) = old else { return };
        let at = units(cx[offset].1);
        let (anchor, _) = window(&old, at, 0, 0);
        if anchor >= new.len() || anchor >= old.len() { return; }
        let content = new[new.len() - 1];
        let max = (content - units(cx[viewport].height)).max(0);
        let next = anchored_offset(&old, &new, anchor, at, max);
        if next != at { cx[offset].1 = next as f32 / UNIT as f32; }
    });
    let row = cx.alloc(row);
    let rows = keyed(move |cx| { let (a, b) = cx[shown]; (a..b).map(|i| (i, i)) }, move |r| {
        let index = r.cx.ctx()[r.item];
        // Its measured height, into the list's.
        let size = r.cx.bounds_cell();
        r.cx.effect(move |cx| cx[size].height, move |cx, h| {
            if h > 0.0 {
                let heights = &mut cx[heights];
                if heights.len() <= index { heights.resize(index + 1, estimate); }
                if heights[index] != h { heights[index] = h; }
            }
        });
        // The item is its index in the whole list.
        let view = row(Row { cx: &mut *r.cx, item: r.item, index: r.item });
        div().bounds(size).child(view).into()
    });
    let container = div().scroll_offset(offset).bounds(viewport)
        .child(div().style_with(move |cx, s| s.h(px(cx[tops][cx[shown].0] as f32 / UNIT as f32))))
        .child(rows)
        .child(div().style_with(move |cx, s| { let t = &cx[tops]; s.h(px((t[t.len() - 1] - t[cx[shown].1]) as f32 / UNIT as f32)) }));
    VirtualList { container, offset, tops }
}

/// A list built by [`virtual_list`]: its container, to style and give an
/// id, and its cells.
pub struct VirtualList<'b> {
    container: Element<'b>,
    /// Its scroll offset: written as it scrolls; write it to scroll.
    pub offset: &'b Input<'static, (f32, f32)>,
    tops: &'b craft_reactive::Derived<'static, Vec<i64>>,
}

impl<'b> VirtualList<'b> {
    /// Row `index`'s top in the list's content, from measured heights and
    /// the estimate: `cx[list.offset] = (0.0, list.top_of(cx, 600))` scrolls
    /// to it (sheet row 35).
    pub fn top_of(&self, cx: &Ctx, index: usize) -> f32 {
        let t = &cx[self.tops];
        t[index.min(t.len() - 1)] as f32 / UNIT as f32
    }
    /// A handle to read positions from handlers after the list is built.
    pub fn tops(&self) -> &'b craft_reactive::Derived<'static, Vec<i64>> { self.tops }
}

impl Styled for VirtualList<'_> {
    fn style(&mut self) -> &mut crate::style::StyleRefinement { self.container.style() }
}

impl<'b> VirtualList<'b> {
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.container = self.container.id(key); self }
}

impl<'b> From<VirtualList<'b>> for View<'b> {
    fn from(list: VirtualList<'b>) -> View<'b> { list.container.into() }
}

/// Row `index`'s top in pixels in a list's content, from its
/// [`VirtualList::tops`]: `cx[list.offset] = (0.0, top(cx, tops, 600))`
/// scrolls to it (sheet row 35).
pub fn top(cx: &Ctx, tops: &craft_reactive::Derived<'static, Vec<i64>>, index: usize) -> f32 {
    let t = &cx[tops];
    t[index.min(t.len() - 1)] as f32 / UNIT as f32
}

/// A vertical list of rows keyed by `K`, in the order `keys` gives, each
/// about `estimate` pixels tall, mounting only the rows near its viewport.
/// Unlike [`virtual_list`], a row is its key's: sorting, inserting or
/// removing rows moves the mounted rows with their keys, so a row keeps its
/// state and focus (sheet rows 33 and 34), and measured heights stay with
/// their rows. When rows are inserted above, or rows above change height,
/// the first visible row stays where the reader sees it (anchored by its
/// key). Give it a height.
pub fn virtual_list_by<'b, K: Ord + Clone + 'static>(
    cx: &mut Ui<'b>,
    keys: impl Fn(&Ctx) -> Vec<K> + 'b,
    estimate: f32,
    row: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, K>) -> View<'c> + 'b,
) -> KeyedVirtualList<'b, K> {
    use alloc::collections::BTreeMap;
    let offset = cx.input((0.0f32, 0.0f32));
    let viewport = cx.bounds_cell();
    let heights: &'b Input<'static, BTreeMap<K, f32>> = cx.input(BTreeMap::new());
    let keys = cx.derive(keys);
    let tops = cx.derive(move |cx| {
        let h = &cx[heights];
        let mut tops = Vec::with_capacity(cx[keys].len() + 1);
        let mut at = 0i64;
        tops.push(0);
        for k in &cx[keys] {
            at = (at + units(h.get(k).copied().unwrap_or(estimate))).min(1 << 50);
            tops.push(at);
        }
        tops
    });
    let shown = cx.derive(move |cx| {
        let height = units(cx[viewport].height);
        window(&cx[tops], units(cx[offset].1), height, height / 2)
    });
    // Anchoring by key: the row at the viewport's top keeps its place on
    // screen through inserts above it, removals, sorts and new heights.
    // The anchor is the first row showing, or with `anchor_end` the last
    // (a timeline: what grows above the newest message moves the older
    // ones up, as a chat does).
    let anchor_end: &'b core::cell::Cell<bool> = cx.alloc(core::cell::Cell::new(false));
    let previous = cx.alloc(core::cell::RefCell::new(None::<(Vec<K>, Vec<i64>)>));
    cx.effect(move |cx| (cx[keys].clone(), cx[tops].clone()), move |cx, (new_keys, new_tops)| {
        let old = previous.borrow_mut().replace((new_keys.clone(), new_tops.clone()));
        let Some((old_keys, old_tops)) = old else { return };
        let at = units(cx[offset].1);
        let height = units(cx[viewport].height);
        let old_end = old_tops[old_tops.len() - 1];
        let max = (new_tops[new_tops.len() - 1] - height).max(0);
        let end = anchor_end.get();
        // At the very start (or, anchored at the end, at the very end)
        // the list stays there.
        if !end && at == 0 { return; }
        if end && at + height >= old_end {
            if max != at { cx[offset].1 = max as f32 / UNIT as f32; }
            return;
        }
        let (first, last) = window(&old_tops, at, height, 0);
        let anchor = if end { last.saturating_sub(1).max(first) } else { first };
        let Some(key) = old_keys.get(anchor) else { return };
        let Some(now) = new_keys.iter().position(|k| k == key) else { return };
        let into = at - old_tops[anchor];
        let next = (new_tops[now] + into).clamp(0, max);
        if next != at { cx[offset].1 = next as f32 / UNIT as f32; }
    });
    // The row holding focus stays mounted when it leaves the window (a
    // cell being edited, a row a screen reader is on): out of flow, at its
    // place in the content, so it keeps its state, its focus and its
    // accessible identity (sheet rows 33, 47 and 48).
    let pinned: &'b Input<'static, Option<K>> = cx.input(None);
    // A row asked to take focus (`ListHandle::focus`): it does when it
    // mounts, or at once if it is mounted.
    let want: &'b Input<'static, Option<K>> = cx.input(None);
    let pinned_place = cx.derive(move |cx| {
        let key = cx[pinned].clone()?;
        let (a, b) = cx[shown];
        let i = cx[keys].iter().position(|k| *k == key)?;
        (i < a || i >= b).then(|| (key, cx[tops][i] as f32 / UNIT as f32))
    });
    let row = cx.alloc(row);
    let rows = keyed(move |cx| {
        let (a, b) = cx[shown];
        let mut rows: Vec<(K, K)> = cx[keys][a..b].iter().map(|k| (k.clone(), k.clone())).collect();
        if let Some((k, _)) = &cx[pinned_place] { rows.push((k.clone(), k.clone())); }
        rows
    }, move |r| {
        let key = r.cx.ctx()[r.item].clone();
        let size = r.cx.bounds_cell();
        let k1 = key.clone();
        r.cx.effect(move |cx| cx[size].height, move |cx, h| {
            if h > 0.0 && cx[heights].get(&k1) != Some(&h) { cx[heights].insert(k1.clone(), h); }
        });
        // Its place in the whole list, not the window: kept by the row
        // (only the window's rows exist).
        let index = r.cx.input(0usize);
        let k0 = key.clone();
        r.cx.effect(move |cx| cx[keys].iter().position(|k| *k == k0).unwrap_or(0), move |cx, at| cx.ctx().set(index, at));
        let view = row(Row { cx: &mut *r.cx, item: r.item, index });
        let (k2, k3, k4) = (key.clone(), key.clone(), key);
        let slot = r.cx.node_ref();
        r.cx.effect(move |cx| cx[want].as_ref() == Some(&k4) && cx[slot].is_some(), move |cx, go| {
            if !go { return; }
            let cx = cx.ctx();
            cx[want] = None;
            if let Some(el) = cx[slot] { el.focus_within(); }
        });
        div().bounds(size).node_ref(slot)
            .on_focus_within(move |cx, on| {
                let cx = cx.ctx();
                if on { if cx[pinned].as_ref() != Some(&k2) { cx[pinned] = Some(k2.clone()); } }
                else if cx[pinned].as_ref() == Some(&k2) { cx[pinned] = None; }
            })
            .style_with(move |cx, s| match &cx[pinned_place] {
                Some((k, top)) if *k == k3 => {
                    use crate::view::arrange::{ItemBuilder, OverlayItem};
                    use crate::style::Insets;
                    let mut s = s;
                    s.refine(&OverlayItem::out_of_flow().left(px(0.0)).right(px(0.0)).top(px(*top)).into_spec().base);
                    s
                }
                _ => s,
            })
            .child(view).into()
    });
    let container = div().scroll_offset(offset).bounds(viewport)
        .child(div().style_with(move |cx, s| s.h(px(cx[tops][cx[shown].0] as f32 / UNIT as f32))))
        .child(rows)
        .child(div().style_with(move |cx, s| { let t = &cx[tops]; s.h(px((t[t.len() - 1] - t[cx[shown].1]) as f32 / UNIT as f32)) }));
    KeyedVirtualList { container, offset, tops, keys, viewport, anchor_end, want }
}

/// A list built by [`virtual_list_by`]: its container, to style and give
/// an id, and the queries and moves a timeline or a grid needs (sheet
/// row 35): which rows show, where a row is, and scrolling to one.
pub struct KeyedVirtualList<'b, K: 'static> {
    container: Element<'b>,
    /// Its scroll offset: written as it scrolls; write it to scroll.
    pub offset: &'b Input<'static, (f32, f32)>,
    tops: &'b craft_reactive::Derived<'static, Vec<i64>>,
    keys: &'b craft_reactive::Derived<'static, Vec<K>>,
    viewport: &'b Input<'static, crate::paint::Bounds>,
    anchor_end: &'b core::cell::Cell<bool>,
    want: &'b Input<'static, Option<K>>,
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
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.container = self.container.id(key); self }
    /// Keeps the last row showing in place instead of the first (a chat
    /// timeline): content growing or arriving above it pushes what is
    /// above up, and a list scrolled to its end stays at its end.
    pub fn anchor_end(self) -> Self { self.anchor_end.set(true); self }
    /// A handle to query and move the list from handlers after it is built.
    pub fn handle(&self) -> ListHandle<'b, K> { ListHandle { offset: self.offset, tops: self.tops, keys: self.keys, viewport: self.viewport, want: self.want } }
}

impl<K: 'static> Styled for KeyedVirtualList<'_, K> {
    fn style(&mut self) -> &mut crate::style::StyleRefinement { self.container.style() }
}

impl<'b, K: 'static> From<KeyedVirtualList<'b, K>> for View<'b> {
    fn from(list: KeyedVirtualList<'b, K>) -> View<'b> { list.container.into() }
}

/// A keyed list's queries and moves, usable from any handler or rule.
pub struct ListHandle<'b, K: 'static> {
    offset: &'b Input<'static, (f32, f32)>,
    tops: &'b craft_reactive::Derived<'static, Vec<i64>>,
    keys: &'b craft_reactive::Derived<'static, Vec<K>>,
    viewport: &'b Input<'static, crate::paint::Bounds>,
    want: &'b Input<'static, Option<K>>,
}

impl<K> Clone for ListHandle<'_, K> {
    fn clone(&self) -> Self { *self }
}
impl<K> Copy for ListHandle<'_, K> {}

impl<'b, K: Ord + Clone + 'static> ListHandle<'b, K> {
    /// The rows that show, wholly or in part: `start..end` in list order.
    /// Reactive: a rule reading it follows scrolling and new rows.
    pub fn visible(&self, cx: &Ctx) -> core::ops::Range<usize> {
        let (a, b) = window(&cx[self.tops], units(cx[self.offset].1), units(cx[self.viewport].height), 0);
        a..b
    }
    /// The keys of the rows that show.
    pub fn visible_keys(&self, cx: &Ctx) -> Vec<K> { cx[self.keys][self.visible(cx)].to_vec() }
    /// Where `key`'s row is in the list order, if it is in the list.
    pub fn index_of(&self, cx: &Ctx, key: &K) -> Option<usize> { cx[self.keys].iter().position(|k| k == key) }
    /// Whether the viewport is at the end of the list (a timeline following
    /// its newest message).
    pub fn at_end(&self, cx: &Ctx) -> bool {
        let t = &cx[self.tops];
        units(cx[self.offset].1) + units(cx[self.viewport].height) >= t[t.len() - 1]
    }
    /// Scrolls so that `key`'s row shows, placed by `align`; whether it is
    /// in the list. Rows not yet measured take the estimate, and anchoring
    /// keeps the row in place as they are.
    pub fn scroll_to(&self, cx: &mut Ctx, key: &K, align: Align) -> bool {
        let Some(i) = self.index_of(cx, key) else { return false };
        let t = &cx[self.tops];
        let (top, bottom, end) = (t[i], t[i + 1], t[t.len() - 1]);
        let height = units(cx[self.viewport].height);
        let at = units(cx[self.offset].1);
        let next = match align {
            Align::Start => top,
            Align::End => bottom - height,
            Align::Nearest => if top < at { top } else if bottom > at + height { bottom - height } else { at },
        }.clamp(0, (end - height).max(0));
        if next != at { cx[self.offset].1 = next as f32 / UNIT as f32; }
        true
    }
    /// Moves focus to `key`'s row (its first focusable element), scrolling
    /// it into view and mounting it if it was not: arrow keys through a
    /// virtual list (sheet rows 47 and 48). Whether it is in the list.
    pub fn focus(&self, cx: &mut Ctx, key: &K) -> bool {
        if !self.scroll_to(cx, key, Align::Nearest) { return false; }
        cx[self.want] = Some(key.clone());
        true
    }
    /// Scrolls to the end: the newest row of a timeline.
    pub fn scroll_to_end(&self, cx: &mut Ctx) {
        let t = &cx[self.tops];
        let next = (t[t.len() - 1] - units(cx[self.viewport].height)).max(0);
        if next != units(cx[self.offset].1) { cx[self.offset].1 = next as f32 / UNIT as f32; }
    }
}

use super::IntoView;
impl<'b> IntoView<'b> for VirtualList<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b, K: 'static> IntoView<'b> for KeyedVirtualList<'b, K> { fn into_view(self) -> View<'b> { self.into() } }
