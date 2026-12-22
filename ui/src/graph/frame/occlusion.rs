//! Occlusion and paint order: damage that an unchanged opaque fill painted
//! later covers is dropped or trimmed (`OccludeWalk`, `plan::occlude`,
//! verified); what lies behind a scroll container's children
//! (`BackdropWalk`); which effect-layer candidates something later meets
//! (`OrderWalk`); and the shapes widening must not cut (`CollectWalk`).
//!
//! Invariants:
//! - Only covers of elements neither recomputed nor moved this frame
//!   count: the canvas shows them in both frames.

use super::*;

impl Graph<'_> {
    /// Drop or trim candidates that an unchanged opaque fill, painted after
    /// them, covers: the canvas shows that fill there in both frames. The
    /// walk collects, in paint order, the covers (opaque units of elements
    /// neither recomputed nor moved this frame) and where each candidate's
    /// element comes; `plan::occlude` (verified) trims.
    pub(super) fn occlude_in(&mut self, mut candidates: Vec<Candidate>, scope: &WalkScope, canvas: IRect) -> Vec<Candidate> {
        if candidates.is_empty() {
            return candidates;
        }
        let mut rects: Vec<IRect> = candidates.iter().map(|candidate| candidate.rect).collect();
        let mut armed = vec![usize::MAX; rects.len()];
        let mut covers = Vec::new();
        let mut visit = OccludeWalk {
            tree: &self.tree,
            scale: self.scale,
            frame: self.frame,
            rects: &rects,
            owners: candidates.iter().map(|candidate| candidate.el).collect(),
            armed: &mut armed,
            covers: &mut covers,
            places: vec![scope.first_place(canvas)],
            moved: vec![false],
            scope,
        };
        if let Some(start) = self.tree.view(scope.start) {
            crate::walk::walk::<crate::memory::Heap, _>(&mut visit, start);
        }
        crate::plan::occlude::<crate::memory::Heap>(&mut rects, &armed, &covers);
        for (candidate, rect) in candidates.iter_mut().zip(rects) {
            candidate.rect = rect;
        }
        candidates.retain(|candidate| !damage::is_empty(&candidate.rect));
        candidates
    }
}

/// Finding what the flat frame shows behind a scroll container's children
/// inside its scrollport (`port`), in paint order: the color of the last
/// opaque unit covering all of it, if every unit meeting it since is one;
/// and whether anything painted after its children meets it (`clean`
/// otherwise). The children themselves are cut from the scope.
pub(crate) struct BackdropWalk<'a> {
    pub(super) tree: &'a Elements,
    pub(super) scale: f32,
    pub(super) port: [IRect; 1],
    pub(super) target: El,
    pub(super) color: Option<u32>,
    pub(super) clean: bool,
    pub(super) reached: bool,
    pub(super) places: Vec<Place>,
    pub(super) scope: &'a WalkScope,
    /// The outermost elements painted after the children that reach into
    /// the port (their subtrees are not entered).
    pub(super) late: Vec<El>,
    /// Outermost subtrees entered after the target. A layer can keep the
    /// paint order within one of these groups when an individual late
    /// element's ink overlaps a later sibling.
    late_groups: Vec<El>,
    late_group: Option<El>,
}

impl<'a> BackdropWalk<'a> {
    pub(crate) fn new(tree: &'a Elements, scale: f32, port: IRect, target: El, start: u32, scope: &'a WalkScope, canvas: IRect) -> Self {
        Self { tree, scale, port: [port], target, color: Some(start), clean: true, reached: false, places: vec![scope.first_place(canvas)], scope, late: Vec::new(), late_groups: Vec::new(), late_group: None }
    }

    /// The color, and whether nothing after the children meets the port.
    pub(crate) fn result(&self) -> (Option<u32>, bool) {
        (self.color, self.clean && self.reached)
    }

    /// Whether the children were reached, the elements that paint above
    /// them, and the larger subtrees that can contain that paint.
    pub(crate) fn late(&self) -> (bool, &[El], &[El]) {
        (self.reached, &self.late, &self.late_groups)
    }
}

impl<'a> crate::walk::Walk for BackdropWalk<'a> {
    type Id = ElView<'a>;

    fn hits(&self, el: ElView<'a>) -> bool {
        !self.scope.hides(el.id()) && (self.scope.opens(el.id()) || hits_in(&self.places, &self.port, el))
    }

