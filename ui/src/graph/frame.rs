//! Painting. Each element caches its segment: its own paint operations in
//! its content space (logical coordinates before the scroll offsets of the
//! scroll containers around it), with device-pixel footprints, glyph by
//! glyph for text, and the opaque interiors of solid fills. A [`Place`]
//! maps a segment onto the canvas: an integer device-pixel shift (minus
//! those scroll offsets) and the ancestors' clips.
//!
//! A frame recomputes the segments of elements that changed and diffs them
//! against the cached ones, operation by operation and glyph by glyph: only
//! what differs is damaged. A solid fill replaced by a fill of the same
//! color damages only what lies outside both interiors. Damage that an
//! unchanged opaque fill painted later covers is dropped. Scrolling moves a
//! container's content space and damages its visible region, without
//! recomputing anything inside. Damage rectangles then widen until none
//! cuts through an antialiased edge (Chromium rasterizes a path that its
//! clip cuts slightly differently). Each replays, in paint order, the
//! operations meeting it, starting from the last one that paints all of it
//! opaquely; subtrees whose extent misses it are skipped, and long child
//! lists are searched through an index of their extents.
//!
//! Diff, occlusion and widening use functions verified in place in
//! `crate::plan`. The incremental child index is checked against the
//! verified flat reference in `crate::prune` by the index tests.
//!
//! `ui/proofs/repaint.rs` proves, with Verus, that the canvas then equals a
//! full repaint at every pixel, given premises that `check_frame` tests
//! against a fresh full paint and `wasm-demo/headless/pixels.html` tests in a
//! browser.
//!
//! The stages, in the order `Graph::paint_frame` runs them, each in its
//! module with its invariants at its top:
//!
//! | Stage | Module |
//! | --- | --- |
//! | Whole-pixel moves taken, pixels moved where they can be | `moves` |
//! | Dirty elements' segments recomputed and diffed; waiting ones woken | `recompute` |
//! | Building a segment; footprints and opaque interiors | `compute`, `segment` |
//! | Where segments land: places, clips, transforms | `place`, `geometry` |
//! | Candidate damage occluded by later opaque fills | `occlusion` |
//! | Damage widened, passes emitted in paint order | `emit` |
//! | Long child lists searched through an index | `index` |
//! | Update flashes recorded | `flashes` |
//! | Layers chosen and composited | `super::compositor` |
//! | The frame checked against a full paint (std) | `check` |

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::{El, Graph, Node};
use crate::damage::{self, IRect};
use crate::paint::{Bounds, CanvasOp, PaintOp, PathCommand, Scene};
use crate::style::{Background, Decoration, NodeKind, ResolvedText, Rgba, TextAlign};
use crate::text::{GlyphPlanes, TextFormat, TextSystem};
use alloc::rc::Rc;
use super::{ElView, Elements};
use super::elements::Move;
use craft_flat::declare::{Lu, XyRect};

#[cfg(feature = "std")]
mod check;
#[cfg(feature = "std")]
pub(crate) use check::{FullPaint, check_composite, check_flashes, check_frame};

mod segment;
#[allow(unused_imports)]
pub(crate) use self::segment::*;
mod compute;
#[allow(unused_imports)]
pub(crate) use self::compute::*;
mod geometry;
#[allow(unused_imports)]
pub(crate) use self::geometry::*;
mod place;
#[allow(unused_imports)]
pub(crate) use self::place::*;
mod recompute;
#[allow(unused_imports)]
pub(crate) use self::recompute::*;
mod flashes;
#[allow(unused_imports)]
pub(crate) use self::flashes::*;
mod emit;
#[allow(unused_imports)]
pub(crate) use self::emit::*;
mod occlusion;
#[allow(unused_imports)]
pub(crate) use self::occlusion::*;
mod moves;
#[allow(unused_imports)]
pub(crate) use self::moves::*;
mod index;
#[allow(unused_imports)]
pub(crate) use self::index::*;

