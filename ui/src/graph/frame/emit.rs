//! Emitting a frame's passes: damage widened until it cuts no
//! antialiased edge, then each rectangle replayed in paint order
//! (`EmitWalk`); extents and inks grown; the full scene.
//!
//! Invariants:
//! - Widened rectangles cut no shape through an antialiased edge; if
//!   widening does not settle, the frame repaints everything, unclipped.
//! - A pass replays, in paint order, every operation meeting its
//!   rectangle, from the last one that paints all of it opaquely.
//! - The extents of an element's ancestors, up to the first that clips,
//!   cover its extent (`extent::grow`, verified), so a walk may skip a
//!   subtree whose extent misses a rectangle.

use super::*;

impl Graph<'_> {
    /// The passes for `damage` over the scope's elements: each rectangle's
    /// operations in paint order (`EmitWalk`).
    pub(crate) fn emit_in(&self, damage: &[IRect], scope: &WalkScope, canvas: IRect) -> Vec<Scene> {
        let mut passes = vec![Scene::default(); damage.len()];
        if !damage.is_empty() {
            let mut visit = EmitWalk {
                tree: &self.tree,
                scale: self.scale,
                damage,
                passes: &mut passes,
                open: Vec::new(),
                places: vec![scope.first_place(canvas)],
                clipped: Vec::new(),
                shifts: vec![None; damage.len()],
                layered: Vec::new(),
                transformed: Vec::new(),
                scope,
            };
            if let Some(start) = self.tree.view(scope.start) {
                crate::walk::walk::<crate::memory::Heap, _>(&mut visit, start);
            }
        }
        passes
    }

    /// Grow the extents of `el`'s ancestors to cover its new extent, up to
    /// the first that clips (its children stay within its bounds)
    /// (`extent::grow`, verified: with `recompute_step`, every element not
    /// still waiting keeps its extent fact).
    pub(super) fn grow_extents(&mut self, el: El) {
        crate::extent::grow(&mut GrowTree { graph: self, ink: false }, el);
        crate::extent::grow(&mut GrowTree { graph: self, ink: true }, el);
    }

    /// Grow the damage rectangles until none cuts through a shape's
    /// antialiased edge: Chromium rasterizes a path its clip cuts slightly
    /// differently from the same path unclipped, so a pass's rectangle must
    /// hold every unit it touches with a pixel to spare, or meet it only
    /// inside its opaque interior; and likewise for the clips around them.
    /// Merging grown rectangles can cut again, so this repeats; if it does
    /// not settle, the frame repaints everything, unclipped.
    pub(super) fn widen_damage(&mut self, canvas: IRect, scope: &WalkScope) {
        let rects = core::mem::take(&mut self.damage);
        self.damage = self.widened(rects, canvas, scope);
    }

    /// `rects` grown until none cuts through a shape's antialiased edge
    /// (`widen_damage`), within `canvas`, over the scope's elements; all of
    /// `canvas` when that does not settle.
    pub(crate) fn widened(&mut self, mut rects: Vec<IRect>, canvas: IRect, scope: &WalkScope) -> Vec<IRect> {
        if rects.is_empty() || rects.as_slice() == [canvas] { return rects; }
        for _ in 0..8 {
            let mut visit = CollectWalk {
                tree: &self.tree,
                text: &mut self.win.text,
                scale: self.win.scale,
                canvas,
                rects: &rects,
                shapes: Vec::new(),
                sane: crate::plan::bounded_rect(&canvas),
                places: vec![scope.first_place(canvas)],
                scope,
            };
            if let Some(start) = self.tree.view(scope.start) {
                crate::walk::walk::<crate::memory::Heap, _>(&mut visit, start);
            }
            let (shapes, sane) = (visit.shapes, visit.sane);
            if !sane {
                break;
            }
            let widened = if shapes.is_empty() { rects.clone() }
                else { crate::plan::widen::<crate::memory::Heap>(rects.clone(), &shapes, canvas) };
            // Widened rectangles can come to cover others; a pass over a
            // covered one would draw its pixels twice.
            let mut normal = Vec::with_capacity(widened.len());
            for rect in widened {
                damage::add_damage::<crate::memory::Heap>(&mut normal, rect);
            }
            if normal == rects {
                // Settled on the shapes these very rectangles meet.
                return rects;
            }
            rects = normal;
        }
        vec![canvas]
    }
}

