//! Interaction state bits (`HOVER`, `FOCUS`, ...), their `:has()` words, and
//! the lookups conditions use (peers, containers, groups).
//!
//! Invariants:
//! - `state_word` packs an element's own bits in the low half and, only for
//!   an element that asked (`watch_has`), its subtree's in the high half;
//!   `refresh_has_above` keeps every watcher on a changed path current.
//! - Changed elements are listed for `take_state_changes` until more than
//!   `STATE_CHANGES_LISTED` are; then it reads `None` (every element counts
//!   as changed), never a partial list.

use super::*;

/// The change classes a new style touches (`invalidation::class`): any
/// change may alter the element's own operations; the rest by field.
pub(super) fn style_classes(old: &Style, new: &Style) -> u32 {
    let mut classes = class::VISUAL;
    if old.text != new.text || old.opacity != new.opacity {
        classes |= class::INHERITED;
    }
    if old.visible != new.visible || old.display != new.display {
        classes |= class::VISIBILITY;
    }
    if old.radius != new.radius || old.concentric != new.concentric {
        classes |= class::RADIUS;
    }
    // Children are clipped inside the border: a border change moves the
    // clip as well as the element's own drawing.
    if old.clip != new.clip || old.border != new.border {
        classes |= class::CLIP;
    }
    // A transform moves the subtree's drawing (its segments, what its
    // children are passed), its clip and where it may paint; so does
    // holding sticky.
    if old.transform != new.transform || old.sticky != new.sticky || old.layout_linear != new.layout_linear {
        classes |= class::INHERITED | class::LAYOUT | class::CLIP;
    }
    if paint_z(old) != paint_z(new) {
        classes |= class::Z;
    }
    classes
}

