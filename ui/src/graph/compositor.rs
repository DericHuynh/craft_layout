//! Compositing, as Chromium's compositor does it. Parts of the page that
//! move as a whole paint into layers kept as tiles between frames, and a
//! frame moves the layers instead of repainting what is in them:
//!
//! - a **scroll layer** holds a scroll container's children; scrolling it
//!   moves where the layer lands and rasters only tiles coming into view;
//! - an **effect layer** holds an element whose opacity is changing (a
//!   dialog and its backdrop fading in) with its subtree, painted without
//!   that opacity; the compositor applies it. When the element stops
//!   changing for a few frames it paints flat again.
//!
//! The canvas (the root layer) paints everything else; with compositing on
//! the renderer keeps it in a texture of its own and each frame composites
//! the root and the layers, in order, within `Frame::composite`.
//!
//! A layer's space is the canvas's with the scroll offsets of composited
//! containers around it (and a scroll layer's own) at zero and no clips
//! around it: the same segments, placed without those shifts. Its damage,
//! occlusion and passes come from the same walks as the canvas's, scoped to
//! it (`frame::WalkScope`).
//!
//! Composited scrolling is exact: a frame equals the flat frame pixel for
//! pixel, because a container composites only when that holds (see
//! `eligible`) and the renderer moves operations by whole pixels exactly
//! (`PaintOp::Shift`). An effect layer in motion is composited as Chromium
//! does, its opacity applied to the layer as a whole; once it settles it
//! paints flat, exactly as without compositing.
//!
//! The parts, each on its own:
//!
//! - `Layer` holds what every layer has, and `LayerKind` what only one kind
//!   has; each rule that differs by kind is one `match` on it (`footprint`,
//!   `ahead`, `can_sleep`, `settled`, ...).
//! - `Compositor` is the state kept between frames: the layers, the
//!   sleeping ones, the fading elements and where each layer showed.
//! - `LayerChange::between` decides, from the last frame's layers and this
//!   frame's choice alone, which layers carry over (and keep their tiles),
//!   which wake from sleep, which enter and which go; `update_layers`
//!   applies it.
//! - `crate::tiles::retile` keeps a layer's tiles and their damage, a
//!   kernel verified with Verus (`ui/proofs/repaint.rs`).

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::frame::{self, Place, WalkScope, dirty};
use super::{El, Graph, Node};
use crate::damage::{self, IRect};
use crate::paint::Scene;
use crate::style::Rgba;

use crate::tiles::tile_rect;

/// Frames an element keeps its effect layer after its opacity last changed.
const LINGER: u64 = 3;

/// At most this many scroll layers sleep with their tiles.
const SLEEPERS: usize = 4;

const CLEAR: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

/// What a layer is, with what only that kind holds.
#[derive(Clone, Debug)]
pub(crate) enum LayerKind {
    Scroll(ScrollLayer),
    Effect(EffectLayer),
}

/// A scroll container's children.
#[derive(Clone, Debug)]
pub(crate) struct ScrollLayer {
    /// The solid color the flat frame shows behind its children: what its
    /// tiles start as.
    pub backdrop: Rgba,
    /// The scroll layer it lies in, if not the root.
    pub parent: Option<usize>,
    /// The axes it scrolls along: it rasters ahead along them.
    pub axes: (bool, bool),
}

/// An element whose opacity or translation is changing, with its subtree.
#[derive(Clone, Debug)]
pub(crate) struct EffectLayer {
    /// Where its content can paint in its space. Chosen from the last
    /// frame's ink (its clip, for a root mounted this frame, which has
    /// none), and set from this frame's after its recompute
    /// (`settle_bounds`).
    pub bounds: IRect,
    /// It is one color over whole pixels (see `Composite::Solid`), in its
    /// space.
    pub solid: Option<(Rgba, IRect)>,
    /// It composites because it paints over a scroll layer's scrollport
    /// (an overlap layer), not because it fades: it stays at opacity 1
    /// where it was laid out, so it composites settled, exactly as painted.
    pub overlap: bool,
}

/// How the compositor draws a layer whose root's scale or rotation is
/// changing (an element zooming or turning): a point `p` of the layer's
/// space lands at `origin + M (p - origin)` on the canvas, then the layer's
/// offset, where `matrix` is `M` as `[a, b, c, d]` (`x' = a x + c y`,
/// `y' = b x + d y`). Its tiles hold the root's subtree untransformed and are
/// sampled with filtering, as Chromium composites such an animation; once
/// it is back at none the layer settles and the frame is exact again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerTransform {
    pub matrix: [f32; 4],
    /// In the layer's space, device pixels.
    pub origin: [f32; 2],
}

impl LayerTransform {
    /// Where the layer point `(x, y)` lands on the canvas with `offset`.
    pub fn point(&self, x: f32, y: f32, offset: (i32, i32)) -> (f32, f32) {
        let [a, b, c, d] = self.matrix;
        let (dx, dy) = (x - self.origin[0], y - self.origin[1]);
        (self.origin[0] + a * dx + c * dy + offset.0 as f32, self.origin[1] + b * dx + d * dy + offset.1 as f32)
    }

    /// The whole canvas pixels `r` (layer space) reaches with `offset`: the
    /// bounds of its corners.
    pub fn covering(&self, r: &IRect, offset: (i32, i32)) -> IRect {
        if damage::is_empty(r) {
            return IRect::default();
        }
        bounds_of([(r.x0, r.y0), (r.x1, r.y0), (r.x0, r.y1), (r.x1, r.y1)].map(|(x, y)| self.point(x as f32, y as f32, offset)))
    }

    /// The whole layer pixels that land in `r` (canvas) with `offset`.
    pub fn source(&self, r: &IRect, offset: (i32, i32)) -> IRect {
        if damage::is_empty(r) {
            return IRect::default();
        }
        let [a, b, c, d] = self.matrix;
        let det = a * d - b * c;
        let (ia, ib, ic, id) = (d / det, -b / det, -c / det, a / det);
        let back = |x: i32, y: i32| {
            let (dx, dy) = (x as f32 - offset.0 as f32 - self.origin[0], y as f32 - offset.1 as f32 - self.origin[1]);
            (self.origin[0] + ia * dx + ic * dy, self.origin[1] + ib * dx + id * dy)
        };
        bounds_of([back(r.x0, r.y0), back(r.x1, r.y0), back(r.x0, r.y1), back(r.x1, r.y1)])
    }
}

/// The whole pixels covering four points.
fn bounds_of(points: [(f32, f32); 4]) -> IRect {
    let fold = |pick: fn(&(f32, f32)) -> f32, min: bool| points.iter().map(pick).fold(if min { f32::INFINITY } else { f32::NEG_INFINITY }, |acc, v| if min { acc.min(v) } else { acc.max(v) });
    let clamp = |v: f32| v.clamp(-(crate::space::LIMIT as f32), crate::space::LIMIT as f32) as i32;
    IRect {
        x0: clamp(libm::floorf(fold(|p| p.0, true))),
        y0: clamp(libm::floorf(fold(|p| p.1, true))),
        x1: clamp(libm::ceilf(fold(|p| p.0, false))),
        y1: clamp(libm::ceilf(fold(|p| p.1, false))),
    }
}

