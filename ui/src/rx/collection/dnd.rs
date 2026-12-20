//! Drag and drop in a collection, as data: where a drop goes
//! ([`DropTarget`]: the collection itself, or an item, on it or before or
//! after it), what it does ([`DropOperation`]), and the rules React Aria's
//! `useDroppableCollection` and `ListDropTargetDelegate` follow to find
//! one: under the pointer ([`target_at`]), from the keyboard ([`step`],
//! [`page`], [`default_target`]), its label ([`label`]), and what a
//! reorder makes of an order ([`reorder`]).
//!
//! The keyboard walks a collection's targets in the order React Aria's
//! `DropTargetKeyboardNavigation` does: the root, then for each item shown
//! its "before" and "on", and "after" an item only where the next one
//! shown is shallower (the last of its folder), climbing out one folder
//! at a time. An item's "after" and the next one's "before" are the same
//! place, so only one is a stop.
//!
//! Nothing here holds cells or elements: a component lends its order as a
//! [`Flow`] and says which targets are valid.

use super::delegate::Paging;
use crate::a11y::Orientation;
use crate::events::{Key, Modifiers};
use alloc::collections::BTreeSet;
use alloc::vec::Vec;

/// Where a drop on an item goes: before it, on it (into it), or after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DropPosition {
    /// Between it and the item before it.
    Before,
    /// Onto it: into a folder, onto a row that takes drops.
    On,
    /// Between it and the item after it.
    After,
}

/// Where a drop goes in a collection (React Aria's `DropTarget`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DropTarget<K> {
    /// The collection as a whole (an empty list, a folder pane).
    Root,
    /// An item, at a position.
    Item(K, DropPosition),
}

impl<K> DropTarget<K> {
    /// Before `key`.
    pub fn before(key: K) -> Self { DropTarget::Item(key, DropPosition::Before) }
    /// On `key`.
    pub fn on(key: K) -> Self { DropTarget::Item(key, DropPosition::On) }
    /// After `key`.
    pub fn after(key: K) -> Self { DropTarget::Item(key, DropPosition::After) }
    /// The item it is at, if not the root.
    pub fn key(&self) -> Option<&K> { match self { DropTarget::Item(k, _) => Some(k), DropTarget::Root => None } }
    /// Its position at its item, if not the root.
    pub fn position(&self) -> Option<DropPosition> { match self { DropTarget::Item(_, p) => Some(*p), DropTarget::Root => None } }
    /// Whether it is between items (before or after one): a reorder or an
    /// insert, not a drop onto something.
    pub fn is_between(&self) -> bool { matches!(self, DropTarget::Item(_, DropPosition::Before | DropPosition::After)) }
}

/// What a drop does with what was dragged (React Aria's `DropOperation`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DropOperation {
    /// The items go: out of where they were, into where they are dropped.
    Move,
    /// Copies of the items come in; the items stay.
    Copy,
    /// Links to the items come in.
    Link,
    /// Nothing: the target does not take this drop.
    Cancel,
}

/// The operations a drag allows (React Aria's `getAllowedDropOperations`),
/// in their order of preference: move, copy, link.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Operations(u8);

impl Operations {
    /// None.
    pub const NONE: Operations = Operations(0);
    /// Move alone.
    pub const MOVE: Operations = Operations(1);
    /// Copy alone.
    pub const COPY: Operations = Operations(2);
    /// Link alone.
    pub const LINK: Operations = Operations(4);
    /// Move, copy and link.
    pub const ALL: Operations = Operations(7);

