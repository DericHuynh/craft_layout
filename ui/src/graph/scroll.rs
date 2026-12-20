//! Scroll containers: offsets, their limits, sticky elements and scrolling
//! into view.
//!
//! Invariants:
//! - An offset stays within `[0, scroll_max]` (`clamp_offset`); a scroll that
//!   changes neither the offset nor the limit changes and repaints nothing.
//! - Scrolling moves content as a shift, never as a layout: the layout
//!   rectangle is before scrolling (`layout_rect`).
//! - `scroll_offsets_hash` changes whenever anything moved.

use super::*;

impl Graph<'_> {
    pub(crate) fn set_scroll(&mut self, el: El, scroll: Scroll) {
        if let Some(data) = self.data_mut(el) {
            let became = data.scroll().map(|old| (old.x, old.y)) != Some((scroll.x, scroll.y));
            let change = data.extra_mut().scroll.set(Some(scroll));
            self.scrolled.push(el);
            self.note(el, change);
            // Its layout parameters read the axes it scrolls on
            // (`scroll_containers_shrink`).
            if became {
                self.refresh_params(el);
            }
        }
    }

    /// Scroll `el` to `offset` (a scroll container): its content moves.
    /// Clamped to what its content allows now (`clamp_offset`); nothing
    /// changes, and nothing repaints, if neither the offset nor the limit
    /// does.
    pub(crate) fn scroll_to(&mut self, el: El, offset: (f32, f32)) {
        let max = self.scroll_max(el);
        let scale = self.scale;
        // Paint reads the scroll only as its content's device shift.
        let shift_before = self.data(el).map(|data| frame::scroll_shift(data, scale));
        if let Some(data) = self.data_mut(el)
            && let Some(state) = data.scroll()
        {
            let offset = (clamp_offset(offset.0, max.0), clamp_offset(offset.1, max.1));
            if offset == state.offset && max == state.max {
                return;
            }
            let before = state.offset;
            let change = data.extra_mut().scroll.update_as(class::SCROLL, |scroll| {
                if let Some(state) = scroll {
                    state.offset = offset;
                    state.max = max;
                }
            });
            if offset != before {
                self.tree.touched.note(el.slot_index() as u32);
                self.scroll_epoch += 1;
                let moved = (offset.0 - before.0).abs() + (offset.1 - before.1).abs();
                self.scroll_travel += (moved * self.scale) as i64 + 2;
                // Update flashes: its content moved.
                if self.flash_active() {
                    self.flash_layout.push(el);
                }
            }
            let shift_after = self.data(el).map(|data| frame::scroll_shift(data, scale));
            if self.layer_of_container(el).is_some() {
                // Composited: its layer lands elsewhere this frame (the
                // compositor composites it whole); nothing repaints.
                let _ = change.classes();
                self.paint_dirty = true;
                self.geometry_epoch += 1;
            } else if offset == before && shift_after == shift_before {
                // Only its limit changed (its content grew or shrank), and
                // not where its content lands: nothing it paints changed.
                let _ = change.classes();
            } else if let (Some(was), Some(now)) = (shift_before, shift_after)
                && self.move_scrolled(el, (was.0 - now.0, was.1 - now.1))
            {
                // Its content moved on the canvas, as a layer's would.
                let _ = change.classes();
                self.paint_dirty = true;
                self.geometry_epoch += 1;
            } else {
                self.note(el, change);
            }
            // What holds sticky in it moves against the scroll.
            let held: Vec<El> = self.sticky.iter().copied().filter(|&s| self.scroller_of(s) == Some(el)).collect();
            for s in held {
                self.unstick(s);
            }
        }
    }



    /// A sticky element's place changed: repaint it as a transform change.
    pub(super) fn unstick(&mut self, el: El) {
        self.invalidate_with(el, crate::invalidation::flags_for(class::INHERITED | class::LAYOUT | class::CLIP));
    }

    /// How far `el`'s content can scroll on each axis it scrolls: its
    /// content's size beyond its own, as laid out.
    pub(crate) fn scroll_max(&self, el: El) -> (f32, f32) {
        let Some(scroll) = self.data(el).and_then(|data| data.scroll()) else { return (0.0, 0.0) };
        let Some(bounds) = self.bounds(el) else { return (0.0, 0.0) };
        let (content_w, content_h) = self.content_size(el);
        let axis = |on: bool, content: f32, size: f32| if on { clamp_offset(content - size, f32::MAX) } else { 0.0 };
        (axis(scroll.x, content_w, bounds.width), axis(scroll.y, content_h, bounds.height))
    }
}

impl Graph<'_> {
    /// The scroll offset applied to `el`'s position by its ancestors.
    pub(super) fn scroll_offset(&self, el: El) -> (f32, f32) {
        let mut offset = (0.0, 0.0);
        let mut current = self.parent(el);
        while let Some(id) = current {
            if let Some(scroll) = self.data(id).and_then(|data| data.scroll()) {
                offset.0 += scroll.offset.0;
                offset.1 += scroll.offset.1;
            }
            current = self.parent(id);
        }
        offset
    }
}

impl Graph<'_> {
    /// Scroll each scroll container around `el`, innermost first, just
    /// enough that `el` shows in its scrollport (its padding box): the
    /// nearest edge, as `scrollIntoView({block: 'nearest'})`.
    pub(crate) fn scroll_into_view(&mut self, el: El) {
        let mut at = self.parent(el);
        while let Some(scroller) = at {
            at = self.parent(scroller);
            let Some(data) = self.data(scroller) else { continue };
            let Some(scroll) = data.scroll() else { continue };
            let offset = scroll.offset;
            let (Some(target), Some(outer)) = (self.bounds(el), self.bounds(scroller)) else { continue };
            let (port, _) = frame::clip_box(&outer, data);
            let nearest = |lo: f32, hi: f32, plo: f32, phi: f32| {
                if hi - lo > phi - plo || lo < plo { lo - plo } else if hi > phi { hi - phi } else { 0.0 }
            };
            let dx = if scroll.x { nearest(target.x, target.right(), port.x, port.right()) } else { 0.0 };
            let dy = if scroll.y { nearest(target.y, target.bottom(), port.y, port.bottom()) } else { 0.0 };
            if dx != 0.0 || dy != 0.0 {
                self.scroll_to(scroller, (offset.0 + dx, offset.1 + dy));
                self.geometry_changed();
            }
        }
    }

    /// Counts layouts and scrolls: it changes when anything moved.
    pub(crate) fn scroll_offsets_hash(&self) -> u64 {
        self.geometry_epoch
    }
}