/// A layer, as kept between frames.
#[derive(Clone, Debug)]
pub(crate) struct Layer {
    /// The scroll container, or the effect's root.
    pub el: El,
    /// The id the renderer keys its tiles by; never reused. Given when the
    /// layer enters (`update_layers`); 0 until then.
    pub id: u32,
    /// Raster damage in the layer's space, for the next frame.
    pub damage: Vec<IRect>,
    /// The tiles holding pixels (tile coordinates), sorted.
    pub tiles: Vec<(i32, i32)>,
    /// The shift from its space to the canvas, and where it may show on the
    /// canvas.
    pub offset: (i32, i32),
    pub clip: IRect,
    /// The opacity it is composited at.
    pub alpha: f32,
    /// An effect layer whose root is scaled or rotated: drawn through that
    /// about its transform origin, before the offset.
    pub transform: Option<LayerTransform>,
    /// The place its content starts from: for a scroll layer its
    /// container's children's, for an effect layer its root's own; without
    /// the shifts of composited containers or the clips around it.
    pub place: Place,
    pub kind: LayerKind,
}

impl Layer {
    fn new(el: El, offset: (i32, i32), clip: IRect, alpha: f32, place: Place, kind: LayerKind) -> Layer {
        Layer { el, id: 0, damage: Vec::new(), tiles: Vec::new(), offset, clip, alpha, transform: None, place, kind }
    }

    pub(crate) fn is_effect(&self) -> bool {
        matches!(self.kind, LayerKind::Effect(_))
    }

    pub(crate) fn is_scroll(&self) -> bool {
        matches!(self.kind, LayerKind::Scroll(_))
    }

    /// What its tiles start as, and each pass clears to: a scroll layer's
    /// backdrop (opaque), clear for an effect layer.
    pub(crate) fn clear(&self) -> Rgba {
        match &self.kind {
            LayerKind::Scroll(scroll) => scroll.backdrop,
            LayerKind::Effect(_) => CLEAR,
        }
    }

    /// Where its content can paint in its space (everything for a scroll
    /// layer).
    pub(crate) fn bounds(&self) -> IRect {
        match &self.kind {
            LayerKind::Scroll(_) => frame::UNCLIPPED,
            LayerKind::Effect(effect) => effect.bounds,
        }
    }

    /// The layer it lies in, if not the root.
    pub(crate) fn parent(&self) -> Option<usize> {
        match &self.kind {
            LayerKind::Scroll(scroll) => scroll.parent,
            LayerKind::Effect(_) => None,
        }
    }

    /// The color it is all of, and where (in its space).
    pub(crate) fn solid(&self) -> Option<(Rgba, IRect)> {
        match &self.kind {
            LayerKind::Scroll(_) => None,
            LayerKind::Effect(effect) => effect.solid,
        }
    }

    /// Where `r` (its space) lands on the canvas: the whole pixels it
    /// covers there.
    fn to_canvas(&self, r: &IRect) -> IRect {
        match &self.transform {
            Some(transform) => transform.covering(r, self.offset),
            None => shifted(r, self.offset),
        }
    }

    /// The pixels of its space that land in `r` on the canvas.
    fn from_canvas(&self, r: &IRect) -> IRect {
        match &self.transform {
            Some(transform) => transform.source(r, self.offset),
            None => shifted(r, (-self.offset.0, -self.offset.1)),
        }
    }

    /// Where it shows on the canvas, as of when it was chosen: an effect
    /// layer where it is and where it was laid out (its ink holds its
    /// translation and scale until its subtree repaints as a layer).
    fn footprint(&self) -> IRect {
        match &self.kind {
            LayerKind::Scroll(_) => self.clip,
            LayerKind::Effect(effect) => damage::intersection(&damage::union(&effect.bounds, &self.to_canvas(&effect.bounds)), &self.clip),
        }
    }

    /// How far beyond `view` (its space) it rasters on each axis: a scroll
    /// layer half a view along each axis it scrolls; tiles another half
    /// further out are kept.
    fn ahead(&self, view: &IRect) -> (i32, i32) {
        match &self.kind {
            LayerKind::Scroll(ScrollLayer { axes: (x, y), .. }) => (if *x { (view.x1 - view.x0) / 2 } else { 0 }, if *y { (view.y1 - view.y0) / 2 } else { 0 }),
            LayerKind::Effect(_) => (0, 0),
        }
    }

    /// A settled effect layer: opacity 1, one color nowhere, where it was
    /// laid out (its space is the canvas's). It composites in one blend, as
    /// painting it directly would (`LayerFrame::interior`).
    fn settled(&self) -> bool {
        match &self.kind {
            LayerKind::Scroll(_) => false,
            LayerKind::Effect(effect) => effect.solid.is_none() && self.alpha == 1.0 && self.offset == (0, 0) && self.transform.is_none() && self.place.shift == (0, 0),
        }
    }
}

/// What `LayerChange::between` needs of a layer.
pub(crate) trait Matching {
    /// The same element, composited the same way.
    fn same_layer(&self, other: &Self) -> bool;
    /// Pixels painted in `self`'s space are true in `next`'s.
    fn same_space(&self, next: &Self) -> bool;
    /// It may sleep with its tiles when it stops compositing, and wake with
    /// them.
    fn can_sleep(&self) -> bool;
}

impl Matching for Layer {
    fn same_layer(&self, other: &Self) -> bool {
        self.el == other.el && core::mem::discriminant(&self.kind) == core::mem::discriminant(&other.kind)
    }

    fn same_space(&self, next: &Self) -> bool {
        self.place.shift == next.place.shift && self.clear() == next.clear() && self.parent() == next.parent()
    }

    /// A top-level scroll layer.
    fn can_sleep(&self) -> bool {
        match &self.kind {
            LayerKind::Scroll(scroll) => scroll.parent.is_none(),
            LayerKind::Effect(_) => false,
        }
    }
}

/// Where a chosen layer comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// It composited last frame too, as layer `prev`; with `tiles`, its
    /// tiles and damage carry over.
    Kept { prev: usize, tiles: bool },
    /// It slept as dormant layer `dormant` and composites again; with
    /// `tiles`, the tiles it slept with and the damage it gathered carry
    /// over.
    Woken { dormant: usize, tiles: bool },
    /// It composites for the first time.
    Entered,
}

/// How this frame's layers follow the last frame's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LayerChange {
    /// For each chosen layer, in order.
    pub sources: Vec<Source>,
    /// The last frame's layers that go, ascending.
    pub gone: Vec<usize>,
}

impl LayerChange {
    /// From the last frame's layers `prev`, the sleeping ones and this
    /// frame's choice `next`. A layer carries over when the same layer
    /// composited last frame; else one that can sleep wakes when it sleeps;
    /// else it enters. Its tiles carry over when its space is the same.
    pub(crate) fn between<L: Matching>(prev: &[L], dormant: &[L], next: &[L]) -> LayerChange {
        let mut used = vec![false; prev.len()];
        let mut woken = vec![false; dormant.len()];
        let sources = next
            .iter()
            .map(|layer| {
                if let Some(i) = (0..prev.len()).find(|&i| !used[i] && prev[i].same_layer(layer)) {
                    used[i] = true;
                    Source::Kept { prev: i, tiles: prev[i].same_space(layer) }
                } else if layer.can_sleep()
                    && let Some(d) = (0..dormant.len()).find(|&d| !woken[d] && dormant[d].same_layer(layer))
                {
                    woken[d] = true;
                    Source::Woken { dormant: d, tiles: dormant[d].same_space(layer) }
                } else {
                    Source::Entered
                }
            })
            .collect();
        let gone = (0..prev.len()).filter(|&i| !used[i]).collect();
        LayerChange { sources, gone }
    }
}

