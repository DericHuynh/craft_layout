//! Where a key press moves focus in a collection: React Aria's
//! `KeyboardDelegate` (react-aria/src/selection/ListKeyboardDelegate.ts),
//! as a trait over keys, with no cells or elements of its own.
//!
//! [`ListDelegate`] moves through an [`Outline`]'s items (headers and
//! separators are not stops), past disabled items or onto them as the
//! disabled behavior says, down a column or along a row (and against it,
//! right to left). [`LinearDelegate`] does the same over a short slice of
//! stops, a tab bar's or a radio group's, which have no outline. Paging
//! reads rows' extents ([`Extents`]): a windowed list's measured and
//! estimated heights, or a page of so many rows.

use super::outline::Outline;
use super::selection::DisabledBehavior;
use crate::a11y::Orientation;
use alloc::string::String;

/// Where focus goes from a key (React Aria's `KeyboardDelegate`): below,
/// above, beside, to either end, a page on, or to the next item whose
/// text starts with what was typed. `None` is nowhere: there is no such
/// item (past an end, or none usable).
pub trait Delegate<K> {
    /// The item after `key` down the column (Down).
    fn below(&self, key: &K) -> Option<K>;
    /// The item before `key` up the column (Up).
    fn above(&self, key: &K) -> Option<K>;
    /// Whether Left and Right move at all (a horizontal list, a grid):
    /// in a vertical list they are left to whatever holds focus.
    fn sideways(&self) -> bool { false }
    /// Whether Up and Down move at all: a horizontal tab bar or toolbar
    /// leaves them to whatever holds focus (React Aria's
    /// `TabsKeyboardDelegate`, `useToolbar`).
    fn upright(&self) -> bool { true }
    /// The item left of `key` (Left).
    fn left(&self, key: &K) -> Option<K> { let _ = key; None }
    /// The item right of `key` (Right).
    fn right(&self, key: &K) -> Option<K> { let _ = key; None }
    /// The first item (Home).
    fn first(&self) -> Option<K>;
    /// The last item (End).
    fn last(&self) -> Option<K>;
    /// Where Home goes from `from` (React Aria's `getFirstKey(from,
    /// global)`): `global` with Ctrl or Cmd held. A grid's cell goes to
    /// the first cell of its row, and with `global` to the first row's;
    /// a list goes to its first item either way.
    fn home(&self, from: Option<&K>, global: bool) -> Option<K> { let _ = (from, global); self.first() }
    /// Where End goes from `from` (React Aria's `getLastKey(from,
    /// global)`), as [`home`](Self::home) the other way.
    fn end(&self, from: Option<&K>, global: bool) -> Option<K> { let _ = (from, global); self.last() }
    /// The key a selection holds for focus on `key`, when it is another
    /// (a grid's cell selects its row); `None`, the key itself.
    fn selects_as(&self, key: &K) -> Option<K> { let _ = key; None }
    /// The item a page below `key` (Page Down): with nothing to page
    /// through, the last.
    fn page_below(&self, key: &K) -> Option<K> { let _ = key; self.last() }
    /// The item a page above `key` (Page Up): with nothing to page
    /// through, the first.
    fn page_above(&self, key: &K) -> Option<K> { let _ = key; self.first() }
    /// The first item after `from` (from the first, with none) whose text
    /// starts with `search`, folded ([`crate::intl::fold`]): what typing
    /// finds. It does not wrap; the caller searches again from the top.
    fn for_search(&self, search: &str, from: Option<&K>) -> Option<K> { let _ = (search, from); None }
}

/// The extent of rows along a list's axis, as a page key reads them:
/// where each starts and how long it is, the viewport's length, and the
/// whole content's. A windowed list answers from its measured and
/// estimated heights (`ListHandle`); React Aria's `LayoutDelegate`.
pub trait Extents<K> {
    /// Where `key`'s row starts in the content, and its length.
    fn extent(&self, key: &K) -> Option<(f32, f32)>;
    /// The viewport's length.
    fn viewport(&self) -> f32;
    /// The content's length.
    fn content(&self) -> f32;
}

