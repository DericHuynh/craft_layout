//! Recomputing segments: what an element inherits and where it lands,
//! invalidation and the damage it shows, and the frame's recompute of the
//! dirty elements, with culling and waiting subtrees.
//!
//! Invariants:
//! - After a frame's recompute, each element's stored segment, extent and
//!   ink are what a fresh paint computes (`check_frame` compares them
//!   with `full_paint`), and every pixel whose stack changed lies in a
//!   candidate or in the damage.
//! - `context_memo` returns what `context_at` returns (checked in debug
//!   builds).
//! - A segment waits unbuilt only far outside the demand rectangle
//!   (`Graph::cull_distance`), and is built before it comes near
//!   (`Graph::wake_stale`).
//! - Recompute walks an explicit worklist: a deep tree costs heap, not
//!   native stack.

use super::*;

/// A whole-pixel translation preserves operations and glyphs. Only the
/// device rectangles and the absolute clip need updating.
struct SegmentMove {
    by: (i32, i32),
    clip: Option<(Bounds, [f32; 4])>,
}

impl SegmentMove {
    fn apply(self, segment: &mut Segment) {
        segment.translate(self.by.0, self.by.1);
        if let Some(clip) = self.clip && let Some(body) = segment.body.as_mut() {
            body.clip = Some(clip);
        }
    }
}