    fn enter(&mut self, el: ElView<'a>) {
        if self.reached && self.late_group.is_none() {
            self.late_group = Some(el.id());
        }
        if self.scope.opens(el.id()) {
            self.places.push(self.places.last().cloned().unwrap_or_else(|| Place::root(IRect::default())));
            return;
        }
        let (Some(place), Some(data)) = (self.places.last().cloned(), el.context()) else {
            self.places.push(Place::root(IRect::default()));
            return;
        };
        let (bounds, offset) = view_placed(el, place.origin);
        // Layer choice can precede segment recomputation. Test the fill
        // against the scrollport at the same layout position used for
        // its child clip, even when the cached offset is a frame behind.
        let own = own_place(&moved_by(place.clone(), offset), data, bounds, self.scale);
        let port = self.port[0];
        let segment = &data.segment;
        for (i, footprint) in segment.footprints.iter().enumerate() {
            if !damage::intersects(&own.device(*footprint), &port) {
                continue;
            }
            if self.reached {
                self.clean = false;
                if !self.late.contains(&el.id()) {
                    self.late.push(el.id());
                }
                if let Some(group) = self.late_group
                    && group != el.id() && !self.late_groups.contains(&group)
                {
                    self.late_groups.push(group);
                }
            } else {
                let (opaque, color) = segment.opaque[i];
                let cover = own.device_opaque(opaque);
                self.color = (!damage::is_empty(&cover) && damage::includes_rect(&cover, &port)).then_some(color);
            }
        }
        if el.id() == self.target {
            self.reached = true;
        }
        self.places.push(child_place_within(bounds, offset, data, &place, self.scale));
    }

    fn kids_of(&mut self, el: ElView<'a>) -> Vec<ElView<'a>> {
        if self.scope.cuts(el.id()) || self.late.contains(&el.id()) { return Vec::new(); }
        kids_in(self.tree, &self.places, &self.port, el)
    }

    fn leave(&mut self, el: ElView<'a>) {
        if self.late_group == Some(el.id()) {
            self.late_group = None;
        }
        self.places.pop();
    }
}

/// Ordering effect layer candidates (elements to composite with their
/// opacity) in paint order, and finding which of them something painted
/// later meets (those must paint flat). Candidates are not entered.
pub(crate) struct OrderWalk<'a> {
    pub(super) tree: &'a Elements,
    pub(super) scale: f32,
    pub(super) places: Vec<Place>,
    pub(super) candidates: &'a [(El, IRect)],
    pub(super) rects: Vec<IRect>,
    /// Each candidate's place in paint order, once reached.
    pub reached: Vec<Option<usize>>,
    /// Whether nothing painted after it meets it.
    pub clean: Vec<bool>,
    pub(super) next: usize,
    /// The candidates' ancestors, always entered: a subtree mounted this
    /// frame has no extent yet to find its candidates by.
    pub(super) above: Vec<El>,
}

impl<'a> OrderWalk<'a> {
    pub(crate) fn new(tree: &'a Elements, scale: f32, canvas: IRect, candidates: &'a [(El, IRect)]) -> Self {
        let rects = candidates.iter().map(|c| c.1).collect();
        let mut above = Vec::new();
        for &(el, _) in candidates {
            let mut at = tree.parent(el);
            while let Some(p) = at {
                if !above.contains(&p) {
                    above.push(p);
                }
                at = tree.parent(p);
            }
        }
        Self { tree, scale, places: vec![Place::root(canvas)], candidates, rects, reached: vec![None; candidates.len()], clean: vec![true; candidates.len()], next: 0, above }
    }

    pub(super) fn candidate(&self, el: El) -> Option<usize> {
        self.candidates.iter().position(|c| c.0 == el)
    }
}

impl<'a> crate::walk::Walk for OrderWalk<'a> {
    type Id = ElView<'a>;

    fn hits(&self, el: ElView<'a>) -> bool {
        self.candidate(el.id()).is_some() || self.above.contains(&el.id()) || hits_in(&self.places, &self.rects, el)
    }

    fn enter(&mut self, el: ElView<'a>) {
        let (Some(place), Some(data)) = (self.places.last().cloned(), el.context()) else {
            self.places.push(Place::root(IRect::default()));
            return;
        };
        if let Some(i) = self.candidate(el.id()) {
            self.reached[i] = Some(self.next);
            self.next += 1;
            self.places.push(place);
            return;
        }
        let (bounds, offset) = view_placed(el, place.origin);
        let own = own_place(&entered(data, &place), data, bounds, self.scale);
        for footprint in &data.segment.footprints {
            let at = own.device(*footprint);
            for (j, (_, rect)) in self.candidates.iter().enumerate() {
                if self.reached[j].is_some() && damage::intersects(&at, rect) {
                    self.clean[j] = false;
                }
            }
        }
        self.places.push(child_place_within(bounds, offset, data, &place, self.scale));
    }