impl Graph<'_> {
    /// The full scene, freshly painted: every element in paint order.
    pub(crate) fn paint(&mut self) -> Scene {
        self.flush_texts();
        // Flat: effect roots paint with their opacity and translation, as
        // without compositing.
        let roots = self.flatten_effects();
        let mut scene = Scene::default();
        let body = self.body;
        let place = Place::root(self.viewport_px());
        self.scene_node(body, &Inherited::root(), &place, &mut scene);
        self.restore_effects(roots);
        scene
    }

    /// `el`'s subtree alone, painted as the full scene paints it but from
    /// the window's corner: what a test compares to see that a change
    /// reached one part of the window.
    pub(crate) fn paint_subtree(&mut self, el: El) -> Scene {
        self.flush_texts();
        let roots = self.flatten_effects();
        let mut scene = Scene::default();
        let place = Place::root(self.viewport_px());
        self.scene_node(el, &Inherited::root(), &place, &mut scene);
        self.restore_effects(roots);
        scene
    }

    /// Clear the effect-root marks for a flat paint; `restore_effects` puts
    /// them back.
    pub(crate) fn flatten_effects(&mut self) -> Vec<El> {
        let roots: Vec<El> = self.compositor.effect_roots().collect();
        for &el in &roots {
            if let Some(data) = self.data_mut(el) {
                data.effect_root = false;
            }
        }
        roots
    }

    pub(crate) fn restore_effects(&mut self, roots: Vec<El>) {
        for el in roots {
            if let Some(data) = self.data_mut(el) {
                data.effect_root = true;
            }
        }
    }

    /// The full scene under `el`, in paint order: each element's
    /// operations, then its children's inside its clip. An explicit
    /// worklist.
    pub(super) fn scene_node(&mut self, el: El, inherited: &Inherited, place: &Place, scene: &mut Scene) {
        struct Open {
            children: Vec<El>,
            next: usize,
            clip: bool,
            /// Its subtree is a layer (group opacity), closed after the clip.
            layer: bool,
            /// It rotates: a transform opened first, closed last.
            transform: bool,
            inherited: Inherited,
            place: Place,
        }
        let mut stack: Vec<Open> = Vec::new();
        let mut shift: Option<(i32, i32)> = None;
        let mut visit = |graph: &mut Graph, el: El, inherited: &Inherited, place: &Place, scene: &mut Scene| -> Option<Open> {
            let data = graph.tree.context(el)?;
            if !Graph::visible(data) {
                return None;
            }
            let segment = compute_segment(&graph.tree, &mut graph.win.text, el, data, inherited, graph.win.scale);
            let mut children = Vec::new();
            Graph::paint_order(&graph.tree, el, data, &mut children);
            // Its segment is from its corner.
            let mine = moved_by(place.clone(), offset_px(&graph.tree, el));
            let own = own_place(&mine, data, layout_bounds(&graph.tree, el), graph.scale);
            let transform = own.clips.len() > place.clips.len();
            if transform && let Some(push) = own.clips.last() {
                scene.ops.push(push.clone());
            }
            let layer = layers(data) && !children.is_empty();
            if layer {
                scene.ops.push(PaintOp::PushLayer { opacity: data.style.opacity });
            }
            if !segment.ops.is_empty() && shift != Some(mine.shift) {
                scene.ops.push(PaintOp::Shift { x: mine.shift.0, y: mine.shift.1 });
                shift = Some(mine.shift);
            }
            let at = segment.landing(graph.scale);
            for index in 0..segment.ops.len() {
                append_op(scene, &segment, index, at, mine.offset(graph.scale));
            }
            let next_inherited = inherited.child(data);
            let next = child_place(&graph.tree, el, data, place, graph.scale);
            if children.is_empty() {
                if transform {
                    scene.ops.push(PaintOp::PopClip);
                }
                return None;
            }
            let clip = next.clips.len() > own.clips.len();
            if clip {
                scene.ops.extend(next.clips[own.clips.len()..].iter().cloned());
                shift = None;
            }
            Some(Open { children, next: 0, clip, layer, transform, inherited: next_inherited, place: next })
        };
        if let Some(open) = visit(self, el, inherited, place, scene) {
            stack.push(open);
        }
        while let Some(top) = stack.last_mut() {
            if let Some(&child) = top.children.get(top.next) {
                top.next += 1;
                let (inherited, place) = (top.inherited.clone(), top.place.clone());
                if let Some(open) = visit(self, child, &inherited, &place, scene) {
                    stack.push(open);
                }
                continue;
            }
            if let Some(done) = stack.pop() {
                if done.clip {
                    scene.ops.push(PaintOp::PopClip);
                }
                if done.layer {
                    scene.ops.push(PaintOp::PopClip);
                }
                if done.transform {
                    scene.ops.push(PaintOp::PopClip);
                }
            }
        }
    }
}

