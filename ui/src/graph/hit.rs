//! Hit testing: the deepest element that takes the pointer at a device pixel.
//!
//! Invariants:
//! - Children are searched in paint order (`paint_order`) and the last one
//!   hit wins, as `crate::hit` (verified) specifies.
//! - An element is hit where it shows: through its rotation, within its
//!   rounded corners and clip, on the shape paint draws
//!   (`frame::shown_shape_in`).
//! - Extents prune the search only while they are current.

use super::*;

/// A hit test of one device pixel over the element tree (`crate::hit`):
/// each element's bounds and extent in its content space, `places` holding
/// the shift of the element being searched (scroll containers move their
/// children by their rounded scroll shift, as painting does).
pub(super) struct HitSearch<'a, 'w> {
    pub(super) graph: &'a Graph<'w>,
    pub(super) x: i32,
    pub(super) y: i32,
    /// The shift and the rotations around the element being searched. Under
    /// a rotation the shift is where it began, and later scroll offsets are
    /// in the map (as `frame::Place` keeps them).
    pub(super) places: Vec<((i32, i32), Option<frame::Mat>)>,
    /// The corner of each place's frame (`frame::origin_px` of the element
    /// entered), beside `places`.
    pub(super) origins: Vec<(i32, i32)>,
    pub(super) lists: Vec<Vec<El>>,
}

impl HitSearch<'_, '_> {
    /// Whether `r`, in content space at `place`, holds the pixel: under a
    /// rotation, the pixel's center mapped back into content space.
    pub(super) fn holds_at(&self, r: &IRect, ((dx, dy), matrix): ((i32, i32), Option<frame::Mat>)) -> bool {
        match matrix {
            None => crate::space::holds(r, dx, dy, self.x, self.y),
            Some(m) => {
                let (x, y) = m.inverse().apply((self.x - dx) as f32 + 0.5, (self.y - dy) as f32 + 0.5);
                (r.x0 as f32) <= x && x < r.x1 as f32 && (r.y0 as f32) <= y && y < r.y1 as f32
            }
        }
    }

    /// The pixel's center in content space at `place` (mapped back through
    /// the rotations, as `holds_at` maps it).
    pub(super) fn center_at(&self, ((dx, dy), matrix): ((i32, i32), Option<frame::Mat>)) -> (f32, f32) {
        let (x, y) = ((self.x - dx) as f32 + 0.5, (self.y - dy) as f32 + 0.5);
        match matrix {
            None => (x, y),
            Some(m) => m.inverse().apply(x, y),
        }
    }

    /// The corner of the frame the element being searched is in.
    pub(super) fn origin(&self) -> (i32, i32) {
        self.origins.last().copied().unwrap_or((0, 0))
    }

    pub(super) fn place(&self) -> ((i32, i32), Option<frame::Mat>) {
        self.places.last().copied().unwrap_or(((0, 0), None))
    }

    /// The place of `el` itself: its own rotation added.
    pub(super) fn own(&self, el: El) -> ((i32, i32), Option<frame::Mat>) {
        let (shift, matrix) = self.place();
        match frame::rotation_at(&self.graph.tree, el, self.graph.scale) {
            Some(r) => (shift, Some(matrix.map_or(r, |m| m.then(r)))),
            None => (shift, matrix),
        }
    }
}

impl crate::hit::Hit for HitSearch<'_, '_> {
    type Id = El;

    fn shows_at(&self, el: El) -> bool {
        self.graph.data(el).is_some_and(Graph::exposed)
    }

    fn clips_at(&self, el: El) -> bool {
        self.graph.data(el).is_some_and(frame::clips)
    }