    fn kids_of(&mut self, el: ElView<'a>) -> Vec<ElView<'a>> {
        if self.candidate(el.id()).is_some() { return Vec::new(); }
        if self.above.contains(&el.id())
            && let Some(data) = el.context()
        {
            let mut order = Vec::new();
            Graph::paint_order(self.tree, el.id(), data, &mut order);
            return order.into_iter().filter_map(|c| self.tree.view(c)).collect();
        }
        kids_in(self.tree, &self.places, &self.rects, el)
    }

    fn leave(&mut self, _: ElView<'a>) {
        self.places.pop();
    }
}

/// Finding covers for occlusion: in paint order (`crate::walk`), where each
/// candidate's element comes (arming it) and the opaque units of elements
/// neither recomputed nor moved this frame.
pub(super) struct OccludeWalk<'a> {
    pub(super) tree: &'a Elements,
    pub(super) scale: f32,
    pub(super) frame: u64,
    pub(super) rects: &'a [IRect],
    pub(super) owners: Vec<El>,
    pub(super) armed: &'a mut [usize],
    pub(super) covers: &'a mut Vec<crate::plan::Cover>,
    pub(super) places: Vec<Place>,
    pub(super) moved: Vec<bool>,
    pub(super) scope: &'a WalkScope,
}

impl<'a> crate::walk::Walk for OccludeWalk<'a> {
    type Id = ElView<'a>;

    fn hits(&self, el: ElView<'a>) -> bool {
        !self.scope.hides(el.id()) && (self.scope.opens(el.id()) || hits_in(&self.places, self.rects, el))
    }

    fn enter(&mut self, el: ElView<'a>) {
        if self.scope.opens(el.id()) {
            let moved = el.context().is_none_or(|data| data.moved == self.frame as u32);
            self.places.push(self.places.last().cloned().unwrap_or_else(|| Place::root(IRect::default())));
            self.moved.push(moved);
            return;
        }
        let (Some(place), Some(data)) = (self.places.last().cloned(), el.context()) else {
            self.places.push(Place::root(IRect::default()));
            self.moved.push(true);
            return;
        };
        let (bounds, offset) = view_placed(el, place.origin);
        let moved = self.moved.last().copied().unwrap_or(true) || data.moved == self.frame as u32;
        if data.painted == self.frame as u32 {
            let id = el.id();
            for (owner, armed) in self.owners.iter().zip(self.armed.iter_mut()) {
                if *owner == id && *armed == usize::MAX {
                    *armed = self.covers.len();
                }
            }
        } else if !moved {
            let own = own_place(&entered(data, &place), data, bounds, self.scale);
            for (i, &(opaque, _)) in data.segment.opaque.iter().enumerate() {
                let cover = own.device_opaque(opaque);
                if !damage::is_empty(&cover) && self.rects.iter().any(|rect| damage::intersects(rect, &cover)) {
                    self.covers.push(crate::plan::Cover { footprint: own.device(data.segment.footprints[i]), opaque: cover });
                }
            }
        }
        self.places.push(child_place_within(bounds, offset, data, &place, self.scale));
        self.moved.push(moved);
    }

    fn kids_of(&mut self, el: ElView<'a>) -> Vec<ElView<'a>> {
        if self.scope.cuts(el.id()) { return Vec::new(); }
        kids_in(self.tree, &self.places, self.rects, el)
    }

    fn leave(&mut self, _: ElView<'a>) {
        self.places.pop();
        self.moved.pop();
    }
}

/// Collecting, for widening, every shape a damage rectangle meets
/// (`crate::walk`): units where they are flat, if anywhere, and clips.
/// Clears `sane` if a shape's coordinates could overflow.
pub(super) struct CollectWalk<'a> {
    pub(super) tree: &'a Elements,
    pub(super) text: &'a mut TextSystem,
    pub(super) scale: f32,
    pub(super) canvas: IRect,
    pub(super) rects: &'a [IRect],
    pub(super) shapes: Vec<crate::plan::Shape>,
    pub(super) sane: bool,
    pub(super) places: Vec<Place>,
    pub(super) scope: &'a WalkScope,
}