    /// The operations in `ops`.
    pub fn of(ops: &[DropOperation]) -> Self { Operations(ops.iter().fold(0, |m, op| m | Self::bit(*op))) }
    pub(crate) fn from_bits(bits: u32) -> Self { Operations(bits as u8 & Self::ALL.0) }
    pub(crate) fn bit(op: DropOperation) -> u8 { match op { DropOperation::Move => 1, DropOperation::Copy => 2, DropOperation::Link => 4, DropOperation::Cancel => 0 } }
    /// Whether it allows `op` (never `Cancel`).
    pub fn allows(self, op: DropOperation) -> bool { op != DropOperation::Cancel && self.0 & Self::bit(op) != 0 }
    /// Those in both.
    pub fn and(self, other: Operations) -> Operations { Operations(self.0 & other.0) }
    /// The first it allows, in the order move, copy, link; `Cancel` with none.
    pub fn first(self) -> DropOperation {
        [DropOperation::Move, DropOperation::Copy, DropOperation::Link].into_iter().find(|op| self.allows(*op)).unwrap_or(DropOperation::Cancel)
    }
}

/// The operation the modifier keys held ask for, as platforms read them
/// during a drag: on a Mac, Option copies, Command moves and both link; on
/// others, Control copies, Shift moves and both link. `None` with none
/// held.
pub fn modifier_operation(modifiers: Modifiers, mac: bool) -> Option<DropOperation> {
    let (copy, mv) = if mac { (modifiers.alt, modifiers.platform) } else { (modifiers.control, modifiers.shift) };
    match (copy, mv) {
        (true, true) => Some(DropOperation::Link),
        (true, false) => Some(DropOperation::Copy),
        (false, true) => Some(DropOperation::Move),
        (false, false) => None,
    }
}

/// What a drop does: of the operations the source allows (narrowed to the
/// one the modifiers ask for, if any), the one the target prefers
/// (`preferred`, React Aria's `getDropOperation`), else the first. `Cancel`
/// when the target prefers one not allowed, or the modifiers ask for one
/// the source does not allow.
pub fn choose_operation(allowed: Operations, modifiers: Modifiers, mac: bool, preferred: Option<DropOperation>) -> DropOperation {
    let allowed = match modifier_operation(modifiers, mac) { Some(op) => allowed.and(Operations::of(&[op])), None => allowed };
    match preferred {
        Some(DropOperation::Cancel) => DropOperation::Cancel,
        Some(op) if allowed.allows(op) => op,
        Some(_) => DropOperation::Cancel,
        None => allowed.first(),
    }
}

/// A collection's items as a drop's keyboard walks them: in the order
/// shown, each at a depth (0 at the top) under its parent. A list is flat.
pub trait Flow<K> {
    /// The first item shown.
    fn first(&self) -> Option<K>;
    /// The last item shown.
    fn last(&self) -> Option<K>;
    /// The item shown after `key`.
    fn next(&self, key: &K) -> Option<K>;
    /// The item shown before `key`.
    fn prev(&self, key: &K) -> Option<K>;
    /// Every item in collection order. Collections can include items that
    /// are unavailable as keyboard drop targets.
    fn all_keys(&self) -> Vec<K> {
        let mut keys = Vec::new();
        let mut next = self.first();
        while let Some(key) = next {
            next = self.next(&key);
            keys.push(key);
        }
        keys
    }
    /// The item to focus after an insertion. A closed branch can
    /// keep focus on the visible folder that received the item.
    fn focus_after_insert(&self, key: &K) -> K where K: Clone { key.clone() }
    /// How deep `key` is, from 0.
    fn depth(&self, key: &K) -> usize { let _ = key; 0 }
    /// The folder `key` is in.
    fn parent(&self, key: &K) -> Option<K> { let _ = key; None }
    /// Whether two items belong to the same section, for sectioned collections.
    fn same_section(&self, a: &K, b: &K) -> Option<bool> { let _ = (a, b); None }
    /// The item a page on from `key` (`down`) or back: the ends by default.
    fn page(&self, key: &K, down: bool) -> Option<K> { let _ = key; if down { self.last() } else { self.first() } }
}