/// Where a layer was composited last frame.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shown {
    offset: (i32, i32),
    clip: IRect,
    alpha: f32,
    transform: Option<LayerTransform>,
    /// Where it showed on the canvas.
    at: IRect,
}

/// The compositor's state, kept between frames.
pub(crate) struct Compositor {
    /// This frame's layers, in composite order: scroll layers (outer
    /// first), then effect layers in paint order.
    pub layers: Vec<Layer>,
    /// Scroll layers not composited for now (something paints over their
    /// scrollport, as a settled dialog's backdrop does), kept with their
    /// tiles: changes inside them still damage their own space, so when
    /// they composite again only that re-rasters.
    pub dormant: Vec<Layer>,
    /// Layers dropped since the last frame, by id.
    pub retired: Vec<u32>,
    /// Where each layer (by id) was composited last frame.
    shown: hashbrown::HashMap<u32, Shown>,
    /// Where the canvas must be composited again next frame beyond its own
    /// damage (layers that went).
    damage: Vec<IRect>,
    /// Elements whose opacity alone changed, and the frame until which they
    /// may stay effect layers.
    fading: Vec<(El, u64)>,
    /// Last frame's overlap layers' roots: tried first this frame.
    overlaps: Vec<El>,
    next_id: u32,
}

impl Compositor {
    pub(crate) fn new() -> Compositor {
        // Id 0 is the canvas's own target.
        Compositor { layers: Vec::new(), dormant: Vec::new(), retired: Vec::new(), shown: hashbrown::HashMap::new(), damage: Vec::new(), fading: Vec::new(), overlaps: Vec::new(), next_id: 1 }
    }

    /// The roots of this frame's effect layers, in composite order.
    pub(crate) fn effect_roots(&self) -> impl Iterator<Item = El> + '_ {
        self.layers.iter().filter(|layer| layer.is_effect()).map(|layer| layer.el)
    }

    /// The containers of this frame's scroll layers, outer ones first.
    pub(crate) fn scroll_containers(&self) -> impl Iterator<Item = El> + '_ {
        self.layers.iter().filter(|layer| layer.is_scroll()).map(|layer| layer.el)
    }

    /// The index of `el`'s scroll layer, if it has one.
    pub(crate) fn scroll_of(&self, el: El) -> Option<usize> {
        self.layers.iter().position(|layer| layer.is_scroll() && layer.el == el)
    }

    /// The index of `el`'s effect layer, if it has one.
    pub(crate) fn effect_of(&self, el: El) -> Option<usize> {
        self.layers.iter().position(|layer| layer.is_effect() && layer.el == el)
    }

    /// `el` may stay an effect layer until frame `until`.
    fn fade_until(&mut self, el: El, until: u64) {
        match self.fading.iter_mut().find(|f| f.0 == el) {
            Some(f) => f.1 = until,
            None => self.fading.push((el, until)),
        }
    }

    /// Whether the frames after `frame` must come without other changes:
    /// a fading element is still timing out, or an effect layer outlived
    /// its fading (it paints flat again next frame). Layers kept for an
    /// open overlay, and overlap layers, stay without frames.
    pub(crate) fn needs_frames(&self, frame: u64) -> bool {
        self.fading.iter().any(|f| f.1 > frame)
            || self.layers.iter().any(|layer| matches!(layer.kind, LayerKind::Effect(EffectLayer { overlap: false, .. })) && !self.fading.iter().any(|f| f.0 == layer.el))
    }

    fn take_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
}

/// Whether a scroll container composites (`Graph::eligible`).
enum Choice {
    Layer(Layer),
    /// Only these elements, painted over its scrollport, keep it flat.
    Covered(Vec<El>),
    Flat,
}

/// What the flat frame shows behind a container's children (`Graph::backdrop`).
enum Backdrop {
    /// One opaque color, and nothing painted after them reaches into the
    /// scrollport.
    Clean(Rgba),
    /// One opaque color, but these elements painted after them reach into it.
    Covered(Vec<El>),
    None,
}

fn roots_of(layers: &[Layer]) -> Vec<El> {
    layers.iter().map(|layer| layer.el).collect()
}

/// What an ancestor does to the place of what lies inside it
/// (`Graph::place_through`).
enum Through {
    /// It cannot be composited across.
    Refuse,
    /// Its children's place.
    Pass,
    /// A layer starts at it: this place.
    Into(Place),
}

fn shifted(r: &IRect, (dx, dy): (i32, i32)) -> IRect {
    crate::space::shifted(&crate::space::bounded(r), dx, dy)
}

/// An ancestor a layer can lie under: shown, not rotated, no group opacity.
fn flat(data: &Node) -> bool {
    !frame::rotates(data) && data.style.opacity >= 1.0 && Graph::visible(data)
}