/// The element tree for `extent::grow`, growing extents or inks.
pub(super) struct GrowTree<'a, 'w> {
    pub(super) graph: &'a Graph<'w>,
    pub(super) ink: bool,
}

impl GrowTree<'_, '_> {
    /// In its own frame.
    pub(super) fn rect_of(&self, data: &Node) -> IRect {
        if self.ink { data.ink.get() } else { data.extent.get() }
    }

    /// In its parent's frame.
    pub(super) fn rect_in(&self, data: &Node) -> IRect {
        if self.ink { data.ink_in() } else { data.extent_in() }
    }
}

impl crate::extent::Grow for GrowTree<'_, '_> {
    type Id = El;

    fn parent_of(&self, n: El) -> Option<El> {
        self.graph.parent(n)
    }

    fn need_of(&self, c: El, p: El) -> Option<IRect> {
        let parent = self.graph.data(p)?;
        let child = self.graph.data(c)?;
        // A rotated element's rectangles are its subtree's, rotated: they
        // are recomputed whole (`recompute`), not grown into.
        if !Graph::visible(child) || rotates(parent) {
            return None;
        }
        let rect = self.rect_in(child);
        if clips(parent) {
            // The child may lie in a scrolled space: the parent holds its
            // bounds once the child draws (an extent holds them already).
            if damage::is_empty(&rect) { None } else { Some(parent.segment.bounds) }
        } else {
            Some(rect)
        }
    }

    fn ext_of(&self, n: El) -> IRect {
        self.graph.data(n).map_or(IRect::default(), |data| self.rect_of(data))
    }

    fn set_ext(&mut self, n: El, r: IRect) {
        if self.ink {
            if let Some(data) = self.graph.data(n) {
                data.ink.set(r);
            }
            return;
        }
        if let Some(data) = self.graph.data(n) {
            data.extent.set(r);
        }
        self.graph.index_note(n);
    }
}

/// All the rectangles of `rects`, as a mask.
pub(super) fn all_of(rects: &[IRect]) -> u64 {
    if rects.len() >= 64 { u64::MAX } else { (1u64 << rects.len()) - 1 }
}

/// The node's place on a walk's stack (the top), its data when it shows,
/// and whether its device extent meets `rects`.
pub(super) fn hits_in(places: &[Place], rects: &[IRect], el: ElView<'_>) -> bool {
    let (Some(place), Some(data)) = (places.last(), el.context()) else { return false };
    Graph::visible(data) && meeting(rects, all_of(rects), &place.device(data.extent_in())) != 0
}

