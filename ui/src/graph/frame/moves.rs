//! Whole-pixel moves: elements that layout or a scroll moved by whole
//! device pixels keep their segments, and where it can the canvas moves
//! their pixels (`PixelMove`) instead of repainting them.
//!
//! Invariants:
//! - Every whole-pixel move takes one path (`Graph::apply_move`): a run
//!   shifts at once where its parent keeps an index of it
//!   (`Graph::shift_run`); other rows are carried, and slide with their
//!   siblings (`Graph::slide`) or are queued.
//! - Each pixel a move lands on shows the old frame's stack one move back
//!   (`proofs/repaint.rs`, `solid_backdrop_moves`), whose premises
//!   `Graph::move_pixels` checks before it moves anything.

use super::*;

/// An ordinary rectangular clip with whole-pixel edges has no partially
/// covered pixels. Fractional or rounded clips still use the region path.
fn square_clip((b, radius): (Bounds, [f32; 4]), scale: f32) -> Option<IRect> {
    if radius != [0.; 4] { return None; }
    let edges = [b.x, b.y, b.right(), b.bottom()].map(|v| v * scale);
    if edges.iter().any(|v| !v.is_finite() || *v != crate::math::round(*v)) { return None; }
    Some(px_bounds(&b, 0., scale, 0))
}