impl Graph<'_> {
    /// What `el` inherits and where it lands, from its ancestors' current
    /// state, and the layer it paints in (`crate::layer_routing::owner`,
    /// which `damage_goes_where_it_paints` proves is the one layer whose
    /// walk paints it).
    pub(crate) fn context_at(&self, el: El) -> (Inherited, Place, Option<usize>) {
        use crate::layer_routing::{Mark, Owner, owner};
        let mut path = Vec::new();
        let mut current = Some(el);
        while let Some(id) = current {
            path.push(id);
            current = self.parent(id);
        }
        path.reverse();
        let n = path.len() - 1;
        let mut inherited = Inherited::root();
        for &ancestor in &path[..n] {
            let Some(data) = self.data(ancestor) else { break };
            inherited = inherited.child(data);
        }
        let marks: Vec<Mark> = path.iter().map(|&e| Mark { container: self.layer_of_container(e).is_some(), effect: self.effect_layer_of(e).is_some() }).collect();
        // The layer, and where its place starts on the path: a scroll
        // layer's place is its container's children's, an effect layer's its
        // root's own.
        let (layer, mut place, from) = match owner(&marks) {
            Owner::Root => (None, Place::root(self.viewport_px()), 0),
            Owner::Scroll(j) => {
                let i = self.layer_of_container(path[j]);
                (i, i.map_or_else(|| Place::root(self.viewport_px()), |i| self.compositor.layers[i].place.clone()), j + 1)
            }
            Owner::Effect(j) => {
                let i = self.effect_layer_of(path[j]);
                (i, i.map_or_else(|| Place::root(self.viewport_px()), |i| self.compositor.layers[i].place.clone()), j)
            }
        };
        for &ancestor in &path[from.min(n)..n] {
            let Some(data) = self.data(ancestor) else { break };
            place = child_place(&self.tree, ancestor, data, &place, self.scale);
        }
        (inherited, place, layer)
    }

    /// `context_at` through a per-frame memo of what each ancestor passes to
    /// its children (`ContextMemo`): siblings share their parent's entry and
    /// a walk stops at the nearest remembered ancestor. Same result as
    /// `context_at` (checked in debug builds): the inherited values fold
    /// `Inherited::child` down the ancestors, and the layer and place follow
    /// `layer_routing::owner`'s innermost mark, which for a node's children is
    /// the node itself if it is a composited container (its scroll layer, from
    /// the layer's place) or an effect root (its effect layer, through its own
    /// `child_place`), else what its parent passes on.
    pub(crate) fn context_memo(&self, el: El, memo: &mut ContextMemo) -> (Inherited, Place, Option<usize>) {
        // What `el`'s parent passes down, from the memo or resolved down from
        // the nearest remembered ancestor.
        let passed = match self.parent(el) {
            None => None,
            Some(parent) => Some(self.passed_down(parent, memo)),
        };
        let (inherited, place, layer) = match passed {
            Some(entry) => entry,
            None => (Inherited::root(), Place::root(self.viewport_px()), None),
        };
        // Its own effect layer paints it from the layer's place.
        let (place, layer) = match self.effect_layer_of(el) {
            Some(i) => (self.compositor.layers[i].place.clone(), Some(i)),
            None => (place, layer),
        };
        debug_assert!({
            let (i, p, l) = self.context_at(el);
            p == place && l == layer && i.opacity.to_bits() == inherited.opacity.to_bits() && i.visible == inherited.visible && i.hidden == inherited.hidden
        }, "memoized paint context differs from context_at");
        (inherited, place, layer)
    }

    /// What `node` passes to its children, memoized for the frame.
    pub(crate) fn passed_down(&self, node: El, memo: &mut ContextMemo) -> (Inherited, Place, Option<usize>) {
        if let Some(found) = memo.get(&node) {
            return found.clone();
        }
        let mut chain = core::mem::take(&mut memo.chain);
        chain.clear();
        let mut at = Some(node);
        let mut above = None;
        while let Some(n) = at {
            if let Some(found) = memo.get(&n) {
                above = Some(found.clone());
                break;
            }
            chain.push(n);
            at = self.parent(n);
        }
        for &n in chain.iter().rev() {
            let (inherited, place, layer) = above.take().unwrap_or_else(|| (Inherited::root(), Place::root(self.viewport_px()), None));
            let Some(data) = self.data(n) else {
                // Not an element: nothing to pass on (as `context_at` stops).
                let entry = (inherited, place, layer);
                memo.insert(n, entry.clone());
                above = Some(entry);
                continue;
            };
            let next_inherited = inherited.child(data);
            let (next_place, next_layer) = if let Some(i) = self.layer_of_container(n) {
                (self.compositor.layers[i].place.clone(), Some(i))
            } else if let Some(i) = self.effect_layer_of(n) {
                (child_place(&self.tree, n, data, &self.compositor.layers[i].place, self.scale), Some(i))
            } else {
                (child_place(&self.tree, n, data, &place, self.scale), layer)
            };
            let entry = (next_inherited, next_place, next_layer);
            memo.insert(n, entry.clone());
            above = Some(entry);
        }
        memo.chain = chain;
        above.unwrap_or_else(|| (Inherited::root(), Place::root(self.viewport_px()), None))
    }

    /// Add damage to layer `layer`'s (`None`: the canvas's).
    pub(crate) fn add_layer_damage(&mut self, layer: Option<usize>, rect: IRect) {
        match layer.and_then(|i| self.compositor.layers.get_mut(i)) {
            Some(layer) => damage::add_damage::<crate::memory::Heap>(&mut layer.damage, rect),
            None => damage::add_damage::<crate::memory::Heap>(&mut self.damage, rect),
        }
    }

    /// Recompute `el`'s segment (and its subtree's when `subtree`), diffing
    /// against the cached ones into the candidates. Returns `el`'s extent.
    /// Recompute `el`'s segment (and its subtree's when `subtree`), diffing
    /// against the cached ones into the candidates. Returns `el`'s extent.
    /// An explicit worklist: a deep tree costs heap, not native stack.
    pub(super) fn recompute(&mut self, el: El, inherited: &Inherited, place: &Place, layer: Option<usize>, subtree: bool, scratch: &mut Scratch) -> IRect {
        let dormant = if scratch.full { None } else { self.dormant_context(el) };
        let Some(open) = self.open_recompute(el, inherited, place, layer, dormant, subtree, scratch) else { return IRect::default() };
        // A local edit only reads the children's cached rectangles. Avoid
        // the deep-walk stack and collecting a temporary list of siblings.
        if !open.subtree {
            return self.close_recompute(open, scratch).1;
        }
        // A resize can dirty hundreds of separate roots. Share the stack
        // capacity across those walks, keeping no nodes beyond the walk.
        let mut stack = core::mem::take(&mut scratch.walk);
        stack.push(open);
        loop {
            let Some(top) = stack.last_mut() else { return IRect::default() };
            if let Some(&child) = top.children.get(top.next) {
                top.next += 1;
                // Descents are always subtree visits. The work stack is
                // detached from scratch, so borrowing the parent is enough.
                if let Some(open) = self.open_recompute(child, &top.inherited, &top.place, top.layer, top.dormant.clone(), true, scratch) {
                    stack.push(open);
                }
                continue;
            }
            let Some(done) = stack.pop() else { return IRect::default() };
            let rects = self.close_recompute(done, scratch);
            match stack.last_mut() {
                Some(parent) => parent.absorb(rects),
                None => {
                    scratch.walk = stack;
                    return rects.1;
                }
            }
        }
    }

    /// `recompute`'s visit of `el` before its children: its new segment and
    /// its diff.
    pub(super) fn open_recompute(&mut self, el: El, inherited: &Inherited, place: &Place, layer: Option<usize>, dormant: Option<(usize, Place)>, subtree: bool, scratch: &mut Scratch) -> Option<Recompute> {
        // An effect root paints in its own layer, from its layer's place.
        let effect = self.effect_layer_of(el).map(|i| (self.compositor.layers[i].place.clone(), Some(i)));
        let (place, layer) = match &effect {
            Some((p, l)) => (p, *l),
            None => (place, layer),
        };
        let data = self.tree.context(el)?;
        let at = Placed::of(&self.tree, el, place.origin);
        // Its own frame's place: what it keeps is from its corner.
        let mine = moved_by(place.clone(), at.offset);
        // Far outside what the frame shows, its segment waits (`Graph::cull_distance`).
        // Where it shows: an ancestor's transform (a sheet sliding in)
        // moves it off its layout rectangle.
        let distance = self.cull_distance_at(at.layout, el, data, &mine, layer);
        let culled = distance.is_some();
        // Waiting with children never built: a visit that builds it builds
        // them. Waiting, its descendants may wait with it, unvisited.
        let subtree = subtree || (data.below_waits && !culled);
        // Its segment is its old one moved (layout moved it, nothing else).
        let mut reused = false;
        let segment = if culled {
            // Its bounds, which its extent covers, and nothing drawn.
            let mut waiting = Segment::default();
            // Its pixels grown by one: they hold its bounds however its
            // segment will round them (`device_bounds`), so its extent
            // covers it until it is built. Where it shows, as a built
            // segment's are (`compute_segment_at`: through `transform_of`).
            if let Some(bounds) = at.layout { waiting.bounds = px_bounds(&bounds, 0.0, self.scale, 1); }
            waiting
        } else if let Some(movement) = self.moved_segment(el, data, at.raw, scratch) {
            self.win.tools.work.reused += 1;
            reused = true;
            // The diff below compares both versions. A subtree carry can
            // instead apply the same update in place.
            let mut moved = data.segment.clone();
            movement.apply(&mut moved);
            moved
        } else { compute_segment_at(&self.tree, &mut self.win.text, el, data, inherited, self.win.scale, || at.raw, &mut scratch.recycle) };
        let deferred = if culled { self.waits_below(el, &mut scratch.below) } else { None };
        let below_waits = deferred.is_some() || (!subtree && data.below_waits);
        scratch.pieces.clear();
        // Hidden now: what its subtree drew goes, where it drew it. Below
        // it, layout puts the hidden elements anywhere (the hidden box's
        // corner), so their own diffs damage where they are now, not
        // where they showed: its ink, from its place as of the last frame,
        // covers every old pixel of the subtree.
        let hidden_ink = (!scratch.full && !Graph::visible(data) && !damage::is_empty(&data.ink.get()))
            .then(|| data.ink_in());
        if let Some(ink) = hidden_ink {
            scratch.pieces.push(place.device(ink));
        }
        // Its old segment, from its corner now (it moved by whole pixels
        // since it was stored when `at` differs).
        let was = data.at();
        let delta = (was.0 - at.offset.0, was.1 - at.offset.1);
        let old = &data.segment;
        if !scratch.full {
            let own = own_place(&mine, data, at.layout, self.scale);
            damage_change(old, delta, &segment, &own, &mut self.win.text, self.win.scale, &mut scratch.damage, &mut scratch.pieces);
        }
        // Update flashes: its paint changed (not only moved by layout,
        // which `take_moved` notes; not waiting to be built).
        let repainted = scratch.flash && !reused && !culled && if scratch.full { *old != segment } else { !scratch.pieces.is_empty() };
        let clipping = clips(data);
        // Its extent holds where it can be hit: its bounds, grown by its
        // hit slop (`hit::bounded`).
        let extent = crate::extent::own_extent(&segment.drawn, &grown(&segment.bounds, hit_slop_px(data, self.scale)));
        let ink = segment.drawn;
        // Only a descending walk uses the inherited values and clips.
        let next_inherited = if subtree { inherited.child(data) } else { inherited.clone() };
        let (next_place, next_layer) = match self.layer_of_container(el) {
            _ if !subtree => (place.clone(), layer),
            Some(i) => (self.compositor.layers[i].place.clone(), Some(i)),
            None => (child_place_from(&at, data, place, self.scale), layer),
        };
        for &rect in &scratch.pieces {
            if !damage::is_empty(&rect) {
                self.win.candidates.push(Candidate { rect, el, layer: layer.map(|i| i as u16) });
            }
        }
        if scratch.flash {
            let damaged = if layer.is_none() { scratch.pieces.iter().fold(IRect::default(), |all, piece| if damage::is_empty(&all) { *piece } else if damage::is_empty(piece) { all } else { damage::union(&all, piece) }) } else { IRect::default() };
            if repainted {
                self.win.flash_paint.push((el, damaged));
            } else if !damage::is_empty(&damaged) && self.in_flash_scope(el) {
                // Damaged where it moved from, its paint the same.
                self.win.flash_shown.push((el, damaged));
            }
        }
        // Inside a dormant scroll layer: the same diff in its space, so its
        // kept tiles stay true (`compositor`).
        if let Some((d, dplace)) = &dormant
            && !scratch.full
        {
            scratch.pieces.clear();
            // A sleeping scroll layer keeps its own copy, in layer
            // coordinates. Clear the former subtree there on wake too.
            if let Some(ink) = hidden_ink {
                scratch.pieces.push(dplace.device(ink));
            }
            let own = own_place(&moved_by(dplace.clone(), at.offset), data, at.layout, self.scale);
            damage_change(old, delta, &segment, &own, &mut self.win.text, self.win.scale, &mut scratch.damage, &mut scratch.pieces);
            if let Some(layer) = self.win.compositor.dormant.get_mut(*d) {
                for &rect in &scratch.pieces {
                    if !damage::is_empty(&rect) {
                        damage::add_damage::<crate::memory::Heap>(&mut layer.damage, rect);
                    }
                }
            }
        }
        let next_dormant = match self.compositor.dormant.iter().position(|l| l.el == el) {
            Some(d) if dormant.is_none() => Some((d, self.compositor.dormant[d].place.clone())),
            _ => dormant.map(|(d, p)| (d, child_place_from(&at, data, &p, self.scale))),
        };
        let mut children = scratch.lists.pop().unwrap_or_default();
        children.clear();
        let read_cached = !subtree && deferred.is_none();
        match deferred {
            // Its descendants wait unvisited: none is queued (each would
            // wait), and those with children build them when visited.
            Some(below) => for &d in below {
                let has_children = self.tree.first_child(d).is_some();
                if let Some(data) = self.data_mut(d) {
                    data.queued = 0;
                    data.below_waits = has_children;
                }
            },
            None if subtree => children.extend(self.children(el)),
            None => {}
        }
        let offset = at.offset;
        let mut open = Recompute { el, segment, stale: distance, extent, ink, clipping, inherited: next_inherited, place: next_place, layer: next_layer, dormant: next_dormant, children, next: 0, subtree, offset, below_waits };
        if read_cached {
            for child in self.children(el) {
                if let Some(data) = self.data(child) {
                    open.absorb((data.extent_in(), data.ink_in()));
                }
            }
        }
        Some(open)
    }

    /// `el`'s segment when only layout moved it since it was built (`dirty::
    /// MOVED`, at its own entry): its old local segment moved by whole device
    /// pixels, if its remainders, size and scale are as before. Its inputs
    /// are otherwise unchanged (any other change clears `MOVED`; what its
    /// ancestors pass down changes only through their subtree visits, which
    /// build it afresh), so this is the segment `compute_segment` builds.
    fn moved_segment(&self, el: El, data: &Node, raw: Option<Bounds>, scratch: &Scratch) -> Option<SegmentMove> {
        // A full rebuild has no individual queued entry. A blank canvas
        // after resize can still reuse a moved entry on the dirty walk.
        if scratch.entry != Some(el) || data.queued & dirty::MOVED == 0 || data.queued & dirty::SUBTREE != 0 || data.stale {
            return None;
        }
        let old = &data.segment;
        let key = old.local()?;
        let absolute = raw?;
        let (_, origin, fresh) = localized(&absolute, self.scale);
        if fresh != Some(key) {
            return None;
        }
        Some(SegmentMove {
            by: (origin.0 - old.origin.0, origin.1 - old.origin.1),
            clip: (clips(data) && old.body.is_some()).then(|| segment_clip(&absolute, data, &Affine2::IDENTITY)),
        })
    }

    /// An element that only carried its subtree by whole device pixels
    /// (`dirty::MOVED` with `FORCE`, nothing else queued): everything below
    /// it is in its frame, so it keeps every value there, and its own
    /// segment, extent and ink, in its parent's frame, move by its move.
    /// Its new ink; `None` where `recompute` is needed.
    pub(super) fn carry(&mut self, el: El, flags: u8, place: &Place, layer: Option<usize>, scratch: &Scratch) -> Option<IRect> {
        if flags & !(dirty::OWN | dirty::FORCE | dirty::MOVED) != 0 || flags & (dirty::FORCE | dirty::MOVED) != (dirty::FORCE | dirty::MOVED) {
            return None;
        }
        if self.effect_layer_of(el).is_some() || self.layer_of_container(el).is_some() || self.compositor.dormant.iter().any(|l| l.el == el) {
            return None;
        }
        let data = self.data(el)?;
        let movement = if data.stale {
            // Waiting, and still far: its bounds grown by one (as
            // `open_recompute` keeps them) move with it.
            if self.cull_distance(el, data, place, layer).is_none() {
                return None;
            }
            let old = data.segment.bounds;
            let new = px_bounds(&layout_bounds(&self.tree, el)?, 0.0, self.scale, 1);
            if new.x1 - new.x0 != old.x1 - old.x0 || new.y1 - new.y0 != old.y1 - old.y0 {
                return None;
            }
            // In its own frame, a move shifts its bounds only where what
            // is left of its corner rounds otherwise: its children's
            // extents would not shift with it.
            let by = (new.x0 - old.x0, new.y0 - old.y0);
            if by != (0, 0) && self.tree.first_child(el).is_some() {
                return None;
            }
            // An unbuilt segment has only its bounds. translate shifts
            // those even for an empty rectangle.
            SegmentMove { by, clip: None }
        } else {
            self.moved_segment(el, data, raw_bounds(&self.tree, el), scratch)?
        };
        let by = movement.by;
        let (extent, ink) = (moved_rect(data.extent.get(), by), moved_rect(data.ink.get(), by));
        let offset = offset_px(&self.tree, el);
        let frame = self.frame;
        self.tools.work.reused += 1;
        let data = self.data_mut(el)?;
        movement.apply(&mut data.segment);
        data.queued &= !(dirty::OWN | dirty::SUBTREE | dirty::MOVED);
        data.painted = frame as u32;
        data.extent.set(extent);
        data.ink.set(ink);
        data.set_at(offset);
        // Its parent's index follows its extent and whether it is plain.
        self.index_note(el);
        Some(moved_rect(ink, offset))
    }

    /// `recompute`'s visit of an element after its children: store its
    /// segment, extent and ink. Returns the extent and the ink, in its
    /// parent's frame.
    pub(super) fn close_recompute(&mut self, done: Recompute, scratch: &mut Scratch) -> (IRect, IRect) {
        let Recompute { el, segment, stale, extent, ink, children, offset, below_waits, .. } = done;
        scratch.lists.push(children);
        // Rotated: its subtree's extent and ink, through the rotation, in
        // its parent's content space.
        let (extent, ink) = match self.data(el).filter(|data| rotates(data)).and_then(|data| rotation_of(data, &layout_bounds(&self.tree, el)?, self.scale)) {
            Some(r) => (r.rect(extent), if damage::is_empty(&ink) { ink } else { r.rect(ink) }),
            None => (extent, ink),
        };
        let frame = self.frame;
        self.tools.work.painted += 1;
        if let Some(data) = self.data_mut(el) {
            data.stale = stale.is_some();
            data.below_waits = below_waits;
            scratch.recycle.retire(data.kind, core::mem::replace(&mut data.segment, segment));
            data.queued &= !(dirty::OWN | dirty::SUBTREE | dirty::MOVED);
            data.painted = frame as u32;
            data.extent.set(extent);
            data.ink.set(ink);
            data.set_at(offset);
        }
        // Its parent's index follows its extent and whether it is plain.
        self.index_note(el);
        if let Some(distance) = stale {
            self.win.stale.push(el, distance, self.win.scroll_travel);
        }
        (moved_rect(extent, offset), moved_rect(ink, offset))
    }

    /// Queue `el` for the next frame. Damage that depends on what the canvas
    /// shows now (its extent before a reorder, its clip region before a
    /// scroll) is added at once.
    pub(crate) fn invalidate_with(&mut self, el: El, flags: u8) {
        // Inside a rotated element, a change reaches the canvas through its
        // rotated extent: the outermost rotated ancestor recomputes its
        // whole subtree (and so that extent) too.
        if TRANSFORMED.with(core::cell::Cell::get) != 0 {
            let mut outermost = None;
            let mut at = self.parent(el);
            while let Some(ancestor) = at {
                if self.data(ancestor).is_some_and(rotates) {
                    outermost = Some(ancestor);
                }
                at = self.parent(ancestor);
            }
            if let Some(rotated) = outermost
                && self.data(rotated).is_some_and(|data| data.queued & dirty::SUBTREE == 0)
            {
                self.invalidate_with(rotated, dirty::OWN | dirty::SUBTREE | dirty::FORCE);
            }
        }
        self.paint_dirty = true;
        if flags & (dirty::REGION | dirty::FORCE) != 0 {
            self.damage_shown(el, flags);
        }
        let next = self.frame + 1;
        let Some(data) = self.data_mut(el) else { return };
        if flags & (dirty::REGION | dirty::FORCE) != 0 {
            data.moved = next as u32;
        }
        let first = data.queued == 0;
        let moved_only = flags & dirty::MOVED != 0 && (first || data.queued & dirty::MOVED != 0);
        data.queued = ((data.queued | flags) & !dirty::MOVED) | if moved_only { dirty::MOVED } else { 0 };
        if first {
            self.dirty.push(el);
        }
    }

    /// Damage what the canvas shows of `el` now: its clip region (`REGION`)
    /// or its extent (`FORCE`).
    pub(super) fn damage_shown(&mut self, el: El, flags: u8) {
        // The entire canvas and the layers will be redrawn. Only the
        // update inspector could still need the previous visible ink.
        if self.canvas_cleared && !self.flash_active() {
            return;
        }
        if !self.data(el).is_some_and(Graph::visible) {
            return;
        }
        // Nothing drawn as of the last frame (made since, as a mounting
        // row's elements are): its ink covers its subtree's footprints, so
        // every rectangle below is empty and the walk to its place is
        // skipped. Effect layers below are left to the walk (their
        // pixels are theirs).
        if self.data(el).is_some_and(|data| crate::damage::is_empty(&data.ink.get()) && crate::damage::is_empty(&data.segment.bounds) && crate::damage::is_empty(&data.segment.drawn))
            && (self.tree.first_child(el).is_none() || self.compositor.effect_roots().next().is_none())
        {
            return;
        }
        let (_, place, layer) = match self.damage_memo.take() {
            Some(mut memo) => {
                let context = self.context_memo(el, &mut memo);
                self.damage_memo = Some(memo);
                context
            }
            None => self.context_at(el),
        };
        let Some(data) = self.data(el) else { return };
        let mut shown = IRect::default();
        if flags & dirty::FORCE != 0 && layer.is_none() && self.effect_below(el) {
            // Effect layers below hold their own pixels: where one showed,
            // the compositor recomposites when it goes, so the canvas
            // repaints only what the rest of the subtree drew.
            for rect in self.shown_outside_effects(el, place) {
                self.add_layer_damage(None, rect);
            }
            self.damage_dormant_shown(el, flags);
            return;
        }
        if flags & dirty::FORCE != 0 {
            shown = place.device(data.ink_in());
        } else if clips(data) {
            shown = own_place(&entered(data, &place), data, layout_bounds(&self.tree, el), self.scale).device(data.segment.bounds);
        }
        if layer.is_none() && !damage::is_empty(&shown) && self.flash_active() && self.in_flash_scope(el) {
            self.flash_shown.push((el, shown));
        }
        self.add_layer_damage(layer, shown);
        self.damage_dormant_shown(el, flags);
    }

    /// Where `el`'s subtree shows on the canvas (layer `None`), leaving out
    /// the subtrees of effect layer roots: each element's own drawing on
    /// the way down to them, and the whole extent of any other subtree.
    pub(super) fn shown_outside_effects(&self, el: El, place: Place) -> Vec<IRect> {
        let effects: Vec<El> = self.compositor.effect_roots().collect();
        let mut out = Vec::new();
        let mut stack = vec![(el, place)];
        while let Some((el, place)) = stack.pop() {
            let Some(data) = self.data(el) else { continue };
            if !Graph::visible(data) || effects.contains(&el) {
                continue;
            }
            let above = effects.iter().any(|&e| self.chain(e).contains(&el));
            if !above || self.layer_of_container(el).is_some() {
                out.push(place.device(data.ink_in()));
                continue;
            }
            out.push(own_place(&entered(data, &place), data, layout_bounds(&self.tree, el), self.scale).device(data.segment.drawn));
            let inner = child_place(&self.tree, el, data, &place, self.scale);
            for child in self.children(el) {
                stack.push((child, inner.clone()));
            }
        }
        out.retain(|r| !damage::is_empty(r));
        out
    }

    /// `damage_shown` in the space of the dormant scroll layer `el` lies
    /// in, if any: where it shows there (its extent or clip region, as of
    /// now).
    pub(crate) fn damage_dormant_shown(&mut self, el: El, flags: u8) {
        let Some((d, dplace)) = self.dormant_context(el) else { return };
        let Some(data) = self.data(el) else { return };
        if !Graph::visible(data) {
            return;
        }
        let mut shown = IRect::default();
        if flags & dirty::FORCE != 0 {
            shown = dplace.device(data.ink_in());
        } else if flags & dirty::REGION != 0 && clips(data) {
            shown = own_place(&entered(data, &dplace), data, layout_bounds(&self.tree, el), self.scale).device(data.segment.bounds);
        }
        self.add_dormant_damage(d, shown);
    }

    /// Damage where `el`'s subtree shows, before it goes.
    pub(crate) fn damage_removed(&mut self, el: El) {
        // Update flashes: where it showed repaints, though it is gone by
        // the frame.
        if self.flash_active() && self.in_flash_scope(el) && let Some(rect) = self.flash_ink_rect(el, self.viewport_px(), true) {
            self.flash_removed.push(rect);
        } else {
            // Flashes turned on later in the frame flash it whole
            // (`record_flashes`): this went unrecorded (flashes off, or on
            // only in scopes it is not in).
            self.win.removed_unflashed = true;
        }
        self.damage_shown(el, dirty::FORCE);
        self.paint_dirty = true;
    }

    /// Forget `el`'s child index: a child's extent, the children or their
    /// order changed.
    pub(crate) fn drop_index(&self, el: El) {
        if let Some(data) = self.data(el) {
            data.set_child_index(None);
        }
    }

    /// The next frame repaints everything.
    pub(crate) fn invalidate_all(&mut self) {
        self.full_repaint = true;
        self.paint_dirty = true;
    }

    pub(crate) fn viewport_px(&self) -> IRect {
        px(0.0, 0.0, self.viewport.x, self.viewport.y, self.scale, 0)
    }

    /// Paint the next frame: only what changed since the last one.
    /// Recompute the queued elements, damaging where each changed.
    pub(super) fn recompute_dirty(&mut self, scratch: &mut Scratch) {
        let mut memo = core::mem::take(&mut scratch.contexts);
        memo.clear();
        for el in core::mem::take(&mut self.dirty) {
            let Some(flags) = self.data(el).map(|data| data.queued) else { continue };
            if flags == 0 {
                continue;
            }
            let (inherited, place, layer) = self.context_memo(el, &mut memo);
            scratch.entry = Some(el);
            // Only what a clip shows of its children moved (its scroll
            // range or offset): its segment, extent and ink stand, and its
            // region is damaged below.
            let region_only = flags == dirty::REGION && self.data(el).is_some_and(|data| data.painted != 0 && !data.stale && clips(data));
            let ink = match if region_only { self.data(el).map(Node::ink_in) } else { self.carry(el, flags, &place, layer, scratch) } {
                Some(ink) => ink,
                None => self.recompute(el, &inherited, &place, layer, flags & dirty::SUBTREE != 0, scratch),
            };
            scratch.entry = None;
            if let Some(data) = self.data_mut(el) {
                data.queued = 0;
            }
            // A full redraw discards dormant tiles and covers the entire
            // canvas. Keep the extents current for emission and hit testing.
            if scratch.full {
                self.grow_extents(el);
                continue;
            }
            if flags & (dirty::FORCE | dirty::REGION) != 0 {
                self.damage_dormant_shown(el, flags);
            }
            // The new extent or clip region, where reordered or moved.
            if flags & dirty::FORCE != 0 {
                if layer.is_none() && self.effect_below(el) {
                    // Effect layers inside hold their own pixels.
                    for rect in self.shown_outside_effects(el, place.clone()) {
                        self.add_layer_damage(None, rect);
                    }
                } else {
                    self.add_layer_damage(layer, place.device(ink));
                }
            }
            if flags & dirty::REGION != 0
                && let Some(data) = self.data(el)
                && clips(data)
            {
                let region = entered(data, &place).device(data.segment.bounds);
                self.add_layer_damage(layer, region);
            }
            self.grow_extents(el);
        }
        scratch.contexts = memo;
    }

    /// The device rectangle beyond which segments wait to be built: the
    /// canvas grown by its own size on every side.
    pub(super) fn demand(&self) -> IRect {
        let c = self.viewport_px();
        let (w, h) = (c.x1 - c.x0, c.y1 - c.y0);
        IRect { x0: c.x0 - w, y0: c.y0 - h, x1: c.x1 + w, y1: c.y1 + h }
    }

    /// Whether `el`'s segment may wait (demand-driven paint,
    /// `docs/history/FRAMEWORK.md` §12), and if so how far outside the
    /// demand it is: on the canvas or a scroll layer, unrotated, drawing
    /// nothing past its bounds (no shadow, outline, transform or sticky
    /// offset), and with its bounds, grown by a margin for glyph overhang,
    /// far outside `demand`.
    pub(super) fn cull_distance(&self, el: El, data: &Node, place: &Place, layer: Option<usize>) -> Option<i64> {
        if place.matrix.is_some() || data.effect_root {
            return None;
        }
        self.cull_distance_at(layout_bounds(&self.tree, el), el, data, &moved_by(place.clone(), offset_px(&self.tree, el)), layer)
    }

    /// `cull_distance` for an element whose `layout_bounds` are `bounds`.
    pub(super) fn cull_distance_at(&self, bounds: Option<Bounds>, el: El, data: &Node, place: &Place, layer: Option<usize>) -> Option<i64> {
        if place.matrix.is_some() || data.effect_root {
            return None;
        }
        // Geometry first, in floats: most elements are near and stop here.
        let bounds = bounds?;
        // A scroll layer retains half a view beyond its half-view
        // lookahead. Its view fits in the canvas, so demand covers that
        // whole region. Also cover tiles straddling the region's edges.
        // Convert to canvas space before measuring scroll travel. Keep
        // the integer offsets exact even far down a long document.
        let (offset, extra) = match layer {
            None => ((0, 0), 0),
            Some(i) => {
                let l = self.compositor.layers.get(i)?;
                if !l.is_scroll() || l.transform.is_some() { return None; }
                (l.offset, crate::tiles::TILE)
            }
        };
        let margin = f64::from(64 + extra);
        let d = &self.demand_rect;
        let sx = f64::from(place.shift.0) + f64::from(offset.0);
        let sy = f64::from(place.shift.1) + f64::from(offset.1);
        let x0 = f64::from(bounds.x * self.scale) + sx - margin;
        let y0 = f64::from(bounds.y * self.scale) + sy - margin;
        let x1 = f64::from(bounds.right() * self.scale) + sx + margin;
        let y1 = f64::from(bounds.bottom() * self.scale) + sy + margin;
        let gap = (f64::from(d.x0) - x1).max(x0 - f64::from(d.x1)).max(f64::from(d.y0) - y1).max(y0 - f64::from(d.y1));
        // Whole pixels clear of the demand, rounded down (finite: bounds
        // are finite and the cast saturates).
        if !(gap >= 1.0) {
            return None;
        }
        let style = &data.style;
        if data.canvas().is_some() || style.transform.is_some() || style.sticky.is_some() || !style.shadows.is_empty()
            || style.outline.iter().any(|&w| w > 0.0) || rotates(data)
            || self.compositor.layers.iter().any(|l| l.el == el)
        {
            return None;
        }
        Some(gap as i64)
    }

    /// The descendants of `el`, whose segment waits, if they may all wait
    /// with it unvisited: none drew anything as of the last frame (no old
    /// pixels to damage), and each lies within its layout rectangle and
    /// draws nothing past its own (`cull_distance_at`'s tests), under no
    /// transform, scroll offset or layer of its own. Each would wait too
    /// (it is at least as far from the demand), and `el`'s extent, its
    /// bounds grown, holds theirs; it comes near first.
    fn waits_below<'a>(&self, el: El, below: &'a mut Vec<El>) -> Option<&'a [El]> {
        let outer = self.tree.layout(el)?;
        // The validated prefix and the pending queue share one buffer.
        // Cap even a very wide first level before deciding to visit it.
        const MOST: usize = 4096;
        below.clear();
        below.extend(self.tree.children(el).take(MOST + 1));
        if below.is_empty() { return None; }
        let mut next = 0;
        while let Some(&d) = below.get(next) {
            if below.len() > MOST { return None; }
            next += 1;
            let data = self.data(d)?;
            if !damage::is_empty(&data.ink.get()) || !damage::is_empty(&data.segment.drawn) || data.effect_root || data.scroll().is_some() || rotates(data) {
                return None;
            }
            let style = &data.style;
            if data.canvas().is_some() || style.transform.is_some() || style.sticky.is_some() || !style.shadows.is_empty() || style.outline.iter().any(|&w| w > 0.0) {
                return None;
            }
            // Laid out where `el` is (none hidden: a hidden one draws
            // nothing, nor does what is under it).
            if let Some(r) = self.tree.layout(d)
                && (r.x[0] < outer.x[0] || r.x[1] > outer.x[1] || r.y[0] < outer.y[0] || r.y[1] > outer.y[1])
            {
                return None;
            }
            below.extend(self.tree.children(d).take(MOST + 1 - below.len()));
        }
        if self.compositor.layers.iter().any(|l| below.contains(&l.el)) || self.compositor.dormant.iter().any(|l| below.contains(&l.el)) {
            return None;
        }
        Some(below)
    }

    /// Build the segments of waiting elements that came near (a scroll or
    /// the canvas moved them since they were checked).
    pub(super) fn wake_stale(&mut self) {
        if self.stale.is_empty() { return; }
        // Resizes can shorten deadlines without any scroll. Retire old
        // deadlines even on a stationary frame so their storage stays bounded.
        let mut stale = core::mem::take(&mut self.stale);
        stale.compact(|el| self.data(el).is_some_and(|data| data.stale));
        self.stale = stale;
        if !self.stale.recheck_all && self.stale_epoch == self.scroll_epoch { return; }
        self.stale_epoch = self.scroll_epoch;
        let mut memo = ContextMemo::default();
        let mut keep = Vec::new();
        let travel = self.scroll_travel;
        // A scale or layer change invalidates old thresholds. Reinsert
        // surviving entries relative to the current travel.
        let due = if core::mem::take(&mut self.stale.recheck_all) { i64::MAX } else { travel };
        while let Some(el) = self.stale.due(due) {
            let Some(data) = self.data(el) else { continue };
            if !data.stale { continue; }
            let (_, place, layer) = self.context_memo(el, &mut memo);
            match self.data(el).and_then(|data| self.cull_distance(el, data, &place, layer)) {
                Some(distance) => keep.push((el, distance)),
                None => self.invalidate_with(el, dirty::OWN),
            }
        }
        for (el, distance) in keep { self.stale.push(el, distance, travel); }
    }
}