/// The node's children that may meet `rects`, in paint order (the top of
/// `places` is their place).
pub(super) fn kids_in<'a>(tree: &'a Elements, places: &[Place], rects: &[IRect], el: ElView<'a>) -> Vec<ElView<'a>> {
    let mut out = Vec::new();
    if let (Some(place), Some(data)) = (places.last(), el.context()) {
        children_meeting(tree, el, data, rows_of(rects, all_of(rects), place.shift), &mut out);
    }
    out
}

/// Which part of the tree a paint walk covers: one compositor layer. The
/// root layer starts at the body; a scroll layer at its scroll container,
/// whose own operations and clip belong to the layer around it, and whose
/// children land at the layer's place. Composited scroll containers inside
/// cut their children off: those paint in their own layers.
#[derive(Clone, Debug)]
pub(crate) struct WalkScope {
    pub start: El,
    pub layer_place: Option<Place>,
    /// The start's own operations belong to the layer around (a scroll
    /// layer's container): only its children paint here.
    pub skip_own: bool,
    /// Composited scroll containers: their children paint elsewhere.
    pub cut: Vec<El>,
    /// Composited effect roots: they and their subtrees paint elsewhere.
    pub hidden: Vec<El>,
}

impl WalkScope {
    /// The whole tree from `start`, nothing cut.
    pub(crate) fn flat(start: El) -> Self {
        Self { start, layer_place: None, skip_own: false, cut: Vec::new(), hidden: Vec::new() }
    }

    /// Whether `el` is a scroll layer's start: only its children paint here.
    pub(super) fn opens(&self, el: El) -> bool {
        crate::layer_routing::opens(self.skip_own, el == self.start)
    }

    /// Whether `el`'s children paint in another layer.
    pub(super) fn cuts(&self, el: El) -> bool {
        crate::layer_routing::cuts(self.opens(el), !self.cut.is_empty() && self.cut.contains(&el))
    }

    /// Whether `el` and its subtree paint in another layer.
    pub(super) fn hides(&self, el: El) -> bool {
        crate::layer_routing::hides(el == self.start, !self.hidden.is_empty() && self.hidden.contains(&el))
    }

    /// The walk's first place.
    pub(crate) fn first_place(&self, canvas: IRect) -> Place {
        self.layer_place.clone().unwrap_or_else(|| Place::root(canvas))
    }
}

/// Emitting each damage rectangle's pass: every segment whose device drawn
/// rectangle meets it, in paint order (`crate::walk`, verified), restarting
/// at an operation painting all of it opaquely (only the open clips carry
/// over).
pub(super) struct EmitWalk<'a> {
    pub(super) tree: &'a Elements,
    pub(super) scale: f32,
    pub(super) damage: &'a [IRect],
    pub(super) passes: &'a mut [Scene],
    pub(super) open: Vec<PaintOp>,
    pub(super) places: Vec<Place>,
    /// For each node entered, the passes its clip opened in and how many
    /// operations it opened (a shift and the clip).
    pub(super) clipped: Vec<Option<(u64, usize)>>,
    /// Each pass's shift so far (`None`: unknown, set it again).
    pub(super) shifts: Vec<Option<(i32, i32)>>,
    /// For each node entered, the passes its layer opened in.
    pub(super) layered: Vec<Option<u64>>,
    /// For each node entered, the passes its rotation opened in.
    pub(super) transformed: Vec<Option<u64>>,
    pub(super) scope: &'a WalkScope,
}

impl<'a> crate::walk::Walk for EmitWalk<'a> {
    type Id = ElView<'a>;

    fn hits(&self, el: ElView<'a>) -> bool {
        !self.scope.hides(el.id()) && (self.scope.opens(el.id()) || hits_in(&self.places, self.damage, el))
    }

