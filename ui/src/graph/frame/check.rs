//! Checking incremental frames against a fresh full paint, for tests
//! (`WebApp::check_frames`): the runtime side of `ui/proofs/repaint.rs`'s
//! premises. Built with the `std` feature only, so web builds leave it out.
//!
//! The model is the proof's: a frame is a sequence of drawing units on the
//! canvas (operations, and glyphs one by one), each with a footprint and
//! possibly an opaque interior painted one color. A pixel's color depends
//! only on its stack: the color of the last unit painting it opaquely (or
//! the background) and the units covering it after that, in order.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::super::{El, Graph};
use super::{Frame, Inherited, Place, Segment, WalkScope, child_place, clips, compute_segment};
use crate::damage::{self, IRect};
use crate::paint::{PaintOp, Scene};
use alloc::rc::Rc;

/// One drawing unit on the canvas, as the proof's model sees it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ModelUnit {
    /// What it draws, moved onto the canvas; a glyph run without its range.
    pub op: PaintOp,
    /// For a glyph: its id and baseline origin bits, moved onto the canvas.
    pub glyph: Option<(u32, u32, u32)>,
    /// The clips it is drawn under.
    pub clips: Rc<[PaintOp]>,
    pub footprint: IRect,
    /// Where it paints `color` whatever lies below.
    pub opaque: IRect,
    pub color: u32,
    /// The device shift it is drawn at (`PaintOp::Shift`), and what it
    /// draws before that shift: a unit moved by whole device pixels keeps
    /// `local` and adds the move to `shift`.
    pub shift: (i32, i32),
    pub local: (PaintOp, Option<(u32, u32, u32)>),
    /// Its clips as drawn, each with the shift it is drawn at.
    pub chain: Rc<[((i32, i32), PaintOp)]>,
    /// Whether its element's updates flash (`Graph::in_flash_scope`).
    /// Not part of what it draws: units equal but for it are equal.
    pub flashing: Flashing,
}

/// Whether a unit's updates flash: beside what it draws, so it compares
/// equal whatever it holds.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Flashing(pub bool, pub El);

impl PartialEq for Flashing {
    fn eq(&self, _: &Self) -> bool { true }
}

/// A fresh full paint: every element's segment computed anew, and the
/// frame's units in paint order.
pub(crate) struct FullPaint {
    scale: f32,
    pub segments: Vec<(El, Segment)>,
    pub units: Vec<ModelUnit>,
    /// The first element whose extent does not cover what the walk's
    /// completeness theorem needs (`crate::walk::covers`), if any.
    pub uncovered: Option<String>,
    /// With composited layers: what each layer's walk paints
    /// (`WalkScope`), the canvas's (the root layer's) first, then each
    /// layer's in its own space, by the id its tiles are kept under.
    pub scoped: Option<Scoped>,
    /// The last verified walk for each layer whose tiles are asleep.
    sleeping: Vec<(u32, Vec<ModelUnit>)>,
    /// The tiles each layer held after the frame this paint checked (by
    /// layer id): only their pixels show, and a tile held anew starts
    /// clear.
    pub tiles: Vec<(u32, Vec<(i32, i32)>)>,
    /// Where each element is drawn from (its device shift, scrolls
    /// included): a unit whose element's shift changed moved (the flash
    /// premise's moves).
    pub origins: Vec<(El, (i32, i32))>,
}

impl FullPaint {
    /// A dormant layer keeps its pixels even though it has no walk in
    /// this frame. Remember exactly the previous checked pixels, never
    /// the current tree: on wake the ordinary damage checks must still
    /// account for all edits made while the layer was dormant.
    pub(crate) fn retain_sleepers(&mut self, graph: &Graph, before: &mut Self) {
        for layer in &graph.compositor.dormant {
            let id = layer.id;
            let Some(index) = before.tiles.iter().position(|(key, _)| *key == id) else { continue };
            let active = before.scoped.iter_mut().flat_map(|s| s.layers.iter_mut());
            if let Some((_, units)) = active.chain(&mut before.sleeping).find(|(key, _)| *key == id) {
                self.sleeping.push((id, core::mem::take(units)));
                self.tiles.push(before.tiles.swap_remove(index));
            }
        }
    }
}

/// The units each layer paints, as `FullPaint::scoped` holds them.
pub(crate) struct Scoped {
    pub root: Vec<ModelUnit>,
    pub layers: Vec<(u32, Vec<ModelUnit>)>,
}

fn strip_range(op: &PaintOp) -> PaintOp {
    match *op {
        PaintOp::Glyphs { font, size, color, skew, opacity, .. } => PaintOp::Glyphs { font, size, color, skew, opacity, start: 0, end: 0 },
        ref op => op.clone(),
    }
}

/// A unit as the renderer draws it: what, which glyph, under which clips.
type Drawn = (PaintOp, Option<(u32, u32, u32)>, Rc<[PaintOp]>);

/// The units of a scene as drawn: glyphs one by one, each with the clips
/// open around it.
///
/// A layer (`PushLayer`) is not a unit and not a clip: its members' own
/// opacities already include its alpha, so the damage model sees them as
/// it would without the layer (see `PaintOp::PushLayer`).
fn scene_units(scene: &Scene) -> Vec<Drawn> {
    let mut out = Vec::new();
    // Open groups: `Some` a clip, `None` a layer.
    let mut open: Vec<Option<PaintOp>> = Vec::new();
    let mut clips: Rc<[PaintOp]> = Rc::from(Vec::new());
    let clips_of = |open: &[Option<PaintOp>]| -> Rc<[PaintOp]> { open.iter().flatten().cloned().collect::<Vec<_>>().into() };
    for op in &scene.ops {
        match op {
            // A rotation shapes how what follows paints, as a clip does.
            PaintOp::PushClip { .. } | PaintOp::PushTransform { .. } => {
                open.push(Some(op.clone()));
                clips = clips_of(&open);
            }
            PaintOp::PushLayer { .. } => open.push(None),
            PaintOp::PopClip => {
                open.pop();
                clips = clips_of(&open);
            }
            PaintOp::Glyphs { start, end, .. } => {
                let stripped = strip_range(op);
                for g in *start as usize..*end as usize {
                    let glyph = (scene.glyphs.ids[g], scene.glyphs.x[g].to_bits(), scene.glyphs.y[g].to_bits());
                    out.push((stripped.clone(), Some(glyph), clips.clone()));
                }
            }
            op => out.push((op.clone(), None, clips.clone())),
        }
    }
    out
}