/// Pixels a frame copies on the canvas before its passes: those `src`
/// holds land `by` device pixels on, at `dst()`. All of a frame's moves
/// read the canvas as the last frame left it (a renderer copies through a
/// scratch texture), and their destinations are disjoint. Translation
/// acting on the canvas (docs/history/FAMILIES_UI.md §4.4): what lies there is the last
/// frame's paint of rows that only moved, so it is this frame's paint of
/// them (`proofs/repaint.rs`, `moved_repaint_is_full_repaint`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelMove {
    /// The device-pixel rectangle the pixels are copied from.
    pub src: IRect,
    /// How far they move, in device pixels.
    pub by: (i32, i32),
}

impl PixelMove {
    /// Where the pixels land.
    pub fn dst(&self) -> IRect {
        shifted(self.src, self.by)
    }
}

/// A frame for the canvas: the damage it repaints and, for each damage
/// rectangle, the operations it replays there, in paint order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// Pixels to move first (`PixelMove`); empty unless
    /// `debug::set_pixel_moves` is on.
    pub moves: Vec<PixelMove>,
    /// Device-pixel rectangles. The frame clears each to the background and
    /// replays its pass inside it; the canvas keeps every other pixel.
    pub damage: Vec<IRect>,
    /// One scene per damage rectangle.
    pub passes: Vec<Scene>,
    /// Whether the damage is the whole canvas.
    pub full: bool,
    /// With compositing on: the composited layers, in the order to
    /// composite them over the canvas after its passes.
    pub layers: Vec<super::compositor::LayerFrame>,
    /// Layers gone since the last frame: their tiles can go.
    pub retired: Vec<u32>,
    /// Compositing is on: the renderer keeps the canvas's passes in a
    /// texture of its own and shows the canvas with the layers over it,
    /// composited again within `composite`.
    pub composited: bool,
    /// With compositing on: the device-pixel rectangles where the canvas and its layers are composited again.
    pub composite: Vec<IRect>,
}

impl Frame {
    /// The root passes with shifts folded into the coordinates
    /// (`Scene::resolved`) for comparison against a full paint.
    pub fn resolved(mut self, scale: f32) -> Frame {
        for pass in &mut self.passes {
            *pass = pass.resolved(scale);
        }
        self
    }

    /// How many operations the passes replay.
    pub fn ops(&self) -> usize {
        self.passes.iter().map(|pass| pass.ops.len()).sum()
    }
}

/// What a dirty element needs at the next frame.
pub(crate) use crate::invalidation::dirty;

/// Damage from a segment diff, which a later unchanged opaque fill can
/// cover.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Candidate {
    pub rect: IRect,
    pub el: El,
    /// The layer it paints in (`None`: the root).
    pub layer: Option<u16>,
}

