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
//! Scroll layers start at their container's layout frame. Their screen
//! translation (including ancestor layers and scroll) is applied when
//! compositing. The layout origin still determines descendant offsets.
//! Damage, occlusion and passes use the canvas walks scoped to the layer
//! (`frame::WalkScope`).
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
//! - `crate::layer_change::between` decides, from the last frame's layers
//!   and this frame's choice alone (`Layer::key`), which layers carry over
//!   (and keep their tiles), which wake from sleep, which enter and which
//!   go; `update_layers` applies it. Verified with Verus.
//! - `choose` picks this frame's layers from the tree alone; `bookkeeping`
//!   applies the choice and keeps the state between frames; `frames`
//!   paints each layer's frame.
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
use crate::layer_change::{Key, Source, between};

mod choose;
#[allow(unused_imports)]
pub(crate) use self::choose::*;
mod bookkeeping;
#[allow(unused_imports)]
pub(crate) use self::bookkeeping::*;
mod frames;
#[allow(unused_imports)]
pub(crate) use self::frames::*;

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
    /// The scale and rotation as `[a, b, c, d]`.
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
            // Overlap layers have no style transform. Their offset moves
            // the retained backing from its anchor to its layout position.
            LayerKind::Effect(effect) if effect.overlap => damage::intersection(&self.to_canvas(&effect.bounds), &self.clip),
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

impl Layer {
    /// What `layer_change::between` compares: which layer it is, the space
    /// its tiles are painted in (its shift, the color its tiles clear to,
    /// its parent layer) and whether it may sleep with its tiles (a
    /// top-level scroll layer).
    fn key(&self) -> Key {
        let clear = self.clear();
        let bits = |a: f32, b: f32| ((a.to_bits() as u64) << 32) | b.to_bits() as u64;
        let shift = ((self.place.shift.0 as u32 as u64) << 32) | self.place.shift.1 as u32 as u64;
        let (kind, sleeps) = match &self.kind {
            LayerKind::Scroll(scroll) => (0, scroll.parent.is_none()),
            LayerKind::Effect(_) => (1, false),
        };
        Key { el: self.el.id(), kind, space: (shift, bits(clear.r, clear.g), bits(clear.b, clear.a), self.parent().map_or(0, |p| p as u64 + 1)), sleeps }
    }

    /// A top-level scroll layer: it may sleep with its tiles.
    fn can_sleep(&self) -> bool {
        self.key().sleeps
    }
}

/// Where a layer was composited last frame.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shown {
    offset: (i32, i32),
    clip: IRect,
    alpha: f32,
    transform: Option<LayerTransform>,
    // A solid has no tile damage to signal a color or bounds change.
    solid: Option<(Rgba, IRect)>,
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
    /// The paint operations to replay into the damage, in order.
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
    Blend {
        /// The opacity, from 0 to 1.
        alpha: f32,
        /// The scale or rotation it is drawn through, if any.
        transform: Option<LayerTransform>,
    },
    /// One color over all of `rect` (canvas pixels) and nothing else (a
    /// dialog's backdrop): it has no tiles, and composites as that color at
    /// `alpha`.
    Solid {
        /// The color.
        color: Rgba,
        /// Where it covers, in canvas pixels.
        rect: IRect,
        /// The opacity, from 0 to 1.
        alpha: f32,
    },
    /// A settled effect layer (opacity 1, not moved) composites with one
    /// blend, as painting it directly would: its tiles are copied only
    /// inside `interior` (canvas pixels its root paints opaquely, where a
    /// texel is the final color whatever lies below), and over `rim` (the
    /// rest of the composite rectangles it shows in) its operations,
    /// `rim_passes`, are drawn straight onto the canvas instead.
    Split {
        /// Where its tiles are copied: what its root paints opaquely, in canvas pixels.
        interior: Vec<IRect>,
        /// The rest of where it shows, in canvas pixels.
        rim: Vec<IRect>,
        /// The operations drawn straight onto the canvas over `rim`.
        rim_passes: Vec<Scene>,
    },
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