/// How Page Up and Page Down move.
pub enum Paging<'a, K> {
    /// To the first or last item: a list that does not scroll (React
    /// Aria's rule when the collection is not scrollable).
    Ends,
    /// This many items on.
    Rows(usize),
    /// By rows' extents: on to the first row starting a viewport on
    /// (React Aria's `getKeyPageBelow`, by rect).
    Extents(&'a dyn Extents<K>),
}

impl<K> Clone for Paging<'_, K> {
    fn clone(&self) -> Self { *self }
}
impl<K> Copy for Paging<'_, K> {}
impl<K> Default for Paging<'_, K> {
    fn default() -> Self { Paging::Ends }
}

/// The keys of an [`Outline`]'s items as React Aria's
/// `ListKeyboardDelegate` moves through them: down and up the items
/// (across groups; headers and separators are not stops), along them too
/// when horizontal (Right is on, Left back; the other way round right to
/// left), the ends, a page, and typeahead by each item's text.
///
/// Disabled items (`off`) are passed over under [`DisabledBehavior::All`],
/// and are stops like any other under `Selection` (they are focused but
/// not selected).
pub struct ListDelegate<'a, K, G = (), R = ()> {
    outline: &'a Outline<K, G, R>,
    off: Option<&'a dyn Fn(&K) -> bool>,
    skip_off: bool,
    orientation: Orientation,
    /// Laid out in lines of this many items (a grid of cards).
    lines: Option<usize>,
    rtl: bool,
    text: Option<&'a dyn Fn(&K) -> String>,
    paging: Paging<'a, K>,
}