impl Graph<'_> {
    /// The index of `el`'s scroll layer when `el` is a composited scroll
    /// container.
    pub(crate) fn layer_of_container(&self, el: El) -> Option<usize> {
        if self.compositor.layers.is_empty() {
            return None;
        }
        self.compositor.scroll_of(el)
    }

    /// The index of `el`'s effect layer when `el` is a composited effect root.
    pub(crate) fn effect_layer_of(&self, el: El) -> Option<usize> {
        if self.compositor.layers.is_empty() || !self.data(el).is_some_and(|data| data.effect_root) {
            return None;
        }
        self.compositor.effect_of(el)
    }

    /// The walk scope of layer `index` (`None`: the root layer).
    pub(crate) fn scope_of(&self, index: Option<usize>) -> WalkScope {
        let cut = self.compositor.scroll_containers().collect();
        let hidden = self.compositor.effect_roots().collect();
        match index {
            None => WalkScope { start: self.body, layer_place: None, skip_own: false, cut, hidden },
            Some(i) => {
                let layer = &self.compositor.layers[i];
                WalkScope { start: layer.el, layer_place: Some(layer.place.clone()), skip_own: layer.is_scroll(), cut, hidden }
            }
        }
    }

    /// The place a layer's content starts from: `place` without the clips
    /// around it.
    fn layer_place(place: &Place) -> Place {
        Place {
            shift: place.shift,
            clip: frame::UNCLIPPED,
            interior: frame::UNCLIPPED,
            clips: alloc::rc::Rc::from(Vec::new()),
            matrix: None,
            base: (0, 0),
            origin: place.origin,
        }
    }

    /// The place `el`'s own box starts from, its ancestors walked outermost
    /// first from `start`: each passes its children's place on, unless
    /// `step` refuses it or starts a layer at it. `None` when refused or an
    /// ancestor is gone.
    fn place_through(&self, el: El, start: Place, mut step: impl FnMut(El, &Node) -> Through) -> Option<Place> {
        let mut place = start;
        for ancestor in self.chain(el) {
            let data = self.data(ancestor)?;
            place = match step(ancestor, data) {
                Through::Refuse => return None,
                Through::Pass => frame::child_place(&self.tree, ancestor, data, &place, self.scale),
                Through::Into(at) => at,
            };
        }
        Some(place)
    }

    /// The dormant scroll layer `el` lies in (strictly inside its
    /// container), and `el`'s place in that layer's space.
    pub(crate) fn dormant_context(&self, el: El) -> Option<(usize, Place)> {
        let dormant = &self.compositor.dormant;
        if dormant.is_empty() {
            return None;
        }
        let mut found: Option<(usize, Place)> = None;
        for ancestor in self.chain(el) {
            let data = self.data(ancestor)?;
            match &mut found {
                Some((_, p)) => *p = frame::child_place(&self.tree, ancestor, data, p, self.scale),
                None => {
                    if let Some(d) = dormant.iter().position(|l| l.el == ancestor) {
                        found = Some((d, dormant[d].place.clone()));
                    }
                }
            }
        }
        found
    }

    /// Add damage to dormant layer `d`, in its space.
    pub(crate) fn add_dormant_damage(&mut self, d: usize, rect: IRect) {
        if let Some(layer) = self.compositor.dormant.get_mut(d)
            && !damage::is_empty(&rect)
        {
            damage::add_damage::<crate::memory::Heap>(&mut layer.damage, rect);
        }
    }

    /// `el`'s opacity changed and nothing else: it may composite as an
    /// effect layer for a while.
    pub(crate) fn note_fading(&mut self, el: El) {
        if self.compositing {
            self.win.compositor.fade_until(el, self.win.frame + 1 + LINGER);
        }
    }

    /// Choose this frame's layers and where each lands, before the dirty
    /// elements are painted. A layer that comes or goes damages where it
    /// shows on the canvas, and an effect root's subtree repaints (its
    /// segments change with whether its opacity is in them).
    pub(crate) fn update_layers(&mut self) {
        // An open overlay (a dialog, a sheet) stays composited while it is
        // open, so closing it starts from its layer, with nothing to set up.
        let frame = self.frame;
        let open: Vec<bool> = self.compositor.fading.iter().map(|f| self.in_open_overlay(f.0)).collect();
        let mut k = 0;
        self.compositor.fading.retain(|f| {
            let keep = f.1 > frame || open[k];
            k += 1;
            keep
        });
        let mut chosen: Vec<Layer> = Vec::new();
        if self.compositing {
            // Composite order: scroll layers (outer first), then effect
            // layers in paint order (nothing painted after one meets it).
            let (scrolls, effects) = self.choose_layers();
            chosen = scrolls;
            chosen.extend(effects);
        }
        self.compositor.overlaps = chosen.iter().filter(|layer| matches!(layer.kind, LayerKind::Effect(EffectLayer { overlap: true, .. }))).map(|layer| layer.el).collect();
        let change = LayerChange::between(&self.compositor.layers, &self.compositor.dormant, &chosen);
        // Each layer keeps its id, and its tiles and damage while its space
        // is the same; a dormant scroll layer coming back keeps the tiles
        // it slept with and the damage it gathered meanwhile.
        let compositor = &mut self.compositor;
        let mut entered = Vec::new();
        let mut woken = Vec::new();
        for (i, (layer, source)) in chosen.iter_mut().zip(&change.sources).enumerate() {
            let (from, tiles) = match *source {
                Source::Kept { prev, tiles } => (&mut compositor.layers[prev], tiles),
                Source::Woken { dormant, tiles } => {
                    woken.push(dormant);
                    entered.push(i);
                    (&mut compositor.dormant[dormant], tiles)
                }
                Source::Entered => {
                    layer.id = compositor.take_id();
                    entered.push(i);
                    continue;
                }
            };
            layer.id = from.id;
            if tiles {
                layer.tiles = core::mem::take(&mut from.tiles);
                layer.damage = core::mem::take(&mut from.damage);
            }
        }
        woken.sort_unstable();
        for &d in woken.iter().rev() {
            compositor.dormant.remove(d);
        }
        let gone: Vec<Layer> = change.gone.iter().map(|&i| compositor.layers[i].clone()).collect();
        for layer in &gone {
            if let Some(before) = compositor.shown.remove(&layer.id) {
                damage::add_damage::<crate::memory::Heap>(&mut compositor.damage, before.at);
            }
        }
        // A top-level scroll layer whose container still shows sleeps with
        // its tiles; anything else goes. At most a few sleep; the oldest go
        // first.
        for layer in &gone {
            let sleeps = self.compositing && layer.can_sleep() && self.data(layer.el).is_some_and(Graph::visible);
            if sleeps {
                self.compositor.dormant.push(layer.clone());
            } else {
                self.compositor.retired.push(layer.id);
            }
        }
        while self.compositor.dormant.len() > SLEEPERS {
            let old = self.compositor.dormant.remove(0);
            self.compositor.retired.push(old.id);
        }
        // The canvas shows what layers held where they come or go: an
        // effect root that shows nothing there (gone, hidden, or at opacity
        // 0, which leaves every pixel as it is) needs no repaint under it.
        let mut root_damage = Vec::new();
        for layer in &gone {
            let shows = layer.is_scroll() || self.data(layer.el).is_some_and(|data| data.style.opacity > 0.0 && Graph::visible(data));
            if shows {
                root_damage.push((layer.footprint(), layer.el));
            }
            if layer.is_effect() {
                self.set_effect_root(layer.el, false);
            }
        }
        for &i in &entered {
            // Painted at opacity 0 last frame: taking it out of the canvas
            // changes no pixel there.
            let layer = &chosen[i];
            let showed = layer.is_scroll() || self.data(layer.el).is_some_and(|data| data.segment.shown_opacity > 0.0);
            if showed {
                root_damage.push((layer.footprint(), layer.el));
            }
            if layer.is_effect() {
                let el = layer.el;
                self.set_effect_root(el, true);
            }
        }
        self.compositor.layers = chosen;
        let canvas = self.viewport_px();
        let flash = self.flash_active();
        let mut memo = frame::ContextMemo::new();
        for (rect, el) in root_damage {
            // Inside another layer (a scroll container in a scrolled page):
            // that layer held its pixels, or holds them now, in its space.
            let enclosing = self.parent(el).map(|parent| self.passed_down(parent, &mut memo)).and_then(|(_, place, layer)| Some((layer?, place)));
            if let Some((i, place)) = enclosing {
                if let Some(data) = self.data(el) {
                    let ink = place.device(data.ink_in());
                    if !damage::is_empty(&ink) {
                        damage::add_damage::<crate::memory::Heap>(&mut self.compositor.layers[i].damage, ink);
                        if flash { self.flash_paint.push((el, IRect::default())); }
                    }
                }
                continue;
            }
            let rect = damage::intersection(&rect, &canvas);
            if !damage::is_empty(&rect) {
                damage::add_damage::<crate::memory::Heap>(&mut self.damage, rect);
                // Update flashes: the canvas repaints it, into or out of
                // its layer.
                if flash { self.flash_paint.push((el, rect)); }
            }
        }
    }

    /// Whether `el` is an open modal overlay's root or inside one.
    fn in_open_overlay(&self, el: El) -> bool {
        if self.focus.modals.is_empty() {
            return false;
        }
        let roots: Vec<El> = self.focus.modals.iter().map(|m| m.0).collect();
        roots.contains(&el) || self.chain(el).iter().any(|a| roots.contains(a))
    }

    /// For a settled effect layer: its root's opaque interiors (layer space)
    /// and the rest of `rects`, cut into disjoint pieces.
    fn interior_and_rim(&self, i: usize, rects: &[IRect]) -> (Vec<IRect>, Vec<IRect>) {
        let layer = &self.compositor.layers[i];
        let Some(data) = self.data(layer.el) else { return (Vec::new(), rects.to_vec()) };
        let own = frame::own_place(&frame::entered(data, &layer.place), data, frame::layout_bounds(&self.tree, layer.el), self.scale);
        let interior: Vec<IRect> = data.segment.opaque.iter().map(|&(rect, _)| own.device_opaque(rect)).filter(|r| !damage::is_empty(r)).collect();
        let mut rim: Vec<IRect> = rects.to_vec();
        let mut next = Vec::new();
        for cut in &interior {
            crate::cull::cut_away::<crate::memory::RustVec>(&rim, cut, &mut next);
            core::mem::swap(&mut rim, &mut next);
        }
        (interior, rim)
    }

    /// After the frame's recompute: each effect layer takes its root's ink
    /// as its bounds (its subtree painted into it this frame, without its
    /// opacity and translation), and its solid color if it has one. The
    /// bounds it was chosen with came from the last frame's ink: a layer
    /// chosen as its root mounted had none, and content that grew this
    /// frame (a label that got longer) reaches past it.
    pub(crate) fn settle_bounds(&mut self) {
        for i in 0..self.compositor.layers.len() {
            let layer = &self.compositor.layers[i];
            let LayerKind::Effect(EffectLayer { overlap, .. }) = layer.kind else { continue };
            let el = layer.el;
            let Some(data) = self.data(el).filter(|data| data.effect_root) else { continue };
            let bounds = layer.place.device(data.ink_in());
            let solid = if overlap { None } else { self.solid_of(el, &layer.place) };
            self.compositor.layers[i].kind = LayerKind::Effect(EffectLayer { bounds, solid, overlap });
        }
    }

    /// Whether choosing the layers now, from this frame's segments, gives
    /// other scroll containers, other backdrops or other overlap layers
    /// than the current choice.
    pub(crate) fn backdrops_changed(&self) -> bool {
        let overlap = |layer: &&Layer| matches!(layer.kind, LayerKind::Effect(EffectLayer { overlap: true, .. }));
        let (scrolls, effects) = self.choose_layers();
        let current = self.compositor.layers.iter().filter(|layer| layer.is_scroll());
        !scrolls.iter().map(|l| (l.el, l.clear())).eq(current.map(|l| (l.el, l.clear())))
            || !effects.iter().filter(overlap).map(|l| l.el).eq(self.compositor.layers.iter().filter(overlap).map(|l| l.el))
    }

    /// This frame's scroll layers and effect layers. Effect layers are the
    /// fading elements that can composite, and overlap layers: elements
    /// painted after a top-level scroll container that reach into its
    /// scrollport, which would otherwise keep it flat (phase C). Last
    /// frame's overlap layers are tried first; when containers are still
    /// kept flat only by elements painted over them, those join, and the
    /// choice with more scroll layers wins. An overlap layer stays only
    /// while it meets a scroll layer's scrollport.
    fn choose_layers(&self) -> (Vec<Layer>, Vec<Layer>) {
        let prior: Vec<El> = self.compositor.overlaps.clone();
        let effects = self.effect_candidates(&prior);
        let (mut scrolls, late) = self.choose_scrolls(&roots_of(&effects));
        let mut effects = effects;
        if !late.is_empty() {
            let mut wanted = prior;
            for el in late {
                if !wanted.contains(&el) {
                    wanted.push(el);
                }
            }
            let more = self.effect_candidates(&wanted);
            let (with, _) = self.choose_scrolls(&roots_of(&more));
            if with.len() > scrolls.len() {
                scrolls = with;
                effects = more;
            }
        }
        effects.retain(|layer| match layer.kind {
            LayerKind::Effect(EffectLayer { overlap: true, .. }) => scrolls.iter().any(|s| s.parent().is_none() && damage::intersects(&s.clip, &layer.footprint())),
            _ => true,
        });
        (scrolls, effects)
    }

    /// The scroll layers to composite, outer ones first, given this frame's
    /// effect roots `effects`: a container's place depends on the scroll
    /// layers around it. Also the elements painted over top-level
    /// containers kept flat by them alone.
    fn choose_scrolls(&self, effects: &[El]) -> (Vec<Layer>, Vec<El>) {
        let mut containers: Vec<(usize, El)> = self.scrolled.iter().map(|&el| (self.depth(el), el)).collect();
        containers.sort_by_key(|&(depth, _)| depth);
        let mut scrolls: Vec<Layer> = Vec::new();
        let mut late: Vec<El> = Vec::new();
        for (_, el) in containers {
            match self.eligible(el, &scrolls, effects) {
                Choice::Layer(layer) => scrolls.push(layer),
                Choice::Covered(over) => {
                    for el in over {
                        if !late.contains(&el) {
                            late.push(el);
                        }
                    }
                }
                Choice::Flat => {}
            }
        }
        (scrolls, late)
    }

    /// Whether an effect layer's root lies strictly inside `el`'s subtree.
    pub(crate) fn effect_below(&self, el: El) -> bool {
        self.compositor.effect_roots().any(|root| root != el && self.chain(root).contains(&el))
    }

    /// Mark `el` an effect root (or not) and repaint its subtree, whose
    /// segments hold its opacity only when it is not.
    fn set_effect_root(&mut self, el: El, on: bool) {
        if let Some(data) = self.data_mut(el)
            && data.effect_root != on
        {
            data.effect_root = on;
            self.invalidate_with(el, dirty::OWN | dirty::SUBTREE);
        }
    }

    fn depth(&self, el: El) -> usize {
        let mut depth = 0;
        let mut at = self.parent(el);
        while let Some(p) = at {
            depth += 1;
            at = self.parent(p);
        }
        depth
    }

    /// The ancestors of `el`, outermost first.
    pub(super) fn chain(&self, el: El) -> Vec<El> {
        let mut chain = Vec::new();
        let mut at = self.parent(el);
        while let Some(p) = at {
            chain.push(p);
            at = self.parent(p);
        }
        chain.reverse();
        chain
    }

    /// The fading elements that can composite as effect layers, in paint
    /// order: shown, not rotated or sticky (a translation or scale is in
    /// its segments either way), under no translucent group or
    /// scroll container, not inside another one, clipped by rectangles
    /// alone, and with nothing painted after them meeting where they show.
    ///
    /// `overlaps` are elements asked to composite as overlap layers: they
    /// join when they are at opacity 1 with no transform (so they composite
    /// exactly as painted) and pass the same tests.
    fn effect_candidates(&self, overlaps: &[El]) -> Vec<Layer> {
        let canvas = self.viewport_px();
        let fading = &self.compositor.fading;
        let mut asked: Vec<El> = fading.iter().map(|f| f.0).collect();
        for &el in overlaps {
            if !asked.contains(&el) && self.data(el).is_some_and(|data| data.style.opacity >= 1.0 && data.style.transform.is_none()) {
                asked.push(el);
            }
        }
        let mut found: Vec<(El, IRect, Place)> = Vec::new();
        for &el in &asked {
            let Some(data) = self.data(el) else { continue };
            // A layout rotation turns its box in its parent's layout: not a
            // visual transform the compositor can apply.
            if !Graph::visible(data) || data.style.layout_linear.is_some() || data.style.sticky.is_some() {
                continue;
            }
            let Some(place) = self.place_through(el, Place::root(canvas), |ancestor, a| {
                let scrolls = a.scroll().is_some_and(|s| s.max.0 > 0.0 || s.max.1 > 0.0);
                if asked.contains(&ancestor) || !flat(a) || scrolls { Through::Refuse } else { Through::Pass }
            }) else {
                continue;
            };
            if !damage::includes_rect(&place.interior, &place.clip) {
                continue;
            }
            // Mounted this frame (an entrance): never painted, so no ink yet.
            // It composites from its first frame, as far as its clip until
            // this frame's recompute gives its ink (`settle_bounds`).
            let Some((offset, transform)) = self.motion_of(el, data, place.shift) else { continue };
            let moved = |r: &IRect| match &transform {
                Some(transform) => transform.covering(r, offset),
                None => shifted(r, offset),
            };
            let at = place.device(data.ink_in());
            let shows = if data.painted == 0 { damage::intersection(&place.clip, &canvas) } else { damage::intersection(&damage::union(&at, &moved(&at)), &canvas) };
            if !damage::is_empty(&shows) {
                found.push((el, shows, place));
            }
        }
        if found.is_empty() {
            return Vec::new();
        }
        let rects: Vec<(El, IRect)> = found.iter().map(|f| (f.0, f.1)).collect();
        let mut visit = frame::OrderWalk::new(&self.tree, self.scale, canvas, &rects);
        if let Some(body) = self.tree.view(self.body) {
            crate::walk::walk::<crate::memory::Heap, _>(&mut visit, body);
        }
        let mut ordered: Vec<(usize, usize)> = (0..found.len()).filter(|&i| visit.clean[i]).filter_map(|i| visit.reached[i].map(|at| (at, i))).collect();
        ordered.sort();
        let mut out = Vec::new();
        for (_, i) in ordered {
            let (el, shows, place) = &found[i];
            let Some(data) = self.data(*el) else { continue };
            let Some((offset, transform)) = self.motion_of(*el, data, place.shift) else { continue };
            let lplace = Graph::layer_place(place);
            let overlap = !fading.iter().any(|f| f.0 == *el);
            let solid = if overlap { None } else { self.solid_of(*el, &lplace) };
            let kind = LayerKind::Effect(EffectLayer { bounds: IRect::default(), solid, overlap });
            let mut layer = Layer::new(*el, offset, place.clip, data.style.opacity, lplace, kind);
            layer.transform = transform;
            // Its ink holds its transform until it is a layer
            // (and its subtree repaints without them): cover both.
            let at = layer.place.device(data.ink_in());
            let bounds = if data.painted == 0 {
                layer.from_canvas(shows)
            } else if data.effect_root {
                at
            } else {
                damage::union(&at, &layer.from_canvas(&at))
            };
            layer.kind = LayerKind::Effect(EffectLayer { bounds, solid, overlap });
            out.push(layer);
        }
        out
    }

    /// What the compositor applies to `el`'s effect layer: its translation
    /// in whole device pixels, and its scale and rotation about its
    /// transform origin (in the layer's space, whose content shift is
    /// `shift`), when it has either. `None` for a scale it cannot draw (not
    /// positive).
    fn motion_of(&self, el: El, data: &Node, shift: (i32, i32)) -> Option<((i32, i32), Option<LayerTransform>)> {
        let Some(t) = data.style.transform else { return Some(((0, 0), None)) };
        let offset = (crate::math::round(t.translate[0] * self.scale) as i32, crate::math::round(t.translate[1] * self.scale) as i32);
        if t.scale == [1.0, 1.0] && t.rotate == 0.0 {
            return Some((offset, None));
        }
        if !(t.scale[0] > 0.0 && t.scale[1] > 0.0) {
            return None;
        }
        // Its origin in its layout box, through its ancestors' transforms
        // (its own leaves the origin where it is).
        let b = frame::parent_bounds(&self.tree, el)?;
        let around = self.parent(el).and_then(|p| self.tree.view(p)).map_or(frame::Affine2::IDENTITY, frame::transform_of);
        let (ox, oy) = (b.x + b.width * t.origin[0], b.y + b.height * t.origin[1]);
        let origin = [(around.sx * ox + around.tx) * self.scale + shift.0 as f32, (around.sy * oy + around.ty) * self.scale + shift.1 as f32];
        // Scaled, then turned (as it paints flat: `frame::rotation_of`).
        let r = frame::Mat::rotation(0.0, 0.0, t.rotate);
        let matrix = [r.a * t.scale[0], r.b * t.scale[0], r.c * t.scale[1], r.d * t.scale[1]];
        Some((offset, Some(LayerTransform { matrix, origin })))
    }

    /// `el` as a scroll layer, if compositing it paints exactly what
    /// painting it flat does (see the module docs). `chosen` holds the
    /// outer scroll layers, `effects` this frame's effect roots.
    fn eligible(&self, el: El, chosen: &[Layer], effects: &[El]) -> Choice {
        match self.scroll_layer(el, chosen, effects) {
            Ok(layer) => Choice::Layer(layer),
            Err(over) => over.map_or(Choice::Flat, Choice::Covered),
        }
    }

    /// `eligible`, with `Err(Some(elements))` when only those elements,
    /// painted after its children and reaching into its scrollport, keep a
    /// top-level container flat.
    fn scroll_layer(&self, el: El, chosen: &[Layer], effects: &[El]) -> Result<Layer, Option<Vec<El>>> {
        let data = self.data(el).ok_or(None)?;
        let scroll = data.scroll().ok_or(None)?;
        if scroll.max.0 <= 0.0 && scroll.max.1 <= 0.0 {
            return Err(None);
        }
        if !flat(data) || data.style.radius.iter().any(|&r| r != 0.0) || data.style.concentric != 0 {
            return Err(None);
        }
        // No rotation, group opacity, hidden ancestor or effect root above
        // it; the innermost composited one is the layer it lies in.
        let mut parent = None;
        let place = self.place_through(el, Place::root(self.viewport_px()), |ancestor, a| {
            if !flat(a) || effects.contains(&ancestor) {
                return Through::Refuse;
            }
            match chosen.iter().position(|layer| layer.el == ancestor) {
                Some(i) => {
                    parent = Some(i);
                    Through::Into(chosen[i].place.clone())
                }
                None => Through::Pass,
            }
        })
        .ok_or(None)?;
        // Where its children show (the scrollport within the clips around
        // it, in the space of the layer it lies in) must be clipped by
        // rectangles alone.
        let kids = frame::child_place(&self.tree, el, data, &place, self.scale);
        if damage::is_empty(&kids.clip) || !damage::includes_rect(&kids.interior, &kids.clip) {
            return Err(None);
        }
        let start = parent.map_or(self.background, |i| chosen[i].clear());
        let backdrop = match self.backdrop(el, parent, chosen, effects, &kids.clip, start) {
            Backdrop::Clean(color) => color,
            Backdrop::Covered(over) if parent.is_none() => return Err(Some(over)),
            Backdrop::Covered(_) | Backdrop::None => return Err(None),
        };
        // Where it lands: the parent layer's offset, less its scroll.
        let (sx, sy) = frame::scroll_shift(data, self.scale);
        let (offset, clip) = match parent {
            Some(i) => {
                let p = &chosen[i];
                ((p.offset.0 - sx, p.offset.1 - sy), damage::intersection(&shifted(&kids.clip, p.offset), &p.clip))
            }
            None => ((-sx, -sy), kids.clip),
        };
        // A sibling layer it overlaps would have to composite in paint
        // order; keep it flat instead.
        if chosen.iter().any(|other| other.parent() == parent && damage::intersects(&other.clip, &clip)) {
            return Err(None);
        }
        // Its children's place without its scroll: `kids` holds the scroll
        // shift; take it back out.
        let mut base = kids.clone();
        base.shift = (kids.shift.0 + sx, kids.shift.1 + sy);
        let kind = LayerKind::Scroll(ScrollLayer { backdrop, parent, axes: (scroll.x, scroll.y) });
        Ok(Layer::new(el, offset, clip, 1.0, Graph::layer_place(&base), kind))
    }

    /// `el`'s color and device rectangle, if it paints one solid square box
    /// with whole-pixel edges and nothing else, and has no children.
    fn solid_of(&self, el: El, place: &Place) -> Option<(Rgba, IRect)> {
        if self.tree.view(el)?.first_child().is_some() {
            return None;
        }
        let data = self.data(el)?;
        // Its own opacity is the layer's (and in the segment until it
        // repaints as a layer): only the color matters here.
        let [crate::paint::PaintOp::Quad { bounds, background: Some(crate::style::Background::Solid(color)), border, radius, shadows, opacity: _, .. }] = &data.segment.ops[..] else { return None };
        if border.iter().any(|&b| b != 0.0) || radius.iter().any(|&r| r != 0.0) || !shadows.is_empty() {
            return None;
        }
        let edges = [bounds.x, bounds.y, bounds.right(), bounds.bottom()].map(|v| v * self.scale);
        if edges.iter().any(|v| *v != libm::roundf(*v)) {
            return None;
        }
        // Its operations land at its segment's origin.
        let (ox, oy) = data.segment.origin;
        let (ox, oy) = (ox + data.at().0, oy + data.at().1);
        let rect = IRect { x0: edges[0] as i32 + ox, y0: edges[1] as i32 + oy, x1: edges[2] as i32 + ox, y1: edges[3] as i32 + oy };
        Some((*color, shifted(&rect, place.shift)))
    }

    /// The solid color the flat frame shows behind `el`'s children inside
    /// `port` (in the space of the layer `el` lies in), and whether
    /// something painted after them reaches into it.
    fn backdrop(&self, el: El, parent: Option<usize>, chosen: &[Layer], effects: &[El], port: &IRect, start: Rgba) -> Backdrop {
        let mut scope = match parent {
            None => WalkScope::flat(self.body),
            Some(i) => WalkScope { start: chosen[i].el, layer_place: Some(chosen[i].place.clone()), skip_own: true, cut: Vec::new(), hidden: Vec::new() },
        };
        scope.cut = chosen.iter().map(|layer| layer.el).collect();
        scope.cut.push(el);
        // Effect layers composite after it.
        scope.hidden = effects.to_vec();
        let mut visit = frame::BackdropWalk::new(&self.tree, self.scale, *port, el, frame::rgba8(start), &scope, self.viewport_px());
        if let Some(root) = self.tree.view(scope.start) {
            crate::walk::walk::<crate::memory::Heap, _>(&mut visit, root);
        }
        let (color, clean) = visit.result();
        let Some(color) = color.filter(|c| c & 0xff == 0xff) else { return Backdrop::None };
        if !clean {
            return match visit.late() {
                (true, over) if !over.is_empty() => Backdrop::Covered(over.to_vec()),
                _ => Backdrop::None,
            };
        }
        let channel = |shift: u32| ((color >> shift) & 0xff) as f32 / 255.0;
        Backdrop::Clean(Rgba { r: channel(24), g: channel(16), b: channel(8), a: 1.0 })
    }

    /// After the layers' damage is in: their tiles (new ones in view are
    /// damaged whole, ones far out of view are dropped), their passes, and
    /// where the canvas must be composited again (`root_damage`, the
    /// canvas's own repaint, included).
    pub(crate) fn layer_frames(&mut self, root_damage: &[IRect], full: bool) -> (Vec<LayerFrame>, Vec<IRect>) {
        let canvas = self.viewport_px();
        let mut composite = core::mem::take(&mut self.compositor.damage);
        if full {
            composite = vec![canvas];
        }
        for r in root_damage {
            damage::add_damage::<crate::memory::Heap>(&mut composite, *r);
        }
        let mut out: Vec<LayerFrame> = Vec::new();
        for i in 0..self.compositor.layers.len() {
            let layer = &mut self.compositor.layers[i];
            let (offset, clip, bounds, transform) = (layer.offset, layer.clip, layer.bounds(), layer.transform);
            let shown = damage::intersection(&damage::intersection(&clip, &canvas), &layer.to_canvas(&bounds));
            let view = damage::intersection(&layer.from_canvas(&shown), &bounds);
            let (ax, ay) = layer.ahead(&view);
            let solid = layer.solid();
            // A solid layer holds no tiles; a full frame starts them over.
            let ahead = if solid.is_some() { IRect::default() } else { damage::intersection(&IRect { x0: (view.x0 - ax).max(0), y0: (view.y0 - ay).max(0), x1: view.x1 + ax, y1: view.y1 + ay }, &bounds) };
            let keep = IRect { x0: ahead.x0 - ax, y0: ahead.y0 - ay, x1: ahead.x1 + ax, y1: ahead.y1 + ay };
            if full || solid.is_some() {
                layer.tiles.clear();
                layer.damage.clear();
            }
            let mut evict = Vec::new();
            let fresh = crate::tiles::retile::<crate::memory::Heap>(&mut layer.tiles, &mut layer.damage, &keep, &ahead, &view, &mut evict);
            let damage_rects = core::mem::take(&mut layer.damage);
            // For a renderer whose clips cut shapes inexactly: grown, like
            // the canvas's, until no rectangle cuts a shape's antialiased
            // edge, within the tiles it holds. A new tile's damage is the
            // tile, whose edges cut whatever crosses them.
            let held = layer.tiles.iter().fold(IRect::default(), |acc, &t| damage::union(&acc, &tile_rect(t)));
            let (id, clear, alpha) = (layer.id, layer.clear(), layer.alpha);
            let damage_rects = if !self.clips_cut || damage_rects.is_empty() || damage::is_empty(&held) {
                damage_rects
            } else {
                let scope = self.scope_of(Some(i));
                self.widened(damage_rects, held, &scope)
            };
            let layer = &self.compositor.layers[i];
            let how = match solid {
                Some((color, rect)) => Composite::Solid { color, rect: layer.to_canvas(&rect), alpha },
                None => Composite::Blend { alpha, transform },
            };
            let tiles = layer.tiles.clone();
            // Where the canvas changes: everywhere the layer shows now and
            // showed before if it moved, faded or came into view; else
            // where its own pixels changed.
            let before = self.compositor.shown.get(&id).copied();
            let moved = full || fresh || before.is_none_or(|b| b.offset != offset || b.clip != clip || b.alpha != alpha || b.transform != transform);
            if moved {
                for r in [shown, before.map_or(IRect::default(), |b| b.at)] {
                    if !damage::is_empty(&r) {
                        damage::add_damage::<crate::memory::Heap>(&mut composite, r);
                    }
                }
            } else {
                // Where it shows now or showed last frame: content that
                // moved inside it (a toast sliding down its stack) leaves
                // the old place, outside where it shows now, to recomposite.
                let layer = &self.compositor.layers[i];
                let reach = before.map_or(shown, |b| damage::union(&shown, &b.at));
                for r in &damage_rects {
                    let r = damage::intersection(&damage::intersection(&layer.to_canvas(r), &reach), &damage::intersection(&clip, &canvas));
                    if !damage::is_empty(&r) {
                        damage::add_damage::<crate::memory::Heap>(&mut composite, r);
                    }
                }
            }
            self.compositor.shown.insert(id, Shown { offset, clip, alpha, transform, at: shown });
            let scope = self.scope_of(Some(i));
            let passes = self.emit_in(&damage_rects, &scope, frame::UNCLIPPED);
            out.push(LayerFrame { id, clear, evict, tiles, damage: damage_rects, passes, offset, clip, composite: how });
        }
        let mut composite: Vec<IRect> = composite.into_iter().map(|r| damage::intersection(&r, &canvas)).filter(|r| !damage::is_empty(r)).collect();
        // Settled layers replay their operations onto the canvas where it
        // is composited: for a renderer whose clips cut shapes inexactly,
        // those rectangles hold every shape of theirs they meet (growing
        // more of the canvas to composite, which only copies).
        if self.clips_cut && !composite.is_empty() {
            for _ in 0..4 {
                let before = composite.clone();
                for i in 0..self.compositor.layers.len() {
                    if self.compositor.layers[i].settled() {
                        let scope = self.scope_of(Some(i));
                        composite = self.widened(composite, canvas, &scope);
                    }
                }
                if composite == before {
                    break;
                }
            }
        }
        // Disjoint: a renderer composites each rectangle in turn, and
        // where two overlapped, whatever blends (a fading layer, a settled
        // layer's rim) would be blended twice there.
        let composite = disjoint(composite);
        // Settled effect layers: one blend, as painted directly.
        for (i, lf) in out.iter_mut().enumerate() {
            let layer = &self.compositor.layers[i];
            if !layer.settled() {
                continue;
            }
            let shown = damage::intersection(&damage::intersection(&lf.clip, &canvas), &layer.bounds());
            let rects: Vec<IRect> = composite.iter().map(|r| damage::intersection(r, &shown)).filter(|r| !damage::is_empty(r)).collect();
            if rects.is_empty() {
                continue;
            }
            // Split into its opaque interior (tiles copied) and the rest
            // (operations replayed); whole, where clips cut shapes.
            let (interior, rim) = if self.clips_cut { (Vec::new(), rects) } else { self.interior_and_rim(i, &rects) };
            let scope = self.scope_of(Some(i));
            let rim_passes = self.emit_in(&rim, &scope, frame::UNCLIPPED);
            lf.composite = Composite::Split { interior, rim, rim_passes };
        }
        (out, composite)
    }
}