impl Graph<'_> {
    /// `el`'s state bits in the low half and, for an element that asks
    /// (`State::has`), its subtree's in the high half.
    pub(crate) fn state_word(&self, el: El) -> u64 {
        self.data(el).map_or(0, |data| u64::from(data.state) | (u64::from(data.extra().map_or(0, |extra| extra.has)) << 32))
    }

    /// Keep `el`'s `has` bits from now on: the states it or any descendant
    /// is in (`State::has`, a `:has()` restricted to states).
    pub(crate) fn watch_has(&mut self, el: El) {
        let Some(data) = self.data_mut(el) else { return };
        if data.extra().is_some_and(|extra| extra.watches_has) {
            return;
        }
        data.extra_mut().watches_has = true;
        self.has_watchers += 1;
        self.refresh_has(el);
    }

    /// Recompute a watcher's `has` bits from its subtree.
    pub(super) fn refresh_has(&mut self, el: El) {
        let mut has = 0;
        let mut stack = alloc::vec![el];
        while let Some(at) = stack.pop() {
            if let Some(data) = self.data(at) {
                has |= data.state;
            }
            stack.extend(self.children(at));
        }
        let Some(data) = self.data_mut(el) else { return };
        let extra = data.extra_mut();
        if extra.has == has {
            return;
        }
        extra.has = has;
        // Its state word changed with them.
        self.note_state_change(el);
    }

    /// `el`'s state word changed: listed for `take_state_changes`.
    pub(super) fn note_state_change(&mut self, el: El) {
        if let Some(changes) = &mut self.state_changes {
            if changes.len() < STATE_CHANGES_LISTED { changes.push(el) } else { self.state_changes = None }
        }
    }

    /// Refresh the `has` bits of the watchers among `el` and its ancestors.
    pub(super) fn refresh_has_above(&mut self, el: El) {
        if self.has_watchers == 0 {
            return;
        }
        let mut at = Some(el);
        while let Some(current) = at {
            if self.data(current).and_then(Node::extra).is_some_and(|extra| extra.watches_has) {
                self.refresh_has(current);
            }
            at = self.parent(current);
        }
    }

    /// The nearest earlier sibling of `el`, or of an ancestor, named `name`
    /// as a peer.
    pub(crate) fn peer_of(&self, el: El, name: crate::name::NameId) -> Option<El> {
        let mut at = el;
        loop {
            let parent = self.parent(at)?;
            let siblings = self.children(parent);
            let index = siblings.iter().position(|&s| s == at)?;
            if let Some(&peer) = siblings[..index].iter().rev().find(|&&s| self.data(s).and_then(Node::peer) == Some(name)) {
                return Some(peer);
            }
            at = parent;
        }
    }

    /// The nearest ancestor of `el` that is a container named `name`, or
    /// of any name.
    pub(crate) fn container_of(&self, el: El, name: Option<crate::name::NameId>) -> Option<El> {
        let mut at = self.parent(el);
        while let Some(current) = at {
            if let Some(found) = self.data(current).and_then(Node::container)
                && name.is_none_or(|name| name == found)
            {
                return Some(current);
            }
            at = self.parent(current);
        }
        None
    }


    pub(crate) fn set_state_bit(&mut self, el: El, bit: u32, on: bool) {
        // Focus lent on: the lender holds its focus bits aside, and the
        // element it lends to shows them.
        if bit & (FOCUS | FOCUS_VISIBLE) != 0 && let Some((lender, to)) = self.focus.lent && lender == el {
            let held = if bit & FOCUS != 0 { FOCUS_LENT } else { 0 } | if bit & FOCUS_VISIBLE != 0 { VISIBLE_LENT } else { 0 };
            self.write_state_bit(el, held, on);
            self.write_state_bit(to, bit & (FOCUS | FOCUS_VISIBLE), on);
            let rest = bit & !(FOCUS | FOCUS_VISIBLE);
            if rest != 0 { self.write_state_bit(el, rest, on); }
            return;
        }
        self.write_state_bit(el, bit, on);
    }

    /// The focused `lender` shows its focus on `to` instead (a search
    /// field on its highlighted option, as React Aria's virtual focus
    /// moves `data-focused` and `data-focus-visible`), or (`None`) takes
    /// it back. Focus itself stays on the lender.
    pub(crate) fn lend_focus(&mut self, lender: El, to: Option<El>) {
        if let Some((was, borrower)) = self.focus.lent.take() {
            if was == lender && to == Some(borrower) { self.focus.lent = Some((was, borrower)); return; }
            let word = self.data(was).map_or(0, |d| d.state);
            self.write_state_bit(borrower, FOCUS | FOCUS_VISIBLE, false);
            self.write_state_bit(was, FOCUS_LENT | VISIBLE_LENT, false);
            self.write_state_bit(was, FOCUS, word & FOCUS_LENT != 0);
            self.write_state_bit(was, FOCUS_VISIBLE, word & VISIBLE_LENT != 0);
        }
        let Some(to) = to else { return };
        if self.focus.focused != Some(lender) || self.data(to).is_none() { return; }
        let word = self.data(lender).map_or(0, |d| d.state);
        self.write_state_bit(lender, FOCUS | FOCUS_VISIBLE, false);
        self.write_state_bit(lender, FOCUS_LENT, word & FOCUS != 0);
        self.write_state_bit(lender, VISIBLE_LENT, word & FOCUS_VISIBLE != 0);
        self.write_state_bit(to, FOCUS, word & FOCUS != 0);
        self.write_state_bit(to, FOCUS_VISIBLE, word & FOCUS_VISIBLE != 0);
        self.focus.lent = Some((lender, to));
    }

    /// Takes back the focus `lender` lent, if it did.
    pub(crate) fn end_lend_from(&mut self, lender: El) {
        if self.focus.lent.is_some_and(|(was, _)| was == lender) { self.lend_focus(lender, None); }
    }

    /// Takes back focus lent to `to`, if it is.
    pub(crate) fn end_lend_to(&mut self, to: El) {
        if let Some((lender, borrower)) = self.focus.lent && borrower == to { self.lend_focus(lender, None); }
    }

    fn write_state_bit(&mut self, el: El, bit: u32, on: bool) {
        let Some(data) = self.data_mut(el) else { return };
        let state = if on { data.state | bit } else { data.state & !bit };
        if state == data.state {
            return;
        }
        data.state = state;
        self.state_epoch += 1;
        self.note_state_change(el);
        self.refresh_has_above(el);
    }

    /// The nearest ancestor of `el` (or `el`) in group `name`.
    pub(crate) fn group_of(&self, el: El, name: crate::name::NameId) -> Option<El> {
        let mut current = Some(el);
        while let Some(id) = current {
            let data = self.data(id)?;
            if data.group() == Some(name) {
                return Some(id);
            }
            current = self.parent(id);
        }
        None
    }
}