impl<K: Ord + Clone, G: Ord + Clone, R: Ord + Clone> Flow<K> for super::Outline<K, G, R> {
    fn first(&self) -> Option<K> { super::Outline::first(self).cloned() }
    fn last(&self) -> Option<K> { super::Outline::last(self).cloned() }
    fn next(&self, key: &K) -> Option<K> { super::Outline::next(self, key).cloned() }
    fn prev(&self, key: &K) -> Option<K> { super::Outline::prev(self, key).cloned() }
    fn same_section(&self, a: &K, b: &K) -> Option<bool> { Some(self.group_of(a)? == self.group_of(b)?) }
}

impl<K: Ord + Clone> Flow<K> for super::TreeOutline<K> {
    fn first(&self) -> Option<K> { super::TreeOutline::first(self).cloned() }
    fn last(&self) -> Option<K> { super::TreeOutline::last(self).cloned() }
    fn next(&self, key: &K) -> Option<K> { super::TreeOutline::next(self, key).cloned() }
    fn prev(&self, key: &K) -> Option<K> { super::TreeOutline::prev(self, key).cloned() }
    fn depth(&self, key: &K) -> usize { self.level(key).unwrap_or(1).saturating_sub(1) }
    fn parent(&self, key: &K) -> Option<K> { super::TreeOutline::parent(self, key).cloned() }
}

/// Items in a slice's order, flat.
pub struct Flat<'a, K>(pub &'a [K]);

impl<K: PartialEq + Clone> Flow<K> for Flat<'_, K> {
    fn first(&self) -> Option<K> { self.0.first().cloned() }
    fn last(&self) -> Option<K> { self.0.last().cloned() }
    fn next(&self, key: &K) -> Option<K> { let i = self.0.iter().position(|k| k == key)?; self.0.get(i + 1).cloned() }
    fn prev(&self, key: &K) -> Option<K> { let i = self.0.iter().position(|k| k == key)?; self.0.get(i.checked_sub(1)?).cloned() }
    fn all_keys(&self) -> Vec<K> { self.0.to_vec() }
}

/// A flow paged by `paging` (rows, or rows' extents), as Page Up and Down
/// move focus in it.
pub struct Paged<'a, K>(pub &'a dyn Flow<K>, pub Paging<'a, K>);

impl<K: Clone> Flow<K> for Paged<'_, K> {
    fn first(&self) -> Option<K> { self.0.first() }
    fn last(&self) -> Option<K> { self.0.last() }
    fn next(&self, key: &K) -> Option<K> { self.0.next(key) }
    fn prev(&self, key: &K) -> Option<K> { self.0.prev(key) }
    fn all_keys(&self) -> Vec<K> { self.0.all_keys() }
    fn focus_after_insert(&self, key: &K) -> K { self.0.focus_after_insert(key) }
    fn depth(&self, key: &K) -> usize { self.0.depth(key) }
    fn parent(&self, key: &K) -> Option<K> { self.0.parent(key) }
    fn same_section(&self, a: &K, b: &K) -> Option<bool> { self.0.same_section(a, b) }
    fn page(&self, key: &K, down: bool) -> Option<K> {
        super::delegate::page(key, down, self.1, |k| if down { self.0.next(k) } else { self.0.prev(k) }, || if down { self.0.last() } else { self.0.first() })
    }
}

/// The first item shown after `key`'s folder's contents (its subtree), if
/// any: what follows it at its depth or shallower.
fn after_subtree<K>(flow: &dyn Flow<K>, key: &K) -> Option<K> {
    let depth = flow.depth(key);
    let mut at = flow.next(key);
    while let Some(k) = at {
        if flow.depth(&k) <= depth { return Some(k); }
        at = flow.next(&k);
    }
    None
}

pub(crate) fn previous_sibling<K: PartialEq>(flow: &dyn Flow<K>, key: &K) -> Option<K> {
    let depth = flow.depth(key);
    let mut at = flow.prev(key);
    while let Some(k) = at {
        if flow.depth(&k) <= depth { return (flow.parent(&k) == flow.parent(key)).then_some(k); }
        at = flow.prev(&k);
    }
    None
}