impl Graph<'_> {
    /// A fresh paint of every element, ignoring the cached segments.
    pub(crate) fn full_paint(&mut self) -> FullPaint {
        // Effect roots paint flat unless a layer composites them: with
        // layers, segments are as the compositor keeps them, and the
        // scoped walks below check what each layer paints.
        let roots = if self.compositor.layers.is_empty() { self.flatten_effects() } else { Vec::new() };
        let mut paint = FullPaint { scale: self.scale, segments: Vec::new(), units: Vec::new(), uncovered: None, scoped: None, sleeping: Vec::new(), tiles: Vec::new(), origins: Vec::new() };
        let body = self.body;
        let place = Place::root(self.viewport_px());
        // The tree holds still while it walks: transforms are kept.
        super::transforms_kept(|| self.full_paint_node(body, &Inherited::root(), &place, &mut paint, None));
        self.restore_effects(roots);
        if !self.compositor.layers.is_empty() {
            let (root, layers) = super::transforms_kept(|| {
                let root = self.scoped_units(&self.scope_of(None));
                let layers = (0..self.compositor.layers.len()).map(|i| (self.compositor.layers[i].id, self.scoped_units(&self.scope_of(Some(i))))).collect();
                (root, layers)
            });
            paint.scoped = Some(Scoped { root, layers });
        }
        paint
    }

    /// The units `scope`'s walk paints, from its first place: what the
    /// frame's passes for that layer replay.
    fn scoped_units(&mut self, scope: &WalkScope) -> Vec<ModelUnit> {
        // What its start inherits, from the body down.
        let mut inherited = Inherited::root();
        let mut path = Vec::new();
        let mut at = self.parent(scope.start);
        while let Some(el) = at {
            path.push(el);
            at = self.parent(el);
        }
        for &el in path.iter().rev() {
            if let Some(data) = self.data(el) {
                inherited = inherited.child(data);
            }
        }
        let mut paint = FullPaint { scale: self.scale, segments: Vec::new(), units: Vec::new(), uncovered: None, scoped: None, sleeping: Vec::new(), tiles: Vec::new(), origins: Vec::new() };
        let place = scope.first_place(self.viewport_px());
        self.full_paint_node(scope.start, &inherited, &place, &mut paint, Some(scope));
        paint.units
    }

    /// `el`'s units and its subtree's into `paint`, from `place`. With a
    /// scope, only what that layer paints (`WalkScope`'s `hides`, `opens`
    /// and `cuts`), and nothing but the units (the segments and extents
    /// are checked once, by the flat walk).
    fn full_paint_node(&mut self, el: El, inherited: &Inherited, place: &Place, paint: &mut FullPaint, scope: Option<&WalkScope>) {
        if scope.is_some_and(|scope| scope.hides(el)) {
            return;
        }
        let Some(data) = self.tree.context(el) else { return };
        if !Graph::visible(data) {
            return;
        }
        // A scroll layer's start: its own units are the layer's around;
        // its children paint here from the place given.
        if scope.is_some_and(|scope| scope.opens(el)) {
            let next_inherited = inherited.child(data);
            let mut children = Vec::new();
            Graph::paint_order(&self.tree, el, data, &mut children);
            for child in children {
                self.full_paint_node(child, &next_inherited, place, paint, scope);
            }
            return;
        }
        let segment = compute_segment(&self.tree, &mut self.win.text, el, data, inherited, self.win.scale);
        let mut scene = Scene::default();
        // Where its operations land: at its origin (`Segment::landing`),
        // under its place's shift, folded as `Scene::resolved` folds it.
        let at = segment.landing(self.scale);
        // Its own units draw through its rotation, if it has one.
        let parent = place;
        // Its segment is from its corner.
        let mine = super::moved_by(parent.clone(), super::offset_px(&self.tree, el));
        if scope.is_none() {
            paint.origins.push((el, mine.shift));
        }
        let own = super::own_place(&mine, data, super::layout_bounds(&self.tree, el), self.scale);
        let place = &own;
        let mut units = Vec::new();
        segment.units(&mut units);
        // A recorded scene's clips and layers (`CanvasOp::Scene`) open
        // groups, not units, as `scene_units` reads them.
        units.retain(|unit| !matches!(segment.ops[unit.op as usize], PaintOp::PushClip { .. } | PaintOp::PushLayer { .. } | PaintOp::PushTransform { .. } | PaintOp::PopClip | PaintOp::Shift { .. }));
        // The clips as the resolved frame draws them.
        let resolved_clips: Rc<[PaintOp]> = Scene { ops: place.clips.to_vec(), glyphs: Default::default() }.resolved(self.scale).ops.into();
        scene.ops.push(PaintOp::Shift { x: mine.shift.0, y: mine.shift.1 });
        let mut local = Scene::default();
        for index in 0..segment.ops.len() {
            super::append_op(&mut scene, &segment, index, at, mine.offset(self.scale));
            super::append_op(&mut local, &segment, index, at, (0.0, 0.0));
        }
        let scene = scene.resolved(self.scale);
        let chain = clip_chain(&place.clips);
        // `scene` holds this segment's units in order, as drawn.
        for (((op, glyph, inner), (local_op, local_glyph, local_inner)), unit) in scene_units(&scene).into_iter().zip(scene_units(&local)).zip(&units) {
            // Under its place's clips and then those its segment opens.
            let (clips, chain) = if inner.is_empty() {
                (resolved_clips.clone(), chain.clone())
            } else {
                (resolved_clips.iter().chain(inner.iter()).cloned().collect(), chain.iter().cloned().chain(local_inner.iter().map(|clip| (mine.shift, clip.clone()))).collect())
            };
            // Units with no footprint draw nothing, but the replay holds them.
            let footprint = place.device(segment.unit_footprint(*unit, &mut self.win.text, self.win.scale));
            let (opaque, color) = segment.unit_opaque(*unit);
            paint.units.push(ModelUnit {
                op,
                glyph,
                clips,
                footprint,
                opaque: place.device_opaque(opaque),
                color,
                shift: mine.shift,
                local: (local_op, local_glyph),
                chain,
                flashing: Flashing(self.in_flash_scope(el), el),
            });
        }
        let next_inherited = inherited.child(data);
        let next = child_place(&self.tree, el, data, parent, self.scale);
        let mut children = Vec::new();
        Graph::paint_order(&self.tree, el, data, &mut children);
        // `covers`, in device pixels: the extent holds the element's drawn
        // rectangle and every showing child's extent.
        let extent = parent.device(data.extent_in());
        // Under a waiting subtree, unvisited (`waits_below`), it has no
        // extent yet: its root's, which holds its bounds, stands for it,
        // and it lies outside every damage rectangle until built.
        let unvisited = data.below_waits || self.parent(el).and_then(|p| self.data(p)).is_some_and(|p| p.below_waits);
        // What waits never shows: it is built before it comes near.
        let waiting = data.stale || self.parent(el).and_then(|p| self.data(p)).is_some_and(|p| p.below_waits);
        if scope.is_none() && waiting && paint.uncovered.is_none() && Graph::visible(data) && damage::intersects(&place.device(segment.drawn), &self.viewport_px()) {
            paint.uncovered = Some(format!("{el:?} waits unbuilt but shows: drawn {:?}", place.device(segment.drawn)));
        }
        if scope.is_none() && paint.uncovered.is_none() && !unvisited {
            if !damage::includes_rect(&extent, &place.device(segment.drawn)) {
                paint.uncovered = Some(format!("{el:?}: extent {extent:?} misses its drawn {:?}", place.device(segment.drawn)));
            }
            for &child in &children {
                if let Some(kid) = self.data(child).filter(|kid| Graph::visible(kid)) {
                    let inner = next.device(kid.extent_in());
                    if !damage::includes_rect(&extent, &inner) {
                        paint.uncovered = Some(format!("{el:?}: extent {extent:?} misses child {child:?}'s {inner:?}"));
                    }
                }
            }
            // `covers` for the ink: it holds the element's drawn rectangle
            // and every showing child's ink (`extent::draws_within`).
            let ink = parent.device(data.ink_in());
            if !damage::includes_rect(&ink, &place.device(segment.drawn)) {
                paint.uncovered = Some(format!("{el:?}: ink {ink:?} misses its drawn {:?}", place.device(segment.drawn)));
            }
            for &child in &children {
                if let Some(kid) = self.data(child).filter(|kid| Graph::visible(kid)) {
                    let inner = next.device(kid.ink_in());
                    if !damage::includes_rect(&ink, &inner) {
                        paint.uncovered = Some(format!("{el:?}: ink {ink:?} misses child {child:?}'s {inner:?}"));
                    }
                }
            }
            // `hit::bounded`, in content space: the extent holds the
            // element's bounds (with its hit slop) and, unless it clips, its children's extents.
            // A rotated element's extent is in its parent's space: it holds
            // its bounds and its children's extents rotated.
            let rotate = |r: IRect| super::rotation_at(&self.tree, el, self.scale).map_or(r, |m| m.rect(r));
            let own = data.extent.get();
            // The bounds a hit tests: grown by the hit slop (`HitSearch::inside_at`).
            if let Some(bounds) = super::device_bounds(&self.tree, el, data, self.scale).map(|b| super::grown(&b, super::hit_slop_px(data, self.scale)))
                && !damage::is_empty(&bounds)
                && !damage::includes_rect(&own, &rotate(bounds))
            {
                paint.uncovered = Some(format!("{el:?}: extent {own:?} misses its bounds {bounds:?}"));
            }
            if !clips(data) {
                for &child in &children {
                    if let Some(kid) = self.data(child).filter(|kid| Graph::visible(kid))
                        && !damage::is_empty(&kid.extent.get())
                        && !damage::includes_rect(&own, &rotate(kid.extent_in()))
                    {
                        paint.uncovered = Some(format!("{el:?}: extent {own:?} misses child {child:?}'s extent {:?} (at {:?})", kid.extent.get(), kid.at.get()));
                    }
                }
            }
        }
        if scope.is_some_and(|scope| scope.cuts(el)) {
            return;
        }
        if scope.is_none() {
            paint.segments.push((el, segment));
        }
        for child in children {
            self.full_paint_node(child, &next_inherited, &next, paint, scope);
        }
    }
}