/// The pixels of `rects`, each once: every rectangle less those before it.
fn disjoint(rects: Vec<IRect>) -> Vec<IRect> {
    let mut out: Vec<IRect> = Vec::with_capacity(rects.len());
    for r in rects {
        let mut pieces = vec![r];
        for kept in &out {
            let mut next = Vec::with_capacity(pieces.len());
            for p in pieces {
                if damage::is_empty(&damage::intersection(&p, kept)) {
                    next.push(p);
                } else {
                    damage::subtract::<crate::memory::Heap>(&p, kept, &mut next);
                }
            }
            pieces = next.into_iter().filter(|p| !damage::is_empty(p)).collect();
        }
        out.extend(pieces);
    }
    out
}

/// What a frame does to one layer.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerFrame {
    /// The layer's id: the renderer keeps its tiles under it.
    pub id: u32,
    /// The color tiles start as, and each pass clears to (transparent for
    /// an effect layer).
    pub clear: Rgba,
    /// Tiles (tile coordinates, `TILE` device pixels a side) to drop.
    pub evict: Vec<(i32, i32)>,
    /// The tiles holding pixels after this frame.
    pub tiles: Vec<(i32, i32)>,
    /// Raster damage in the layer's space: each rectangle clears to `clear`
    /// and replays its pass, in every tile it meets.
    pub damage: Vec<IRect>,
    pub passes: Vec<Scene>,
    /// The shift from the layer's space to the canvas.
    pub offset: (i32, i32),
    /// Where on the canvas it may show.
    pub clip: IRect,
    /// How it composites onto what lies below.
    pub composite: Composite,
}