pub(crate) fn next_sibling<K: PartialEq>(flow: &dyn Flow<K>, key: &K) -> Option<K> {
    after_subtree(flow, key).filter(|next| flow.parent(next) == flow.parent(key))
}

/// The final visible row in this branch, where its trailing target sits.
pub(crate) fn subtree_end<K: Clone>(flow: &dyn Flow<K>, key: &K) -> K {
    let depth = flow.depth(key);
    let mut last = key.clone();
    while let Some(next) = flow.next(&last) {
        if flow.depth(&next) <= depth { break; }
        last = next;
    }
    last
}

/// Every boundary that physically follows this row, inner level first.
pub(crate) fn trailing_keys<K: Clone>(flow: &dyn Flow<K>, key: &K) -> Vec<K> {
    let next = flow.next(key).map_or(0, |k| flow.depth(&k));
    let mut at = Some(key.clone());
    let mut keys = Vec::new();
    while let Some(k) = at.filter(|k| next <= flow.depth(k)) {
        at = flow.parent(&k);
        keys.push(k);
    }
    keys
}

/// `key`'s ancestor (or itself) at `depth`.
fn at_depth<K: Clone>(flow: &dyn Flow<K>, key: &K, depth: usize) -> K {
    let mut k = key.clone();
    while flow.depth(&k) > depth {
        match flow.parent(&k) { Some(p) => k = p, None => break }
    }
    k
}

/// The target after `from` (`None`: before the first, so the root) in the
/// keyboard's order, or before it when not `forward`; `None` past the end
/// (or before the root). See the [module](self) for the order.
pub fn step<K: Clone + PartialEq>(flow: &dyn Flow<K>, from: Option<&DropTarget<K>>, forward: bool) -> Option<DropTarget<K>> {
    use DropPosition::*;
    if forward {
        match from {
            None => Some(DropTarget::Root),
            Some(DropTarget::Root) => flow.first().map(DropTarget::before),
            Some(DropTarget::Item(k, Before)) => Some(DropTarget::on(k.clone())),
            Some(DropTarget::Item(k, On)) => match flow.next(k) {
                Some(n) if flow.depth(&n) >= flow.depth(k) => Some(DropTarget::before(n)),
                _ => Some(DropTarget::after(k.clone())),
            },
            Some(DropTarget::Item(k, After)) => {
                let depth = flow.depth(k);
                match after_subtree(flow, k) {
                    // The next item is a sibling: "after" this one was its
                    // "before", so on to it.
                    Some(n) if flow.depth(&n) >= depth => Some(DropTarget::on(n)),
                    Some(n) if depth > flow.depth(&n) + 1 => flow.parent(k).map(DropTarget::after),
                    Some(n) => Some(DropTarget::before(n)),
                    None => flow.parent(k).map(DropTarget::after),
                }
            }
        }
    } else {
        match from {
            None => flow.last().map(|l| DropTarget::after(at_depth(flow, &l, 0))).or(Some(DropTarget::Root)),
            Some(DropTarget::Root) => None,
            Some(DropTarget::Item(k, On)) => Some(DropTarget::before(k.clone())),
            Some(DropTarget::Item(k, Before)) => match flow.prev(k) {
                None => Some(DropTarget::Root),
                Some(p) if flow.depth(&p) <= flow.depth(k) => Some(DropTarget::on(p)),
                Some(p) => Some(DropTarget::after(at_depth(flow, &p, flow.depth(k) + 1))),
            },
            Some(DropTarget::Item(k, After)) => {
                let depth = flow.depth(k);
                match flow.next(k) {
                    // A folder open: "after" it comes after its last child's.
                    Some(c) if flow.depth(&c) > depth => Some(DropTarget::after(at_depth(flow, &subtree_end(flow, k), depth + 1))),
                    _ => Some(DropTarget::on(k.clone())),
                }
            }
        }
    }
}