    /// Through its own rotation: a rotated element is hit where it shows.
    /// Its rounded corners count: the pixel's center must be within them,
    /// on the shape its quad and its clip are painted with
    /// (`frame::shown_shape_in`, through `paint::corner_radii`). A clipping
    /// element's children are searched only where it holds the pixel, so a
    /// rounded clip cuts what is hit as it cuts what is seen.
    fn inside_at(&self, el: El) -> bool {
        let place = self.own(el);
        let s = self.graph.scale;
        // Its hit slop: whole device pixels, as its extent grows by
        // (`frame::hit_slop_px`), so the extent still bounds its hits.
        let Some(data) = self.graph.data(el) else { return false };
        let slop = frame::hit_slop_px(data, s);
        if !frame::device_bounds_in(&self.graph.tree, el, data, s, self.origin()).is_some_and(|bounds| self.holds_at(&frame::grown(&bounds, slop), place)) {
            return false;
        }
        let Some((shape, radii)) = frame::shown_shape_in(&self.graph.tree, el, self.origin()) else { return true };
        if radii.iter().all(|r| *r <= 0.0) {
            return true;
        }
        let (x, y) = self.center_at(place);
        let k = slop as f32;
        let corners = self.graph.tree.context(el).map_or(2.0, |data| data.style.corners);
        crate::paint::within_shape([shape.x * s - k, shape.y * s - k, shape.width * s + 2.0 * k, shape.height * s + 2.0 * k], radii.map(|r| if r > 0.0 { r * s + k } else { 0.0 }), corners, x, y)
    }

    /// Its extent is in its parent's content space (a rotated element's
    /// holds its subtree rotated).
    fn in_extent_at(&self, el: El) -> bool {
        self.graph.data(el).is_some_and(|data| self.holds_at(&data.extent_in(), self.place()))
    }

    fn takes_at(&self, el: El) -> bool {
        self.graph.data(el).is_some_and(|data| data.style.pointer_events && data.kind != NodeKind::Anchor) && self.graph.shown(el)
    }

    fn enter(&mut self, el: El) -> Vec<El> {
        let mut kids = self.lists.pop().unwrap_or_default();
        let (shift, matrix) = self.own(el);
        let Some(data) = self.graph.data(el) else {
            kids.clear();
            self.places.push((shift, matrix));
            self.origins.push(self.origin());
            return kids;
        };
        let (sx, sy) = frame::scroll_shift(data, self.graph.scale);
        // Its children's frame: its corner (`frame::offset_px`).
        let frame = self.origin();
        let (ox, oy) = frame::offset_in(&self.graph.tree, el, frame);
        self.origins.push((frame.0 + ox, frame.1 + oy));
        match matrix {
            Some(m) => self.places.push((shift, Some(m.then(frame::Mat::translation((ox - sx) as f32, (oy - sy) as f32))))),
            None => {
                let (x, y) = crate::space::scrolled(shift.0, shift.1, sx, sy);
                self.places.push(((x.saturating_add(ox), y.saturating_add(oy)), None));
            }
        }
        Graph::paint_order(&self.graph.tree, el, data, &mut kids);
        kids
    }

    fn recycle(&mut self, kids: Vec<El>) {
        self.lists.push(kids);
    }

    fn leave(&mut self, _: El) {
        self.places.pop();
        self.origins.pop();
    }
}

impl Graph<'_> {
    /// `el`'s children in paint order: by z-index when any child has one.
    pub(crate) fn paint_order(tree: &Elements, el: El, data: &Node, out: &mut Vec<El>) {
        out.clear();
        out.extend(tree.children(el));
        if data.z_children > 0 {
            // By z, ties in tree order (`zorder::z_order`, verified).
            let z: Vec<i32> = out.iter().map(|child| tree.context(*child).map_or(0, |data| paint_z(&data.style))).collect();
            let children = core::mem::take(out);
            for index in crate::zorder::z_order::<crate::memory::Heap>(&z) {
                out.push(children[index]);
            }
        }
    }

    /// The deepest element under `(x, y)` that takes pointer events: the
    /// last, in paint order, whose bounds hold the device pixel there
    /// (`crate::hit`, verified; pruned by extents while they are current,
    /// which `hit::pruning_is_exact` shows finds the same element).
    pub(crate) fn hit(&self, x: f32, y: f32) -> Option<El> {
        // A focus or hover change can add or remove the last transform
        // between press and release, without changing layout. Until paint
        // rebuilds the extents, they are in the previous coordinate space.
        let prune = self.extents_epoch == self.geometry_epoch && self.framed == frame::framed();
        self.hit_with(x, y, prune)
    }

    pub(super) fn hit_with(&self, x: f32, y: f32, prune: bool) -> Option<El> {
        let pixel = |v: f32| crate::space::clamp(crate::math::floor(v * self.scale) as i64);
        frame::set_frame_scale(self.scale);
        let mut search = HitSearch { graph: self, x: pixel(x), y: pixel(y), places: vec![((0, 0), None)], origins: vec![(0, 0)], lists: Vec::new() };
        crate::hit::hit::<crate::memory::Heap, _>(&mut search, self.body, prune)
    }
}