/// How a layer composites onto what lies below.
#[derive(Clone, Debug, PartialEq)]
pub enum Composite {
    /// Its tiles, blended at `alpha` (1 for a scroll layer), drawn through
    /// `transform` when it has one.
    Blend { alpha: f32, transform: Option<LayerTransform> },
    /// One color over all of `rect` (canvas pixels) and nothing else (a
    /// dialog's backdrop): it has no tiles, and composites as that color at
    /// `alpha`.
    Solid { color: Rgba, rect: IRect, alpha: f32 },
    /// A settled effect layer (opacity 1, not moved) composites with one
    /// blend, as painting it directly would: its tiles are copied only
    /// inside `interior` (canvas pixels its root paints opaquely, where a
    /// texel is the final color whatever lies below), and over `rim` (the
    /// rest of the composite rectangles it shows in) its operations,
    /// `rim_passes`, are drawn straight onto the canvas instead.
    Split { interior: Vec<IRect>, rim: Vec<IRect>, rim_passes: Vec<Scene> },
}

impl Composite {
    /// The opacity it composites at.
    pub fn alpha(&self) -> f32 {
        match self {
            Composite::Blend { alpha, .. } | Composite::Solid { alpha, .. } => *alpha,
            Composite::Split { .. } => 1.0,
        }
    }