/// The first valid target after `from` (or before it), skipping those
/// `valid` refuses; with `wrap`, past either end round to the other (as
/// React Aria's arrows go). `None` when no target is valid, or none is
/// left that way without `wrap`.
pub fn next_valid<K: Clone + PartialEq>(flow: &dyn Flow<K>, from: Option<&DropTarget<K>>, forward: bool, valid: &dyn Fn(&DropTarget<K>) -> bool, wrap: bool) -> Option<DropTarget<K>> {
    let mut at = step(flow, from, forward);
    let mut wrapped = false;
    loop {
        match at {
            Some(t) => {
                if valid(&t) { return Some(t); }
                if from == Some(&t) { return None; }
                at = step(flow, Some(&t), forward);
            }
            None => {
                if !wrap || wrapped { return None; }
                wrapped = true;
                at = step(flow, None, forward);
            }
        }
        // Round once and back to where it started: nothing valid.
        if wrapped && from.is_none() && at.is_none() { return None; }
    }
}

/// Where Page Down (`down`) or Page Up goes from `from` (React Aria's
/// drop target paging): a page on from its item, keeping its position;
/// from the root, a page on from the first item, after it. Past the last
/// item, after it; back from the first item, the root. A target that does
/// not take the drop gives way to the next valid one that way, else the
/// one the other way.
pub fn page<K: Clone + PartialEq>(flow: &dyn Flow<K>, from: Option<&DropTarget<K>>, down: bool, valid: &dyn Fn(&DropTarget<K>) -> bool) -> Option<DropTarget<K>> {
    let Some(from) = from else { return next_valid(flow, None, true, valid, false) };
    let target = if down {
        let (key, position) = match from {
            DropTarget::Item(k, p) => (flow.page(k, true), *p),
            DropTarget::Root => (flow.first().and_then(|f| flow.page(&f, true)), DropPosition::After),
        };
        let last = flow.last();
        match (key, from.key()) {
            (_, Some(k)) if Some(k) == last.as_ref() => last.map(DropTarget::after),
            (None, _) => last.map(DropTarget::after),
            (Some(k), _) => Some(DropTarget::Item(k, position)),
        }
    } else {
        match from {
            DropTarget::Root => Some(DropTarget::Root),
            DropTarget::Item(k, p) => {
                if flow.first().as_ref() == Some(k) { Some(DropTarget::Root) } else { flow.page(k, false).map(|n| DropTarget::Item(n, *p)) }
            }
        }
    };
    let target = target?;
    if valid(&target) { return Some(target); }
    next_valid(flow, Some(&target), down, valid, false).or_else(|| next_valid(flow, Some(&target), !down, valid, false))
}

/// Where a keyboard drag starts in a collection (React Aria's default drop
/// target): with items selected, before the first selected when it was
/// the item last focused, else after the last selected; with none, after
/// the item last focused; on that item if the place between is not
/// valid; else the first valid target.
pub fn default_target<K: Clone + PartialEq>(flow: &dyn Flow<K>, focused: Option<&K>, selected: &[K], valid: &dyn Fn(&DropTarget<K>) -> bool) -> Option<DropTarget<K>> {
    let wanted = match (selected.first(), selected.last()) {
        (Some(first), Some(last)) => Some(if focused == Some(first) { DropTarget::before(first.clone()) } else { DropTarget::after(last.clone()) }),
        _ => focused.map(|k| DropTarget::after(k.clone())),
    };
    if let Some(t) = wanted {
        if valid(&t) { return Some(t); }
        if let Some(k) = t.key() {
            let on = DropTarget::on(k.clone());
            if valid(&on) { return Some(on); }
        }
        if let Some(n) = next_valid(flow, Some(&t), true, valid, true) { return Some(n); }
    }
    next_valid(flow, None, true, valid, true)
}