/// Clips as drawn (`Place::clips`: each after the shift it is drawn at),
/// each with that shift.
fn clip_chain(clips: &[PaintOp]) -> Rc<[((i32, i32), PaintOp)]> {
    let mut shift = (0, 0);
    let mut out = Vec::new();
    for op in clips {
        match *op {
            PaintOp::Shift { x, y } => shift = (x, y),
            ref op => out.push((shift, op.clone())),
        }
    }
    out.into()
}

/// Whether unit `b` at `(x, y)` paints as unit `a` does `by` back: the
/// renderer premise `translates` of `proofs/repaint.rs` at one pixel. Both
/// draw the same before their shifts, `b`'s shift is `a`'s moved by `by`,
/// and each clip around them either moved with them or changes neither
/// pixel (both lie in its interior).
fn translates(a: &ModelUnit, b: &ModelUnit, by: (i32, i32), (x, y): (i32, i32), scale: f32) -> bool {
    let unaffected = |(shift, op): &((i32, i32), PaintOp), (x, y): (i32, i32)| match op {
        PaintOp::PushClip { bounds, radius, .. } => contains(&super::shifted(super::clip_interior(bounds, radius, scale), *shift), x, y),
        _ => false,
    };
    a.local == b.local
        && a.color == b.color
        && (b.shift.0, b.shift.1) == (a.shift.0 + by.0, a.shift.1 + by.1)
        && a.chain.len() == b.chain.len()
        && a.chain.iter().zip(b.chain.iter()).all(|(ca, cb)| {
            ca.1 == cb.1 && ((cb.0.0, cb.0.1) == (ca.0.0 + by.0, ca.0.1 + by.1) || (cb.0 == ca.0 && unaffected(cb, (x, y)) && unaffected(ca, (x - by.0, y - by.1))))
        })
}