impl Graph<'_> {
    /// One frame: the moves taken, the dirty segments recomputed and
    /// diffed, the candidates occluded and the damage widened (or, for a
    /// full frame, the canvas), the passes emitted, the layers composited
    /// and the flashes recorded. The stages are in this module's table.
    pub(crate) fn paint_frame(&mut self) -> Frame {
        set_frame_scale(self.scale);
        let _paint = crate::stages::span("paint");
        self.flush_texts();
        let s_pre = crate::stages::span("paint.pre");
        // Frames change meaning when transforms come or all go: what paint
        // keeps is in the old ones.
        if self.framed != framed() {
            self.framed = framed();
            self.full_repaint = true;
        }
        self.take_moved();
        self.demand_rect = self.demand();
        let theme = crate::theme::current_theme();
        if !self.painted_theme.as_ref().is_some_and(|painted| alloc::rc::Rc::ptr_eq(painted, &theme)) {
            self.painted_theme = Some(theme);
            self.full_repaint = true;
        }
        self.frame += 1;
        let canvas = self.viewport_px();
        // The canvas needs every pixel after a resize, including previously
        // clipped pixels. The segments are cached in content space, so
        // unchanged ones can be replayed through the new viewport directly.
        let rebuild = core::mem::take(&mut self.full_repaint);
        let full = core::mem::take(&mut self.canvas_cleared) || rebuild;
        let mut scratch = Scratch { full, flash: self.flash_active(), ..Scratch::default() };
        // Concentric corners follow the layout just solved.
        self.resolve_concentric();
        // Which layers composite this frame, before anything paints.
        self.update_layers();
        // Evaluate waiting segments in the same layer space as recompute.
        // A resize can demote a layer until its backdrop is repainted.
        self.wake_stale();
        drop(s_pre);
        let s_rc = crate::stages::span("paint.recompute");
        if rebuild {
            for el in core::mem::take(&mut self.dirty) {
                if let Some(data) = self.data_mut(el) {
                    data.queued = 0;
                }
            }
            let body = self.body;
            self.recompute(body, &Inherited::root(), &Place::root(canvas), None, true, &mut scratch);
        } else {
            self.recompute_dirty(&mut scratch);
        }
        drop(s_rc);
        { let _s = crate::stages::span("paint.bounds"); self.settle_bounds(); }
        // The layers were chosen from the last frame's segments: a scroll
        // layer's backdrop is the color the flat frame shows behind it, which
        // this frame may have changed (a theme switch, a page background).
        // Choose again from the new ones; elements the new choice dirties
        // (effect roots coming or going) repaint in this frame too.
        if self.compositing && (full || !self.candidates.is_empty() || !self.damage.is_empty()) && self.backdrops_changed() {
            self.update_layers();
            self.wake_stale();
            scratch.full = false;
            self.recompute_dirty(&mut scratch);
            self.settle_bounds();
        }
        let s_dmg = crate::stages::span("paint.damage");
        if full {
            self.candidates.clear();
            self.damage.clear();
            self.damage.push(canvas);
            for layer in &mut self.compositor.layers {
                layer.damage.clear();
            }
            // Everything repaints: kept tiles of sleeping layers are stale.
            for layer in core::mem::take(&mut self.compositor.dormant) {
                self.compositor.retired.push(layer.id);
            }
        } else {
            let candidates = core::mem::take(&mut self.candidates);
            for index in core::iter::once(None).chain((0..self.compositor.layers.len()).map(Some)) {
                let tag = index.map(|i| i as u16);
                let damaged = index.map_or(&self.damage, |i| &self.compositor.layers[i].damage);
                // Occlusion only trims candidates. An unconditional damage
                // rectangle already covering one makes that walk redundant.
                let mine: Vec<Candidate> = candidates.iter().filter(|c| {
                    c.layer == tag && !damaged.iter().any(|rect| damage::includes_rect(rect, &c.rect))
                }).cloned().collect();
                if mine.is_empty() { continue; }
                let scope = self.scope_of(index);
                let bounds = if index.is_some() { UNCLIPPED } else { canvas };
                for candidate in self.occlude_in(mine, &scope, bounds) {
                    self.add_layer_damage(index, candidate.rect);
                }
            }
            // Pixels outside the canvas do not exist.
            let damage = core::mem::take(&mut self.damage);
            for rect in damage {
                let rect = damage::intersection(&rect, &canvas);
                if !damage::is_empty(&rect) {
                    damage::add_damage::<crate::memory::Heap>(&mut self.damage, rect);
                }
            }
            let scope = self.scope_of(None);
            self.widen_damage(canvas, &scope);
        }
        drop(s_dmg);
        let s_emit = crate::stages::span("paint.emit");
        let damage = core::mem::take(&mut self.damage);
        let scope = self.scope_of(None);
        let passes = self.emit_in(&damage, &scope, canvas);
        drop(s_emit);
        let _s = crate::stages::span("paint.post");
        let (layers, composite) = if self.compositing { self.layer_frames(&damage, full) } else { (Vec::new(), Vec::new()) };
        let retired = core::mem::take(&mut self.compositor.retired);
        self.extents_epoch = self.geometry_epoch;
        // An effect layer paints flat again a few frames after its last
        // change: keep frames coming until then.
        // (Layers kept for an open overlay stay without frames: only those
        // still timing out need the next ones.)
        let frame = self.frame;
        self.paint_dirty = self.compositor.needs_frames(frame);
        // A full frame repaints everything: nothing to move.
        let moves = if full { self.moves.clear(); Vec::new() } else { core::mem::take(&mut self.moves) };
        // The frame the flashes turned on in flashes whole if what went
        // before they did went unrecorded (a menu closing as its choice
        // turns them on).
        let unrecorded = core::mem::take(&mut self.win.removed_unflashed);
        self.record_flashes(full || (crate::graph::take_flash_turned_on() && unrecorded), canvas);
        Frame { moves, damage, passes, full, layers, retired, composited: self.compositing, composite }
    }
}