/// What a key does while a keyboard drag is over a collection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropKey<K> {
    /// The target moves here.
    Target(DropTarget<K>),
    /// Drop on the target (Enter, Space).
    Drop,
    /// Stop dragging (Escape).
    Cancel,
    /// On to the next collection that takes drops (Tab), or back (Shift+Tab).
    Leave {
        /// Whether forward.
        forward: bool,
    },
    /// Not a drag's key, or nowhere to go.
    Ignore,
}

/// What `key` does while a keyboard drag's target in a collection is
/// `current`: the arrows along the collection's `orientation` (right to
/// left with `rtl`) step through the targets, round past the ends; Home
/// and End go to the first and last; Page Up and Down a page; Enter drops,
/// Escape cancels, Tab leaves.
pub fn drop_key<K: Clone + PartialEq>(flow: &dyn Flow<K>, current: Option<&DropTarget<K>>, key: Key, modifiers: Modifiers, orientation: Orientation, rtl: bool, valid: &dyn Fn(&DropTarget<K>) -> bool) -> DropKey<K> {
    let forward = forward_key(&key, orientation, rtl);
    let moved = match key {
        _ if forward.is_some() => next_valid(flow, current, forward.unwrap_or(true), valid, true),
        Key::Home => next_valid(flow, None, true, valid, false),
        Key::End => next_valid(flow, None, false, valid, false),
        Key::PageDown => page(flow, current, true, valid),
        Key::PageUp => page(flow, current, false, valid),
        Key::Enter | Key::Space => return if current.is_some() { DropKey::Drop } else { DropKey::Ignore },
        Key::Escape => return DropKey::Cancel,
        Key::Tab => return DropKey::Leave { forward: !modifiers.shift },
        _ => return DropKey::Ignore,
    };
    match moved { Some(t) => DropKey::Target(t), None => DropKey::Ignore }
}

pub(crate) fn forward_key(key: &Key, orientation: Orientation, rtl: bool) -> Option<bool> {
    match (key, orientation) {
        (Key::Down, Orientation::Vertical) => Some(true),
        (Key::Up, Orientation::Vertical) => Some(false),
        (Key::Right, Orientation::Horizontal) => Some(!rtl),
        (Key::Left, Orientation::Horizontal) => Some(rtl),
        _ => None,
    }
}

/// How a drop indicator or a target is read (React Aria's
/// `useDropIndicator` labels), by the items it is between.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropLabel<K> {
    /// "Drop on" the collection.
    Root,
    /// "Drop on" an item.
    On(K),
    /// "Insert before" the first item.
    Before(K),
    /// "Insert between" two items.
    Between(K, K),
    /// "Insert after" the last item.
    After(K),
}

/// How `target` is read in `flow`.
pub fn label<K: Clone + PartialEq>(flow: &dyn Flow<K>, target: &DropTarget<K>) -> DropLabel<K> {
    match target {
        DropTarget::Root => DropLabel::Root,
        DropTarget::Item(k, DropPosition::On) => DropLabel::On(k.clone()),
        DropTarget::Item(k, p) => {
            let (before, after) = match p {
                DropPosition::Before => (previous_sibling(flow, k), Some(k.clone())),
                _ => (Some(k.clone()), next_sibling(flow, k)),
            };
            match (before, after) {
                (Some(a), Some(b)) => DropLabel::Between(a, b),
                (Some(a), None) => DropLabel::After(a),
                (None, Some(b)) => DropLabel::Before(b),
                (None, None) => DropLabel::Root,
            }
        }
    }
}