    fn enter(&mut self, el: ElView<'a>) {
        if self.scope.opens(el.id()) {
            self.clipped.push(None);
            self.layered.push(None);
            self.transformed.push(None);
            self.places.push(self.places.last().cloned().unwrap_or_else(|| Place::root(IRect::default())));
            return;
        }
        let (Some(place), Some(data)) = (self.places.last().cloned(), el.context()) else {
            self.places.push(Place::root(IRect::default()));
            self.clipped.push(None);
            self.layered.push(None);
            self.transformed.push(None);
            return;
        };
        let mask = meeting(self.damage, all_of(self.damage), &place.device(data.extent_in()));
        // A rotation opens first: its own units and its subtree draw through it.
        let origin = place.origin;
        let (bounds, offset) = view_placed(el, origin);
        let own = own_place(&entered(data, &place), data, bounds, self.scale);
        let transform = own.clips.len() > place.clips.len();
        if transform && let Some(push) = own.clips.last() {
            for_each_rect(mask, |r| self.passes[r].ops.push(push.clone()));
            self.open.push(push.clone());
        }
        self.transformed.push(transform.then_some(mask));
        let place = own;
        // A translucent element with children is one group: the layer opens
        // before its own units and closes after its subtree.
        let layer = layers(data) && Graph::visible(data) && el.first_child().is_some();
        if layer {
            let push = PaintOp::PushLayer { opacity: data.style.opacity };
            for_each_rect(mask, |r| self.passes[r].ops.push(push.clone()));
            self.open.push(push);
        }
        self.layered.push(layer.then_some(mask));
        let segment = &data.segment;
        let drawn = meeting(self.damage, mask, &place.device(segment.drawn));
        if drawn != 0 {
            let shift = place.shift;
            let at = segment.landing(self.scale);
            for index in 0..segment.ops.len() {
                // Glyph runs carry their own paint state. Skip runs outside
                // the clip or damage without omitting group delimiters.
                let drawn = if data.kind == NodeKind::Text && matches!(segment.ops[index], PaintOp::Glyphs { .. }) {
                    meeting(self.damage, drawn, &place.device(segment.footprints[index]))
                } else { drawn };
                if drawn == 0 { continue; }
                let cover = place.device_opaque(segment.opaque[index].0);
                for_each_rect(drawn, |r| {
                    let pass = &mut self.passes[r];
                    if !damage::is_empty(&cover) && damage::includes_rect(&cover, &self.damage[r]) {
                        pass.ops.clear();
                        pass.glyphs = GlyphPlanes::default();
                        pass.ops.extend(self.open.iter().cloned());
                        self.shifts[r] = None;
                    }
                    if self.shifts[r] != Some(shift) {
                        pass.ops.push(PaintOp::Shift { x: shift.0, y: shift.1 });
                        self.shifts[r] = Some(shift);
                    }
                    append_op(pass, segment, index, at, place.offset(self.scale));
                });
            }
        }
        let next = child_place_within(bounds, offset, data, self.places.last().unwrap_or(&place), self.scale);
        let clip = next.clips.len() > place.clips.len() && el.first_child().is_some();
        if clip {
            let pushes = next.clips[place.clips.len()..].to_vec();
            for_each_rect(mask, |r| {
                self.passes[r].ops.extend(pushes.iter().cloned());
                self.shifts[r] = None;
            });
            self.open.extend(pushes.iter().cloned());
            self.clipped.push(Some((mask, pushes.len())));
        } else {
            self.clipped.push(None);
        }
        self.places.push(next);
    }

    fn kids_of(&mut self, el: ElView<'a>) -> Vec<ElView<'a>> {
        if self.scope.cuts(el.id()) { return Vec::new(); }
        kids_in(self.tree, &self.places, self.damage, el)
    }

    fn leave(&mut self, _: ElView<'a>) {
        self.places.pop();
        if let Some(Some((mask, opened))) = self.clipped.pop() {
            self.open.truncate(self.open.len().saturating_sub(opened));
            for_each_rect(mask, |r| self.passes[r].ops.push(PaintOp::PopClip));
        }
        if let Some(Some(mask)) = self.layered.pop() {
            self.open.pop();
            for_each_rect(mask, |r| self.passes[r].ops.push(PaintOp::PopClip));
        }
        if let Some(Some(mask)) = self.transformed.pop() {
            self.open.pop();
            for_each_rect(mask, |r| self.passes[r].ops.push(PaintOp::PopClip));
        }
    }
}