impl Graph<'_> {
    /// Handle a resize without moving the clip's children. Their own
    /// changes are diffed independently, even in the exposed strip.
    fn damage_clip_change(&mut self, el: El) -> bool {
        let Some(data) = self.data(el) else { return false };
        if data.scroll().is_some() || data.stale || data.effect_root || !self.compositor.dormant.is_empty()
            || data.queued & (dirty::REGION | dirty::FORCE) != 0 || !Graph::visible(data) {
            return false;
        }
        let Some(old) = data.segment.clip else { return false };
        let Some(bounds) = layout_bounds(&self.tree, el) else { return false };
        let new = clip_box(&bounds, data);
        if old == new { return true; }
        let (Some(old), Some(new)) = (square_clip(old, self.scale), square_clip(new, self.scale)) else { return false };
        let (_, place, layer) = self.context_at(el);
        if place.matrix.is_some() { return false; }
        let own = entered(data, &place);
        let (old, new) = (own.device(old), own.device(new));
        for rect in damage::partition::clip_changes::<crate::memory::Heap>(old, new) {
            // When shrinking, a strip outside the new clip would miss
            // the shapes the clip now cuts. Include their inner edge so
            // the normal widening walk can replay them in full.
            let rect = if self.clips_cut { damage::intersection(&grown(&rect, 1), &damage::union(&old, &new)) } else { rect };
            self.add_layer_damage(layer, rect);
        }
        // A descendant was not necessarily opaque at the old clip edge.
        let frame = (self.frame + 1) as u32;
        if let Some(data) = self.data_mut(el) { data.moved = frame; }
        true
    }

    /// Nodes the layout moved: their segments are stale, and a clip that
    /// moved moves what its children show.
    ///
    /// Every whole-pixel move takes one path (`apply_move`): a run shifts
    /// at once where its parent keeps an index of it (`shift_run`); every
    /// other row it moves is carried, and slides in place with its
    /// siblings (`slide`) or is queued (`invalidate_with`).
    pub(super) fn take_moved(&mut self) {
        let mut carried: Vec<(El, (i32, i32))> = Vec::new();
        for m in self.tree.take_moves() {
            self.apply_move(m, &mut carried);
        }
        // Rows that slid together under one parent: moved in place, the
        // parent damaged once (`slide`). Only those whose one change since
        // the last frame is that carry: `at` then moves by it exactly. A
        // row carried twice (a scene shift counts no change of a row; a
        // pass's carries stay while another takes the moves) moved twice,
        // and is not slid.
        let can_slide = carried.len() >= 16 && self.compositor.layers.is_empty() && self.compositor.dormant.is_empty() && !self.full_repaint;
        let once: Vec<bool> = if !can_slide { Vec::new() } else {
            let mut seen = vec![0u8; carried.iter().map(|(el, _)| el.slot_index() + 1).max().unwrap_or(0)];
            for (el, _) in &carried { seen[el.slot_index()] = seen[el.slot_index()].saturating_add(1); }
            carried.iter().map(|(el, _)| seen[el.slot_index()] == 1 && self.tree.carried_alone(*el)).collect()
        };
        let flash = self.flash_active();
        // Carried rows moved: their rectangles changed.
        let mut moved = self.tree.take_moved();
        // Moved and carried rows (among them), slid or not, for the update
        // flashes; those the layout resized at the corner they were
        // painted at (not carried: a carry moves) flash as their own box.
        if flash {
            if geometry::framed() {
                let resized: Vec<El> = moved.iter().copied().filter(|&el| self.data(el).is_some_and(|data| data.painted != 0 && data.at() == offset_px(&self.tree, el))).collect();
                self.win.flash_resized.extend(resized);
            }
            self.flash_layout.extend(moved.iter().copied());
            self.flash_layout.extend(carried.iter().map(|&(el, _)| el));
        }
        moved.extend(carried.iter().map(|&(el, _)| el));
        let slid = self.slide(&carried, &once);
        // Marked by index: the moves and the carried test each in O(1).
        let mark: Vec<bool> = if slid.is_empty() { Vec::new() } else {
            let mut mark = vec![false; slid.iter().map(|el| el.slot_index() + 1).max().unwrap_or(0)];
            for el in &slid { mark[el.slot_index()] = true; }
            mark
        };
        let was_slid = |el: &El| mark.get(el.slot_index()).copied().unwrap_or(false);
        if !slid.is_empty() { carried.retain(|(el, _)| !was_slid(el)); }
        // Many moved at once share their ancestors' places.
        self.damage_memo = Some(ContextMemo::default());
        for el in moved {
            if was_slid(&el) { continue; }
            // Its layout rectangle changed (`class::LAYOUT`); only a clip's
            // region holds what its children show.
            let flags = crate::invalidation::flags_for(crate::invalidation::class::LAYOUT);
            let Some(data) = self.data(el) else { continue };
            // Its corner moved (and its size changed, or it would have
            // carried): its descendants moved with it, each at its offset
            // from it as before, so none is queued, and their old pixels
            // are where it was. Its extent, as of the frame, goes
            // (`dirty::FORCE`), as a carry's does.
            let children = self.tree.first_child(el).is_some();
            let corner = children && data.painted != 0 && data.at() != offset_px(&self.tree, el);
            // A leaf has no child paint to clip. A composited scroller's
            // children paint into their own tiles, so resizing its clip
            // alone need not damage the parent's entire scrollport. The
            // segment diff still covers the scroller's own decorations.
            // On demotion update_layers restores both footprints.
            let clipping = children && clips(data);
            let placed = framed() && !corner && data.painted != 0;
            // A new box changes the pivot of the transform applied to
            // descendants, including a fixed child whose layout did not
            // move. Effect roots apply their transform in the compositor.
            let transform = children && (rotates(data) || (!data.effect_root && data.style.transform.is_some()));
            let force = if transform { dirty::FORCE | dirty::SUBTREE } else if corner { dirty::FORCE } else { 0 };
            let region = clipping && !(placed && !transform
                && (self.compositor.scroll_of(el).is_some() || self.damage_clip_change(el)));
            self.invalidate_with(el, (if region { flags } else { flags & !dirty::REGION }) | dirty::MOVED | force);
            // Gap rules follow the children.
            if let Some(parent) = self.parent(el)
                && self.data(parent).is_some_and(|data| data.style.gap_rules.iter().any(Option::is_some))
            {
                self.invalidate_with(parent, flags & !dirty::REGION);
            }
        }
        // Elements that carried their subtree: what they and their
        // descendants show moves whole (`dirty::FORCE`: their extent before,
        // their ink after). Descendants waiting to be built moved too: the
        // waiting are checked again, as after a scroll as far.
        let mut far = 0i64;
        for &(el, (dx, dy)) in &carried {
            // A layer inside keeps a place of its own: its subtree is
            // queued element by element, as for any other move.
            let layered = self.compositor.layers.iter().chain(&self.compositor.dormant).any(|layer| layer.el == el || self.is_below(layer.el, el));
            if layered {
                let flags = crate::invalidation::flags_for(crate::invalidation::class::LAYOUT);
                // Carrying a framed scroller moves its clip on the canvas,
                // but no descendant clip moves relative to its tiles.
                // Independent changes still contribute their own flags.
                let local = framed() && self.compositor.scroll_of(el).is_some();
                let mut stack: Vec<El> = self.children(el).into_iter().collect();
                while let Some(c) = stack.pop() {
                    let region = !local && self.tree.first_child(c).is_some() && self.data(c).is_some_and(clips);
                    self.invalidate_with(c, (if region { flags } else { flags & !dirty::REGION }) | dirty::MOVED);
                    stack.extend(self.children(c));
                }
                continue;
            }
            far = far.max(i64::from(dx.unsigned_abs().max(dy.unsigned_abs())));
            // The loop above already queued this row and checked its
            // parent's gap rules. A moving corner already damaged its ink.
            if !self.data(el).is_some_and(|data| data.queued & dirty::FORCE != 0) {
                self.invalidate_with(el, dirty::FORCE | dirty::MOVED);
            }
        }
        if far > 0 && !self.stale.is_empty() {
            self.scroll_epoch += 1;
            self.scroll_travel += far + 2;
        }
        self.damage_memo = None;
    }

    /// Children carried by whole device pixels, many under one parent (a
    /// row inserted above a long list): what each keeps is from its own
    /// corner (docs/history/FAMILIES_UI.md §4.4), so only its offset from its parent
    /// changes, and the parent damages where they showed and show now,
    /// once. The children slid;
    /// the rest go through the queue (`invalidate_with`).
    pub(super) fn slide(&mut self, carried: &[(El, (i32, i32))], once: &[bool]) -> Vec<El> {
        debug_assert!(once.is_empty() || once.len() == carried.len());
        /// Fewer under one parent go through the queue.
        const MANY: usize = 16;
        let mut slid = Vec::new();
        if carried.len() < MANY || !self.compositor.layers.is_empty() || !self.compositor.dormant.is_empty() || self.full_repaint {
            return slid;
        }
        // By parent: carried children come in runs under theirs, so the
        // stable sort finds them in order.
        let mut by_parent: Vec<(El, El, (i32, i32))> = carried.iter().zip(once).filter(|(_, alone)| **alone).filter_map(|(&(el, by), _)| Some((self.parent(el)?, el, by))).collect();
        // Usually in runs already (siblings publish together).
        if !by_parent.chunk_by(|a, b| a.0 == b.0).map(|run| run[0].0).is_sorted() {
            by_parent.sort_by_key(|&(p, _, _)| p);
        }
        let frame = (self.frame + 1) as u32;
        let mut far = 0i64;
        // Where the scale multiplies layout units exactly, a move by whole
        // device pixels keeps what is left of the corner (`framed_bounds`):
        // a segment is kept where its size is.
        let exact = exact_scale(self.scale);
        for rows in by_parent.chunk_by(|a, b| a.0 == b.0) {
            if rows.len() < MANY { continue; }
            let parent = rows[0].0;
            let Some(pdata) = self.data(parent) else { continue };
            if pdata.style.gap_rules.iter().any(Option::is_some) || rotates(pdata) || !Graph::visible(pdata) { continue; }
            let (_, place, layer) = self.context_at(parent);
            if layer.is_some() || place.matrix.is_some() { continue; }
            let inner = child_place(&self.tree, parent, pdata, &place, self.scale);
            let mut shown = IRect::default();
            // The children whose new rectangles reach furthest each way:
            // the parent's extent and ink grow by them alone.
            let mut reach: [Option<(El, i32)>; 8] = [None; 8];
            let mut moved_any = false;
            for &(_, el, by) in rows {
                let Some(data) = self.data(el) else { continue };
                if data.queued != 0 || clips(data) || data.effect_root || rotates(data) || data.z_children > 0 || data.segment.local().is_none() && !data.stale { continue; }
                // A built segment is reused only where its remainders and
                // size are as before (`moved_segment`'s test).
                if !data.stale && !if exact { same_size(&self.tree, el, data.segment.local()) } else { localized(&match raw_bounds(&self.tree, el) { Some(b) => b, None => continue }, self.scale).2 == data.segment.local() } { continue; }
                // What it keeps is from its corner: moved by whole device
                // pixels, only `at` changes, to where its corner is now.
                let now = offset_px(&self.tree, el);
                debug_assert_eq!(now, (data.at().0 + by.0, data.at().1 + by.1), "a carried child's offset moves by its move");
                // A waiting segment waits on only while still far.
                if data.stale {
                    let b = moved_rect(data.segment.bounds, now);
                    let (sx, sy) = inner.shift;
                    let d = &self.demand_rect;
                    const MARGIN: i32 = 64;
                    let gap = (d.x0 - (b.x1 + sx + MARGIN)).max((b.x0 + sx - MARGIN) - d.x1).max(d.y0 - (b.y1 + sy + MARGIN)).max((b.y0 + sy - MARGIN) - d.y1);
                    if gap < 1 { continue; }
                }
                let extent = moved_rect(data.extent.get(), now);
                // A waiting segment draws nothing: only its extent moves.
                let ink = if data.stale && damage::is_empty(&data.ink.get()) { IRect::default() } else {
                    let ink = moved_rect(data.ink.get(), now);
                    if Graph::visible(data) {
                        shown = damage::union(&shown, &damage::union(&data.ink_in(), &ink));
                    }
                    ink
                };
                data.set_at(now);
                if let Some(data) = self.data_mut(el) { data.painted = frame; }
                self.index_note(el);
                self.tools.work.reused += 1;
                let mut reach_of = |i: usize, v: i32| if reach[i].is_none_or(|(_, best)| v > best) { reach[i] = Some((el, v)); };
                if !damage::is_empty(&extent) { reach_of(0, -extent.x0); reach_of(1, -extent.y0); reach_of(2, extent.x1); reach_of(3, extent.y1); }
                if !damage::is_empty(&ink) { reach_of(4, -ink.x0); reach_of(5, -ink.y0); reach_of(6, ink.x1); reach_of(7, ink.y1); }
                far = far.max(i64::from(by.0.unsigned_abs().max(by.1.unsigned_abs())));
                slid.push(el);
                moved_any = true;
            }
            if !moved_any { continue; }
            if !damage::is_empty(&shown) { self.add_layer_damage(None, inner.device(shown)); }
            let mut grown: Vec<El> = reach.iter().filter_map(|r| r.map(|(el, _)| el)).collect();
            grown.sort_unstable();
            grown.dedup();
            for el in grown { self.grow_extents(el); }
            self.paint_dirty = true;
        }
        // The waiting are checked again, as after a scroll as far.
        if far > 0 && !self.stale.is_empty() {
            self.scroll_epoch += 1;
            self.scroll_travel += far + 2;
        }
        slid
    }

    /// One whole-pixel move (`Move`): shifted as a run where it can be
    /// (`shift_run`), its rows otherwise carried, into `carried`, each by
    /// the move.
    pub(super) fn apply_move(&mut self, m: Move, carried: &mut Vec<(El, (i32, i32))>) {
        let Move { first, count, by, kept } = m;
        if self.flash_active() {
            // Rows a move moved, for the update flashes (a few hundred at
            // most: those past the canvas show nothing).
            let mut at = Some(first);
            for _ in 0..count.map_or(512, |n| (n as usize).min(512)) {
                let Some(el) = at else { break };
                self.flash_layout.push(el);
                at = self.tree.next_sibling(el);
            }
        }
        if kept && self.shift_run(first, count.map(|n| n as usize), by, carried) {
            return;
        }
        let mut at = Some(first);
        for _ in 0..count.map_or(usize::MAX, |n| n as usize) {
            let Some(el) = at else { break };
            carried.push((el, by));
            at = self.tree.next_sibling(el);
        }
    }

    /// Rows `first` and the `count - 1` siblings after it, moved by `by`
    /// whole device pixels and nothing else (`Elements::take_moves`): where
    /// their parent keeps an index of them and nothing around them keeps
    /// a place of its own, their runs shift at once (`Run::shift`), and
    /// only rows in view are read; rows not plain go into `carried`.
    /// False, having changed nothing, where it does not apply.
    pub(super) fn shift_run(&mut self, first: El, count: Option<usize>, by: (i32, i32), carried: &mut Vec<(El, (i32, i32))>) -> bool {
        if by.0 != 0 || self.full_repaint || !self.compositor.layers.is_empty() || !self.compositor.dormant.is_empty() || !framed() {
            return false;
        }
        let Some(parent) = self.parent(first) else { return false };
        let Some(pdata) = self.data(parent) else { return false };
        if pdata.style.gap_rules.iter().any(Option::is_some) || rotates(pdata) || !Graph::visible(pdata) {
            return false;
        }
        let Some(index) = pdata.child_index() else { return false };
        let Some(fdata) = self.data(first) else { return false };
        let Some((run, k0)) = index.find(first, fdata) else { return false };
        let (_, place, layer) = self.context_at(parent);
        if layer.is_some() || place.matrix.is_some() {
            return false;
        }
        let pdata = self.data(parent).expect("checked");
        let inner = child_place(&self.tree, parent, pdata, &place, self.scale);
        let clipping = clips(pdata);
        // The rows the canvas shows, in the children's space.
        let band = if damage::is_empty(&inner.clip) { (0, 0) } else { (inner.clip.y0 - inner.shift.1, inner.clip.y1 - inner.shift.1) };
        let meets = |top: i32, bottom: i32, dy: i32| bottom.saturating_add(dy) > band.0 && top.saturating_add(dy) < band.1;
        // The stretch of each run the rows take.
        let runs = index.runs.borrow().clone();
        let Some(r0) = runs.iter().position(|r| Rc::ptr_eq(r, &run)) else { return false };
        let mut parts: Vec<(usize, usize, usize)> = Vec::new();
        // `None`: to the last child.
        let to_end = count.is_none();
        let (mut left, mut k) = (count.unwrap_or(usize::MAX), k0);
        let mut count = 0;
        for (r, run) in runs.iter().enumerate().skip(r0) {
            if left == 0 { break; }
            let len = run.rows.borrow().children.len();
            let take = left.min(len.saturating_sub(k));
            if take > 0 { parts.push((r, k, k + take)); }
            left -= take;
            count += take;
            k = 0;
        }
        if !to_end && left != 0 {
            return false;
        }
        #[cfg(debug_assertions)]
        {
            let mut at = Some(first);
            for &(r, lo, hi) in &parts {
                for &child in &runs[r].rows.borrow().children[lo..hi] {
                    debug_assert_eq!(Some(child), at, "a run's rows are its parent's index's, in order");
                    at = self.tree.next_sibling(child);
                }
            }
            if to_end { debug_assert_eq!(at, None, "a run to the end reaches the last child"); }
        }
        let frame = (self.frame + 1) as u32;
        // Moving pixels: the other children's ink where the move reads or
        // lands (`move_run`), before any row moves.
        let moving = self.pixel_moves && !self.compositing && self.data(parent).is_some_and(|data| data.z_children == 0);
        let mut others: Vec<IRect> = Vec::new();
        if moving {
            for (r, run) in runs.iter().enumerate() {
                let rows = run.rows.borrow();
                let dy = run.shift.get().1;
                let near = |top: i32, bottom: i32| meets(top, bottom, dy) || meets(top, bottom, dy.saturating_add(by.1));
                if !near(rows.top_min, rows.bottom_max) { continue; }
                for k in 0..rows.children.len() {
                    if !near(rows.tops[k], rows.bottoms[k]) { continue; }
                    let moves = rows.plain[k] && parts.iter().any(|&(pr, lo, hi)| pr == r && lo <= k && k < hi);
                    if !moves && let Some(data) = self.data(rows.children[k]) && Graph::visible(data) {
                        others.push(data.ink_in());
                    }
                }
            }
        }
        let mut shown = IRect::default();
        let (mut low, mut high) = (i32::MAX, i32::MIN);
        let mut seen: Vec<El> = Vec::new();
        for &(r, lo, hi) in &parts {
            let run = &runs[r];
            let dy = run.shift.get().1;
            let whole = {
                let rows = run.rows.borrow();
                lo == 0 && hi == rows.children.len() && rows.odd == 0
            };
            // Where they showed.
            {
                let rows = run.rows.borrow();
                if meets(rows.top_min, rows.bottom_max, dy) {
                    for k in lo..hi {
                        if meets(rows.tops[k], rows.bottoms[k], dy) && let Some(data) = self.data(rows.children[k]) && Graph::visible(data) {
                            shown = damage::union(&shown, &data.ink_in());
                        }
                    }
                }
            }
            if whole {
                run.shift.set((run.shift.get().0 + by.0, dy + by.1));
            } else {
                let mut rows = run.rows.borrow_mut();
                for k in lo..hi {
                    let child = rows.children[k];
                    if !rows.plain[k] {
                        carried.push((child, by));
                        continue;
                    }
                    if let Some(data) = self.data(child) {
                        let own = data.own_at();
                        data.at.set((own.0 + by.0, own.1 + by.1));
                    }
                    rows.tops[k] = rows.tops[k].saturating_add(by.1);
                    rows.bottoms[k] = rows.bottoms[k].saturating_add(by.1);
                    let span = (rows.tops[k], rows.bottoms[k]);
                    rows.widen(span);
                }
            }
            // Where they show.
            let dy = run.shift.get().1;
            let rows = run.rows.borrow();
            if rows.top_min <= rows.bottom_max {
                low = low.min(rows.top_min.saturating_add(dy));
                high = high.max(rows.bottom_max.saturating_add(dy));
            }
            if meets(rows.top_min, rows.bottom_max, dy) {
                for k in lo..hi {
                    if meets(rows.tops[k], rows.bottoms[k], dy) && rows.plain[k] {
                        seen.push(rows.children[k]);
                    }
                }
            }
        }
        // Where the rows showed (each was there, `by` back).
        let was = shown;
        for el in seen {
            if let Some(data) = self.data(el) && Graph::visible(data) {
                shown = damage::union(&shown, &data.ink_in());
            }
            if let Some(data) = self.data_mut(el) { data.painted = frame; }
        }
        self.tools.work.reused += count as u64;
        if !damage::is_empty(&shown) {
            if moving {
                self.move_run(parent, &inner, was, shown, by, &others);
            } else {
                self.add_layer_damage(None, inner.device(shown));
            }
        }
        // The parent's extent and ink reach as far as its rows now do
        // (within its own, across; a clip's hold its bounds already).
        if !clipping && low < high {
            for ink in [false, true] {
                let mut grow = GrowTree { graph: self, ink };
                let held = crate::extent::Grow::ext_of(&grow, parent);
                if damage::is_empty(&held) { continue; }
                let need = IRect { x0: held.x0, y0: low, x1: held.x1, y1: high };
                let grown = damage::union(&held, &need);
                if grown != held {
                    crate::extent::Grow::set_ext(&mut grow, parent, grown);
                    crate::extent::grow(&mut grow, parent);
                }
            }
        }
        let far = i64::from(by.0.unsigned_abs().max(by.1.unsigned_abs()));
        if far > 0 && !self.stale.is_empty() {
            self.scroll_epoch += 1;
            self.scroll_travel += far + 2;
        }
        self.paint_dirty = true;
        true
    }

    /// Damage for rows of `parent` that moved by `by` whole device pixels
    /// and nothing else, which showed within `was` and show within
    /// `shown` (both in its children's space, `inner`'s): where it can,
    /// the canvas moves their pixels (`PixelMove`) and only what the move
    /// cannot bring is damaged. `others` holds the ink of `parent`'s other
    /// children near them.
    ///
    /// Each pixel the move lands on (outside the damage) then has, in the
    /// new frame, the old frame's stack one move back with every unit
    /// moved: `proofs/repaint.rs`'s `solid_backdrop_moves`, whose premises
    /// are what is checked here:
    /// - below the children, one solid opaque color where the move reads
    ///   and lands, and nothing painted after them there
    ///   (`BackdropWalk`, from `parent`'s whole-pixel place);
    /// - the moved rows' units the same, moved by `by` (they changed in
    ///   nothing else: `Elements::take_moves`), and the renderer moves whole
    ///   pixels exactly (COMPOSITOR.md §2);
    /// - no other child paints where the move reads or lands: its ink
    ///   `x` (what it shows that the damage does not repaint lies in it)
    ///   and `x + by` are cut from the destination;
    /// - no clip changes the pixels it reads or lands on: both lie in the
    ///   interior of the clips around the rows.
    pub(super) fn move_run(&mut self, parent: El, inner: &Place, was: IRect, shown: IRect, by: (i32, i32), others: &[IRect]) {
        let all = inner.device(shown);
        let others: Vec<IRect> = others.iter().map(|&other| shifted(other, inner.shift)).collect();
        let lands = if inner.matrix.is_some() { None } else { self.move_pixels(parent, inner, shifted(was, inner.shift), by, &others) };
        let Some(lands) = lands else {
            self.add_layer_damage(None, all);
            return;
        };
        for r in damage::partition::outside::<crate::memory::Heap>(all, &lands) {
            self.add_layer_damage(None, r);
        }
    }

    /// `el` scrolled: its content moved `by` device pixels, all of it
    /// (`scroll_shift`). With pixel moves on and nothing in it that stays
    /// put (sticky), its pixels in its scrollport move and only what comes
    /// into view is damaged (`move_pixels`). False, having noted nothing,
    /// where that does not apply.
    pub(crate) fn move_scrolled(&mut self, el: El, by: (i32, i32)) -> bool {
        if !self.pixel_moves || self.compositing || self.full_repaint || by == (0, 0) {
            return false;
        }
        // Unlike moving layout rows, a scroll changes only a whole-pixel
        // shift, even when segments have window-relative coordinates. A
        // sticky descendant stays put and a rotation changes its matrix.
        if self.sticky.iter().chain(&self.rotations).any(|&s| self.is_below(s, el)) {
            return false;
        }
        let (_, place, layer) = self.context_at(el);
        if layer.is_some() || place.matrix.is_some() {
            return false;
        }
        let Some(data) = self.data(el) else { return false };
        if !Graph::visible(data) || rotates(data) {
            return false;
        }
        // Where its children show, as the scroll left it.
        let inner = child_place(&self.tree, el, data, &place, self.scale);
        let port = damage::intersection(&inner.interior, &self.viewport_px());
        let Some(lands) = self.move_pixels(el, &inner, port, by, &[]) else { return false };
        // Its clip region less what moved in: what comes into view.
        for r in damage::partition::outside::<crate::memory::Heap>(inner.clip, &lands) {
            self.add_layer_damage(None, r);
        }
        true
    }

    /// Move the canvas's pixels of `parent`'s children within `was`
    /// (device pixels) by `by`, where `proofs/repaint.rs`'s
    /// `solid_backdrop_moves` holds (see `move_run`): what lies below them
    /// there is one solid opaque color, nothing painted after them reaches
    /// there, neither does what the destinations leave out (`others`, and
    /// each moved by `by`), and both ends lie inside the clips around the
    /// children (`inner.interior`). The destinations, or `None` having
    /// moved nothing.
    ///
    /// The damage noted so far is where the canvas is not the last frame's
    /// paint: where it lies inside what moves, it moves too (translation
    /// acts on the damage as on the pixels).
    pub(super) fn move_pixels(&mut self, parent: El, inner: &Place, was: IRect, by: (i32, i32), others: &[IRect]) -> Option<Vec<IRect>> {
        let canvas = self.viewport_px();
        // Whole pixels of the window: a host may round its last, partial row
        // or column away, and there is nothing to move from there.
        let whole = inner_px(0., 0., self.viewport.x, self.viewport.y, self.scale);
        let interior = damage::intersection(&inner.interior, &whole);
        let back = shifted(interior, (-by.0, -by.1));
        let src = damage::intersection(&damage::intersection(&was, &interior), &back);
        if by == (0, 0) || damage::is_empty(&src) || inner.matrix.is_some() {
            return None;
        }
        let dst = shifted(src, by);
        // One solid opaque color behind the children, nothing after them.
        let port = damage::union(&src, &dst);
        let mut scope = WalkScope::flat(self.body);
        scope.cut.push(parent);
        let solid = {
            let mut visit = BackdropWalk::new(&self.tree, self.scale, port, parent, rgba8(self.background), &scope, canvas);
            if let Some(root) = self.tree.view(scope.start) {
                crate::walk::walk::<crate::memory::Heap, _>(&mut visit, root);
            }
            let (color, clean) = visit.result();
            clean && color.is_some_and(|c| c & 0xff == 0xff)
        };
        if !solid {
            return None;
        }
        let holes: Vec<IRect> = others.iter().flat_map(|&other| [other, shifted(other, by)]).collect();
        let lands = damage::partition::outside::<crate::memory::Heap>(dst, &holes);
        // Destinations stay disjoint, and few.
        const PIECES: usize = 8;
        if lands.is_empty() || lands.len() > PIECES || lands.iter().any(|d| self.moves.iter().any(|m| damage::intersects(&m.dst(), d))) {
            return None;
        }
        let carried: Vec<IRect> = self.damage.iter().map(|d| damage::intersection(d, &src)).filter(|d| !damage::is_empty(d)).map(|d| shifted(d, by)).collect();
        for d in carried {
            self.add_layer_damage(None, d);
        }
        for d in &lands {
            self.moves.push(PixelMove { src: shifted(*d, (-by.0, -by.1)), by });
        }
        Some(lands)
    }

    /// Whether `el` is strictly below `ancestor`.
    pub(super) fn is_below(&self, el: El, ancestor: El) -> bool {
        let mut at = self.parent(el);
        while let Some(p) = at {
            if p == ancestor {
                return true;
            }
            at = self.parent(p);
        }
        false
    }
}