impl CollectWalk<'_> {
    pub(super) fn push(&mut self, shape: IRect, flat: [IRect; 2]) {
        if damage::is_empty(&shape) || meeting(self.rects, all_of(self.rects), &shape) == 0 {
            return;
        }
        let bounded = crate::plan::bounded_rect(&shape);
        self.sane &= bounded;
        if bounded && self.settled(&shape) {
            return;
        }
        self.shapes.push(crate::plan::Shape { shape, flat0: flat[0], flat1: flat[1] });
    }

    /// Whether every rectangle already cuts `shape`, and any shape inside
    /// it, as `plan::safe` asks: apart from it, or holding it with the
    /// pixel around it. Such a shape cannot grow these rectangles; if they
    /// grow for another, `widened` collects again against the new ones.
    pub(super) fn settled(&self, shape: &IRect) -> bool {
        let room = crate::plan::spare(shape, &self.canvas);
        self.rects.iter().all(|r| !damage::intersects(r, shape) || damage::includes_rect(r, &room))
    }
}

impl<'a> crate::walk::Walk for CollectWalk<'a> {
    type Id = ElView<'a>;

    fn hits(&self, el: ElView<'a>) -> bool {
        if self.scope.hides(el.id()) { return false; }
        if self.scope.opens(el.id()) { return true; }
        let (Some(place), Some(data)) = (self.places.last(), el.context()) else { return false };
        if !Graph::visible(data) { return false; }
        let extent = place.device(data.extent_in());
        if meeting(self.rects, all_of(self.rects), &extent) == 0 { return false; }
        // Its whole subtree settled (inside each rectangle it meets, with a
        // pixel to spare): no shape in it can widen them.
        !(crate::plan::bounded_rect(&extent) && self.settled(&extent))
    }

    fn enter(&mut self, el: ElView<'a>) {
        if self.scope.opens(el.id()) {
            self.places.push(self.places.last().cloned().unwrap_or_else(|| Place::root(IRect::default())));
            return;
        }
        let (Some(place), Some(data)) = (self.places.last().cloned(), el.context()) else {
            self.places.push(Place::root(IRect::default()));
            return;
        };
        let segment = &data.segment;
        let all = all_of(self.rects);
        let parent = place;
        let (bounds, offset) = view_placed(el, parent.origin);
        let place = own_place(&entered(data, &parent), data, bounds, self.scale);
        // Under a rotation nothing is pixel-aligned: no flat parts.
        let rotated = place.matrix.is_some();
        if meeting(self.rects, all, &place.device(segment.drawn)) != 0 {
            for (i, op) in segment.ops.iter().enumerate() {
                let shape = place.device(segment.footprints[i]);
                if meeting(self.rects, all, &shape) == 0 {
                    continue;
                }
                match *op {
                    PaintOp::Glyphs { start, end, .. } => {
                        // The run's footprint holds each glyph's: settled
                        // whole, no glyph of it needs measuring.
                        if crate::plan::bounded_rect(&shape) && self.settled(&shape) {
                            continue;
                        }
                        for g in start..end {
                            let glyph = place.device(segment.unit_footprint(Unit { op: i as u32, glyph: g }, self.text, self.scale));
                            self.push(glyph, [IRect::default(); 2]);
                        }
                    }
                    _ => self.push(shape, if rotated { [IRect::default(); 2] } else { segment.flat[i].map(|flat| place.device(flat)) }),
                }
            }
        }
        if let Some((bounds, radius)) = segment.clip
            && el.first_child().is_some()
        {
            if rotated {
                let shape = damage::intersection(&place.device(segment.bounds), &self.canvas);
                self.push(shape, [IRect::default(); 2]);
            } else {
                let shape = damage::intersection(&shifted(segment.bounds, place.shift), &self.canvas);
                let cross = rounded_cross(bounds.x, bounds.y, bounds.right(), bounds.bottom(), max4(&radius), self.scale);
                self.push(shape, cross.map(|flat| shifted(flat, place.shift)));
            }
        }
        self.places.push(child_place_within(bounds, offset, data, &parent, self.scale));
    }

    fn kids_of(&mut self, el: ElView<'a>) -> Vec<ElView<'a>> {
        if self.scope.cuts(el.id()) { return Vec::new(); }
        kids_in(self.tree, &self.places, self.rects, el)
    }

    fn leave(&mut self, _: ElView<'a>) {
        self.places.pop();
    }
}