/// The target under a point `at` along a collection's axis, its rows
/// `rows` in order (each its key, where it starts and its length): on the
/// row there when that is valid, before or after it within a few pixels
/// of its edges when those are; when "on" is not valid, before it in its
/// first half and after it in its second. Before the first row, before
/// it; past the last, after it. With no rows, the root (React Aria's
/// `ListDropTargetDelegate.getDropTargetFromPoint`).
pub fn target_at<K: Clone>(rows: &[(K, f32, f32)], at: f32, valid: &dyn Fn(&DropTarget<K>) -> bool) -> DropTarget<K> {
    const EDGE: f32 = 5.0;
    let Some(first) = rows.first() else { return DropTarget::Root };
    if at < first.1 { return DropTarget::before(first.0.clone()); }
    let last = &rows[rows.len() - 1];
    if at >= last.1 + last.2 { return DropTarget::after(last.0.clone()); }
    // The last row starting at or before the point.
    let i = rows.partition_point(|r| r.1 <= at).saturating_sub(1);
    let (key, start, len) = &rows[i];
    let (start, end) = (*start, *start + *len);
    let on = DropTarget::on(key.clone());
    let before = DropTarget::before(key.clone());
    let after = DropTarget::after(key.clone());
    if valid(&on) {
        if at <= start + EDGE && valid(&before) { return before; }
        if at >= end - EDGE && valid(&after) { return after; }
        return on;
    }
    let mid = start + len / 2.0;
    if at <= mid && valid(&before) { return before; }
    if at >= mid && valid(&after) { return after; }
    on
}

/// `order` with the items `moving` taken out and put back together, in
/// their order there, where `target` says: before or after an item (when
/// that item is one of those moving, beside the nearest that is not),
/// at the end for the root. A drop on an item is no reorder: the order
/// stays.
pub fn reorder<K: Ord + Clone>(order: &[K], moving: &[K], target: &DropTarget<K>) -> Vec<K> {
    let moving: BTreeSet<&K> = moving.iter().collect();
    let moved: Vec<K> = order.iter().filter(|k| moving.contains(k)).cloned().collect();
    let mut rest: Vec<K> = order.iter().filter(|k| !moving.contains(k)).cloned().collect();
    let at = match target {
        DropTarget::Root => rest.len(),
        DropTarget::Item(_, DropPosition::On) => return order.to_vec(),
        DropTarget::Item(k, p) => {
            let i = order.iter().position(|o| o == k);
            let Some(i) = i else { return order.to_vec() };
            let (anchor, before) = if moving.contains(k) {
                // Beside the nearest item not moving: the next one for
                // "before", the one before for "after".
                match p {
                    DropPosition::Before => (order[i..].iter().find(|o| !moving.contains(o)), true),
                    _ => (order[..i].iter().rev().find(|o| !moving.contains(o)), false),
                }
            } else {
                (Some(k), *p == DropPosition::Before)
            };
            match anchor {
                Some(a) => { let j = rest.iter().position(|r| r == a).unwrap_or(rest.len()); if before { j } else { j + 1 } }
                None => if *p == DropPosition::Before { rest.len() } else { 0 },
            }
        }
    };
    let tail = rest.split_off(at);
    rest.extend(moved);
    rest.extend(tail);
    rest
}

/// How far to scroll a viewport running `start..end` along its axis while
/// a drag is at `at`: toward an edge the pointer is within `ZONE` of,
/// faster the nearer it is; 0 elsewhere.
pub fn auto_scroll(at: f32, start: f32, end: f32) -> f32 {
    const ZONE: f32 = 20.0;
    if end - start <= 2.0 * ZONE { return 0.0; }
    if at < start + ZONE && at >= start - ZONE { return -(2.0 + (start + ZONE - at).min(ZONE) * 0.5); }
    if at > end - ZONE && at <= end + ZONE { return 2.0 + (at - (end - ZONE)).min(ZONE) * 0.5; }
    0.0
}

/// How long a drag held over a closed folder waits before it opens it
/// (React Aria's `DROP_ACTIVATE_TIMEOUT`), in milliseconds.
pub const OPEN_AFTER_MS: f64 = 800.0;
