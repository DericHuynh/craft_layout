//! Update flashes (`debug::set_flash_updates`, `Element::flash_updates`):
//! which elements flash, and the flashes a frame records.
//!
//! Invariants:
//! - An element flashes as the nearest element up from it that says so
//!   (a portal's content goes on up from where it was opened), else as
//!   the window's switch.
//! - With flashes on, every canvas pixel a flashing element's change
//!   alters lies under a flash the frame recorded (`check_flashes`, which
//!   judges what is gone or only moved by `Graph::flashing_now`).

use super::*;

/// Every pixel, before any clip.
/// For how many frames after it flashed an element's flash follows it
/// (`UpdateKind::Track`): longer than a host shows a flash at 60 frames a
/// second.
pub(super) const FLASH_FOLLOWED: u16 = 90;

impl Graph<'_> {
    /// Update flashes are on for the window or under some element.
    pub(crate) fn flash_active(&self) -> bool {
        crate::graph::flash_updates() || self.flash_scopes.iter().any(|&el| self.flash_scope(el) == Some(true))
    }

    /// Whether a change to what `el` drew flashes now (the frame
    /// checker's premise, `check_flashes`): one gone, by the window's
    /// switch; one only moved, by the innermost scope whose root did not
    /// move (`root_moved` says which did: the move came from inside it);
    /// one hidden, by the outermost hidden element over it, whose change
    /// hid it; else by its own scope.
    #[cfg(feature = "std")]
    pub(crate) fn flashing_now(&self, el: El, moved: Option<&dyn Fn(El) -> bool>) -> bool {
        if self.data(el).is_none() { return crate::graph::flash_updates(); }
        if let Some(root_moved) = moved {
            let mut at = Some(el);
            while let Some(x) = at {
                if let Some(on) = self.flash_scope(x) && !root_moved(x) { return on; }
                at = self.data(x).and_then(|data| data.extra()).and_then(|extra| extra.opened_by).or_else(|| self.parent(x));
            }
            return crate::graph::flash_updates();
        }
        let mut by = el;
        let mut at = Some(el);
        while let Some(x) = at {
            let Some(data) = self.data(x) else { break };
            if !Graph::visible(data) { by = x; }
            at = self.parent(x);
        }
        self.in_flash_scope(by)
    }

    /// What `el` says of its subtree's update flashes, if anything.
    pub(super) fn flash_scope(&self, el: El) -> Option<bool> {
        self.data(el).and_then(|data| data.extra()).and_then(|extra| extra.flash_scope)
    }

    /// Set (`Some`) or clear `el`'s update flashes for its subtree
    /// (`rx::Element::flash_updates`).
    pub(crate) fn set_flash_scope(&mut self, el: El, on: Option<bool>) {
        let Some(data) = self.data_mut(el) else { return };
        let Some(extra) = data.extra_for(on.is_some()) else { return };
        let listed = extra.flash_scope.is_some();
        extra.flash_scope = on;
        if on.is_some() && !listed {
            self.flash_scopes.push(el);
        }
        // Those that no longer say, or are gone, leave the list.
        let mut scopes = core::mem::take(&mut self.win.flash_scopes);
        scopes.retain(|&el| self.flash_scope(el).is_some());
        self.win.flash_scopes = scopes;
    }

    /// Whether `el`'s updates flash: the nearest element up from it that
    /// says, else the window's switch. A portal's content (a popover, a
    /// menu) goes on up from where it was opened.
    pub(super) fn in_flash_scope(&self, el: El) -> bool {
        if !self.flash_scopes.is_empty() {
            let mut at = Some(el);
            while let Some(x) = at {
                if let Some(on) = self.flash_scope(x) { return on; }
                at = self.data(x).and_then(|data| data.extra()).and_then(|extra| extra.opened_by).or_else(|| self.parent(x));
            }
        }
        crate::graph::flash_updates()
    }

    /// Where `el` shows on the canvas, in device pixels: its bounds through
    /// scrolls and transforms (as hit testing finds it), cut by the clips
    /// above it and the canvas; `None` when nothing of it shows (hidden,
    /// scrolled away, empty).
    pub(super) fn flash_rect(&self, el: El, canvas: IRect) -> Option<IRect> {
        self.flash_cut(el, canvas, None)
    }

    /// `flash_rect` grown by what `el` draws (`subtree`: and everything
    /// under it), which can reach past its bounds (a shadow, a path's
    /// arcs): all a repaint of it touches. In a composited layer, where
    /// the ink is in the layer's space, its bounds alone.
    pub(super) fn flash_ink_rect(&self, el: El, canvas: IRect, subtree: bool) -> Option<IRect> {
        let ink = match self.context_at(el) {
            // A clip holds its subtree to its bounds: its own ink and
            // those are all it shows.
            (_, place, None) => self.data(el).map(|data| if subtree && !clips(data) {
                place.device(data.ink_in())
            } else {
                own_place(&entered(data, &place), data, layout_bounds(&self.tree, el), self.scale).device(data.segment.drawn)
            }),
            _ => None,
        };
        self.flash_cut(el, canvas, ink.filter(|ink| !damage::is_empty(ink)))
    }

    /// `el`'s bounds on the canvas, with `ink` (canvas device pixels), cut
    /// by the clips above it and the canvas.
    pub(super) fn flash_cut(&self, el: El, canvas: IRect, ink: Option<IRect>) -> Option<IRect> {
        let scale = self.scale;
        let device = |b: Bounds| IRect { x0: libm::floorf(b.x * scale) as i32, y0: libm::floorf(b.y * scale) as i32, x1: libm::ceilf((b.x + b.width) * scale) as i32, y1: libm::ceilf((b.y + b.height) * scale) as i32 };
        let own = device(self.bounds(el)?);
        let own = match ink {
            Some(ink) if !damage::is_empty(&own) => damage::union(&own, &ink),
            Some(ink) => ink,
            None => own,
        };
        let mut rect = damage::intersection(&own, &canvas);
        let mut at = Some(el);
        while let Some(x) = at {
            let data = self.data(x)?;
            if !Graph::visible(data) { return None; }
            if x != el && clips(data) && let Some(b) = self.bounds(x) {
                rect = damage::intersection(&rect, &device(b));
            }
            at = self.parent(x);
        }
        (!damage::is_empty(&rect)).then_some(rect)
    }

    /// With update flashes on: this frame's repainted elements and layout
    /// moves, each where it shows now, and a full repaint as the canvas
    /// (`crate::graph::set_flash_updates`, `rx::Element::flash_updates`).
    pub(super) fn record_flashes(&mut self, full: bool, canvas: IRect) {
        let mut moved = core::mem::take(&mut self.flash_layout);
        let mut resized = core::mem::take(&mut self.win.flash_resized);
        let mut painted = core::mem::take(&mut self.flash_paint);
        let mut shown = core::mem::take(&mut self.flash_shown);
        let removed = core::mem::take(&mut self.flash_removed);
        if !self.flash_active() {
            self.flash_tracked.clear();
            return;
        }
        let mut updates: Vec<_> = removed.into_iter().map(|rect| crate::graph::Update { rect, kind: crate::graph::UpdateKind::Paint, el: 0 }).collect();
        if full {
            // A full repaint repainted all of each flashing scope: the
            // canvas for the window's switch, else the outermost scopes on.
            if self.in_flash_scope(self.body) {
                updates.push(crate::graph::Update { rect: canvas, kind: crate::graph::UpdateKind::Full, el: 0 });
            } else {
                let outer: Vec<El> = self.flash_scopes.iter().copied().filter(|&el| self.flash_scope(el) == Some(true) && !self.parent(el).is_some_and(|p| self.in_flash_scope(p))).collect();
                updates.extend(outer.into_iter().filter_map(|el| self.flash_rect(el, canvas)).map(|rect| crate::graph::Update { rect, kind: crate::graph::UpdateKind::Full, el: 0 }));
            }
        }
        // Painted: what each damaged with its ink now, the union of an
        // element's entries.
        painted.sort_unstable_by_key(|&(el, _)| el);
        let mut painted_at: Vec<(El, IRect)> = Vec::with_capacity(painted.len());
        for (el, rect) in painted {
            match painted_at.last_mut() {
                Some((last, all)) if *last == el => if !damage::is_empty(&rect) { *all = if damage::is_empty(all) { rect } else { damage::union(all, &rect) } },
                _ => painted_at.push((el, rect)),
            }
        }
        moved.sort_unstable();
        moved.dedup();
        resized.sort_unstable();
        resized.dedup();
        // Where moved elements were goes with their layout flash; an
        // element that only showed anew or hid (no own repaint, no move)
        // flashes as a repaint.
        shown.sort_unstable_by_key(|&(el, _)| el);
        let mut shown_at: Vec<(El, IRect)> = Vec::with_capacity(shown.len());
        for (el, rect) in shown {
            match shown_at.last_mut() {
                Some((last, all)) if *last == el => *all = damage::union(all, &rect),
                _ => shown_at.push((el, rect)),
            }
        }
        let shown_of = |el: El| shown_at.binary_search_by_key(&el, |&(e, _)| e).ok().map_or(IRect::default(), |i| shown_at[i].1);
        let only_shown: Vec<(El, IRect)> = shown_at.iter().copied().filter(|&(el, _)| moved.binary_search(&el).is_err() && painted_at.binary_search_by_key(&el, |&(e, _)| e).is_err()).collect();
        let moved: Vec<(El, IRect)> = moved.into_iter().map(|el| (el, shown_of(el))).collect();
        let entries = painted_at.into_iter().chain(only_shown).map(|(el, rect)| (el, rect, crate::graph::UpdateKind::Paint)).chain(moved.into_iter().map(|(el, rect)| (el, rect, crate::graph::UpdateKind::Layout)));
        for (el, damaged, kind) in entries {
            if !self.in_flash_scope(el) { continue; }
            // The flash covers what repainted; it follows the bounds. A
            // move takes the subtree with it; a resize in place only its
            // own box (a descendant it moved is listed itself).
            let subtree = kind == crate::graph::UpdateKind::Layout && resized.binary_search(&el).is_err();
            let rect = self.flash_ink_rect(el, canvas, subtree);
            let rect = match rect {
                _ if damage::is_empty(&damaged) => rect,
                Some(rect) => Some(damage::union(&rect, &damage::intersection(&damaged, &canvas))),
                None => Some(damage::intersection(&damaged, &canvas)).filter(|r| !damage::is_empty(r)),
            };
            if let Some(rect) = rect {
                updates.push(crate::graph::Update { rect, kind, el: el.id() });
                let followed = self.flash_rect(el, canvas).unwrap_or(rect);
                self.flash_tracked.insert(el, (followed, FLASH_FOLLOWED));
            }
        }
        // The elements flashed lately that are elsewhere now: their
        // flashes follow them.
        let mut done = Vec::new();
        let tracked: Vec<(El, IRect, u16)> = self.flash_tracked.iter().map(|(&el, &(rect, left))| (el, rect, left)).collect();
        for (el, was, left) in tracked {
            if left == FLASH_FOLLOWED { self.flash_tracked.insert(el, (was, left - 1)); continue; }
            let now = self.flash_rect(el, canvas).unwrap_or(IRect { x0: 0, y0: 0, x1: 0, y1: 0 });
            if now != was { updates.push(crate::graph::Update { rect: now, kind: crate::graph::UpdateKind::Track, el: el.id() }); }
            if left <= 1 || self.data(el).is_none() { done.push(el); } else { self.flash_tracked.insert(el, (now, left - 1)); }
        }
        for el in done { self.flash_tracked.remove(&el); }
        crate::graph::record_updates(updates);
    }
}