/// The device rows the rectangles of `mask` span, moved into a space
/// `shift` from the canvas.
pub(super) fn rows_of(damage: &[IRect], mask: u64, shift: (i32, i32)) -> (i32, i32) {
    let (mut y0, mut y1) = (i32::MAX, i32::MIN);
    for_each_rect(mask, |r| {
        y0 = y0.min(damage[r].y0);
        y1 = y1.max(damage[r].y1);
    });
    (y0.saturating_sub(shift.1), y1.saturating_sub(shift.1))
}

/// Reusable buffers for a frame.
/// An element `Graph::recompute` has visited and whose children it is
/// visiting.
pub(super) struct Recompute {
    pub(super) el: El,
    pub(super) segment: Segment,
    /// Its segment waits (`Graph::cull_distance`): how far outside the demand.
    pub(super) stale: Option<i64>,
    /// Its extent so far: its own, and its unclipped children's.
    pub(super) extent: IRect,
    /// Its ink so far: its drawn rectangle and what its children need.
    pub(super) ink: IRect,
    pub(super) clipping: bool,
    /// What its children inherit, and where they land.
    pub(super) inherited: Inherited,
    pub(super) place: Place,
    /// The layer its children paint in.
    pub(super) layer: Option<usize>,
    /// Its children's place in a dormant scroll layer's space, when they
    /// lie in one (`Graph::dormant`).
    pub(super) dormant: Option<(usize, Place)>,
    pub(super) children: Vec<El>,
    pub(super) next: usize,
    pub(super) subtree: bool,
    /// Its children wait unbuilt (`Node::below_waits`).
    pub(super) below_waits: bool,
    /// Its corner less its parent's (`offset_px`): what it keeps is from
    /// its corner, its children's rectangles from theirs moved by theirs.
    pub(super) offset: (i32, i32),
}