/// Within `piece`, outside the damage, where move `by` lands: every cell
/// the units' edges cut it into has, in the new frame, the old frame's
/// stack `by` back with each unit moved (`corresponds` in
/// `proofs/repaint.rs`).
fn check_moved_cells(old: &[&ModelUnit], new: &[&ModelUnit], piece: &IRect, by: (i32, i32), scale: f32) -> Result<(), String> {
    let back = super::shifted(*piece, (-by.0, -by.1));
    let old: Vec<&ModelUnit> = old.iter().copied().filter(|u| damage::intersects(&u.footprint, &back)).collect();
    let new: Vec<&ModelUnit> = new.iter().copied().filter(|u| damage::intersects(&u.footprint, piece)).collect();
    let (mut xs, mut ys) = (vec![piece.x0, piece.x1], vec![piece.y0, piece.y1]);
    let mut edges = |rect: IRect| {
        xs.extend([rect.x0, rect.x1].into_iter().filter(|&x| piece.x0 < x && x < piece.x1));
        ys.extend([rect.y0, rect.y1].into_iter().filter(|&y| piece.y0 < y && y < piece.y1));
    };
    for unit in &new {
        edges(unit.footprint);
        edges(unit.opaque);
    }
    for unit in &old {
        edges(super::shifted(unit.footprint, by));
        edges(super::shifted(unit.opaque, by));
    }
    // Clip interiors bound where a static clip leaves a unit alone.
    for unit in old.iter().chain(&new) {
        for (shift, op) in unit.chain.iter() {
            if let PaintOp::PushClip { bounds, radius, .. } = op {
                let inside = super::shifted(super::clip_interior(bounds, radius, scale), *shift);
                edges(inside);
                edges(super::shifted(inside, by));
            }
        }
    }
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    for &y in &ys[..ys.len() - 1] {
        let (old_row, new_row) = (band(&old, y - by.1), band(&new, y));
        for &x in &xs[..xs.len() - 1] {
            let (a, b) = (stack(old_row.iter().copied(), x - by.0, y - by.1), stack(new_row.iter().copied(), x, y));
            let alike = a.0 == b.0 && a.1.len() == b.1.len() && a.1.iter().zip(&b.1).all(|(ua, ub)| translates(ua, ub, by, (x, y), scale));
            if !alike {
                return Err(format!("pixel ({x}, {y}) a move by {by:?} lands on, outside the damage, is not the old one moved: {a:?} vs {b:?}"));
            }
        }
    }
    Ok(())
}

fn contains(r: &IRect, x: i32, y: i32) -> bool {
    r.x0 <= x && x < r.x1 && r.y0 <= y && y < r.y1
}

/// The stack at pixel `(x, y)`: the opaque base color (`None`: the
/// background) and the units covering the pixel after it.
fn stack<'a>(units: impl IntoIterator<Item = &'a ModelUnit>, x: i32, y: i32) -> (Option<u32>, Vec<&'a ModelUnit>) {
    let mut base = None;
    let mut over = Vec::new();
    for unit in units {
        if !contains(&unit.footprint, x, y) {
            continue;
        }
        if contains(&unit.opaque, x, y) {
            base = Some(unit.color);
            over.clear();
        } else {
            over.push(unit);
        }
    }
    (base, over)
}

/// The units of `units` whose footprint spans row `y`, in order: a row
/// of cells' stacks are those of these alone (`stack`), as every cell is
/// cut at every footprint's edges. Sweeping row by row, each cell looks
/// at the units across its row, not at all of them.
fn band<'a>(units: &[&'a ModelUnit], y: i32) -> Vec<&'a ModelUnit> {
    units.iter().copied().filter(|unit| unit.footprint.y0 <= y && y < unit.footprint.y1).collect()
}

/// The units that show: those with a footprint (the rest draw nothing,
/// though a replay holds them), borrowed.
fn shows(units: &[ModelUnit]) -> Vec<&ModelUnit> {
    units.iter().filter(|unit| !damage::is_empty(&unit.footprint)).collect()
}