impl<'a, K: Ord + Clone, G: Ord + Clone, R: Ord + Clone> ListDelegate<'a, K, G, R> {
    /// Over `outline`'s items, vertical, none disabled, paging to the ends.
    pub fn new(outline: &'a Outline<K, G, R>) -> Self {
        ListDelegate { outline, off: None, skip_off: true, orientation: Orientation::Vertical, lines: None, rtl: false, text: None, paging: Paging::Ends }
    }
    /// Laid out in lines of `n` items, a grid (React Aria's `layout="grid"`):
    /// vertical, rows of `n` left to right, so Left and Right go to the item
    /// beside and Up and Down to the one above or below; horizontal, columns
    /// of `n` top to bottom, the other way round.
    pub fn lines(mut self, n: usize) -> Self { self.lines = (n > 1).then_some(n); self }
    /// Items `off` holds disabled, passed over or not as `behavior` says.
    pub fn disabled(mut self, off: &'a dyn Fn(&K) -> bool, behavior: DisabledBehavior) -> Self {
        self.off = Some(off);
        self.skip_off = behavior == DisabledBehavior::All;
        self
    }
    /// Which way the items run.
    pub fn orientation(mut self, orientation: Orientation) -> Self { self.orientation = orientation; self }
    /// Right to left: a horizontal list's Left moves on.
    pub fn rtl(mut self, rtl: bool) -> Self { self.rtl = rtl; self }
    /// Each item's text, as typing finds it.
    pub fn text(mut self, text: &'a dyn Fn(&K) -> String) -> Self { self.text = Some(text); self }
    /// How Page Up and Page Down move.
    pub fn paging(mut self, paging: Paging<'a, K>) -> Self { self.paging = paging; self }

    /// Whether `key` is a stop: an item, not passed over as disabled.
    fn stop(&self, key: &K) -> bool { !(self.skip_off && self.off.is_some_and(|off| off(key))) }

    /// The first stop from `key` on, `key` included, each next by `step`.
    fn from(&self, key: Option<K>, step: impl Fn(&K) -> Option<K>) -> Option<K> {
        let mut at = key;
        while let Some(k) = at {
            if self.stop(&k) { return Some(k); }
            at = step(&k);
        }
        None
    }

    /// The stop after `key` in the items' order (React Aria's
    /// `getNextKey`).
    pub fn next(&self, key: &K) -> Option<K> { self.from(self.outline.next(key).cloned(), |k| self.outline.next(k).cloned()) }

    /// The stop before `key` (React Aria's `getPreviousKey`).
    pub fn prev(&self, key: &K) -> Option<K> { self.from(self.outline.prev(key).cloned(), |k| self.outline.prev(k).cloned()) }

    /// How far a page goes from `key`, and which way: `down` on.
    fn page(&self, key: &K, down: bool) -> Option<K> {
        page(key, down, self.paging, |k| if down { self.below(k) } else { self.above(k) }, || if down { self.last() } else { self.first() })
    }
}

/// Where a page goes from `key` by `paging` (`down` on), each step by
/// `step`, to `end` when there is nothing to page through: React Aria's
/// `getKeyPageBelow` and `getKeyPageAbove`, by rows' extents.
pub(crate) fn page<K: Clone>(key: &K, down: bool, paging: Paging<'_, K>, step: impl Fn(&K) -> Option<K>, end: impl Fn() -> Option<K>) -> Option<K> {
    match paging {
        Paging::Ends => end(),
        Paging::Rows(n) => {
            let mut at = key.clone();
            for _ in 0..n.max(1) {
                match step(&at) { Some(k) => at = k, None => break }
            }
            Some(at)
        }
        Paging::Extents(rows) => {
            let (top, len) = rows.extent(key)?;
            let (viewport, content) = (rows.viewport(), rows.content());
            if content <= viewport { return end(); }
            // React Aria's walk, by rect: on until a row starts past the
            // page's edge (or, up, ends before it).
            let edge = if down { (top - len + viewport).min(content) } else { (top + len - viewport).max(0.0) };
            let mut at = Some(key.clone());
            let mut start = Some(top);
            while let (Some(k), Some(y)) = (&at, start) {
                if if down { y >= edge } else { y <= edge } { break; }
                at = step(k);
                start = at.as_ref().and_then(|k| rows.extent(k)).map(|(y, _)| y);
            }
            at.or_else(end)
        }
    }
}

impl<'a, K: Ord + Clone, G: Ord + Clone, R: Ord + Clone> ListDelegate<'a, K, G, R> {
    /// A line on from `key` (`by` lines, back when negative) in a grid
    /// layout, at the same place in its line, passing over items that are
    /// not stops a line at a time.
    fn across(&self, key: &K, on: bool) -> Option<K> {
        let n = self.lines?;
        let mut at = self.outline.place(key)?;
        loop {
            at = if on { at + n } else { at.checked_sub(n)? };
            let k = self.outline.key_at(at)?;
            if self.stop(k) { return Some(k.clone()); }
        }
    }
    /// The arrows of the lines' own axis (Left and Right in rows of a
    /// vertical grid) move item by item.
    fn along(&self, key: &K, on: bool) -> Option<K> { if on { self.next(key) } else { self.prev(key) } }
}

impl<K: Ord + Clone, G: Ord + Clone, R: Ord + Clone> Delegate<K> for ListDelegate<'_, K, G, R> {
    fn below(&self, key: &K) -> Option<K> {
        match (self.lines, self.orientation) { (Some(_), Orientation::Vertical) => self.across(key, true), _ => self.next(key) }
    }
    fn above(&self, key: &K) -> Option<K> {
        match (self.lines, self.orientation) { (Some(_), Orientation::Vertical) => self.across(key, false), _ => self.prev(key) }
    }
    fn sideways(&self) -> bool { self.orientation == Orientation::Horizontal || self.lines.is_some() }
    fn left(&self, key: &K) -> Option<K> {
        if !self.sideways() { return None; }
        match (self.lines, self.orientation) {
            (Some(_), Orientation::Horizontal) => self.across(key, self.rtl),
            _ => self.along(key, self.rtl),
        }
    }
    fn right(&self, key: &K) -> Option<K> {
        if !self.sideways() { return None; }
        match (self.lines, self.orientation) {
            (Some(_), Orientation::Horizontal) => self.across(key, !self.rtl),
            _ => self.along(key, !self.rtl),
        }
    }
    fn first(&self) -> Option<K> { self.from(self.outline.first().cloned(), |k| self.outline.next(k).cloned()) }
    fn last(&self) -> Option<K> { self.from(self.outline.last().cloned(), |k| self.outline.prev(k).cloned()) }
    fn page_below(&self, key: &K) -> Option<K> { self.page(key, true) }
    fn page_above(&self, key: &K) -> Option<K> { self.page(key, false) }
    fn for_search(&self, search: &str, from: Option<&K>) -> Option<K> {
        let text = self.text?;
        let search = crate::intl::fold(search);
        let mut at = match from { Some(k) => self.next(k), None => self.first() };
        while let Some(k) = at {
            if crate::intl::fold(&text(&k)).starts_with(&search) { return Some(k); }
            at = self.next(&k);
        }
        None
    }
}

/// A short row or column of stops with no collection: a tab bar's tabs,
/// a radio group's radios, a menu's items, a toolbar's controls. Keys are
/// places, from 0; `usable[i]` says whether stop `i` takes focus (a
/// disabled one is passed over).
///
/// By default the arrows of both axes move (a radio group: Up and Left
/// back, Down and Right on); [`along_only`](Self::along_only) keeps them
/// to the stops' own axis (a tab bar, a toolbar). Stops have no pages:
/// Page Up and Page Down are left alone.
pub struct LinearDelegate<'a> {
    usable: &'a [bool],
    orientation: Orientation,
    rtl: bool,
    along_only: bool,
    text: Option<&'a dyn Fn(usize) -> String>,
}