impl Recompute {
    /// A child's extent and ink: clipped children stay within the bounds,
    /// in another space when scrolled.
    pub(super) fn absorb(&mut self, (extent, ink): (IRect, IRect)) {
        self.extent = crate::extent::absorb(&self.extent, &extent, self.clipping, &self.segment.bounds);
        self.ink = crate::extent::absorb(&self.ink, &ink, self.clipping, &self.segment.bounds);
    }
}

#[derive(Default)]
pub(super) struct Scratch {
    /// A full repaint: no diffs.
    pub(super) full: bool,
    /// The queued element being recomputed: its own visit may reuse its
    /// segment (`moved_segment`), not its descendants'.
    pub(super) entry: Option<El>,
    /// What each ancestor passes down this frame (`Graph::context_memo`).
    pub(super) contexts: ContextMemo,
    pub(super) walk: Vec<Recompute>,
    pub(super) below: Vec<El>,
    pub(super) lists: Vec<Vec<El>>,
    pub(super) damage: super::segment::DamageScratch,
    pub(super) recycle: super::compute::SegmentRecycle,
    pub(super) pieces: Vec<IRect>,
    /// Update flashes are on somewhere: visits note what repainted.
    pub(super) flash: bool,
}

/// The rectangles of `mask` that `rect` meets.
pub(super) fn meeting(damage: &[IRect], mask: u64, rect: &IRect) -> u64 {
    let mut out = 0;
    for (r, d) in damage.iter().enumerate().take(64) {
        if mask & (1 << r) != 0 && damage::intersects(d, rect) {
            out |= 1 << r;
        }
    }
    out
}

pub(super) fn for_each_rect(mask: u64, mut f: impl FnMut(usize)) {
    let mut rest = mask;
    while rest != 0 {
        let r = rest.trailing_zeros() as usize;
        f(r);
        rest &= rest - 1;
    }
}