/// Which units of `old` and `new` an order-preserving matching of equal
/// units leaves unmatched. Any such matching will do: at a pixel no
/// unmatched unit covers, both frames have the same covering units in the
/// same order.
fn unmatched(old: &[&ModelUnit], new: &[&ModelUnit]) -> (Vec<bool>, Vec<bool>) {
    let (mut old_free, mut new_free) = (vec![true; old.len()], vec![true; new.len()]);
    let mut prefix = 0;
    while prefix < old.len() && prefix < new.len() && old[prefix] == new[prefix] {
        old_free[prefix] = false;
        new_free[prefix] = false;
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < old.len() - prefix && suffix < new.len() - prefix && old[old.len() - 1 - suffix] == new[new.len() - 1 - suffix] {
        old_free[old.len() - 1 - suffix] = false;
        new_free[new.len() - 1 - suffix] = false;
        suffix += 1;
    }
    // The middle: match each old unit to the next equal new unit. The new
    // units are listed by a cheap key (equal units have equal keys), in
    // order, so the next equal one is found among those with its key from
    // the first at or past `next`: the same matching as a scan forward,
    // without rereading the units between.
    let key = |unit: &ModelUnit| (unit.footprint.x0, unit.footprint.y0, unit.footprint.x1, unit.footprint.y1, unit.color);
    let end = new.len() - suffix;
    let mut by_key: alloc::collections::BTreeMap<_, Vec<usize>> = alloc::collections::BTreeMap::new();
    for j in prefix..end {
        by_key.entry(key(new[j])).or_default().push(j);
    }
    let mut next = prefix;
    for i in prefix..old.len() - suffix {
        let Some(at) = by_key.get(&key(old[i])) else { continue };
        let from = at.partition_point(|&j| j < next);
        if let Some(&j) = at[from..].iter().find(|&&j| new[j] == old[i]) {
            old_free[i] = false;
            new_free[j] = false;
            next = j + 1;
        }
    }
    (old_free, new_free)
}

/// Whether `part` is a subsequence of `whole`.
fn subsequence<T: PartialEq>(part: &[T], whole: &[T]) -> Result<(), usize> {
    let mut rest = whole.iter();
    for (i, item) in part.iter().enumerate() {
        if !rest.any(|candidate| candidate == item) {
            return Err(i);
        }
    }
    Ok(())
}

/// Check an incremental frame against the proof's premises, given the full
/// paints before and after it:
///
/// 1. the cached segments equal fresh ones;
/// 2. outside the damage, every pixel has the same stack in both frames
///    (checked wherever an unmatched unit paints, one pixel per cell of the
///    units' edges, within which every stack is constant);
/// 3. each damage rectangle replays a subsequence of the new frame holding
///    every unit meeting it from the last unit painting all of it opaquely.
///
/// With these, `incremental_repaint_is_full_repaint` says the canvas equals
/// a full repaint.
pub(crate) fn check_frame(graph: &Graph, before: &FullPaint, after: &FullPaint, frame: &Frame) -> Result<(), String> {
    for (el, fresh) in &after.segments {
        // A segment that waits (demand-driven paint) is checked when it is
        // built; until then it lies outside every damage rectangle.
        // So does one under a waiting subtree, unvisited (`waits_below`).
        if graph.data(*el).is_some_and(|data| data.stale) || graph.parent(*el).and_then(|p| graph.data(p)).is_some_and(|data| data.below_waits) {
            continue;
        }
        // Every move left its offset where the layout put its corner,
        // whichever way it took (a run's shift, a slide, a repaint).
        // (`Placed`: none without a rectangle.)
        if let Some(data) = graph.data(*el) && data.painted != 0 {
            let corner = super::Placed::of(&graph.tree, *el, super::frame_of(&graph.tree, *el)).offset;
            if data.at() != corner {
                return Err(format!("{el:?}'s offset {:?} is not its corner's {corner:?}", data.at()));
            }
        }
        let cached = graph.data(*el).map(|data| &data.segment);
        if cached != Some(fresh) {
            let effect = graph.data(*el).is_some_and(|data| data.effect_root);
            return Err(format!("stale segment for {el:?} (effect root {effect}, {} layers, framed {}): cached {cached:?}, fresh {fresh:?}", graph.compositor.layers.len(), super::framed()));
        }
    }
    if let Some(uncovered) = &after.uncovered {
        return Err(format!("extents do not cover: {uncovered}"));
    }
    // With layers, each layer's walk is checked on its own: the canvas
    // against what the root layer paints, each layer in its space against
    // what it painted last frame (nothing, as it enters).
    let canvas_units = |paint: &'_ FullPaint| -> Vec<ModelUnit> { paint.scoped.as_ref().map_or_else(|| paint.units.clone(), |scoped| scoped.root.clone()) };
    check_units(graph, &canvas_units(before), &canvas_units(after), &frame.damage, &frame.passes, &frame.moves, frame.full, None).map_err(|e| format!("canvas: {e}"))?;
    let empty = Vec::new();
    let layer_units = |paint: &'_ FullPaint, id: u32| -> Option<Vec<ModelUnit>> { paint.scoped.as_ref()?.layers.iter().find(|(lid, _)| *lid == id).map(|(_, units)| units.clone()) };
    for layer in &frame.layers {
        let Some(new) = layer_units(after, layer.id) else { return Err(format!("layer {} has a frame but no walk", layer.id)) };
        let old = layer_units(before, layer.id)
            .or_else(|| before.sleeping.iter().find(|(id, _)| *id == layer.id).map(|(_, units)| units.clone()))
            .unwrap_or_else(|| empty.clone());
        let passes: Vec<Scene> = layer.passes.iter().map(|pass| pass.resolved(graph.scale)).collect();
        let held = before.tiles.iter().find(|(id, _)| *id == layer.id).map_or(&[][..], |(_, tiles)| &tiles[..]);
        check_units(graph, &old, &new, &layer.damage, &passes, &[], false, Some((held, &layer.tiles))).map_err(|e| {
            let el = graph.compositor.layers.iter().find(|l| l.id == layer.id).map(|l| l.el);
            format!("layer {} (root {el:?}, {} units before, {} after, damage {:?}, tiles {:?} then {:?}): {e}", layer.id, old.len(), new.len(), layer.damage, held, layer.tiles)
        })?;
    }
    if let Some(scoped) = &after.scoped
        && let Some((id, _)) = scoped.layers.iter().find(|(id, _)| !frame.layers.iter().any(|l| l.id == *id))
    {
        return Err(format!("layer {id} paints but has no frame"));
    }
    Ok(())
}

/// Unit `b` of the flat frame is layer unit `a` composited at `by`
/// (`composite_ok`, cell by cell): drawn alike, moved by
/// `by`, under the same clips moved with it, past clips of the flat frame
/// around the layer (its scroll container's and those above, which the
/// layer leaves out) that leave pixel `(x, y)` whole.
fn composites(a: &ModelUnit, b: &ModelUnit, by: (i32, i32), (x, y): (i32, i32), scale: f32) -> bool {
    let whole = |(shift, op): &((i32, i32), PaintOp)| match op {
        PaintOp::PushClip { bounds, radius, .. } => contains(&super::shifted(super::clip_interior(bounds, radius, scale), *shift), x, y),
        _ => false,
    };
    if a.local != b.local || a.color != b.color || (b.shift.0, b.shift.1) != (a.shift.0 + by.0, a.shift.1 + by.1) || b.chain.len() < a.chain.len() {
        return false;
    }
    let around = b.chain.len() - a.chain.len();
    b.chain[..around].iter().all(whole)
        && a.chain.iter().zip(&b.chain[around..]).all(|(ca, cb)| ca.1 == cb.1 && ((cb.0.0, cb.0.1) == (ca.0.0 + by.0, ca.0.1 + by.1) || (whole(cb) && whole(&((ca.0.0 + by.0, ca.0.1 + by.1), ca.1.clone())))))
}

/// With composited scroll layers (and no other kind): wherever this frame
/// repaints the canvas or composites anew, the screen shows the flat frame
/// (`composite_is_flat_at` in `proofs/repaint.rs`). Where no layer shows, the
/// flat frame has the canvas's stack; where layer `i` is the last to show,
/// it has that layer's stack composited at its offset, over the color its
/// tiles clear to. Everywhere else the screen is left as it was, so no
/// pixel of the flat frame may change there (`incremental_composite`'s
/// premise; checked from the second frame on, `before`).
pub(crate) fn check_composite(graph: &Graph, before: Option<&FullPaint>, after: &FullPaint, frame: &Frame) -> Result<(), String> {
    let Some(scoped) = &after.scoped else { return Ok(()) };
    if !frame.composited || frame.layers.is_empty() || graph.compositor.layers.iter().any(|layer| !layer.is_scroll() || layer.transform.is_some()) {
        return Ok(());
    }
    let canvas = graph.viewport_px();
    let (flat, root) = (shows(&after.units), shows(&scoped.root));
    if let Some(before) = before.filter(|_| !frame.full) {
        let anew: Vec<IRect> = frame.composite.iter().chain(&frame.damage).copied().collect();
        if let Some((x, y)) = changed_outside(&shows(&before.units), &flat, &anew, Some(canvas), None, after.scale) {
            return Err(format!("pixel ({x}, {y}) of the flat frame changed outside the rectangles composited anew ({anew:?})"));
        }
    }
    struct Port<'a> { rect: IRect, by: (i32, i32), clear: u32, units: Vec<&'a ModelUnit> }
    let mut ports = Vec::new();
    for lf in &frame.layers {
        let Some((_, units)) = scoped.layers.iter().find(|(id, _)| *id == lf.id) else { return Err(format!("layer {} composites but has no walk", lf.id)) };
        ports.push(Port { rect: damage::intersection(&lf.clip, &canvas), by: lf.offset, clear: super::rgba8(lf.clear), units: shows(units) });
    }
    let scale = graph.scale;
    for region in frame.composite.iter().chain(&frame.damage) {
        let region = damage::intersection(region, &canvas);
        if damage::is_empty(&region) {
            continue;
        }
        fn meets<'a>(units: &[&'a ModelUnit], by: (i32, i32), region: &IRect) -> Vec<&'a ModelUnit> { units.iter().copied().filter(|u| damage::intersects(&super::shifted(u.footprint, by), region)).collect() }
        let (flat, root) = (meets(&flat, (0, 0), &region), meets(&root, (0, 0), &region));
        let layer_units: Vec<Vec<&ModelUnit>> = ports.iter().map(|port| meets(&port.units, port.by, &region)).collect();
        let (mut xs, mut ys) = (vec![region.x0, region.x1], vec![region.y0, region.y1]);
        let mut edges = |rect: IRect| {
            xs.extend([rect.x0, rect.x1].into_iter().filter(|&x| region.x0 < x && x < region.x1));
            ys.extend([rect.y0, rect.y1].into_iter().filter(|&y| region.y0 < y && y < region.y1));
        };
        let unit_edges = |unit: &ModelUnit, by: (i32, i32), edges: &mut dyn FnMut(IRect)| {
            edges(super::shifted(unit.footprint, by));
            edges(super::shifted(unit.opaque, by));
            for (shift, op) in unit.chain.iter() {
                if let PaintOp::PushClip { bounds, radius, .. } = op {
                    edges(super::shifted(super::shifted(super::clip_interior(bounds, radius, scale), *shift), by));
                }
            }
        };
        for unit in flat.iter().chain(&root) {
            unit_edges(unit, (0, 0), &mut edges);
        }
        for (port, units) in ports.iter().zip(&layer_units) {
            edges(port.rect);
            for unit in units {
                unit_edges(unit, port.by, &mut edges);
            }
        }
        xs.sort_unstable();
        xs.dedup();
        ys.sort_unstable();
        ys.dedup();
        for &y in &ys[..ys.len() - 1] {
            let (flat_row, root_row) = (band(&flat, y), band(&root, y));
            let layer_rows: Vec<Vec<&ModelUnit>> = ports.iter().zip(&layer_units).map(|(port, units)| band(units, y - port.by.1)).collect();
            for &x in &xs[..xs.len() - 1] {
                let shown = stack(flat_row.iter().copied(), x, y);
                match ports.iter().rposition(|port| contains(&port.rect, x, y)) {
                    None => {
                        let under = stack(root_row.iter().copied(), x, y);
                        if shown != under {
                            return Err(format!("pixel ({x}, {y}), under no layer, is not the canvas's: flat {shown:?}, canvas {under:?}"));
                        }
                    }
                    Some(i) => {
                        let port = &ports[i];
                        let (base, over) = stack(layer_rows[i].iter().copied(), x - port.by.0, y - port.by.1);
                        let alike = shown.0 == Some(base.unwrap_or(port.clear)) && shown.1.len() == over.len() && over.iter().zip(&shown.1).all(|(a, b)| composites(a, b, port.by, (x, y), scale));
                        if !alike {
                            return Err(format!("pixel ({x}, {y}) under layer {i} (at {:?}, clear {:#x}) is not the flat frame's: flat {shown:?}, layer {:?}", port.by, port.clear, (base, over)));
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// With update flashes on: every canvas pixel whose stack a flashing
/// element's unit changed (one in a scope whose flashes are on, as
/// `flash_updates_with` scopes them) lies under a flash this frame recorded (`flashes`, not counting
/// `Track`, which follows an old flash), and a full frame flashes the
/// canvas. Composited layers are left out: their flashes are in canvas
/// space and their pixels in their own.
///
/// What a frame changed is judged by whether its element flashes now
/// (`Graph::flashing_now`): a change of scope, a component removed or
/// hidden, is the scope's as it is after the frame; a unit only moved
/// (its element draws the same, elsewhere) is the innermost scope's whose
/// root did not move with it (the move came from inside that scope).
/// A unit moved when its element's shift did.
pub(crate) fn check_flashes(before: &FullPaint, after: &FullPaint, frame: &Frame, flashes: &[crate::graph::Update], flashing_now: &dyn Fn(El, Option<&dyn Fn(El) -> bool>) -> bool) -> Result<(), String> {
    use crate::graph::UpdateKind;
    if frame.full {
        return if flashes.iter().any(|f| f.kind == UpdateKind::Full) { Ok(()) } else { Err(format!("a full frame records no full flash: {flashes:?}")) };
    }
    fn canvas_units(paint: &FullPaint) -> Vec<&ModelUnit> {
        shows(paint.scoped.as_ref().map_or(&paint.units, |scoped| &scoped.root))
    }
    let (old, new) = (canvas_units(before), canvas_units(after));
    let lit: Vec<IRect> = flashes.iter().filter(|f| f.kind != UpdateKind::Track).map(|f| f.rect).collect();
    let moved: alloc::collections::BTreeSet<El> = {
        let was: alloc::collections::BTreeMap<El, (i32, i32)> = before.origins.iter().copied().collect();
        after.origins.iter().filter(|(el, at)| was.get(el).is_some_and(|was| was != at)).map(|(el, _)| *el).collect()
    };
    let root_moved = |el: El| moved.contains(&el);
    // A unit is judged by its element now, a moved one by where the move
    // came from, a new one that did not move by its own flag.
    let judge = |el: El, flag: Option<bool>| {
        if moved.contains(&el) { flashing_now(el, Some(&root_moved)) } else { flag.unwrap_or_else(|| flashing_now(el, None)) }
    };
    match changed_outside(&old, &new, &lit, None, Some(&judge), after.scale) {
        Some((x, y)) => {
            let ops = |units: &[&ModelUnit]| -> Vec<(PaintOp, IRect)> { stack(units.iter().copied(), x, y).1.iter().map(|unit| (unit.op.clone(), unit.footprint)).collect() };
            Err(format!("pixel ({x}, {y}) changed but no flash covers it: {:?} then {:?} (flashes {flashes:?})", ops(&old), ops(&new)))
        }
        None => Ok(()),
    }
}

/// A clip resized outside the cell does not change what is drawn in it.
/// Require identical paint, order and placement. A differing clip must
/// leave *every* pixel of this cell whole on both sides. Do not infer
/// coverage from a single sample point or a rotated clip's bounding box.
fn same_cell(
    a: &(Option<u32>, Vec<&ModelUnit>), b: &(Option<u32>, Vec<&ModelUnit>), cell: IRect, scale: f32,
) -> bool {
    let whole = |(shift, op): &((i32, i32), PaintOp)| match op {
        PaintOp::PushClip { bounds, radius, .. } if *radius == [0.; 4] =>
            damage::includes_rect(&super::shifted(super::clip_interior(bounds, radius, scale), *shift), &cell),
        _ => false,
    };
    a.0 == b.0 && a.1.len() == b.1.len() && a.1.iter().zip(&b.1).all(|(&old, &new)| {
        old == new || (old.op == new.op && old.glyph == new.glyph && old.local == new.local
            && old.color == new.color && old.shift == new.shift && old.chain.len() == new.chain.len()
            && old.chain.iter().zip(new.chain.iter()).all(|(ca, cb)|
                matches!(ca.1, PaintOp::PushClip { .. }) && (ca == cb || whole(ca) && whole(cb))))
    })
}

/// A pixel outside `lit` whose stack differs between `old` and `new`, if
/// any (within `within`, when given), searched cell by cell over the
/// unmatched units' footprints.
/// `judge`: only the units it says flash count (by element, and for a
/// new unit its own flag).
fn changed_outside(old: &[&ModelUnit], new: &[&ModelUnit], lit: &[IRect], within: Option<IRect>, judge: Option<&dyn Fn(El, Option<bool>) -> bool>, scale: f32) -> Option<(i32, i32)> {
    let (old_free, new_free) = unmatched(old, new);
    let olds = old.iter().zip(&old_free).filter(|(unit, free)| **free && judge.is_none_or(|judge| judge(unit.flashing.1, None)));
    let news = new.iter().zip(&new_free).filter(|(unit, free)| **free && judge.is_none_or(|judge| judge(unit.flashing.1, Some(unit.flashing.0))));
    let free = olds.chain(news).map(|(unit, _)| unit.footprint);
    for piece in free {
        let (mut xs, mut ys) = (vec![piece.x0, piece.x1], vec![piece.y0, piece.y1]);
        for unit in old.iter().chain(new).filter(|unit| damage::intersects(&unit.footprint, &piece)) {
            for rect in [unit.footprint, unit.opaque] {
                xs.extend([rect.x0, rect.x1].into_iter().filter(|&x| piece.x0 < x && x < piece.x1));
                ys.extend([rect.y0, rect.y1].into_iter().filter(|&y| piece.y0 < y && y < piece.y1));
            }
        }
        for rect in lit {
            xs.extend([rect.x0, rect.x1].into_iter().filter(|&x| piece.x0 < x && x < piece.x1));
            ys.extend([rect.y0, rect.y1].into_iter().filter(|&y| piece.y0 < y && y < piece.y1));
        }
        xs.sort_unstable();
        xs.dedup();
        ys.sort_unstable();
        ys.dedup();
        for pair in ys.windows(2) {
            let (y, y1) = (pair[0], pair[1]);
            let (old_row, new_row) = (band(old, y), band(new, y));
            for pair in xs.windows(2) {
                let (x, x1) = (pair[0], pair[1]);
                if within.is_none_or(|r| contains(&r, x, y)) && !lit.iter().any(|rect| contains(rect, x, y))
                    && !same_cell(&stack(old_row.iter().copied(), x, y), &stack(new_row.iter().copied(), x, y), IRect { x0: x, y0: y, x1, y1 }, scale) {
                    return Some((x, y));
                }
            }
        }
    }
    None
}

/// The units of one layer (the canvas, or a composited layer in its own
/// space): outside `damage` and the moves' landings, `old` and `new` show
/// the same; each pass replays, in order, what `new` needs in its
/// rectangle.
fn check_units(graph: &Graph, old: &[ModelUnit], new: &[ModelUnit], damage_rects: &[IRect], passes: &[Scene], moves: &[super::PixelMove], full: bool, tiles: Option<(&[(i32, i32)], &[(i32, i32)])>) -> Result<(), String> {
    struct View<'a> { damage: &'a [IRect], passes: &'a [Scene], moves: &'a [super::PixelMove], full: bool }
    let frame = View { damage: damage_rects, passes, moves, full };
    if frame.passes.len() != frame.damage.len() {
        return Err(format!("{} passes for {} damage rectangles", frame.passes.len(), frame.damage.len()));
    }
    let (old_shown, new_shown) = (shows(old), shows(new));
    // `rects` less `holes`.
    let less = |rects: Vec<IRect>, holes: &mut dyn Iterator<Item = IRect>| -> Vec<IRect> {
        let mut rects = rects;
        let mut pieces = Vec::new();
        for hole in holes {
            let mut next = Vec::new();
            for piece in rects {
                pieces.clear();
                damage::subtract::<crate::memory::Heap>(&piece, &hole, &mut pieces);
                next.extend(pieces.iter().copied().filter(|piece| !damage::is_empty(piece)));
            }
            rects = next;
        }
        rects
    };
    if frame.full && !frame.moves.is_empty() {
        return Err(format!("a full frame moves pixels: {:?}", frame.moves));
    }
    // The moves read and land on the canvas, and land apart.
    let canvas = graph.viewport_px();
    for (i, m) in frame.moves.iter().enumerate() {
        if !damage::includes_rect(&canvas, &m.src) || !damage::includes_rect(&canvas, &m.dst()) {
            return Err(format!("move {m:?} reaches off the canvas {canvas:?}"));
        }
        if let Some(n) = frame.moves[..i].iter().find(|n| damage::intersects(&n.dst(), &m.dst())) {
            return Err(format!("moves {n:?} and {m:?} land on the same pixels"));
        }
    }
    if !frame.full {
        let (old_free, new_free) = unmatched(&old_shown, &new_shown);
        let free = old_shown.iter().zip(&old_free).chain(new_shown.iter().zip(&new_free)).filter(|(_, free)| **free).map(|(unit, _)| unit.footprint);
        for footprint in free {
            // The footprint outside the damage and every move's landing.
            let outside = less(vec![footprint], &mut frame.damage.iter().copied().chain(frame.moves.iter().map(|m| m.dst())));
            for piece in outside {
                match tiles {
                    None => check_cells(&old_shown, &new_shown, &piece, graph.scale)?,
                    // A layer: only the pixels of tiles it kept.
                    Some((held, now)) => {
                        for tile in now.iter().filter(|t| held.contains(t)).map(|&t| tile_rect(t)) {
                            let part = damage::intersection(&piece, &tile);
                            if !damage::is_empty(&part) {
                                check_cells(&old_shown, &new_shown, &part, graph.scale)?;
                            }
                        }
                    }
                }
            }
        }
        // A tile held anew starts clear: outside the damage, nothing in
        // it paints.
        if let Some((held, now)) = tiles {
            for tile in now.iter().filter(|t| !held.contains(t)).map(|&t| tile_rect(t)) {
                for piece in less(vec![tile], &mut frame.damage.iter().copied()) {
                    check_cells(&[], &new_shown, &piece, graph.scale).map_err(|e| format!("new tile {tile:?}: {e}"))?;
                }
            }
        }
        // Where a move lands, outside the damage: the old frame moved.
        for m in frame.moves {
            for piece in less(vec![m.dst()], &mut frame.damage.iter().copied()) {
                check_moved_cells(&old_shown, &new_shown, &piece, m.by, graph.scale)?;
            }
        }
    }
    for (rect, pass) in frame.damage.iter().zip(frame.passes) {
        let replayed: Vec<Drawn> = scene_units(pass);
        let drawn = |unit: &ModelUnit| (unit.op.clone(), unit.glyph, unit.clips.clone());
        let start = new.iter().rposition(|unit| damage::includes_rect(&unit.opaque, rect) && !damage::is_empty(&unit.opaque)).unwrap_or(0);
        let needed: Vec<_> = new[start..].iter().filter(|unit| damage::intersects(&unit.footprint, rect)).map(drawn).collect();
        let all: Vec<_> = new.iter().map(drawn).collect();
        if let Err(i) = subsequence(&replayed, &all) {
            return Err(format!("pass {rect:?} replays {:?}, not in the frame's order", replayed[i]));
        }
        if let Err(i) = subsequence(&needed, &replayed) {
            return Err(format!("pass {rect:?} misses {:?}", needed[i]));
        }
    }
    Ok(())
}

/// A layer tile's pixels, in the layer's space.
fn tile_rect((x, y): (i32, i32)) -> IRect {
    let t = crate::tiles::TILE;
    IRect { x0: x * t, y0: y * t, x1: (x + 1) * t, y1: (y + 1) * t }
}

/// Within `piece`, outside the damage, compare the stacks of every cell the
/// units' edges cut it into.
fn check_cells(old: &[&ModelUnit], new: &[&ModelUnit], piece: &IRect, scale: f32) -> Result<(), String> {
    let (mut xs, mut ys) = (vec![piece.x0, piece.x1], vec![piece.y0, piece.y1]);
    for unit in old.iter().chain(new) {
        if !damage::intersects(&unit.footprint, piece) {
            continue;
        }
        for rect in [unit.footprint, unit.opaque] {
            xs.extend([rect.x0, rect.x1].into_iter().filter(|&x| piece.x0 < x && x < piece.x1));
            ys.extend([rect.y0, rect.y1].into_iter().filter(|&y| piece.y0 < y && y < piece.y1));
        }
    }
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    for pair in ys.windows(2) {
        let (y, y1) = (pair[0], pair[1]);
        let (old_row, new_row) = (band(old, y), band(new, y));
        for pair in xs.windows(2) {
            let (x, x1) = (pair[0], pair[1]);
            let (a, b) = (stack(old_row.iter().copied(), x, y), stack(new_row.iter().copied(), x, y));
            if !same_cell(&a, &b, IRect { x0: x, y0: y, x1, y1 }, scale) {
                return Err(format!("pixel ({x}, {y}) outside the damage changes: {a:?} vs {b:?}"));
            }
        }
    }
    Ok(())
}