    /// Where its operations are drawn straight onto the canvas (only a
    /// settled layer has any).
    pub fn rim(&self) -> &[IRect] {
        match self {
            Composite::Split { rim, .. } => rim,
            Composite::Blend { .. } | Composite::Solid { .. } => &[],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LayerChange, Matching, Source};
    use alloc::vec;
    use alloc::vec::Vec;

    /// A layer reduced to what matching reads.
    #[derive(Clone, Copy)]
    struct L {
        el: u32,
        scroll: bool,
        space: u32,
        top: bool,
    }

    impl Matching for L {
        fn same_layer(&self, other: &Self) -> bool {
            self.el == other.el && self.scroll == other.scroll
        }
        fn same_space(&self, next: &Self) -> bool {
            self.space == next.space
        }
        fn can_sleep(&self) -> bool {
            self.scroll && self.top
        }
    }

    fn scroll(el: u32, space: u32) -> L {
        L { el, scroll: true, space, top: true }
    }

    fn effect(el: u32) -> L {
        L { el, scroll: false, space: 0, top: false }
    }

    #[test]
    fn a_layer_composited_again_carries_over_with_its_tiles_while_its_space_holds() {
        let change = LayerChange::between(&[scroll(1, 0), effect(2)], &[], &[scroll(1, 0), effect(2)]);
        assert_eq!(change.sources, vec![Source::Kept { prev: 0, tiles: true }, Source::Kept { prev: 1, tiles: true }]);
        assert!(change.gone.is_empty());
        let moved = LayerChange::between(&[scroll(1, 0)], &[], &[scroll(1, 5)]);
        assert_eq!(moved.sources, vec![Source::Kept { prev: 0, tiles: false }]);
    }

    #[test]
    fn the_same_element_as_another_kind_is_another_layer() {
        let change = LayerChange::between(&[scroll(1, 0)], &[], &[effect(1)]);
        assert_eq!(change.sources, vec![Source::Entered]);
        assert_eq!(change.gone, vec![0]);
    }

    #[test]
    fn a_sleeping_scroll_layer_wakes_and_others_enter() {
        let nested = L { top: false, ..scroll(3, 0) };
        let change = LayerChange::between(&[effect(9)], &[scroll(1, 0), scroll(3, 0)], &[scroll(1, 0), nested, effect(4)]);
        // A nested layer cannot sleep, so it never wakes.
        assert_eq!(change.sources, vec![Source::Woken { dormant: 0, tiles: true }, Source::Entered, Source::Entered]);
        assert_eq!(change.gone, vec![0]);
    }

    #[test]
    fn a_layer_composited_last_frame_does_not_wake_its_sleeping_copy() {
        let change = LayerChange::between(&[scroll(1, 0)], &[scroll(1, 7)], &[scroll(1, 0)]);
        assert_eq!(change.sources, vec![Source::Kept { prev: 0, tiles: true }]);
    }
}