impl<'a> LinearDelegate<'a> {
    /// Over stops `usable` says take focus, vertical.
    pub fn new(usable: &'a [bool]) -> Self { LinearDelegate { usable, orientation: Orientation::Vertical, rtl: false, along_only: false, text: None } }
    /// Which way the stops run.
    pub fn orientation(mut self, orientation: Orientation) -> Self { self.orientation = orientation; self }
    /// Right to left: a horizontal row's Left moves on.
    pub fn rtl(mut self, rtl: bool) -> Self { self.rtl = rtl; self }
    /// Only the arrows along the stops' axis move: Left and Right in a
    /// row, Up and Down in a column (React Aria's tabs and toolbar).
    pub fn along_only(mut self) -> Self { self.along_only = true; self }
    /// Each stop's text, as typing finds it.
    pub fn text(mut self, text: &'a dyn Fn(usize) -> String) -> Self { self.text = Some(text); self }
    /// How many stops there are.
    pub fn len(&self) -> usize { self.usable.len() }
    /// Whether there are none.
    pub fn is_empty(&self) -> bool { self.usable.is_empty() }

    fn usable(&self, i: usize) -> bool { self.usable.get(i).copied().unwrap_or(false) }
    fn next(&self, i: usize) -> Option<usize> { (i + 1..self.usable.len()).find(|&j| self.usable(j)) }
    fn prev(&self, i: usize) -> Option<usize> { (0..i.min(self.usable.len())).rev().find(|&j| self.usable(j)) }
    /// Whether the arrows across the stops' axis move too.
    fn across(&self) -> bool { !self.along_only }
}

impl Delegate<usize> for LinearDelegate<'_> {
    fn below(&self, key: &usize) -> Option<usize> { self.next(*key) }
    fn above(&self, key: &usize) -> Option<usize> { self.prev(*key) }
    fn sideways(&self) -> bool { self.orientation == Orientation::Horizontal || self.across() }
    fn upright(&self) -> bool { self.orientation == Orientation::Vertical || self.across() }
    fn left(&self, key: &usize) -> Option<usize> {
        if !self.sideways() { return None; }
        if self.rtl { self.next(*key) } else { self.prev(*key) }
    }
    fn right(&self, key: &usize) -> Option<usize> {
        if !self.sideways() { return None; }
        if self.rtl { self.prev(*key) } else { self.next(*key) }
    }
    fn first(&self) -> Option<usize> { (0..self.usable.len()).find(|&j| self.usable(j)) }
    fn last(&self) -> Option<usize> { (0..self.usable.len()).rev().find(|&j| self.usable(j)) }
    fn page_below(&self, _: &usize) -> Option<usize> { None }
    fn page_above(&self, _: &usize) -> Option<usize> { None }
    fn for_search(&self, search: &str, from: Option<&usize>) -> Option<usize> {
        let text = self.text?;
        let search = crate::intl::fold(search);
        let mut at = match from { Some(&i) => self.next(i), None => self.first() };
        while let Some(i) = at {
            if crate::intl::fold(&text(i)).starts_with(&search) { return Some(i); }
            at = self.next(i);
        }
        None
    }
}
