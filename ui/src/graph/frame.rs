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
//! The decisions (an element's diff, occlusion, widening, the child index)
//! are made by functions verified in place, in `crate::plan` and
//! `crate::prune`; this module walks the tree and hands them flat data.
//!
//! `ui/proofs/repaint.rs` proves, with Verus, that the canvas then equals a
//! full repaint at every pixel, given premises that `check_frame` tests
//! against a fresh full paint and `wasm-demo/www/pixels.html` tests in a
//! browser.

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
use craft_layout::{Lu, XyRect};

/// An element of the tree a walk borrows, checked once (`craft_layout::NodeView`).

#[cfg(feature = "std")]
mod check;
#[cfg(feature = "std")]
pub(crate) use check::{FullPaint, check_composite, check_flashes, check_frame};

/// An element's own paint operations and where they can paint, in device
/// pixels of its content space. Only an element that paints keeps its
/// operations (`SegmentBody`); every element keeps its bounds and the
/// rectangle it draws in. Reads see an empty body when it has none.
///
/// Local segments (`docs/history/FRAMEWORK.md` §6.4, §9.1): the operations and glyphs
/// of most elements are built with the element at its sub-pixel remainder
/// and land `origin` whole device pixels away (a `Shift`); its rectangles
/// are in content space, moved by `origin` exactly. So an element moved by
/// whole device pixels has the same operations, and its rectangles move by
/// an integer add (`translate`).
///
/// A segment not built (a culled element's, waiting: `frame::culled`)
/// keeps only its bounds; the rest (`SegmentHead`) is boxed, made when the
/// segment is first written, and reads see an empty head until then.
#[derive(Clone, Debug, Default)]
pub(crate) struct Segment {
    /// The element's bounds.
    pub bounds: IRect,
    head: Option<Box<SegmentHead>>,
}

impl PartialEq for Segment {
    fn eq(&self, other: &Segment) -> bool { self.bounds == other.bounds && **self == **other }
}

impl core::ops::Deref for Segment {
    type Target = SegmentHead;

    #[inline]
    fn deref(&self) -> &SegmentHead {
        match &self.head {
            Some(head) => head,
            None => &EMPTY_HEAD,
        }
    }
}

impl core::ops::DerefMut for Segment {
    #[inline]
    fn deref_mut(&mut self) -> &mut SegmentHead {
        self.head.get_or_insert_with(Default::default)
    }
}

// A segment's head before it is built: nothing drawn, nothing kept.
static EMPTY_HEAD: SegmentHead = SegmentHead {
    origin: (0, 0),
    local: [0; 5],
    drawn: IRect { x0: 0, y0: 0, x1: 0, y1: 0 },
    shown_opacity: 0.0,
    body: None,
};

/// What a built segment keeps beside its bounds.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SegmentHead {
    /// Where its operations land, in device pixels of its content space.
    pub origin: (i32, i32),
    /// For a local segment: its remainders, size and scale (`f32` bits),
    /// what besides its inputs its operations read (`local()`; all zero
    /// for none: a scale is never 0).
    local: [u32; 5],
    /// The union of the footprints.
    pub drawn: IRect,
    /// The opacity it shows at, its ancestors' included (0 when it or an
    /// ancestor is hidden, or it was never painted): at 0 it and its
    /// subtree change no pixel.
    pub shown_opacity: f32,
    body: Option<Box<SegmentBody>>,
}

impl SegmentHead {
    /// For a local segment, its key: remainders, size and scale.
    #[inline]
    pub(crate) fn local(&self) -> Option<[u32; 5]> {
        (self.local[4] != 0).then_some(self.local)
    }

    pub(crate) fn set_local(&mut self, local: Option<[u32; 5]>) {
        debug_assert!(local.is_none_or(|key| key[4] != 0), "a scale is never 0");
        self.local = local.unwrap_or_default();
    }

    /// Whether it keeps a body: it paints something.
    pub(crate) fn has_body(&self) -> bool {
        self.body.is_some()
    }
}

impl core::ops::Deref for SegmentHead {
    type Target = SegmentBody;

    #[inline]
    fn deref(&self) -> &SegmentBody {
        match &self.body {
            Some(body) => body,
            None => &EMPTY_BODY,
        }
    }
}

// The body of a segment that paints nothing: empty vectors allocate
// nothing, so one constant serves every thread.
static EMPTY_BODY: SegmentBody = SegmentBody {
    ops: Vec::new(),
    glyphs: GlyphPlanes { ids: Vec::new(), x: Vec::new(), y: Vec::new() },
    footprints: Vec::new(),
    opaque: Vec::new(),
    flat: Vec::new(),
    clip: None,
};

/// What a segment that paints keeps beside its bounds.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SegmentBody {
    pub ops: Vec<PaintOp>,
    /// The planes of this segment's glyph runs; runs index into them.
    pub glyphs: GlyphPlanes,
    /// Each operation's footprint: it paints no pixel outside. A glyph
    /// run's is the union of its glyphs' (see `unit_footprint`).
    pub footprints: Vec<IRect>,
    /// Each operation's opaque interior (empty when none) and its color:
    /// there it paints that color whatever lies below.
    pub opaque: Vec<(IRect, u32)>,
    /// Where each operation has no antialiased pixels, as the union of two
    /// rectangles (a rounded shape's: all but its corners): a damage
    /// rectangle may cut it there (see `widen_damage`).
    pub flat: Vec<[IRect; 2]>,
    /// The clip the element applies to its children.
    pub clip: Option<(Bounds, [f32; 4])>,
}

/// The elements waiting to be built (`Graph::stale`), soonest due first:
/// each is due once the scroll travel reaches the travel when it was
/// checked plus its distance then.
#[derive(Default)]
pub(crate) struct Stale {
    heap: alloc::collections::BinaryHeap<core::cmp::Reverse<(i64, El)>>,
    /// Its length after the last compaction.
    kept: usize,
}

impl Stale {
    /// `el`, `distance` device pixels away at travel `at`.
    pub(crate) fn push(&mut self, el: El, distance: i64, at: i64) {
        self.heap.push(core::cmp::Reverse((at.saturating_add(distance), el)));
    }

    /// One waiting element that travel `travel` may have brought near,
    /// taken; `None` when none is due.
    fn due(&mut self, travel: i64) -> Option<El> {
        let &core::cmp::Reverse((due, _)) = self.heap.peek()?;
        if due > travel { return None; }
        self.heap.pop().map(|core::cmp::Reverse((_, el))| el)
    }

    /// Drops the entries of elements no longer waiting (`live` false),
    /// once the entries have doubled since the last time: in all, a
    /// constant per entry.
    fn compact(&mut self, live: impl Fn(El) -> bool) {
        if self.heap.len() <= 2 * self.kept.max(64) { return; }
        self.heap.retain(|core::cmp::Reverse((_, el))| live(*el));
        self.kept = self.heap.len();
    }

    pub(crate) fn is_empty(&self) -> bool { self.heap.is_empty() }
}

/// What a segment's content reads from the element's ancestors.
#[derive(Clone, Debug)]
pub(crate) struct Inherited {
    pub opacity: f32,
    pub text: ResolvedText,
    /// Every ancestor shows.
    pub visible: bool,
    /// The `visible` setting it inherits: hidden by an ancestor's
    /// `invisible()` (`Style::visible`).
    pub hidden: bool,
}

impl Inherited {
    pub(crate) fn root() -> Self {
        Self { opacity: 1.0, text: ResolvedText::default(), visible: true, hidden: false }
    }

    /// What `data`'s children inherit.
    fn child(&self, data: &Node) -> Self {
        Self {
            // An effect layer's opacity is the compositor's.
            opacity: if data.effect_root { self.opacity } else { self.opacity * data.style.opacity },
            text: if *data.sets_text { data.style.text.inherit(&self.text) } else { self.text },
            visible: self.visible && Graph::visible(data),
            hidden: !data.style.visible.unwrap_or(!self.hidden),
        }
    }
}

/// What each element passes to its children while a frame paints: inherited
/// values, place and layer (`Graph::context_memo`).
/// An index by slot into the entries set (an element's generation
/// checked): a frame's lookups are a table read, not a hash. The index is
/// four bytes a slot, kept between memos (a memo's dropping empties what
/// it set and gives it back), so a new memo writes no table the size of
/// the tree.
pub(crate) struct ContextMemo {
    index: Vec<u32>,
    entries: Vec<(El, (Inherited, Place, Option<usize>))>,
}

crate::local::ui_local! {
    static MEMO_INDEX: core::cell::Cell<Vec<u32>> = core::cell::Cell::new(Vec::new());
}

impl ContextMemo {
    /// A memo with the kept index, if no other memo holds it.
    pub(crate) fn new() -> Self {
        ContextMemo { index: MEMO_INDEX.with(|i| i.take()), entries: Vec::new() }
    }

    #[inline]
    pub(crate) fn get(&self, el: &El) -> Option<&(Inherited, Place, Option<usize>)> {
        let at = *self.index.get(el.slot_index())?;
        match self.entries.get(at.wrapping_sub(1) as usize) {
            Some((e, entry)) if e == el => Some(entry),
            _ => None,
        }
    }

    pub(crate) fn insert(&mut self, el: El, entry: (Inherited, Place, Option<usize>)) {
        let i = el.slot_index();
        if self.index.len() <= i { self.index.resize(i + 1, 0); }
        match self.index[i] {
            0 => { self.entries.push((el, entry)); self.index[i] = self.entries.len() as u32; }
            at => self.entries[at as usize - 1] = (el, entry),
        }
    }

    pub(crate) fn clear(&mut self) {
        for (el, _) in self.entries.drain(..) { self.index[el.slot_index()] = 0; }
    }
}

impl Default for ContextMemo {
    fn default() -> Self { ContextMemo::new() }
}

impl Drop for ContextMemo {
    fn drop(&mut self) {
        self.clear();
        let index = core::mem::take(&mut self.index);
        if index.capacity() == 0 { return; }
        let give = |i: &core::cell::Cell<Vec<u32>>| { let kept = i.take(); i.set(if kept.capacity() >= index.capacity() { kept } else { index }); };
        // (At a thread's end the kept index may be gone first.)
        #[cfg(feature = "std")]
        let _ = MEMO_INDEX.try_with(give);
        #[cfg(not(feature = "std"))]
        MEMO_INDEX.with(give);
    }
}

/// Where a content space lands on the canvas.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Place {
    /// Device pixels added to content coordinates: minus the scroll offsets
    /// of the scroll containers around it.
    pub shift: (i32, i32),
    /// The canvas and the ancestors' clips, intersected.
    pub clip: IRect,
    /// Pixels well inside every ancestor clip, where clipping changes
    /// nothing.
    pub interior: IRect,
    /// The ancestors' clips and rotations as drawn, outermost first: they
    /// shape how every operation under them paints.
    pub clips: Rc<[PaintOp]>,
    /// The rotations around it, and the scroll offsets inside them, in
    /// device pixels of its content space: under a rotation a rectangle
    /// reaches the canvas at `base` plus the bounds of its corners through
    /// this map (`Mat::rect`). `shift` stays the renderer's offset.
    pub matrix: Option<Mat>,
    /// The shift where the outermost rotation began.
    pub base: (i32, i32),
    /// The corner of the frame its children's values are in: the element's
    /// `origin_px` (each `moved_by` adds the offset `shift` takes on).
    pub origin: (i32, i32),
}

/// A 2D affine map: `x' = a x + c y + e`, `y' = b x + d y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}

impl Mat {
    /// A rotation by `degrees` clockwise (y down) about `(px, py)`.
    pub(crate) fn rotation(px: f32, py: f32, degrees: f32) -> Mat {
        // Quarter turns are exact: a turned box lands on its slot.
        let quarter = degrees / 90.0;
        let (sin, cos) = if quarter == crate::math::round(quarter) {
            match crate::math::round(quarter) as i64 % 4 {
                0 => (0.0, 1.0),
                1 | -3 => (1.0, 0.0),
                2 | -2 => (0.0, -1.0),
                _ => (-1.0, 0.0),
            }
        } else {
            let radians = degrees.to_radians();
            (crate::math::sin(radians), crate::math::cos(radians))
        };
        Mat { a: cos, b: sin, c: -sin, d: cos, e: px - cos * px + sin * py, f: py - sin * px - cos * py }
    }

    /// `inner`, then this.
    pub(crate) fn then(self, inner: Mat) -> Mat {
        Mat {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e,
            f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }

    pub(crate) fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        (self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }

    pub(crate) fn inverse(&self) -> Mat {
        let det = self.a * self.d - self.b * self.c;
        let k = if det.abs() > f32::EPSILON { 1.0 / det } else { 0.0 };
        let (a, b, c, d) = (self.d * k, -self.b * k, -self.c * k, self.a * k);
        Mat { a, b, c, d, e: -(a * self.e + c * self.f), f: -(b * self.e + d * self.f) }
    }

    /// The same map with lengths divided by `scale` (device to logical).
    fn logical(self, scale: f32) -> Mat {
        Mat { e: self.e / scale, f: self.f / scale, ..self }
    }

    pub(crate) fn translation(x: f32, y: f32) -> Mat {
        Mat { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: x, f: y }
    }

    /// The device pixels covering `r` through the map: the bounds of its
    /// corners, a pixel out for antialiasing. Empty stays empty.
    pub(crate) fn rect(&self, r: IRect) -> IRect {
        if damage::is_empty(&r) {
            return r;
        }
        let r = crate::space::bounded(&r);
        let corners = [(r.x0, r.y0), (r.x1, r.y0), (r.x0, r.y1), (r.x1, r.y1)].map(|(x, y)| self.apply(x as f32, y as f32));
        let fold = |pick: fn(&(f32, f32)) -> f32, min: bool| corners.iter().map(pick).fold(if min { f32::INFINITY } else { f32::NEG_INFINITY }, |acc, v| if min { acc.min(v) } else { acc.max(v) });
        let clamp = |v: f32| v.clamp(-(crate::space::LIMIT as f32), crate::space::LIMIT as f32) as i32;
        IRect {
            x0: clamp(crate::math::floor(fold(|p| p.0, true))) - 1,
            y0: clamp(crate::math::floor(fold(|p| p.1, true))) - 1,
            x1: clamp(crate::math::ceil(fold(|p| p.0, false))) + 1,
            y1: clamp(crate::math::ceil(fold(|p| p.1, false))) + 1,
        }
    }
}

impl Place {
    /// The root's place: the canvas `canvas` is the only clip. Pixels
    /// outside it do not exist.
    pub(crate) fn root(canvas: IRect) -> Self {
        Self { shift: (0, 0), clip: canvas, interior: canvas, clips: Rc::from(Vec::new()), matrix: None, base: (0, 0), origin: (0, 0) }
    }

    /// `rect`, in content space, on the canvas within the clips.
    pub(crate) fn device(&self, rect: IRect) -> IRect {
        match &self.matrix {
            Some(m) => crate::extent::place_device(&m.rect(rect), self.base.0, self.base.1, &self.clip),
            None => crate::extent::place_device(&rect, self.shift.0, self.shift.1, &self.clip),
        }
    }

    /// An opaque interior `rect` on the canvas: where clipping leaves it
    /// whole.
    pub(crate) fn device_opaque(&self, rect: IRect) -> IRect {
        // Under a rotation, no rectangle is whole on the canvas.
        if self.matrix.is_some() {
            return IRect::default();
        }
        let rect = crate::space::device(&crate::space::bounded(&rect), self.shift.0, self.shift.1, &self.interior);
        if damage::is_empty(&rect) { IRect::default() } else { rect }
    }

    /// The shift in logical pixels, for translating operations.
    fn offset(&self, scale: f32) -> (f32, f32) {
        (self.shift.0 as f32 / scale, self.shift.1 as f32 / scale)
    }
}

/// Every pixel, before any clip.
/// For how many frames after it flashed an element's flash follows it
/// (`UpdateKind::Track`): longer than a host shows a flash at 60 frames a
/// second.
const FLASH_FOLLOWED: u16 = 90;

pub(crate) const UNCLIPPED: IRect = IRect { x0: i32::MIN / 4, y0: i32::MIN / 4, x1: i32::MAX / 4, y1: i32::MAX / 4 };

/// `rects` less `holes`.
fn less(rects: Vec<IRect>, holes: &[IRect]) -> Vec<IRect> {
    let mut rects = rects;
    let mut part = Vec::new();
    for hole in holes {
        let mut next = Vec::with_capacity(rects.len());
        for piece in rects {
            part.clear();
            damage::subtract::<crate::memory::Heap>(&piece, hole, &mut part);
            next.extend(part.iter().copied().filter(|p| !damage::is_empty(p)));
        }
        rects = next;
    }
    rects
}

/// `r` moved by `shift` (see `space::shifted`, verified).
fn shifted(r: IRect, (dx, dy): (i32, i32)) -> IRect {
    crate::space::shifted(&crate::space::bounded(&r), dx, dy)
}

/// The device pixels a logical rectangle touches, grown by `margin` device
/// pixels. Non-finite edges cover everything.
fn px(x0: f32, y0: f32, x1: f32, y1: f32, scale: f32, margin: i32) -> IRect {
    let edges = [x0 * scale, y0 * scale, x1 * scale, y1 * scale];
    if edges.iter().any(|edge| !edge.is_finite()) {
        return UNCLIPPED;
    }
    let lo = |v: f32| (crate::math::floor(v).max((i32::MIN / 4) as f32) as i32).saturating_sub(margin);
    let hi = |v: f32| (crate::math::ceil(v).min((i32::MAX / 4) as f32) as i32).saturating_add(margin);
    IRect { x0: lo(edges[0]), y0: lo(edges[1]), x1: hi(edges[2]), y1: hi(edges[3]) }
}

/// The device pixels lying entirely inside a logical rectangle.
fn inner_px(x0: f32, y0: f32, x1: f32, y1: f32, scale: f32) -> IRect {
    let edges = [x0 * scale, y0 * scale, x1 * scale, y1 * scale];
    if edges.iter().any(|edge| !edge.is_finite() || edge.abs() > (i32::MAX / 4) as f32) {
        return IRect::default();
    }
    let r = IRect {
        x0: crate::math::ceil(edges[0]) as i32,
        y0: crate::math::ceil(edges[1]) as i32,
        x1: crate::math::floor(edges[2]) as i32,
        y1: crate::math::floor(edges[3]) as i32,
    };
    if damage::is_empty(&r) { IRect::default() } else { r }
}

fn px_bounds(bounds: &Bounds, grow: f32, scale: f32, margin: i32) -> IRect {
    px(bounds.x - grow, bounds.y - grow, bounds.right() + grow, bounds.bottom() + grow, scale, margin)
}

fn max4(values: &[f32; 4]) -> f32 {
    values.iter().fold(0.0f32, |max, &v| max.max(v))
}

/// A color as the frame buffer stores it: RGBA, eight bits each.
pub(crate) fn rgba8(color: Rgba) -> u32 {
    let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    (channel(color.r) << 24) | (channel(color.g) << 16) | (channel(color.b) << 8) | channel(color.a)
}

/// The two rectangles a rounded rectangle holds whole, as device pixels
/// lying entirely inside: its full height between the corner columns, and
/// its full width between the corner rows. Together, all but its corners.
fn rounded_cross(x0: f32, y0: f32, x1: f32, y1: f32, radius: f32, scale: f32) -> [IRect; 2] {
    [inner_px(x0 + radius, y0, x1 - radius, y1, scale), inner_px(x0, y0 + radius, x1, y1 - radius, scale)]
}

/// The larger of `rounded_cross`'s rectangles.
fn rounded_interior(x0: f32, y0: f32, x1: f32, y1: f32, radius: f32, scale: f32) -> IRect {
    let [tall, wide] = rounded_cross(x0, y0, x1, y1, radius, scale);
    let area = |r: &IRect| if damage::is_empty(r) { 0 } else { (r.x1 - r.x0) as i64 * (r.y1 - r.y0) as i64 };
    if area(&tall) >= area(&wide) { tall } else { wide }
}

/// Pixels a clip with these bounds and radii leaves whole: inside its edges
/// and away from its rounded corners.
fn clip_interior(bounds: &Bounds, radius: &[f32; 4], scale: f32) -> IRect {
    rounded_interior(bounds.x, bounds.y, bounds.right(), bounds.bottom(), max4(radius), scale)
}

/// A solid fill's opaque interior: inside its border and away from its
/// rounded corners, every pixel is the fill color, whatever lies below.
fn opaque_of(op: &PaintOp, scale: f32) -> (IRect, u32) {
    if let PaintOp::Quad { bounds, background: Some(Background::Solid(fill)), border, radius, opacity, .. } = op {
        let color = rgba8(*fill);
        if *opacity == 1.0 && color & 0xff == 0xff {
            // Inside the border; the inner corners curve no more than the
            // outer ones.
            let inset = max4(border);
            let rect = rounded_interior(bounds.x + inset, bounds.y + inset, bounds.right() - inset, bounds.bottom() - inset, max4(radius), scale);
            if !damage::is_empty(&rect) {
                return (rect, color);
            }
        }
    }
    (IRect::default(), 0)
}

/// Where `op` covers pixels only wholly or not at all. A quad with
/// whole-pixel edges and borders, square corners and no shadow: everywhere.
/// Another quad: inside its border ring, away from its corners (filled
/// wholly, or not at all), unless a shadow could show through a
/// translucent fill. Anything else: its opaque interior.
fn flat_of(op: &PaintOp, opaque: IRect, scale: f32) -> [IRect; 2] {
    if let PaintOp::Quad { bounds, background, border, dashed, radius, shadows, opacity, .. } = op {
        let whole = |v: f32| (v * scale - crate::math::round(v * scale)).abs() < 1e-3;
        let solid = matches!(background, None | Some(Background::Solid(_)));
        if shadows.is_empty()
            && solid
            && !*dashed
            && radius.iter().all(|&r| r == 0.0)
            && [bounds.x, bounds.y, bounds.right(), bounds.bottom()].into_iter().chain(*border).all(whole)
        {
            let all = px_bounds(bounds, 0.0, scale, 0);
            return [all, all];
        }
        let see_through = *opacity < 1.0 || !matches!(background, Some(Background::Solid(fill)) if rgba8(*fill) & 0xff == 0xff);
        // An inset shadow draws inside the box: nothing is flat there.
        if shadows.iter().any(|shadow| shadow.inset) {
            return [opaque, IRect::default()];
        }
        if shadows.is_empty() || !see_through {
            let inset = max4(border);
            return rounded_cross(bounds.x + inset, bounds.y + inset, bounds.right() - inset, bounds.bottom() - inset, max4(radius), scale);
        }
    }
    [opaque, IRect::default()]
}

/// A glyph's ink box at `size` pixels with baseline origin `(x, y)`,
/// slanted by `skew`, in logical pixels: `[left, top, right, bottom]`.
/// The renderer maps an outline point (gx, gy) to
/// (x + size * (gx + skew * gy), y - size * gy).
fn glyph_box(ink: [f32; 4], x: f32, y: f32, size: f32, skew: f32) -> [f32; 4] {
    let [x0, y0, x1, y1] = ink;
    let (slant0, slant1) = (skew * size * y0, skew * size * y1);
    [x + size * x0 + slant0.min(slant1), y - size * y1, x + size * x1 + slant0.max(slant1), y - size * y0]
}

/// A glyph's footprint: the pixels its ink box touches. Antialiasing only
/// shades pixels the outline passes through, and the outline stays within
/// its control points.
fn glyph_footprint(ink: Option<[f32; 4]>, x: f32, y: f32, size: f32, skew: f32, scale: f32) -> IRect {
    let Some(ink) = ink else { return IRect::default() };
    let [left, top, right, bottom] = glyph_box(ink, x, y, size, skew);
    px(left, top, right, bottom, scale, 0)
}

/// A glyph run's footprint: the pixels its glyphs' ink boxes touch. Kept
/// out of line: inlined into the segment loop it measured slower (callgrind,
/// full repaint of 10,000 rows).
#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn run_footprint(text: &mut TextSystem, glyphs: &GlyphPlanes, font: u32, size: f32, skew: f32, start: usize, end: usize, scale: f32) -> IRect {
    let mut b = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
    let slot = text.ink_slot(font);
    for g in start..end {
        if let Some(ink) = text.ink_in(slot, font, glyphs.ids[g]) {
            let [left, top, right, bottom] = glyph_box(ink, glyphs.x[g], glyphs.y[g], size, skew);
            b = [b[0].min(left), b[1].min(top), b[2].max(right), b[3].max(bottom)];
        }
    }
    if b[0] > b[2] { IRect::default() } else { px(b[0], b[1], b[2], b[3], scale, 0) }
}

/// A conservative footprint of `op`: every pixel the canvas renderer can
/// change while drawing it, antialiasing and shadows included. Shapes shade
/// only the pixels their outline touches; shadows blur beyond it. A glyph
/// run's is `run`, from its glyphs.
fn footprint(op: &PaintOp, run: IRect, scale: f32) -> IRect {
    match op {
        PaintOp::Quad { bounds, shadows, .. } => {
            let mut rect = px_bounds(bounds, 0.0, scale, 0);
            // An inset shadow stays inside the box.
            for shadow in shadows.iter().filter(|shadow| !shadow.inset) {
                // A canvas shadow blurs with sigma blur / 2; three sigma,
                // the spread and the offset bound it.
                let reach = 2.0 * shadow.blur + shadow.spread.max(0.0) + shadow.x.abs().max(shadow.y.abs());
                rect = damage::union(&rect, &px_bounds(bounds, reach, scale, 2));
            }
            rect
        }
        PaintOp::Glyphs { .. } => run,
        PaintOp::Path { bounds, view, commands, stroke, .. } => {
            let sx = if view.0 > 0.0 { bounds.width / view.0 } else { 1.0 };
            let sy = if view.1 > 0.0 { bounds.height / view.1 } else { 1.0 };
            let (mut x0, mut y0, mut x1, mut y1) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
            let mut add = |x: f32, y: f32, r: f32| {
                x0 = x0.min(x - r);
                y0 = y0.min(y - r);
                x1 = x1.max(x + r);
                y1 = y1.max(y + r);
            };
            for command in commands {
                match *command {
                    PathCommand::MoveTo(x, y) | PathCommand::LineTo(x, y) => add(x, y, 0.0),
                    PathCommand::QuadTo(cx, cy, x, y) => {
                        add(cx, cy, 0.0);
                        add(x, y, 0.0);
                    }
                    PathCommand::CubicTo(ax, ay, bx, by, x, y) => {
                        add(ax, ay, 0.0);
                        add(bx, by, 0.0);
                        add(x, y, 0.0);
                    }
                    // An arc stays within its radii of its endpoint (and of
                    // the previous point, already added).
                    PathCommand::ArcTo(rx, ry, _, _, x, y) => add(x, y, 2.0 * rx.abs().max(ry.abs())),
                    PathCommand::Close => {}
                }
            }
            if x0 > x1 {
                return IRect::default();
            }
            let grow = stroke.map_or(0.0, |(_, width)| width);
            px(bounds.x + x0 * sx - grow, bounds.y + y0 * sy - grow, bounds.x + x1 * sx + grow, bounds.y + y1 * sy + grow, scale, 1)
        }
        PaintOp::Icon { bounds, stroke_width, .. } => {
            let unit = bounds.width.min(bounds.height) / 24.0;
            px_bounds(bounds, stroke_width * unit, scale, 1)
        }
        PaintOp::Image { bounds, .. } => px_bounds(bounds, 0.0, scale, 1),
        PaintOp::PushClip { .. } | PaintOp::PushLayer { .. } | PaintOp::PushTransform { .. } | PaintOp::PopClip | PaintOp::Shift { .. } => IRect::default(),
    }
}

/// `el`'s layout rectangle as bounds, in content space.
/// `el`'s laid-out rectangle, before any paint-time transform.
/// In its own frame (its corner, `origin_px`), as its segment is.
pub(crate) fn raw_bounds(tree: &Elements, el: El) -> Option<Bounds> {
    let rect = tree.layout(el)?;
    let frame = if framed() { corner_of(&rect, FRAME_SCALE.with(core::cell::Cell::get)) } else { (0, 0) };
    Some(framed_bounds(&rect, frame))
}

/// `raw_bounds` in its parent's frame.
pub(crate) fn parent_bounds(tree: &Elements, el: El) -> Option<Bounds> {
    let frame = frame_of(tree, el);
    tree.layout(el).map(|rect| framed_bounds(&rect, frame))
}

/// `el`'s layout rectangle in the window's logical pixels.
pub(crate) fn absolute_bounds(tree: &Elements, el: El) -> Option<Bounds> {
    tree.layout(el).map(|rect| Bounds::new(crate::math::px(rect.x[0]), crate::math::px(rect.y[0]), crate::math::px(rect.x[1] - rect.x[0]), crate::math::px(rect.y[1] - rect.y[0])))
}

// Paint frames (`docs/history/FAMILIES_UI.md`, steps G and P). What paint keeps of
// an element (its segment, extent and ink) is in its own frame: the
// window's device pixels less its corner, a whole device pixel
// (`origin_px`), with how far that corner is from its parent's (`Node::
// at`). So an element moved by whole device pixels keeps every value but
// `at`. The places walks pass down are its parent's children's; its own
// is that moved by its offset (`entered`), and its children's add theirs.
// While any stored style has a transform, every frame is the window's
// (corners at 0), since transforms compose in window coordinates.

/// The scale frames are counted in (`Graph::scale`), set as it changes.
crate::local::window_local! {
    static FRAME_SCALE: core::cell::Cell<f32> = core::cell::Cell::new(1.0);
}

pub(crate) fn set_frame_scale(scale: f32) {
    FRAME_SCALE.with(|s| s.set(scale));
}

/// Whether frames are the elements' own corners (no transform stored).
pub(crate) fn framed() -> bool {
    TRANSFORMED.with(core::cell::Cell::get) == 0
}

/// `rect`'s corner in whole device pixels at `scale`, as `split_px`
/// finds it, from its layout units: exact (in `f64`) wherever `scale`
/// multiplies them exactly, so a rectangle moved by whole device pixels
/// keeps what is left (`framed_bounds`).
#[inline]
fn corner_of(rect: &XyRect, scale: f32) -> (i32, i32) {
    let whole = |v: Lu| -> Option<i32> {
        let d = device_f64(v, scale);
        if !(d.abs() < 1.0e9) {
            return None;
        }
        // The whole pixel at or below (a cast truncates toward zero).
        let t = d as i32;
        let w = if f64::from(t) > d { t - 1 } else { t };
        Some(if d - f64::from(w) > 1.0 - 1.0 / 1024.0 { w + 1 } else { w })
    };
    match (whole(rect.x[0]), whole(rect.y[0])) {
        (Some(x), Some(y)) => (x, y),
        _ => (0, 0),
    }
}

/// `v` in device pixels at `scale`.
#[inline]
fn device_f64(v: Lu, scale: f32) -> f64 {
    v.units() as f64 * f64::from(scale) / Lu::PER_PX as f64
}

/// `rect` as bounds in logical pixels, in the frame whose corner is
/// `frame` device pixels (the window's while frames are not kept). Where
/// it is not the window's, the corner is taken off in device pixels
/// before rounding to `f32`: what is left is the same wherever the
/// rectangle moves by whole device pixels.
#[inline]
fn framed_bounds(rect: &XyRect, frame: (i32, i32)) -> Bounds {
    let (width, height) = (crate::math::px(rect.x[1] - rect.x[0]), crate::math::px(rect.y[1] - rect.y[0]));
    if frame == (0, 0) || !framed() {
        return Bounds::new(crate::math::px(rect.x[0]), crate::math::px(rect.y[0]), width, height);
    }
    let scale = FRAME_SCALE.with(core::cell::Cell::get);
    let at = |v: Lu, f: i32| ((device_f64(v, scale) - f64::from(f)) / f64::from(scale)) as f32;
    Bounds::new(at(rect.x[0], frame.0), at(rect.y[0], frame.1), width, height)
}

/// Whether `scale` multiplies any layout length exactly in `f64` (its
/// significand has at most 5 bits, as 1, 1.25, 1.5, 2 or 2.25 do), so
/// that `corner_of` and `framed_bounds` are exact.
pub(crate) fn exact_scale(scale: f32) -> bool {
    scale.is_finite() && scale > 0.0 && scale.to_bits() & ((1 << 19) - 1) == 0
}

/// Whether `el`'s rectangle has the size of the segment keyed `key`
/// (`localized`).
#[inline]
fn same_size(tree: &Elements, el: El, key: Option<[u32; 5]>) -> bool {
    match (tree.local_rect(el), key) {
        (Some(rect), Some(key)) => crate::math::px(rect.x[1] - rect.x[0]).to_bits() == key[2] && crate::math::px(rect.y[1] - rect.y[0]).to_bits() == key[3],
        _ => false,
    }
}


/// `v` logical pixels at `scale`: the whole device pixel at or below it,
/// or the one above when within 1/1024 of it, and what is left in logical
/// pixels. `None` past ±2^30 device pixels.
fn split_px(v: f32, scale: f32) -> Option<(i32, f32)> {
    let d = v * scale;
    // Within ±2^30: whole pixels convert exactly and stay in `i32`.
    if !(d.abs() < 1.0e9) {
        return None;
    }
    // The whole pixel at or below (a cast truncates toward zero).
    let t = d as i32;
    let whole = if (t as f32) > d { t - 1 } else { t };
    // Exact: both are within a pixel of each other.
    let rest = d - whole as f32;
    const NEAR: f32 = 1.0 / 1024.0;
    if rest < NEAR {
        Some((whole, 0.0))
    } else if rest > 1.0 - NEAR {
        Some((whole + 1, 0.0))
    } else {
        Some((whole, rest / scale))
    }
}

/// `el`'s corner in whole device pixels of the window: the whole pixel a
/// local segment of its rectangle lands on (`localized`). The window's
/// origin while transforms are stored, or for an element not laid out.
pub(crate) fn origin_px(tree: &Elements, el: El) -> (i32, i32) {
    if !framed() {
        return (0, 0);
    }
    match tree.layout(el) {
        Some(rect) => corner_of(&rect, FRAME_SCALE.with(core::cell::Cell::get)),
        None => (0, 0),
    }
}

/// The corner of `el`'s frame: its parent's (`origin_px`).
pub(crate) fn frame_of(tree: &Elements, el: El) -> (i32, i32) {
    tree.parent(el).map_or((0, 0), |p| origin_px(tree, p))
}

/// How far `el`'s children's frame is from its own: its corner less its
/// parent's.
pub(crate) fn offset_px(tree: &Elements, el: El) -> (i32, i32) {
    if !framed() {
        return (0, 0);
    }
    let (a, b) = (origin_px(tree, el), frame_of(tree, el));
    (a.0 - b.0, a.1 - b.1)
}

/// `offset_px` for an element in the frame whose corner is `frame`.
pub(crate) fn offset_in(tree: &Elements, el: El, frame: (i32, i32)) -> (i32, i32) {
    if !framed() {
        return (0, 0);
    }
    debug_assert_eq!(frame, frame_of(tree, el), "a frame is its element's parent's corner");
    let a = origin_px(tree, el);
    (a.0 - frame.0, a.1 - frame.1)
}

/// `by`, a move of a rectangle in layout units, in whole device pixels:
/// `None` unless it is whole (exactly, where `exact_scale`; else within
/// `localized`'s 1/1024) and frames are
/// the elements' corners, so that a subtree moved by it keeps what paint
/// holds of it below its root.
pub(crate) fn whole_px(by: (craft_layout::Lu, craft_layout::Lu)) -> Option<(i32, i32)> {
    if !framed() {
        return None;
    }
    let scale = FRAME_SCALE.with(core::cell::Cell::get);
    // Exactly whole where the scale multiplies layout units exactly: a
    // subtree carried keeps what is left of each corner, so a move a unit
    // short of a pixel (rounding in a flex share) is not one.
    let exact = exact_scale(scale);
    let whole = |v: craft_layout::Lu| -> Option<i32> {
        if exact {
            let d = device_f64(v, scale);
            let r = libm::round(d);
            return (d == r && r.abs() < 1.0e9).then_some(r as i32);
        }
        let d = crate::math::px(v) * scale;
        let r = crate::math::round(d);
        ((d - r).abs() < 1.0 / 1024.0 && r.abs() < 1.0e9).then_some(r as i32)
    };
    Some((whole(by.0)?, whole(by.1)?))
}

/// `r` moved by `offset` device pixels, from a child's frame to its
/// parent's (empty stays empty).
#[inline]
pub(crate) fn moved_rect(r: IRect, offset: (i32, i32)) -> IRect {
    if offset == (0, 0) || damage::is_empty(&r) {
        return r;
    }
    shifted(r, offset)
}


/// Where `el` shows: its layout rectangle through its own and its
/// ancestors' paint-time transforms. Painting, clipping, extents and hit
/// testing all read this, so a transform is part of where a pixel lands
/// and of `inside` (`crate::hit`).
pub(crate) fn layout_bounds(tree: &Elements, el: El) -> Option<Bounds> {
    let bounds = raw_bounds(tree, el)?;
    Some(tree.view(el).map_or(bounds, |view| transform_of(view).rect(&bounds)))
}

/// `layout_bounds` in the window's logical pixels, whatever the frames.
pub(crate) fn window_bounds(tree: &Elements, el: El) -> Option<Bounds> {
    let bounds = absolute_bounds(tree, el)?;
    Some(tree.view(el).map_or(bounds, |view| transform_of(view).rect(&bounds)))
}


/// A view's `layout_bounds` and `offset_px`, from one read of its layout.
/// `frame` is its parent's corner, as the place its parent passed on
/// holds it (`Place::origin`).
fn view_placed(el: ElView<'_>, frame: (i32, i32)) -> (Option<Bounds>, (i32, i32)) {
    let Some(rect) = el.layout() else { return (None, (0, 0)) };
    if !framed() {
        return (Some(transform_of(el).rect(&framed_bounds(&rect, (0, 0)))), (0, 0));
    }
    debug_assert!(frame == el.parent().map_or((0, 0), view_origin), "a place's origin is its element's corner");
    let own = corner_of(&rect, FRAME_SCALE.with(core::cell::Cell::get));
    (Some(transform_of(el).rect(&framed_bounds(&rect, own))), (own.0 - frame.0, own.1 - frame.1))
}

/// `origin_px` for a view.
fn view_origin(el: ElView<'_>) -> (i32, i32) {
    if !framed() {
        return (0, 0);
    }
    el.layout().map_or((0, 0), |rect| corner_of(&rect, FRAME_SCALE.with(core::cell::Cell::get)))
}


/// An axis-aligned affine map: `(x, y)` to `(sx x + tx, sy y + ty)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Affine2 {
    pub sx: f32,
    pub sy: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Affine2 {
    pub(crate) const IDENTITY: Affine2 = Affine2 { sx: 1.0, sy: 1.0, tx: 0.0, ty: 0.0 };

    pub(crate) fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    /// `inner`, then this.
    fn after(self, inner: Affine2) -> Affine2 {
        Affine2 { sx: self.sx * inner.sx, sy: self.sy * inner.sy, tx: self.sx * inner.tx + self.tx, ty: self.sy * inner.ty + self.ty }
    }

    pub(crate) fn rect(&self, b: &Bounds) -> Bounds {
        if self.is_identity() {
            return *b;
        }
        let (x0, x1) = (self.sx * b.x + self.tx, self.sx * b.right() + self.tx);
        let (y0, y1) = (self.sy * b.y + self.ty, self.sy * b.bottom() + self.ty);
        Bounds::new(x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs())
    }

    /// How much a length grows: the smaller scale (radii, stroke widths).
    fn length(&self) -> f32 {
        self.sx.abs().min(self.sy.abs())
    }
}

// How many stored styles have a transform: none means no element needs
// its ancestors walked.
crate::local::window_local! {
    static TRANSFORMED: core::cell::Cell<usize> = core::cell::Cell::new(0);
}

/// `style`'s own transform for an element laid out at `bounds`, in layout
/// coordinates: about its origin, scale then translation.
fn local_transform(style: &crate::style::Style, bounds: &Bounds) -> Affine2 {
    local_transform_of(style, bounds, false)
}

/// `local_transform`, or none for a composited effect root (`as_layer`):
/// the compositor moves and scales the layer instead (an effect root does
/// not rotate).
fn local_transform_of(style: &crate::style::Style, bounds: &Bounds, as_layer: bool) -> Affine2 {
    let Some(t) = style.transform else { return Affine2::IDENTITY };
    if as_layer {
        return Affine2::IDENTITY;
    }
    let (ox, oy) = (bounds.x + bounds.width * t.origin[0], bounds.y + bounds.height * t.origin[1]);
    Affine2 { sx: t.scale[0], sy: t.scale[1], tx: ox + t.translate[0] - t.scale[0] * ox, ty: oy + t.translate[1] - t.scale[1] * oy }
}

/// What an element's own transform does to the transform `total` below it
/// (`transform_of`'s step): nothing (`None`), its style's transform about
/// its bounds, or, sticky, its hold in view and then that.
enum Own {
    None,
    Local(Affine2),
    Sticky(Affine2, (f32, f32)),
}

impl Own {
    fn of(view: ElView<'_>) -> Own {
        let (Some(data), Some(rect)) = (view.context(), view.layout()) else { return Own::None };
        let bounds = Bounds::new(crate::math::px(rect.x[0]), crate::math::px(rect.y[0]), crate::math::px(rect.x[1] - rect.x[0]), crate::math::px(rect.y[1] - rect.y[0]));
        match data.style.sticky {
            // Held in view first, then its own transform about where it holds.
            Some(insets) => {
                let (dx, dy) = sticky_offset(view, insets, &bounds);
                let held = Bounds::new(bounds.x + dx, bounds.y + dy, bounds.width, bounds.height);
                Own::Sticky(local_transform(&data.style, &held), (dx, dy))
            }
            None if data.style.transform.is_none() => Own::None,
            None => Own::Local(local_transform_of(&data.style, &bounds, data.effect_root)),
        }
    }

    fn apply(self, total: Affine2) -> Affine2 {
        match self {
            Own::None => total,
            Own::Local(local) => local.after(total),
            Own::Sticky(local, (dx, dy)) => local.after(Affine2 { sx: 1.0, sy: 1.0, tx: dx, ty: dy }.after(total)),
        }
    }
}

crate::local::window_local! {
    /// While the oracle's full paint walks (`Graph::full_paint`), when the
    /// tree holds still: each element's `transform_of`, by slot.
    static TRANSFORMS: core::cell::RefCell<Option<Vec<Option<(El, Affine2)>>>> = core::cell::RefCell::new(None);
}

/// Keeps `transform_of`'s values while `f` runs, which changes nothing
/// they read (layout, styles, scroll offsets, effect roots).
pub(crate) fn transforms_kept<R>(f: impl FnOnce() -> R) -> R {
    let was = TRANSFORMS.with(|memo| memo.borrow_mut().replace(Vec::new()));
    let r = f();
    TRANSFORMS.with(|memo| *memo.borrow_mut() = was);
    r
}

/// The transform from `el`'s layout coordinates to where it shows: its own
/// and every ancestor's, innermost first.
///
/// Kept (`transforms_kept`): an element with no transform of its own shows
/// as its parent does, the very value (`Own::None` leaves `total` as it
/// is), so only elements with one walk their ancestors, and each element
/// is reached once.
pub(crate) fn transform_of(el: ElView<'_>) -> Affine2 {
    if TRANSFORMED.with(core::cell::Cell::get) == 0 {
        return Affine2::IDENTITY;
    }
    let kept = TRANSFORMS.with(|memo| memo.borrow().is_some());
    if !kept {
        return transform_walk(el);
    }
    let get = |view: ElView<'_>| TRANSFORMS.with(|memo| {
        let memo = memo.borrow();
        let id = view.id();
        memo.as_ref()?.get(id.slot_index()).copied().flatten().filter(|&(at, _)| at == id).map(|(_, t)| t)
    });
    // Up to the first element whose value is known or has a transform of
    // its own; those below it show as it does.
    let mut path = Vec::new();
    let mut at = Some(el);
    let total = loop {
        let Some(view) = at else { break Affine2::IDENTITY };
        if let Some(t) = get(view) { break t; }
        if !matches!(Own::of(view), Own::None) {
            let t = transform_walk(view);
            path.push(view.id());
            break t;
        }
        path.push(view.id());
        at = view.parent();
    };
    TRANSFORMS.with(|memo| {
        if let Some(memo) = memo.borrow_mut().as_mut() {
            for id in path {
                let i = id.slot_index();
                if memo.len() <= i { memo.resize(i + 1, None); }
                memo[i] = Some((id, total));
            }
        }
    });
    total
}

/// `transform_of`, every ancestor walked.
fn transform_walk(el: ElView<'_>) -> Affine2 {
    let mut total = Affine2::IDENTITY;
    let mut at = Some(el);
    while let Some(view) = at {
        total = Own::of(view).apply(total);
        at = view.parent();
    }
    total
}

/// How far a sticky element laid out at `bounds` moves to hold in view
/// (`Style::sticky`, insets top, right, bottom, left): within its nearest
/// scroll container's padding box as scrolled, each side with an inset no
/// closer to that edge than the inset, and the element kept inside its
/// parent's content box (the scrolled content when the parent is the
/// scroll container, as CSS's containing block is). Nothing without a
/// scroll container.
pub(crate) fn sticky_offset(el: ElView<'_>, insets: [Option<f32>; 4], bounds: &Bounds) -> (f32, f32) {
    let box_of = |view: ElView<'_>| view.layout().map(|r| Bounds::new(crate::math::px(r.x[0]), crate::math::px(r.y[0]), crate::math::px(r.x[1] - r.x[0]), crate::math::px(r.y[1] - r.y[0])));
    let parent = el.parent();
    let mut at = parent;
    let mut container = None;
    while let Some(view) = at {
        if let Some(data) = view.context()
            && let Some(scroll) = data.scroll()
        {
            container = Some((view, data, scroll));
            break;
        }
        at = view.parent();
    }
    let Some((scroller, data, scroll)) = container else { return (0.0, 0.0) };
    let Some(view_box) = box_of(scroller) else { return (0.0, 0.0) };
    let [bt, br, bb, bl] = data.style.border;
    // The scrollport, in the coordinates the content is laid out in.
    let port = [view_box.x + bl + scroll.offset.0, view_box.y + bt + scroll.offset.1, view_box.right() - br + scroll.offset.0, view_box.bottom() - bb + scroll.offset.1];
    // The parent's content box, unless the parent is the scroller.
    let within = match parent {
        Some(p) if p.context().is_some_and(|d| d.scroll().is_none()) => box_of(p).zip(p.context()).map(|(b, d)| {
            let [pt, pr, pb, pl] = d.style.padding;
            let [qt, qr, qb, ql] = d.style.border;
            [b.x + pl + ql, b.y + pt + qt, b.right() - pr - qr, b.bottom() - pb - qb]
        }),
        _ => None,
    };
    let [top, right, bottom, left] = insets;
    let axis = |start: Option<f32>, end: Option<f32>, lo: f32, hi: f32, port: (f32, f32), within: Option<(f32, f32)>| {
        let mut d = 0.0f32;
        if let Some(inset) = start {
            d = d.max(port.0 + inset - lo);
        }
        if let Some(inset) = end {
            d = d.min(port.1 - inset - hi);
        }
        match within {
            Some((_, last)) if d > 0.0 => d.min((last - hi).max(0.0)),
            Some((first, _)) if d < 0.0 => d.max((first - lo).min(0.0)),
            _ => d,
        }
    };
    let dx = axis(left, right, bounds.x, bounds.right(), (port[0], port[2]), within.map(|w| (w[0], w[2])));
    let dy = axis(top, bottom, bounds.y, bounds.bottom(), (port[1], port[3]), within.map(|w| (w[1], w[3])));
    (dx, dy)
}

/// Radii drawn on a box after a transform scaled lengths by `k`, on the
/// box it shows as (`shown`): one rule for quads, clips and hit testing.
fn shown_radii(radius: &[f32; 4], k: f32, shown: &Bounds) -> [f32; 4] {
    crate::paint::corner_radii(shown.width, shown.height, radius.map(|r| r * k))
}

/// The box `el` shows as and the corner radii it is drawn and clipped
/// with, in logical pixels: exactly its quad's and its clip's (the same
/// `corner_radii` in its own space, then through its transforms). Hit
/// testing tests this shape.
pub(crate) fn shown_shape(tree: &Elements, el: El) -> Option<(Bounds, [f32; 4])> {
    shown_shape_in(tree, el, origin_px(tree, el))
}

/// `shown_shape` in the frame whose corner is `frame` (`device_bounds_in`).
pub(crate) fn shown_shape_in(tree: &Elements, el: El, frame: (i32, i32)) -> Option<(Bounds, [f32; 4])> {
    let bounds = framed_bounds(&tree.layout(el)?, frame);
    let view = tree.view(el)?;
    let radius = sided(view.context()?).radius;
    Some(shape_of(&bounds, radius, &transform_of(view)))
}

/// A box laid out at `bounds` asking for `radius`, shown through `shown`:
/// where it shows and its corner radii there, as its quad is painted
/// (radii from `corner_radii`, then `mapped` when there is a transform).
fn shape_of(bounds: &Bounds, radius: [f32; 4], shown: &Affine2) -> (Bounds, [f32; 4]) {
    let local = crate::paint::corner_radii(bounds.width, bounds.height, radius);
    if shown.is_identity() {
        return (*bounds, local);
    }
    let rect = shown.rect(bounds);
    (rect, shown_radii(&local, shown.length(), &rect))
}

/// `op` through `a`: positions and sizes through the map, widths and radii
/// by its smaller scale. Glyph positions move with their planes.
fn mapped(op: &PaintOp, a: Affine2) -> PaintOp {
    let k = a.length();
    match op {
        PaintOp::Quad { bounds, background, border, border_color, dashed, radius, corners, shadows, opacity } => PaintOp::Quad {
            corners: *corners,
            bounds: a.rect(bounds),
            background: background.clone(),
            border: [border[0] * a.sy.abs(), border[1] * a.sx.abs(), border[2] * a.sy.abs(), border[3] * a.sx.abs()],
            border_color: *border_color,
            dashed: *dashed,
            radius: shown_radii(radius, k, &a.rect(bounds)),
            shadows: shadows
                .iter()
                .map(|shadow| crate::style::Shadow { x: shadow.x * a.sx, y: shadow.y * a.sy, blur: shadow.blur * k, spread: shadow.spread * k, ..*shadow })
                .collect(),
            opacity: *opacity,
        },
        PaintOp::Glyphs { font, size, color, skew, opacity, start, end } => {
            PaintOp::Glyphs { font: *font, size: size * a.sy.abs(), color: *color, skew: *skew, opacity: *opacity, start: *start, end: *end }
        }
        PaintOp::Path { bounds, view, commands, fill, stroke, opacity } => {
            PaintOp::Path { bounds: a.rect(bounds), view: *view, commands: commands.clone(), fill: *fill, stroke: stroke.map(|(color, width)| (color, width * k)), opacity: *opacity }
        }
        PaintOp::Icon { bounds, data, color, stroke_width, fill, opacity } => {
            PaintOp::Icon { bounds: a.rect(bounds), data, color: *color, stroke_width: stroke_width * k, fill: *fill, opacity: *opacity }
        }
        PaintOp::Image { bounds, image, opacity } => PaintOp::Image { bounds: a.rect(bounds), image: *image, opacity: *opacity },
        PaintOp::PushClip { bounds, radius, corners } => PaintOp::PushClip { bounds: a.rect(bounds), radius: shown_radii(radius, k, &a.rect(bounds)), corners: *corners },
        other => other.clone(),
    }
}

/// `el`'s layout bounds in device pixels of its content space (the pixels
/// they touch), as its segment records them.
pub(crate) fn device_bounds(tree: &Elements, el: El, data: &Node, scale: f32) -> Option<IRect> {
    device_bounds_in(tree, el, data, scale, origin_px(tree, el))
}

/// `device_bounds` in the frame whose corner is `frame` (its parent's
/// `origin_px`, as a walk down to it holds).
pub(crate) fn device_bounds_in(tree: &Elements, el: El, data: &Node, scale: f32, frame: (i32, i32)) -> Option<IRect> {
    let absolute = framed_bounds(&tree.layout(el)?, frame);
    let shown = tree.view(el).map_or(Affine2::IDENTITY, transform_of);
    if is_local(data, &shown) && let (bounds, origin, Some(_)) = localized(&absolute, scale) {
        let r = px_bounds(&bounds, 0.0, scale, 0);
        return Some(IRect { x0: r.x0 + origin.0, y0: r.y0 + origin.1, x1: r.x1 + origin.0, y1: r.y1 + origin.1 });
    }
    Some(px_bounds(&shown.rect(&absolute), 0.0, scale, 0))
}

/// Whether `data`'s segment is local (`Segment`): it is not turned and does
/// not read its children's places (gap rules).
fn is_local(data: &Node, shown: &Affine2) -> bool {
    shown.is_identity() && !data.style.gap_rules.iter().any(Option::is_some)
}

/// `data`'s hit slop in whole device pixels, rounded up.
pub(crate) fn hit_slop_px(data: &Node, scale: f32) -> i32 {
    let px = data.style.hit_slop * scale;
    if px > 0.0 { crate::math::ceil(px) as i32 } else { 0 }
}

/// `r` grown by `k` device pixels on every side (empty stays empty).
pub(crate) fn grown(r: &IRect, k: i32) -> IRect {
    if k <= 0 || damage::is_empty(r) {
        return *r;
    }
    IRect { x0: r.x0 - k, y0: r.y0 - k, x1: r.x1 + k, y1: r.y1 + k }
}

/// Whether `data` draws its subtree as one group at its opacity (when it
/// has children): translucent content fades as one surface, with nothing
/// below showing through between its parts.
pub(crate) fn layers(data: &Node) -> bool {
    data.style.opacity < 1.0 && !data.effect_root
}

/// Whether `data` clips its children to its bounds: by `overflow_hidden`,
/// as a scroller, or as an element that keeps its children off its corners
/// (`avoid_corners`), whose children's content already lies inside its
/// shape and whose padded rows and pictures run to its edges (layout's
/// `children_clearance`): their backgrounds end at its curve.
pub(crate) fn clips(data: &Node) -> bool {
    data.style.clip || data.scroll().is_some() || data.style.containment.avoids_corners()
}

/// The scroll offset as the device-pixel shift of the content.
pub(crate) fn scroll_shift(data: &Node, scale: f32) -> (i32, i32) {
    // Within `[0, max]` in device pixels whatever the offset holds
    // (`space::scroll_px`, verified); painting and hit testing both place
    // the content by this shift.
    let device = |offset: f32, max: f32| crate::space::scroll_px(crate::math::round(offset * scale) as i64, crate::math::floor(max * scale) as i64);
    data.scroll().map_or((0, 0), |scroll| (device(scroll.offset.0, scroll.max.0), device(scroll.offset.1, scroll.max.1)))
}

/// `data`'s rotation, if it has one, in device pixels of its content
/// space: its layout transform (`Style::layout_linear`) about the centre of
/// its own box (`bounds`, which the engine centres in its slot), then its
/// visual rotation about its origin in that slot, as WPF applies a
/// `LayoutTransform` and then a `RenderTransform`.
pub(crate) fn rotation_of(data: &Node, bounds: &Bounds, scale: f32) -> Option<Mat> {
    let layout = data.style.layout_linear;
    // A composited effect root's rotation is the compositor's.
    let visual = data.style.transform.filter(|t| t.rotate != 0.0 && !data.effect_root);
    if layout.is_none() && visual.is_none() {
        return None;
    }
    let (cx, cy) = ((bounds.x + bounds.width * 0.5) * scale, (bounds.y + bounds.height * 0.5) * scale);
    // The layout map's entries as paint reads them.
    let layout = layout.map(|l| [l.a, l.b, l.c, l.d].map(crate::math::number));
    let turn = layout.map(|[a, b, c, d]| Mat { a, b, c, d, e: cx - (a * cx + c * cy), f: cy - (b * cx + d * cy) });
    let Some(t) = visual else { return turn };
    // Its slot: the bounds of its box mapped, about its centre.
    let (w, h) = match layout {
        Some([a, b, c, d]) => (a.abs() * bounds.width + c.abs() * bounds.height, b.abs() * bounds.width + d.abs() * bounds.height),
        None => (bounds.width, bounds.height),
    };
    let (x0, y0) = (bounds.x + (bounds.width - w) * 0.5, bounds.y + (bounds.height - h) * 0.5);
    let (px, py) = ((x0 + w * t.origin[0]) * scale, (y0 + h * t.origin[1]) * scale);
    let spin = Mat::rotation(px, py, t.rotate);
    Some(turn.map_or(spin, |turn| spin.then(turn)))
}

/// Where `el` itself draws, given where its parent's content lands: there,
/// rotated by its own rotation, if it has one. The rotation opens a
/// transform the renderer draws its operations and its subtree through.
pub(crate) fn own_place(place: &Place, data: &Node, bounds: Option<Bounds>, scale: f32) -> Place {
    let Some(r) = bounds.and_then(|bounds| rotation_of(data, &bounds, scale)) else { return place.clone() };
    // The renderer draws in logical pixels already moved by the shift.
    let (dx, dy) = place.offset(scale);
    let bracket = Mat::translation(dx, dy).then(r.logical(scale)).then(Mat::translation(-dx, -dy));
    let mut clips = place.clips.to_vec();
    clips.push(PaintOp::PushTransform { matrix: [bracket.a, bracket.b, bracket.c, bracket.d, bracket.e, bracket.f] });
    let (matrix, base) = match place.matrix {
        Some(m) => (m.then(r), place.base),
        // The first rotation: rectangles go through it from here.
        None => (r, place.shift),
    };
    Place { matrix: Some(matrix), base, interior: IRect::default(), clips: clips.into(), ..place.clone() }
}

/// `el`'s rotation as shown, if it has one (see `rotation_of`).
pub(crate) fn rotation_at(tree: &Elements, el: El, scale: f32) -> Option<Mat> {
    let data = tree.context(el)?;
    if !rotates(data) {
        return None;
    }
    rotation_of(data, &layout_bounds(tree, el)?, scale)
}

/// The rotations of `el` and its ancestors, composed (outermost last
/// applied), in device pixels: where it shows, as `Place::matrix` and its
/// own rotation give it.
pub(crate) fn rotations_of(tree: &Elements, el: El, scale: f32) -> Option<Mat> {
    if TRANSFORMED.with(core::cell::Cell::get) == 0 {
        return None;
    }
    let mut total: Option<Mat> = None;
    let mut at = Some(el);
    while let Some(current) = at {
        if let Some(r) = rotation_at(tree, current, scale) {
            total = Some(total.map_or(r, |inner| r.then(inner)));
        }
        at = tree.parent(current);
    }
    total
}

/// Where the logical rectangle `rect` of `el` shows when a rotation is on
/// its path: its corners through, from `el` outward, each ancestor's scroll
/// (on its content) and each element's rotation, as `Place` maps them.
/// `None` without a rotation (the caller then subtracts scroll offsets).
pub(crate) fn shown_corners(tree: &Elements, el: El, rect: &Bounds, scale: f32) -> Option<[(f32, f32); 4]> {
    rotations_of(tree, el, scale)?;
    let mut corners = [(rect.x, rect.y), (rect.right(), rect.y), (rect.x, rect.bottom()), (rect.right(), rect.bottom())].map(|(x, y)| (x * scale, y * scale));
    let mut at = Some(el);
    let mut first = true;
    while let Some(current) = at {
        let Some(data) = tree.context(current) else { break };
        if !first {
            let (sx, sy) = scroll_shift(data, scale);
            corners = corners.map(|(x, y)| (x - sx as f32, y - sy as f32));
        }
        if let Some(r) = rotation_at(tree, current, scale) {
            corners = corners.map(|(x, y)| r.apply(x, y));
        }
        first = false;
        at = tree.parent(current);
    }
    Some(corners.map(|(x, y)| (x / scale, y / scale)))
}

/// Whether `data` rotates what it and its subtree draw.
pub(crate) fn rotates(data: &Node) -> bool {
    data.style.layout_linear.is_some() || data.style.transform.is_some_and(|t| t.rotate != 0.0) && !data.effect_root
}

/// Where `el`'s children land, given where `el` does.
pub(crate) fn child_place(tree: &Elements, el: El, data: &Node, place: &Place, scale: f32) -> Place {
    if !clips(data) && !rotates(data) {
        return moved_by(place.clone(), offset_px(tree, el));
    }
    child_place_within(layout_bounds(tree, el), offset_px(tree, el), data, place, scale)
}

/// Where `el`'s own segment, extent and ink land, given the place its
/// parent passes on: that moved by its offset as stored (`Node::at`).
pub(crate) fn entered(data: &Node, place: &Place) -> Place {
    moved_by(place.clone(), data.at())
}

/// `child_place` from what `Placed` measured of `el` once.
fn child_place_from(at: &Placed, data: &Node, place: &Place, scale: f32) -> Place {
    if !clips(data) && !rotates(data) {
        return moved_by(place.clone(), at.offset);
    }
    child_place_within(at.layout, at.offset, data, place, scale)
}

/// An element's geometry, read once from its layout and the corner of the
/// frame it is in (its place's `origin`), for walks that would otherwise
/// read it several times over.
pub(crate) struct Placed {
    /// `raw_bounds` (its own frame).
    pub raw: Option<Bounds>,
    /// `layout_bounds` (its own frame).
    pub layout: Option<Bounds>,
    /// `offset_px`.
    pub offset: (i32, i32),
}

impl Placed {
    /// `el`'s, in the frame whose corner is `frame` (its parent's
    /// `origin_px`).
    pub(crate) fn of(tree: &Elements, el: El, frame: (i32, i32)) -> Self {
        let Some(rect) = tree.layout(el) else {
            return Self { raw: None, layout: None, offset: (0, 0) };
        };
        if !framed() {
            let absolute = framed_bounds(&rect, (0, 0));
            let layout = tree.view(el).map_or(absolute, |view| transform_of(view).rect(&absolute));
            return Self { raw: Some(absolute), layout: Some(layout), offset: (0, 0) };
        }
        debug_assert_eq!(frame, frame_of(tree, el), "a place's origin is its element's parent's corner");
        let own = corner_of(&rect, FRAME_SCALE.with(core::cell::Cell::get));
        let raw = framed_bounds(&rect, own);
        let layout = tree.view(el).map_or(raw, |view| transform_of(view).rect(&raw));
        Self { raw: Some(raw), layout: Some(layout), offset: (own.0 - frame.0, own.1 - frame.1) }
    }
}

/// `child_place` for an element whose layout bounds are `bounds`.
/// Where an element clips its children (CSS `overflow`): its padding box,
/// inside its border, with each corner's radius less the wider border
/// beside it. Children never paint over its border.
pub(crate) fn clip_box(bounds: &Bounds, data: &Node) -> (Bounds, [f32; 4]) {
    let style = sided(data);
    let [top, right, bottom, left] = style.border.map(|b| b.max(0.0));
    let inner = Bounds::new(bounds.x + left, bounds.y + top, (bounds.width - left - right).max(0.0), (bounds.height - top - bottom).max(0.0));
    let outer = crate::paint::corner_radii(bounds.width, bounds.height, style.radius);
    let [tl, tr, br, bl] = outer;
    let radius = [(tl - top.max(left)).max(0.0), (tr - top.max(right)).max(0.0), (br - bottom.max(right)).max(0.0), (bl - bottom.max(left)).max(0.0)];
    (inner, crate::paint::corner_radii(inner.width, inner.height, radius))
}

#[inline]
/// `bounds` are in its own frame, `place` the one its parent passes on.
fn child_place_within(bounds: Option<Bounds>, offset: (i32, i32), data: &Node, place: &Place, scale: f32) -> Place {
    child_place_at(bounds, data, &moved_by(place.clone(), offset), scale)
}

/// `place` with its children's frame `offset` device pixels on (`offset_px`).
pub(crate) fn moved_by(mut place: Place, offset: (i32, i32)) -> Place {
    if offset != (0, 0) {
        place.shift = (place.shift.0.saturating_add(offset.0), place.shift.1.saturating_add(offset.1));
        place.origin = (place.origin.0 + offset.0, place.origin.1 + offset.1);
        if let Some(m) = &mut place.matrix {
            *m = m.then(Mat::translation(offset.0 as f32, offset.1 as f32));
        }
    }
    place
}

/// `child_place_within` before the children's frame moves on.
fn child_place_at(bounds: Option<Bounds>, data: &Node, place: &Place, scale: f32) -> Place {
    let own = own_place(place, data, bounds, scale);
    let place = &own;
    if !clips(data) {
        return own.clone();
    }
    // Without layout the element has no bounds to clip to, and nothing
    // under it paints: its children's clip is empty (`extent::nests`).
    let Some(bounds) = bounds else {
        return Place { clip: IRect::default(), interior: IRect::default(), ..place.clone() };
    };
    // The clip (its padding box) in content space, under the shift it
    // lands at.
    let (bounds, radius) = clip_box(&bounds, data);
    let mut clips = place.clips.to_vec();
    clips.push(PaintOp::Shift { x: place.shift.0, y: place.shift.1 });
    clips.push(PaintOp::PushClip { bounds, radius, corners: data.style.corners });
    let (sx, sy) = scroll_shift(data, scale);
    Place {
        shift: crate::space::scrolled(place.shift.0, place.shift.1, sx, sy),
        clip: place.device(px_bounds(&bounds, 0.0, scale, 0)),
        interior: if place.matrix.is_some() { IRect::default() } else { damage::intersection(&place.interior, &shifted(clip_interior(&bounds, &radius, scale), place.shift)) },
        clips: clips.into(),
        // Inside a rotation, the scroll moves the content before the
        // rotation does: it goes into the map.
        matrix: place.matrix.map(|m| m.then(Mat::translation(-(sx as f32), -(sy as f32)))),
        base: place.base,
        // Scrolling moves what paints, not the layout corners.
        origin: place.origin,
    }
}

/// An outline as a border-only quad around `bounds`: each side `offset`
/// out and then its own width wide; rounded corners grow with it, as CSS
/// outlines follow `border-radius`.
pub(crate) fn outline_quad(bounds: Bounds, style: &crate::style::Style, color: Rgba, opacity: f32) -> PaintOp {
    let [top, right, bottom, left] = style.outline;
    let offset = style.outline_offset;
    let outer = Bounds::new(bounds.x - offset - left, bounds.y - offset - top, bounds.width + 2.0 * offset + left + right, bounds.height + 2.0 * offset + top + bottom);
    // Top-left, top-right, bottom-right, bottom-left, each with its two sides.
    let sides = [(top, left), (top, right), (bottom, right), (bottom, left)];
    let radius = core::array::from_fn(|corner| {
        let r = style.radius[corner];
        let (a, b) = sides[corner];
        if r > 0.0 { (r + offset + a.max(b)).max(0.0) } else { 0.0 }
    });
    let radius = crate::paint::corner_radii(outer.width, outer.height, radius);
    PaintOp::Quad { bounds: outer, background: None, border: style.outline, border_color: [color; 4], dashed: style.outline_dashed, radius, corners: style.corners, shadows: Vec::new(), opacity }
}

/// The quads of `el`'s gap rules, column rules first: in a grid along its
/// tracks (broken where an item spans the gap unless the rule is full), in
/// a stack midway between consecutive items.
fn gap_rules(tree: &Elements, el: El, style: &crate::style::Style, opacity: f32, ops: &mut Vec<PaintOp>) {
    let from = ops.len();
    gap_rules_in_window(tree, el, style, opacity, ops);
    // Laid out in the window's coordinates: into `el`'s frame.
    let frame = origin_px(tree, el);
    if frame != (0, 0) {
        let scale = FRAME_SCALE.with(core::cell::Cell::get);
        let (dx, dy) = (frame.0 as f32 / scale, frame.1 as f32 / scale);
        for op in &mut ops[from..] {
            if let PaintOp::Quad { bounds, .. } = op { *bounds = Bounds::new(bounds.x - dx, bounds.y - dy, bounds.width, bounds.height); }
        }
    }
}

/// `gap_rules` in the window's logical pixels.
fn gap_rules_in_window(tree: &Elements, el: El, style: &crate::style::Style, opacity: f32, ops: &mut Vec<PaintOp>) {
    use crate::style::RuleExtent;
    let Some(view) = tree.view(el) else { return };
    let quad = |ops: &mut Vec<PaintOp>, rule: &crate::style::ResolvedRule, vertical: bool, at: f32, from: f32, to: f32| {
        let (from, to) = (from + rule.inset, to - rule.inset);
        if to <= from || rule.width <= 0.0 { return; }
        let bounds = if vertical { Bounds::new(at - rule.width / 2.0, from, rule.width, to - from) } else { Bounds::new(from, at - rule.width / 2.0, to - from, rule.width) };
        ops.push(PaintOp::Quad { bounds, background: Some(Background::Solid(rule.color)), border: [0.0; 4], border_color: [rule.color; 4], dashed: false, radius: [0.0; 4], corners: 2.0, shadows: Vec::new(), opacity });
    };
    let in_flow = |child: &ElView<'_>| !child.params().node.disabled && !child.params().item.free_placement;
    if let Some(geometry) = view.grid_geometry() {
        // Each in-flow item's columns and rows, `[start, end)`.
        let x_main = matches!(geometry.main_axis, craft_layout::Axis::X);
        let items: Vec<[[u32; 2]; 2]> = view.children().filter(in_flow).filter_map(|child| {
            let [main, cross] = child.grid_cell()?;
            let span = child.params().item.grid_span;
            let (column, row, columns, rows) = if x_main { (main, cross, span.x, span.y) } else { (cross, main, span.y, span.x) };
            Some([[column, column + u32::from(columns.max(1))], [row, row + u32::from(rows.max(1))]])
        }).collect();
        let tracks = [&geometry.columns, &geometry.rows];
        for axis in 0..2 {
            let Some(rule) = style.gap_rules[axis] else { continue };
            let (across, along) = (tracks[axis], tracks[1 - axis]);
            if along.is_empty() { continue; }
            for gap in 1..across.len() {
                let at = (across[gap - 1][1] + across[gap][0]) / craft_layout::Lu::px(2);
                if rule.extent == RuleExtent::Full {
                    quad(ops, &rule, axis == 0, crate::math::px(at), crate::math::px(along[0][0]), crate::math::px(along[along.len() - 1][1]));
                    continue;
                }
                // Runs of tracks along the gap that no item crosses.
                let mut start: Option<f32> = None;
                for (index, track) in along.iter().enumerate() {
                    let crossed = items.iter().any(|item| {
                        let [a, b] = item[axis];
                        let [c, d] = item[1 - axis];
                        a < gap as u32 && b > gap as u32 && c <= index as u32 && d > index as u32
                    });
                    match (crossed, start) {
                        (false, None) => start = Some(crate::math::px(track[0])),
                        (true, Some(from)) => { quad(ops, &rule, axis == 0, crate::math::px(at), from, crate::math::px(along[index - 1][1])); start = None; }
                        _ => {}
                    }
                }
                if let Some(from) = start { quad(ops, &rule, axis == 0, crate::math::px(at), from, crate::math::px(along[along.len() - 1][1])); }
            }
        }
        return;
    }
    // A stack: between consecutive items, across its content box.
    let Some(axis) = style.main_axis() else { return };
    let main = if axis == craft_layout::Axis::X { 0 } else { 1 };
    let Some(rule) = style.gap_rules[main] else { return };
    let Some(own) = view.layout() else { return };
    let pad = [[style.padding[3] + style.border[3], style.padding[1] + style.border[1]], [style.padding[0] + style.border[0], style.padding[2] + style.border[2]]];
    let cross = if main == 0 { [own.y[0] + crate::math::lu(pad[1][0]), own.y[1] - crate::math::lu(pad[1][1])] } else { [own.x[0] + crate::math::lu(pad[0][0]), own.x[1] - crate::math::lu(pad[0][1])] };
    let mut ranges: Vec<[f32; 2]> = view.children().filter(in_flow).filter_map(|child| child.layout()).map(|r| if main == 0 { r.x } else { r.y }.map(crate::math::px)).collect();
    ranges.sort_by(|a, b| a[0].total_cmp(&b[0]));
    for pair in ranges.windows(2) {
        quad(ops, &rule, main == 0, (pair[0][1] + pair[1][0]) / 2.0, crate::math::px(cross[0]), crate::math::px(cross[1]));
    }
}

/// `data`'s style as it is drawn and hit: right to left (`Node::rtl`), its
/// left and right sides traded (padding, borders and their colors, corner
/// radii, outline), so it mirrors in its parent as its layout does
/// (`style::layout_params` trades its padding, borders and margins).
pub(crate) fn sided(data: &Node) -> alloc::borrow::Cow<'_, crate::style::Style> {
    if !data.rtl() && data.style.concentric == 0 {
        return alloc::borrow::Cow::Borrowed(&**data.style);
    }
    let mut style = (**data.style).clone();
    // Concentric corners, as last resolved (physical corners).
    if style.concentric != 0 {
        let [tl, tr, br, bl] = data.extra().map_or([0.0; 4], |extra| extra.concentric);
        // Stored physically: in logical order before the trade below.
        let logical = if data.rtl() { [tr, tl, bl, br] } else { [tl, tr, br, bl] };
        for (c, radius) in logical.into_iter().enumerate() {
            if style.concentric & (1 << c) != 0 {
                style.radius[c] = radius;
            }
        }
    }
    if !data.rtl() {
        return alloc::borrow::Cow::Owned(style);
    }
    let swap = |[top, right, bottom, left]: [f32; 4]| [top, left, bottom, right];
    style.padding = swap(style.padding);
    style.border = swap(style.border);
    style.outline = swap(style.outline);
    let [ct, cr, cb, cl] = style.border_color;
    style.border_color = [ct, cl, cb, cr];
    let [tl, tr, br, bl] = style.radius;
    style.radius = [tr, tl, bl, br];
    alloc::borrow::Cow::Owned(style)
}

/// Text alignment as drawn: right to left, left and right trade places
/// (so the default, left, is the start).
pub(crate) fn sided_align(align: TextAlign, rtl: bool) -> TextAlign {
    match align {
        TextAlign::Left if rtl => TextAlign::Right,
        TextAlign::Right if rtl => TextAlign::Left,
        other => other,
    }
}

/// Compute `el`'s segment from its style, layout and inherited state.
pub(crate) fn compute_segment(tree: &Elements, text: &mut TextSystem, el: El, data: &Node, inherited: &Inherited, scale: f32) -> Segment {
    compute_segment_at(tree, text, el, data, inherited, scale, || raw_bounds(tree, el))
}

/// `compute_segment` for an element whose `raw_bounds` `bounds` gives.
pub(crate) fn compute_segment_at(tree: &Elements, text: &mut TextSystem, el: El, data: &Node, inherited: &Inherited, scale: f32, bounds: impl FnOnce() -> Option<Bounds>) -> Segment {
    let mut segment = Segment::default();
    if !inherited.visible || !Graph::visible(data) {
        return segment;
    }
    // Built where it is laid out, then moved where it shows (`mapped`).
    let Some(absolute) = bounds() else { return segment };
    let shown = tree.view(el).map_or(Affine2::IDENTITY, transform_of);
    // Local unless it is turned or reads its children's places (gap rules).
    let (bounds, origin, local) = if is_local(data, &shown) {
        localized(&absolute, scale)
    } else {
        (absolute, (0, 0), None)
    };
    let resolved_text = if *data.sets_text { data.style.text.inherit(&inherited.text) } else { inherited.text };
    let opacity = if data.effect_root { inherited.opacity } else { inherited.opacity * data.style.opacity };
    segment.shown_opacity = if inherited.visible && Graph::visible(data) { inherited.opacity * data.style.opacity } else { 0.0 };
    let sided_style = sided(data);
    let style = &*sided_style;
    segment.bounds = px_bounds(&shown.rect(&bounds), 0.0, scale, 0);
    let mut body = SegmentBody::default();
    let ops = &mut body.ops;
    let glyphs = &mut body.glyphs;
    if style.visible.unwrap_or(!inherited.hidden) {
        let has_border = style.border.iter().any(|&w| w > 0.0);
        if style.bg.is_some() || has_border || !style.shadows.is_empty() {
            let theme_border = || crate::theme::colors().border.resolve(&crate::theme::current_theme());
            // Written out: the array `map` here is not always inlined, and
            // this runs for every box painted.
            let sides = &style.border_color;
            let border_color = [sides[0].unwrap_or_else(theme_border), sides[1].unwrap_or_else(theme_border), sides[2].unwrap_or_else(theme_border), sides[3].unwrap_or_else(theme_border)];
            let radius = crate::paint::corner_radii(bounds.width, bounds.height, style.radius);
            ops.push(PaintOp::Quad { bounds, background: style.bg.clone(), border: style.border, border_color, dashed: style.dashed, radius, corners: style.corners, shadows: style.shadows.clone(), opacity });
        }
        if style.gap_rules.iter().any(Option::is_some) {
            gap_rules(tree, el, style, opacity, ops);
        }
        if style.outline.iter().any(|&w| w > 0.0) {
            let color = style.outline_color.unwrap_or_else(|| crate::theme::colors().ring.resolve(&crate::theme::current_theme()));
            ops.push(outline_quad(bounds, style, color, opacity));
        }
        let content = Bounds::new(
            bounds.x + style.padding[3] + style.border[3],
            bounds.y + style.padding[0] + style.border[0],
            bounds.width - style.padding[1] - style.padding[3] - style.border[1] - style.border[3],
            bounds.height - style.padding[0] - style.padding[2] - style.border[0] - style.border[2],
        );
        // An image fills the content box, under the element's text and
        // drawing and under its children.
        if let Some(image) = data.image() {
            ops.push(PaintOp::Image { bounds: content, image, opacity });
        }
        if data.kind == NodeKind::Text
            && let Some(own) = data.block()
            && own.font.is_some()
        {
            let resolved = &mut data.text_style();
            // `text_fit`: the text set again at the size that fits the box.
            let fitted = if resolved.fit && own.width > content.width + 0.01 && own.width > 0.0 {
                let ratio = (content.width / own.width).max(0.05);
                resolved.size *= ratio;
                resolved.line_height *= ratio;
                Some(text.layout_rich(data.text(), crate::text::TextFormat { size: own.format.size * ratio, line_height: own.format.line_height * ratio, ..own.format }, &[], data.text_spans()))
            } else {
                None
            };
            let block = fitted.as_ref().unwrap_or(own);
            let font = block.font.or(own.font).unwrap_or_default();
            // A fitting text is one line, at the size that fits.
            // The last row its shape leaves room on, when its lines follow it.
            let mut shape_last = None;
            let lines = if resolved.no_wrap || resolved.fit { block.lines(None) }
                else if matches!(style.containment, craft_layout::Containment::FollowShape | craft_layout::Containment::FollowShapeCenter) {
                    // Its lines follow its outline (`GEOMETRY.md` §6).
                    let rows = crate::text::shaped_rows(style.radius, style.corners, [bounds.width, bounds.height],
                        [content.x - bounds.x, content.y - bounds.y, content.width, content.height], block.format.line_height);
                    shape_last = rows.last().map(|row| row.row);
                    if style.containment == craft_layout::Containment::FollowShapeCenter { block.centred_shaped_lines(&rows, content.width, scale) }
                    else { block.shaped_lines(&rows, content.width, scale) }
                }
                else { block.wrapped_lines(content.width, scale, resolved.wrap) };
            let (shown, cut) = resolved.shown_shaped_lines(&lines, shape_last);
            let ellipsis = if resolved.ellipsis || cut { text.ellipsis(font, resolved.size) } else { None };
            let lines = &lines[..shown];
            let align = match sided_align(resolved.align, data.rtl()) {
                TextAlign::Left => 0.0,
                TextAlign::Center => 0.5,
                TextAlign::Right => 1.0,
            };
            let start = glyphs.len() as u32;
            let mut spans = Vec::new();
            // Runs with their own styles (`Text::spans`); a text transform
            // moves the bytes they cover, so it drops them.
            let runs = if resolved.transform == crate::style::Transform::None { data.text_spans() } else { &[] };
            let decorated = resolved.decoration != Decoration::None
                || runs.iter().any(|run| run.style.decoration.is_some_and(|decoration| decoration != Decoration::None));
            let cuts = crate::text::Cut { ellipsis, last: cut, middle: resolved.middle };
            // A box sized to its text is snapped to device pixels and may end
            // a fraction of one short of it: that is no overflow, and does not
            // cut the text (an ellipsis would take whole letters).
            let room = if block.width > content.width && (block.width - content.width) * scale <= 1.0 { block.width } else { content.width };
            block.place(lines, content.x, content.y, room, align, cuts, glyphs, decorated.then_some(&mut spans));
            let end = glyphs.len() as u32;
            let skew = if resolved.italic { 0.2 } else { 0.0 };
            let placed = if runs.is_empty() { Vec::new() } else { block.placed(lines, room, cuts) };
            if !runs.is_empty() && placed.len() as u32 == end - start {
                // Rich text: each glyph takes its run's color, slant and
                // decoration by the byte it starts at (an ellipsis takes the
                // element's), and its font from the shaping.
                let look = |glyph: &crate::text::Placed| {
                    let style = runs.iter().find(|run| glyph.byte >= run.start && glyph.byte < run.end).map(|run| run.style).unwrap_or_default();
                    (
                        glyph.font,
                        style.color.unwrap_or(resolved.color),
                        if style.italic.unwrap_or(resolved.italic) { 0.2 } else { 0.0 },
                        style.decoration.unwrap_or(resolved.decoration),
                    )
                };
                // One glyph run per stretch of one font, color and slant.
                let mut run = start;
                for (i, glyph) in placed.iter().enumerate() {
                    let (font, color, skew, _) = look(glyph);
                    let ends = placed.get(i + 1).is_none_or(|next| { let (f, c, s, _) = look(next); (f, c, s) != (font, color, skew) });
                    if ends {
                        let stop = start + i as u32 + 1;
                        ops.push(PaintOp::Glyphs { font, size: resolved.size, color, skew, opacity, start: run, end: stop });
                        run = stop;
                    }
                }
                // Decorations: under each stretch of glyphs of one line,
                // decoration and color that touch.
                if decorated {
                    let (underline, strikeout) = block.decorations();
                    let mut open: Option<(u32, Decoration, Rgba, f32, f32)> = None;
                    let mut marks = Vec::new();
                    for (i, glyph) in placed.iter().enumerate() {
                        let (_, color, _, decoration) = look(glyph);
                        if decoration == Decoration::None { continue; }
                        let left = glyphs.get(start as usize + i).x;
                        let right = left + glyph.advance;
                        match &mut open {
                            Some((line, kind, tint, from, to)) if *line == glyph.line && *kind == decoration && *tint == color && left <= *to + 0.5 && right >= *from - 0.5 => {
                                *from = from.min(left);
                                *to = to.max(right);
                            }
                            _ => {
                                marks.extend(open.take());
                                open = Some((glyph.line, decoration, color, left, right));
                            }
                        }
                    }
                    marks.extend(open);
                    for (line, decoration, color, from, to) in marks {
                        let Some(&(_, baseline, _)) = spans.get(line as usize) else { continue };
                        let (offset, thickness) = if decoration == Decoration::Underline { underline } else { strikeout };
                        ops.push(PaintOp::Quad {
                            bounds: Bounds::new(from, baseline + offset, to - from, thickness),
                            background: Some(Background::Solid(color)),
                            border: [0.0; 4],
                            border_color: [Rgba::TRANSPARENT; 4],
                            dashed: false,
                            radius: [0.0; 4],
                            corners: 2.0,
                            shadows: Vec::new(),
                            opacity,
                        });
                    }
                }
            } else {
            match block.placed_fonts(lines, content.width, cuts) {
                // Fallback fonts: one glyph run per font.
                Some(fonts) if fonts.len() as u32 == end - start => {
                    let mut run = start;
                    for g in start..end {
                        let here = fonts[(g - start) as usize];
                        if g + 1 == end || fonts[(g + 1 - start) as usize] != here {
                            ops.push(PaintOp::Glyphs { font: here, size: resolved.size, color: resolved.color, skew, opacity, start: run, end: g + 1 });
                            run = g + 1;
                        }
                    }
                }
                _ => ops.push(PaintOp::Glyphs { font, size: resolved.size, color: resolved.color, skew, opacity, start, end }),
            }
            if decorated {
                let (underline, strikeout) = block.decorations();
                let (offset, thickness) = if resolved.decoration == Decoration::Underline { underline } else { strikeout };
                for (left, baseline, width) in spans {
                    ops.push(PaintOp::Quad {
                        bounds: Bounds::new(left, baseline + offset, width, thickness),
                        background: Some(Background::Solid(resolved.color)),
                        border: [0.0; 4],
                        border_color: [Rgba::TRANSPARENT; 4],
                        dashed: false,
                        radius: [0.0; 4],
                        corners: 2.0,
                        shadows: Vec::new(),
                        opacity,
                    });
                }
            }
            }
        }
        if let Some(canvas) = data.canvas() {
            for op in canvas.iter() {
                match op {
                    CanvasOp::Path { commands, fill, stroke } => ops.push(PaintOp::Path {
                        bounds: Bounds::new(bounds.x, bounds.y, 1.0, 1.0),
                        view: (1.0, 1.0),
                        commands: commands.clone(),
                        fill: *fill,
                        stroke: *stroke,
                        opacity,
                    }),
                    CanvasOp::Text { x, y, text: label, size, color, align } => {
                        let format = TextFormat { size: *size, line_height: size * 1.2, ..TextFormat::default() };
                        let block = text.layout(label, format);
                        let Some(font) = block.font else { continue };
                        let lines = block.lines(None);
                        let width = lines.first().map_or(0.0, |line| line.width);
                        let left = match align {
                            TextAlign::Left => *x,
                            TextAlign::Center => x - width / 2.0,
                            TextAlign::Right => x - width,
                        };
                        let start = glyphs.len() as u32;
                        // `y` is the baseline; place the line box around it.
                        let top = bounds.y + y - block.baseline();
                        block.place(&lines, bounds.x + left, top, width, 0.0, crate::text::Cut::default(), glyphs, None);
                        let end = glyphs.len() as u32;
                        ops.push(PaintOp::Glyphs { font, size: *size, color: *color, skew: 0.0, opacity, start, end });
                    }
                }
            }
        }
        if let Some(icon) = data.icon() {
            let path = if data.rtl() { icon.mirrored.unwrap_or(icon.data) } else { icon.data };
            ops.push(PaintOp::Icon { bounds: content, data: path, color: resolved_text.color, stroke_width: icon.stroke_width, fill: icon.fill, opacity });
        }
    }
    if !shown.is_identity() {
        body.ops = body.ops.iter().map(|op| mapped(op, shown)).collect();
        for x in &mut body.glyphs.x {
            *x = shown.sx * *x + shown.tx;
        }
        for y in &mut body.glyphs.y {
            *y = shown.sy * *y + shown.ty;
        }
    }
    body.footprints = body
        .ops
        .iter()
        .map(|op| {
            let run = match *op {
                PaintOp::Glyphs { font, size, skew, start, end, .. } => run_footprint(text, &body.glyphs, font, size, skew, start as usize, end as usize, scale),
                _ => IRect::default(),
            };
            footprint(op, run, scale)
        })
        .collect();
    body.opaque = body.ops.iter().map(|op| opaque_of(op, scale)).collect();
    body.flat = body.ops.iter().zip(&body.opaque).map(|(op, &(opaque, _))| flat_of(op, opaque, scale)).collect();
    segment.drawn = body.footprints.iter().fold(IRect::default(), |drawn, footprint| damage::union(&drawn, footprint));
    if clips(data) {
        body.clip = Some(segment_clip(&absolute, data, &shown));
    }
    // At opacity 0 every operation leaves every pixel as it is: it paints
    // nothing, so an element that mounts or sits invisible costs no repaint.
    if opacity <= 0.0 {
        body.ops.clear();
        body.glyphs = GlyphPlanes::default();
        body.footprints.clear();
        body.opaque.clear();
        body.flat.clear();
        segment.drawn = IRect::default();
    }
    if !body.ops.is_empty() || body.clip.is_some() {
        segment.body = Some(Box::new(body));
    }
    segment.set_local(local);
    segment.translate(origin.0, origin.1);
    segment
}

/// The clip an element applies to its children, in content space.
fn segment_clip(absolute: &Bounds, data: &Node, shown: &Affine2) -> (Bounds, [f32; 4]) {
    let (inner, radius) = clip_box(absolute, data);
    shape_of(&inner, radius, shown)
}

/// `bounds` as a local segment builds it: at its remainder of a whole
/// device pixel, with that pixel (the origin) and the segment's key. A
/// position within 1/1024 device pixel of a whole one counts as whole, so
/// that snapped layouts (whose edges are whole device pixels up to
/// rounding) move without changing their operations.
#[inline]
fn localized(bounds: &Bounds, scale: f32) -> (Bounds, (i32, i32), Option<[u32; 5]>) {
    let split = |v: f32| split_px(v, scale);
    match (split(bounds.x), split(bounds.y)) {
        (Some((ix, fx)), Some((iy, fy))) => {
            let key = [fx.to_bits(), fy.to_bits(), bounds.width.to_bits(), bounds.height.to_bits(), scale.to_bits()];
            (Bounds::new(fx, fy, bounds.width, bounds.height), (ix, iy), Some(key))
        }
        _ => (*bounds, (0, 0), None),
    }
}

/// `op` moved by `(dx, dy)` logical pixels; glyph runs move with their
/// planes (see `append_op`).
/// Append `segment`'s operation `index` to `scene`, moved by `(dx, dy)`.
pub(crate) fn append_op(scene: &mut Scene, segment: &Segment, index: usize, (dx, dy): (f32, f32)) {
    match segment.ops[index] {
        PaintOp::Glyphs { font, size, color, skew, opacity, start, end } => {
            let base = scene.glyphs.len() as u32;
            let (s, e) = (start as usize, end as usize);
            scene.glyphs.ids.extend_from_slice(&segment.glyphs.ids[s..e]);
            crate::simd::extend_offset(&mut scene.glyphs.x, &segment.glyphs.x[s..e], dx);
            crate::simd::extend_offset(&mut scene.glyphs.y, &segment.glyphs.y[s..e], dy);
            scene.ops.push(PaintOp::Glyphs { font, size, color, skew, opacity, start: base, end: base + (end - start) });
        }
        ref op => scene.ops.push(if dx == 0.0 && dy == 0.0 { op.clone() } else { crate::paint::translated(op, dx, dy) }),
    }
}

/// One drawing step as the canvas performs it: a whole operation, or one
/// glyph of a run. Damage and the proof's model reason about units.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Unit {
    pub op: u32,
    /// The glyph, or `WHOLE`.
    pub glyph: u32,
}

pub(crate) const WHOLE: u32 = u32::MAX;

impl Segment {
    /// Where its operations land, in logical pixels of its place: its
    /// origin, as `Scene::resolved` folds a `Shift` (so a renderer that
    /// takes the place's `Shift` exactly draws each operation within float
    /// rounding of `origin` plus its local coordinates, which its
    /// footprints, in whole device pixels with their margins, hold).
    #[inline]
    pub(crate) fn landing(&self, scale: f32) -> (f32, f32) {
        (self.origin.0 as f32 / scale, self.origin.1 as f32 / scale)
    }

    /// Moved `(dx, dy)` whole device pixels: its origin and its rectangles
    /// (empty ones stay as they are; its bounds always move).
    pub(crate) fn translate(&mut self, dx: i32, dy: i32) {
        if (dx, dy) == (0, 0) {
            return;
        }
        let shift = |r: &mut IRect| *r = IRect { x0: r.x0.saturating_add(dx), y0: r.y0.saturating_add(dy), x1: r.x1.saturating_add(dx), y1: r.y1.saturating_add(dy) };
        let moved = |r: &mut IRect| if !damage::is_empty(r) { shift(r) };
        shift(&mut self.bounds);
        // Not built: only its bounds (its origin lands nothing).
        let Some(head) = self.head.as_deref_mut() else { return };
        moved(&mut head.drawn);
        head.origin = (head.origin.0.saturating_add(dx), head.origin.1.saturating_add(dy));
        if let Some(body) = &mut head.body {
            body.footprints.iter_mut().for_each(moved);
            body.opaque.iter_mut().for_each(|(r, _)| moved(r));
            body.flat.iter_mut().for_each(|pair| pair.iter_mut().for_each(moved));
        }
    }

    pub(crate) fn units(&self, out: &mut Vec<Unit>) {
        out.clear();
        for (i, op) in self.ops.iter().enumerate() {
            match *op {
                PaintOp::Glyphs { start, end, .. } => out.extend((start..end).map(|glyph| Unit { op: i as u32, glyph })),
                _ => out.push(Unit { op: i as u32, glyph: WHOLE }),
            }
        }
    }

    pub(crate) fn unit_footprint(&self, unit: Unit, text: &mut TextSystem, scale: f32) -> IRect {
        if unit.glyph == WHOLE {
            return self.footprints[unit.op as usize];
        }
        let g = unit.glyph as usize;
        match self.ops[unit.op as usize] {
            PaintOp::Glyphs { font, size, skew, .. } => {
                let r = glyph_footprint(text.ink(font, self.glyphs.ids[g]), self.glyphs.x[g], self.glyphs.y[g], size, skew, scale);
                if damage::is_empty(&r) { r } else { IRect { x0: r.x0 + self.origin.0, y0: r.y0 + self.origin.1, x1: r.x1 + self.origin.0, y1: r.y1 + self.origin.1 } }
            }
            _ => IRect::default(),
        }
    }

    pub(crate) fn unit_opaque(&self, unit: Unit) -> (IRect, u32) {
        if unit.glyph == WHOLE { self.opaque[unit.op as usize] } else { (IRect::default(), 0) }
    }
}

/// A glyph run's style: everything but its glyphs.
fn run_style(op: &PaintOp) -> Option<(u32, u32, Rgba, u32, u32)> {
    match *op {
        PaintOp::Glyphs { font, size, color, skew, opacity, .. } => Some((font, size.to_bits(), color, skew.to_bits(), opacity.to_bits())),
        _ => None,
    }
}

/// Whether two units paint identically, in the same content space. A
/// glyph's footprint follows from its glyph, origin and run style.
fn same_unit(a: &Segment, ua: Unit, b: &Segment, ub: Unit) -> bool {
    match (ua.glyph == WHOLE, ub.glyph == WHOLE) {
        (true, true) => a.footprints[ua.op as usize] == b.footprints[ub.op as usize] && a.ops[ua.op as usize] == b.ops[ub.op as usize],
        (false, false) => {
            let (ga, gb) = (ua.glyph as usize, ub.glyph as usize);
            run_style(&a.ops[ua.op as usize]) == run_style(&b.ops[ub.op as usize])
                && a.origin == b.origin
                && a.glyphs.ids[ga] == b.glyphs.ids[gb]
                && a.glyphs.x[ga].to_bits() == b.glyphs.x[gb].to_bits()
                && a.glyphs.y[ga].to_bits() == b.glyphs.y[gb].to_bits()
        }
        _ => false,
    }
}

/// The damage between an element's old and new segments at `place`, onto
/// `out`. Units equal in both, before and after the first and last
/// difference, need none. Between them, when both sides have as many units,
/// the units pair up in order: equal pairs need none, and a pair of solid
/// fills of one color needs only what lies outside both opaque interiors.
/// Every other unit damages its footprint.
/// The damage of an element's segment changing from `old` to `new`. Moved
/// whole (the same size elsewhere), every unit moved: what it drew before
/// and what it draws now, without comparing unit by unit (each unit's
/// footprint is inside its segment's `drawn`, so this covers what the
/// comparison would). Otherwise the comparison ([`diff_damage`]).
fn damage_change(old: &Segment, new: &Segment, place: &Place, text: &mut TextSystem, scale: f32, scratch: &mut (Vec<Unit>, Vec<Unit>), out: &mut Vec<IRect>) {
    let size = |r: &IRect| (r.x1 - r.x0, r.y1 - r.y0);
    let moved = (old.bounds.x0, old.bounds.y0) != (new.bounds.x0, new.bounds.y0) && size(&old.bounds) == size(&new.bounds);
    if moved {
        out.push(place.device(old.drawn));
        out.push(place.device(new.drawn));
    } else {
        diff_damage(old, new, place, text, scale, scratch, out);
    }
}

/// Changed units beyond which a segment's damage is its changed ops whole
/// (`diff_damage`).
const WHOLE_OPS: usize = 24;

fn diff_damage(old: &Segment, new: &Segment, place: &Place, text: &mut TextSystem, scale: f32, scratch: &mut (Vec<Unit>, Vec<Unit>), out: &mut Vec<IRect>) {
    use crate::plan::{Side, common_ends, cover_all, paired_middle};
    let (a, b) = scratch;
    old.units(a);
    new.units(b);
    let eq = |i: usize, j: usize| same_unit(old, a[i], new, b[j]);
    // Equalities from the front and from the back, each up to its first
    // difference; `common_ends` (verified) takes the prefix and suffix.
    let n = a.len().min(b.len());
    let (mut front, mut back) = (Vec::new(), Vec::new());
    for i in 0..n {
        let same = eq(i, i);
        front.push(same);
        if !same {
            break;
        }
    }
    for s in 0..n {
        let same = eq(a.len() - 1 - s, b.len() - 1 - s);
        back.push(same);
        if !same {
            break;
        }
    }
    let (prefix, suffix) = common_ends(&front, &back, a.len(), b.len());
    let (a_end, b_end) = (a.len() - suffix, b.len() - suffix);
    // Much of it changed (other words): each op the changed units are of,
    // whole, instead of a footprint a glyph. A run's footprint holds its
    // glyphs', so this covers every pixel the pairing would.
    if a_end - prefix + b_end - prefix > WHOLE_OPS {
        for (segment, units) in [(old, &a[prefix..a_end]), (new, &b[prefix..b_end])] {
            let mut last = u32::MAX;
            for unit in units {
                if unit.op == last { continue; }
                last = unit.op;
                let footprint = segment.footprints[unit.op as usize];
                if !damage::is_empty(&footprint) { out.push(place.device(footprint)); }
            }
        }
        return;
    }
    let mut side = |segment: &Segment, unit: Unit| {
        let (opaque, color) = segment.unit_opaque(unit);
        Side { footprint: place.device(segment.unit_footprint(unit, text, scale)), opaque: place.device_opaque(opaque), color }
    };
    let sides_a: Vec<Side> = a[prefix..a_end].iter().map(|&unit| side(old, unit)).collect();
    let sides_b: Vec<Side> = b[prefix..b_end].iter().map(|&unit| side(new, unit)).collect();
    if sides_a.len() == sides_b.len() {
        let same: Vec<bool> = (prefix..a_end).map(|k| eq(k, k)).collect();
        paired_middle::<crate::memory::Heap>(&sides_a, &sides_b, &same, out);
    } else {
        cover_all::<crate::memory::Heap>(&sides_a, out);
        cover_all::<crate::memory::Heap>(&sides_b, out);
    }
}

/// Pixels a frame copies on the canvas before its passes: those `src`
/// holds land `by` device pixels on, at `dst()`. All of a frame's moves
/// read the canvas as the last frame left it (a renderer copies through a
/// scratch texture), and their destinations are disjoint. Translation
/// acting on the canvas (docs/history/FAMILIES_UI.md §4.4): what lies there is the last
/// frame's paint of rows that only moved, so it is this frame's paint of
/// them (`proofs/repaint.rs`, `moved_repaint_is_full_repaint`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelMove {
    pub src: IRect,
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
    pub composite: Vec<IRect>,
}

impl Frame {
    /// The passes with their shifts folded into the coordinates
    /// (`Scene::resolved`), as the 2D canvas draws them.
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
        let mut chain = Vec::new();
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
    fn recompute(&mut self, el: El, inherited: &Inherited, place: &Place, layer: Option<usize>, subtree: bool, scratch: &mut Scratch) -> IRect {
        let dormant = if scratch.full { None } else { self.dormant_context(el) };
        let Some(open) = self.open_recompute(el, inherited, place, layer, dormant, subtree, scratch) else { return IRect::default() };
        let mut stack = vec![open];
        loop {
            let Some(top) = stack.last_mut() else { return IRect::default() };
            if let Some(&child) = top.children.get(top.next) {
                top.next += 1;
                let child_rects = if top.subtree {
                    let (inherited, place, layer, dormant) = (top.inherited.clone(), top.place.clone(), top.layer, top.dormant.clone());
                    match self.open_recompute(child, &inherited, &place, layer, dormant, true, scratch) {
                        Some(open) => {
                            stack.push(open);
                            continue;
                        }
                        None => (IRect::default(), IRect::default()),
                    }
                } else {
                    self.data(child).map_or((IRect::default(), IRect::default()), |data| (data.extent_in(), data.ink_in()))
                };
                top.absorb(child_rects);
                continue;
            }
            let Some(done) = stack.pop() else { return IRect::default() };
            let rects = self.close_recompute(done, scratch);
            match stack.last_mut() {
                Some(parent) => parent.absorb(rects),
                None => return rects.1,
            }
        }
    }

    /// `recompute`'s visit of `el` before its children: its new segment and
    /// its diff.
    fn open_recompute(&mut self, el: El, inherited: &Inherited, place: &Place, layer: Option<usize>, dormant: Option<(usize, Place)>, subtree: bool, scratch: &mut Scratch) -> Option<Recompute> {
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
        // Far outside what the frame shows, its segment waits (`culled`).
        let distance = self.cull_distance_at(at.raw, el, data, &mine, layer);
        let culled = distance.is_some();
        // Waiting with children never built: a visit that builds it builds
        // them. Waiting, its descendants may wait with it, unvisited.
        let subtree = subtree || (data.below_waits && !culled);
        let deferred = if culled { self.waits_below(el) } else { None };
        let below_waits = deferred.is_some() || (!subtree && data.below_waits);
        // Its segment is its old one moved (layout moved it, nothing else).
        let mut reused = false;
        let segment = if culled {
            // Its bounds, which its extent covers, and nothing drawn.
            let mut waiting = Segment::default();
            // Its pixels grown by one: they hold its bounds however its
            // segment will round them (`device_bounds`), so its extent
            // covers it until it is built.
            if let Some(bounds) = at.raw { waiting.bounds = px_bounds(&bounds, 0.0, self.scale, 1); }
            waiting
        } else if let Some(moved) = self.moved_segment(el, data, at.raw, scratch) {
            self.win.tools.work.reused += 1;
            reused = true;
            moved
        } else { compute_segment_at(&self.tree, &mut self.win.text, el, data, inherited, self.win.scale, || at.raw) };
        scratch.pieces.clear();
        // Hidden now: what its subtree drew goes, where it drew it. Below
        // it, layout puts the hidden elements anywhere (the hidden box's
        // corner), so their own diffs damage where they are now, not
        // where they showed: its ink, from its place as of the last frame,
        // covers every old pixel of the subtree.
        if !scratch.full && !Graph::visible(data) && !damage::is_empty(&data.ink.get()) {
            scratch.pieces.push(place.device(data.ink_in()));
        }
        // Its old segment, from its corner now (it moved by whole pixels
        // since it was stored when `at` differs).
        let was = data.at();
        let moved_old;
        let old = if was == at.offset || scratch.full { &data.segment } else {
            let mut old = data.segment.clone();
            old.translate(was.0 - at.offset.0, was.1 - at.offset.1);
            moved_old = old;
            &moved_old
        };
        if !scratch.full {
            let own = own_place(&mine, data, at.layout, self.scale);
            damage_change(old, &segment, &own, &mut self.win.text, self.win.scale, &mut scratch.units, &mut scratch.pieces);
        }
        // Update flashes: its paint changed (not only moved by layout,
        // which `take_moved` notes; not waiting to be built).
        let repainted = scratch.flash && !reused && !culled && if scratch.full { *old != segment } else { !scratch.pieces.is_empty() };
        let clipping = clips(data);
        // Its extent holds where it can be hit: its bounds, grown by its
        // hit slop (`hit::bounded`).
        let extent = crate::extent::own_extent(&segment.drawn, &grown(&segment.bounds, hit_slop_px(data, self.scale)));
        let ink = segment.drawn;
        let next_inherited = inherited.child(data);
        let (next_place, next_layer) = match self.layer_of_container(el) {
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
            let own = own_place(&moved_by(dplace.clone(), at.offset), data, at.layout, self.scale);
            damage_change(old, &segment, &own, &mut self.win.text, self.win.scale, &mut scratch.units, &mut scratch.pieces);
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
        match deferred {
            // Its descendants wait unvisited: none is queued (each would
            // wait), and those with children build them when visited.
            Some(below) => for d in below {
                let has_children = self.tree.first_child(d).is_some();
                if let Some(data) = self.data_mut(d) {
                    data.queued = 0;
                    data.below_waits = has_children;
                }
            },
            None => children.extend(self.children(el)),
        }
        let offset = at.offset;
        Some(Recompute { el, segment, stale: distance, extent, ink, clipping, inherited: next_inherited, place: next_place, layer: next_layer, dormant: next_dormant, children, next: 0, subtree, offset, below_waits })
    }

    /// `el`'s segment when only layout moved it since it was built (`dirty::
    /// MOVED`, at its own entry): its old local segment moved by whole device
    /// pixels, if its remainders, size and scale are as before. Its inputs
    /// are otherwise unchanged (any other change clears `MOVED`; what its
    /// ancestors pass down changes only through their subtree visits, which
    /// build it afresh), so this is the segment `compute_segment` builds.
    fn moved_segment(&self, el: El, data: &Node, raw: Option<Bounds>, scratch: &Scratch) -> Option<Segment> {
        if scratch.full || scratch.entry != Some(el) || data.queued & dirty::MOVED == 0 || data.queued & dirty::SUBTREE != 0 || data.stale {
            return None;
        }
        let old = &data.segment;
        let key = old.local()?;
        let absolute = raw?;
        let (_, origin, fresh) = localized(&absolute, self.scale);
        if fresh != Some(key) {
            return None;
        }
        let mut segment = old.clone();
        segment.translate(origin.0 - old.origin.0, origin.1 - old.origin.1);
        if clips(data) && let Some(body) = segment.body.as_mut() {
            body.clip = Some(segment_clip(&absolute, data, &Affine2::IDENTITY));
        }
        Some(segment)
    }

    /// An element that only carried its subtree by whole device pixels
    /// (`dirty::MOVED` with `FORCE`, nothing else queued): everything below
    /// it is in its frame, so it keeps every value there, and its own
    /// segment, extent and ink, in its parent's frame, move by its move.
    /// Its new ink; `None` where `recompute` is needed.
    fn carry(&mut self, el: El, flags: u8, place: &Place, layer: Option<usize>, scratch: &Scratch) -> Option<IRect> {
        if flags & !(dirty::OWN | dirty::FORCE | dirty::MOVED) != 0 || flags & (dirty::FORCE | dirty::MOVED) != (dirty::FORCE | dirty::MOVED) {
            return None;
        }
        if self.effect_layer_of(el).is_some() || self.layer_of_container(el).is_some() || self.compositor.dormant.iter().any(|l| l.el == el) {
            return None;
        }
        let data = self.data(el)?;
        let (segment, by) = if data.stale {
            // Waiting, and still far: its bounds grown by one (as
            // `open_recompute` keeps them) move with it.
            if scratch.full || self.cull_distance(el, data, place, layer).is_none() {
                return None;
            }
            let old = data.segment.bounds;
            let new = px_bounds(&raw_bounds(&self.tree, el)?, 0.0, self.scale, 1);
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
            let mut segment = data.segment.clone();
            segment.bounds = new;
            (segment, by)
        } else {
            let segment = self.moved_segment(el, data, raw_bounds(&self.tree, el), scratch)?;
            let by = (segment.origin.0 - data.segment.origin.0, segment.origin.1 - data.segment.origin.1);
            (segment, by)
        };
        let (extent, ink) = (moved_rect(data.extent.get(), by), moved_rect(data.ink.get(), by));
        let offset = offset_px(&self.tree, el);
        let frame = self.frame;
        self.tools.work.reused += 1;
        let data = self.data_mut(el)?;
        data.segment = segment;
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
    fn close_recompute(&mut self, done: Recompute, scratch: &mut Scratch) -> (IRect, IRect) {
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
        let newly_stale = stale.is_some() && self.data(el).is_some_and(|data| !data.stale);
        if let Some(data) = self.data_mut(el) {
            data.stale = stale.is_some();
            data.below_waits = below_waits;
            data.segment = segment;
            data.queued &= !(dirty::OWN | dirty::SUBTREE | dirty::MOVED);
            data.painted = frame as u32;
            data.extent.set(extent);
            data.ink.set(ink);
            data.set_at(offset);
        }
        // Its parent's index follows its extent and whether it is plain.
        self.index_note(el);
        if let Some(distance) = stale.filter(|_| newly_stale) {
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
    fn damage_shown(&mut self, el: El, flags: u8) {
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
    fn shown_outside_effects(&self, el: El, place: Place) -> Vec<IRect> {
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
    fn recompute_dirty(&mut self, scratch: &mut Scratch) {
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
            if flags & (dirty::FORCE | dirty::REGION) != 0 {
                self.damage_dormant_shown(el, flags);
            }
            if let Some(data) = self.data_mut(el) {
                data.queued = 0;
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
    fn demand(&self) -> IRect {
        let c = self.viewport_px();
        let (w, h) = (c.x1 - c.x0, c.y1 - c.y0);
        IRect { x0: c.x0 - w, y0: c.y0 - h, x1: c.x1 + w, y1: c.y1 + h }
    }

    /// Whether `el`'s segment may wait (demand-driven paint, `docs/history/FRAMEWORK.md`
    /// §12): on the canvas layer, not under a rotation, drawing nothing
    /// past its bounds (no shadow, outline, transform or sticky offset), and
    /// with its bounds, grown by a margin for glyph overhang, far outside
    /// `demand`.
    fn culled(&self, el: El, data: &Node, place: &Place, layer: Option<usize>) -> bool {
        self.cull_distance(el, data, place, layer).is_some()
    }

    /// `culled`'s test, with how far outside the demand the element is.
    fn cull_distance(&self, el: El, data: &Node, place: &Place, layer: Option<usize>) -> Option<i64> {
        if layer.is_some() || place.matrix.is_some() || data.effect_root {
            return None;
        }
        self.cull_distance_at(raw_bounds(&self.tree, el), el, data, &moved_by(place.clone(), offset_px(&self.tree, el)), layer)
    }

    /// `cull_distance` for an element whose `raw_bounds` are `bounds`.
    fn cull_distance_at(&self, bounds: Option<Bounds>, el: El, data: &Node, place: &Place, layer: Option<usize>) -> Option<i64> {
        if layer.is_some() || place.matrix.is_some() || data.effect_root {
            return None;
        }
        // Geometry first, in floats: most elements are near and stop here.
        let bounds = bounds?;
        const MARGIN: f32 = 64.0;
        let d = &self.demand_rect;
        let (sx, sy) = (place.shift.0 as f32, place.shift.1 as f32);
        let x0 = bounds.x * self.scale + sx - MARGIN;
        let y0 = bounds.y * self.scale + sy - MARGIN;
        let x1 = bounds.right() * self.scale + sx + MARGIN;
        let y1 = bounds.bottom() * self.scale + sy + MARGIN;
        let gap = (d.x0 as f32 - x1).max(x0 - d.x1 as f32).max(d.y0 as f32 - y1).max(y0 - d.y1 as f32);
        // Whole pixels clear of the demand, rounded down (finite: bounds
        // are finite and the cast saturates).
        if !(gap >= 1.0) {
            return None;
        }
        let style = &data.style;
        if style.transform.is_some() || style.sticky.is_some() || !style.shadows.is_empty()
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
    fn waits_below(&self, el: El) -> Option<Vec<El>> {
        let outer = self.tree.layout(el)?;
        let mut below = Vec::new();
        let mut stack: Vec<El> = self.tree.children(el).collect();
        if stack.is_empty() { return None; }
        // A larger subtree is visited (the test would cost about as much).
        const MOST: usize = 4096;
        while let Some(d) = stack.pop() {
            if below.len() == MOST { return None; }
            let data = self.data(d)?;
            if !damage::is_empty(&data.ink.get()) || !damage::is_empty(&data.segment.drawn) || data.effect_root || data.scroll().is_some() || rotates(data) {
                return None;
            }
            let style = &data.style;
            if style.transform.is_some() || style.sticky.is_some() || !style.shadows.is_empty() || style.outline.iter().any(|&w| w > 0.0) {
                return None;
            }
            // Laid out where `el` is (none hidden: a hidden one draws
            // nothing, nor does what is under it).
            if let Some(r) = self.tree.layout(d)
                && (r.x[0] < outer.x[0] || r.x[1] > outer.x[1] || r.y[0] < outer.y[0] || r.y[1] > outer.y[1])
            {
                return None;
            }
            below.push(d);
            stack.extend(self.tree.children(d));
        }
        if self.compositor.layers.iter().any(|l| below.contains(&l.el)) || self.compositor.dormant.iter().any(|l| below.contains(&l.el)) {
            return None;
        }
        Some(below)
    }

    /// Build the segments of waiting elements that came near (a scroll or
    /// the canvas moved them since they were checked).
    fn wake_stale(&mut self) {
        if self.stale.is_empty() || self.stale_epoch == self.scroll_epoch {
            return;
        }
        self.stale_epoch = self.scroll_epoch;
        let mut memo = ContextMemo::default();
        let mut keep = Vec::new();
        let travel = self.scroll_travel;
        // Only those the travel since reached: the others cannot have come
        // near.
        while let Some(el) = self.stale.due(travel) {
            let Some(data) = self.data(el) else { continue };
            if !data.stale { continue; }
            let (_, place, layer) = self.context_memo(el, &mut memo);
            match self.data(el).and_then(|data| self.cull_distance(el, data, &place, layer)) {
                Some(distance) => keep.push((el, distance)),
                None => self.invalidate_with(el, dirty::OWN),
            }
        }
        for (el, distance) in keep { self.stale.push(el, distance, travel); }
        // Entries of elements built or gone since (skipped when due) go
        // when they have come to outnumber the rest.
        let mut stale = core::mem::take(&mut self.stale);
        stale.compact(|el| self.data(el).is_some_and(|data| data.stale));
        self.stale = stale;
    }

    pub(crate) fn paint_frame(&mut self) -> Frame {
        set_frame_scale(self.scale);
        // Frames change meaning when transforms come or all go: what paint
        // keeps is in the old ones.
        if self.framed != framed() {
            self.framed = framed();
            self.full_repaint = true;
        }
        self.take_moved();
        self.demand_rect = self.demand();
        self.wake_stale();
        let theme = crate::theme::current_theme();
        if !self.painted_theme.as_ref().is_some_and(|painted| alloc::rc::Rc::ptr_eq(painted, &theme)) {
            self.painted_theme = Some(theme);
            self.full_repaint = true;
        }
        self.frame += 1;
        let mut scratch = Scratch { flash: self.flash_active(), ..Scratch::default() };
        let canvas = self.viewport_px();
        let full = core::mem::take(&mut self.full_repaint);
        // Concentric corners follow the layout just solved.
        self.resolve_concentric();
        // Which layers composite this frame, before anything paints.
        self.update_layers();
        if full {
            for el in core::mem::take(&mut self.dirty) {
                if let Some(data) = self.data_mut(el) {
                    data.queued = 0;
                }
            }
            let body = self.body;
            scratch.full = true;
            self.recompute(body, &Inherited::root(), &Place::root(canvas), None, true, &mut scratch);
        } else {
            self.recompute_dirty(&mut scratch);
        }
        self.settle_bounds();
        // The layers were chosen from the last frame's segments: a scroll
        // layer's backdrop is the color the flat frame shows behind it, which
        // this frame may have changed (a theme switch, a page background).
        // Choose again from the new ones; elements the new choice dirties
        // (effect roots coming or going) repaint in this frame too.
        if self.compositing && (full || !self.candidates.is_empty() || !self.damage.is_empty()) && self.backdrops_changed() {
            self.update_layers();
            scratch.full = false;
            self.recompute_dirty(&mut scratch);
            self.settle_bounds();
        }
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
                let mine: Vec<Candidate> = candidates.iter().filter(|c| c.layer == tag).cloned().collect();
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
        let damage = core::mem::take(&mut self.damage);
        let scope = self.scope_of(None);
        let passes = self.emit_in(&damage, &scope, canvas);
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
        self.record_flashes(full, canvas);
        Frame { moves, damage, passes, full, layers, retired, composited: self.compositing, composite }
    }

    /// Update flashes are on for the window or under some element.
    pub(crate) fn flash_active(&self) -> bool {
        super::flash_updates() || self.flash_scopes.iter().any(|&el| self.flash_scope(el) == Some(true))
    }

    /// Whether a change to what `el` drew flashes now (the frame
    /// checker's premise, `check_flashes`): one gone, by the window's
    /// switch; one only moved, by the innermost scope whose root did not
    /// move (`root_moved` says which did: the move came from inside it);
    /// one hidden, by the outermost hidden element over it, whose change
    /// hid it; else by its own scope.
    pub(crate) fn flashing_now(&self, el: El, moved: Option<&dyn Fn(El) -> bool>) -> bool {
        if self.data(el).is_none() { return super::flash_updates(); }
        if let Some(root_moved) = moved {
            let mut at = Some(el);
            while let Some(x) = at {
                if let Some(on) = self.flash_scope(x) && !root_moved(x) { return on; }
                at = self.data(x).and_then(|data| data.extra()).and_then(|extra| extra.opened_by).or_else(|| self.parent(x));
            }
            return super::flash_updates();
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
    fn flash_scope(&self, el: El) -> Option<bool> {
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
    fn in_flash_scope(&self, el: El) -> bool {
        if !self.flash_scopes.is_empty() {
            let mut at = Some(el);
            while let Some(x) = at {
                if let Some(on) = self.flash_scope(x) { return on; }
                at = self.data(x).and_then(|data| data.extra()).and_then(|extra| extra.opened_by).or_else(|| self.parent(x));
            }
        }
        super::flash_updates()
    }

    /// Where `el` shows on the canvas, in device pixels: its bounds through
    /// scrolls and transforms (as hit testing finds it), cut by the clips
    /// above it and the canvas; `None` when nothing of it shows (hidden,
    /// scrolled away, empty).
    fn flash_rect(&self, el: El, canvas: IRect) -> Option<IRect> {
        self.flash_cut(el, canvas, None)
    }

    /// `flash_rect` grown by what `el` draws (`subtree`: and everything
    /// under it), which can reach past its bounds (a shadow, a path's
    /// arcs): all a repaint of it touches. In a composited layer, where
    /// the ink is in the layer's space, its bounds alone.
    fn flash_ink_rect(&self, el: El, canvas: IRect, subtree: bool) -> Option<IRect> {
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
    fn flash_cut(&self, el: El, canvas: IRect, ink: Option<IRect>) -> Option<IRect> {
        let scale = self.scale;
        let device = |b: Bounds| IRect { x0: (b.x * scale).floor() as i32, y0: (b.y * scale).floor() as i32, x1: ((b.x + b.width) * scale).ceil() as i32, y1: ((b.y + b.height) * scale).ceil() as i32 };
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
    /// (`super::set_flash_updates`, `rx::Element::flash_updates`).
    fn record_flashes(&mut self, full: bool, canvas: IRect) {
        let mut moved = core::mem::take(&mut self.flash_layout);
        let mut painted = core::mem::take(&mut self.flash_paint);
        let mut shown = core::mem::take(&mut self.flash_shown);
        let removed = core::mem::take(&mut self.flash_removed);
        if !self.flash_active() {
            self.flash_tracked.clear();
            return;
        }
        let mut updates: Vec<_> = removed.into_iter().map(|rect| super::Update { rect, kind: super::UpdateKind::Paint, el: 0 }).collect();
        if full {
            // A full repaint repainted all of each flashing scope: the
            // canvas for the window's switch, else the outermost scopes on.
            if self.in_flash_scope(self.body) {
                updates.push(super::Update { rect: canvas, kind: super::UpdateKind::Full, el: 0 });
            } else {
                let outer: Vec<El> = self.flash_scopes.iter().copied().filter(|&el| self.flash_scope(el) == Some(true) && !self.parent(el).is_some_and(|p| self.in_flash_scope(p))).collect();
                updates.extend(outer.into_iter().filter_map(|el| self.flash_rect(el, canvas)).map(|rect| super::Update { rect, kind: super::UpdateKind::Full, el: 0 }));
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
        let entries = painted_at.into_iter().chain(only_shown).map(|(el, rect)| (el, rect, super::UpdateKind::Paint)).chain(moved.into_iter().map(|(el, rect)| (el, rect, super::UpdateKind::Layout)));
        for (el, damaged, kind) in entries {
            if !self.in_flash_scope(el) { continue; }
            // The flash covers what repainted; it follows the bounds.
            let rect = self.flash_ink_rect(el, canvas, kind == super::UpdateKind::Layout);
            let rect = match rect {
                _ if damage::is_empty(&damaged) => rect,
                Some(rect) => Some(damage::union(&rect, &damage::intersection(&damaged, &canvas))),
                None => Some(damage::intersection(&damaged, &canvas)).filter(|r| !damage::is_empty(r)),
            };
            if let Some(rect) = rect {
                updates.push(super::Update { rect, kind, el: el.id() });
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
            if now != was { updates.push(super::Update { rect: now, kind: super::UpdateKind::Track, el: el.id() }); }
            if left <= 1 || self.data(el).is_none() { done.push(el); } else { self.flash_tracked.insert(el, (now, left - 1)); }
        }
        for el in done { self.flash_tracked.remove(&el); }
        super::record_updates(updates);
    }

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
    fn grow_extents(&mut self, el: El) {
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
    fn widen_damage(&mut self, canvas: IRect, scope: &WalkScope) {
        let rects = core::mem::take(&mut self.damage);
        self.damage = self.widened(rects, canvas, scope);
    }

    /// `rects` grown until none cuts through a shape's antialiased edge
    /// (`widen_damage`), within `canvas`, over the scope's elements; all of
    /// `canvas` when that does not settle.
    pub(crate) fn widened(&mut self, mut rects: Vec<IRect>, canvas: IRect, scope: &WalkScope) -> Vec<IRect> {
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
            let widened = crate::plan::widen::<crate::memory::Heap>(rects.clone(), &shapes, canvas);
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

    /// Drop or trim candidates that an unchanged opaque fill, painted after
    /// them, covers: the canvas shows that fill there in both frames. The
    /// walk collects, in paint order, the covers (opaque units of elements
    /// neither recomputed nor moved this frame) and where each candidate's
    /// element comes; `plan::occlude` (verified) trims.
    fn occlude_in(&mut self, mut candidates: Vec<Candidate>, scope: &WalkScope, canvas: IRect) -> Vec<Candidate> {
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

    /// Nodes the layout moved: their segments are stale, and a clip that
    /// moved moves what its children show.
    ///
    /// Every whole-pixel move takes one path (`apply_move`): a run shifts
    /// at once where its parent keeps an index of it (`shift_run`); every
    /// other row it moves is carried, and slides in place with its
    /// siblings (`slide`) or is queued (`invalidate_with`).
    fn take_moved(&mut self) {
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
        let once: Vec<bool> = if carried.len() < 16 { Vec::new() } else {
            let mut seen = vec![0u8; carried.iter().map(|(el, _)| el.slot_index() + 1).max().unwrap_or(0)];
            for (el, _) in &carried { seen[el.slot_index()] = seen[el.slot_index()].saturating_add(1); }
            carried.iter().map(|(el, _)| seen[el.slot_index()] == 1 && self.tree.carried_alone(*el)).collect()
        };
        let flash = self.flash_active();
        // Carried rows moved: their rectangles changed.
        let mut moved = self.tree.take_moved();
        moved.extend(carried.iter().map(|&(el, _)| el));
        // Moved and carried rows (among them), slid or not, for the update
        // flashes.
        if flash {
            self.flash_layout.extend(moved.iter().copied());
        }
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
            let region = self.data(el).is_some_and(clips);
            // Its corner moved (and its size changed, or it would have
            // carried): its descendants moved with it, each at its offset
            // from it as before, so none is queued, and their old pixels
            // are where it was. Its extent, as of the frame, goes
            // (`dirty::FORCE`), as a carry's does.
            let corner = self.tree.first_child(el).is_some() && self.data(el).is_some_and(|data| data.painted != 0 && data.at() != offset_px(&self.tree, el));
            let force = if corner { dirty::FORCE } else { 0 };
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
                let mut stack: Vec<El> = self.children(el).into_iter().collect();
                while let Some(c) = stack.pop() {
                    let region = self.data(c).is_some_and(clips);
                    self.invalidate_with(c, (if region { flags } else { flags & !dirty::REGION }) | dirty::MOVED);
                    stack.extend(self.children(c));
                }
                continue;
            }
            if let Some(parent) = self.parent(el)
                && self.data(parent).is_some_and(|data| data.style.gap_rules.iter().any(Option::is_some))
            {
                let flags = crate::invalidation::flags_for(crate::invalidation::class::LAYOUT);
                self.invalidate_with(parent, flags & !dirty::REGION);
            }
            far = far.max(i64::from(dx.unsigned_abs().max(dy.unsigned_abs())));
            // After its move is queued, keeping `MOVED`: only damage grows.
            self.invalidate_with(el, dirty::FORCE | dirty::MOVED);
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
    fn slide(&mut self, carried: &[(El, (i32, i32))], once: &[bool]) -> Vec<El> {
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
    fn apply_move(&mut self, m: Move, carried: &mut Vec<(El, (i32, i32))>) {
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
    fn shift_run(&mut self, first: El, count: Option<usize>, by: (i32, i32), carried: &mut Vec<(El, (i32, i32))>) -> bool {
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
    fn move_run(&mut self, parent: El, inner: &Place, was: IRect, shown: IRect, by: (i32, i32), others: &[IRect]) {
        let all = inner.device(shown);
        let others: Vec<IRect> = others.iter().map(|&other| shifted(other, inner.shift)).collect();
        let lands = if inner.matrix.is_some() { None } else { self.move_pixels(parent, inner, shifted(was, inner.shift), by, &others) };
        let Some(lands) = lands else {
            self.add_layer_damage(None, all);
            return;
        };
        for r in less(vec![all], &lands) {
            self.add_layer_damage(None, r);
        }
    }

    /// `el` scrolled: its content moved `by` device pixels, all of it
    /// (`scroll_shift`). With pixel moves on and nothing in it that stays
    /// put (sticky), its pixels in its scrollport move and only what comes
    /// into view is damaged (`move_pixels`). False, having noted nothing,
    /// where that does not apply.
    pub(crate) fn move_scrolled(&mut self, el: El, by: (i32, i32)) -> bool {
        if !self.pixel_moves || self.compositing || self.full_repaint || !framed() || by == (0, 0) {
            return false;
        }
        if self.sticky.iter().any(|&s| self.is_below(s, el)) {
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
        for r in less(vec![inner.clip], &lands) {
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
    fn move_pixels(&mut self, parent: El, inner: &Place, was: IRect, by: (i32, i32), others: &[IRect]) -> Option<Vec<IRect>> {
        let canvas = self.viewport_px();
        let interior = damage::intersection(&inner.interior, &canvas);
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
        let lands = less(vec![dst], &holes);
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
    fn is_below(&self, el: El, ancestor: El) -> bool {
        let mut at = self.parent(el);
        while let Some(p) = at {
            if p == ancestor {
                return true;
            }
            at = self.parent(p);
        }
        false
    }

    /// The full scene, freshly painted: every element in paint order.
    pub(crate) fn paint(&mut self) -> Scene {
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
    fn scene_node(&mut self, el: El, inherited: &Inherited, place: &Place, scene: &mut Scene) {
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
                append_op(scene, &segment, index, at);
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
struct GrowTree<'a, 'w> {
    graph: &'a Graph<'w>,
    ink: bool,
}

impl GrowTree<'_, '_> {
    /// In its own frame.
    fn rect_of(&self, data: &Node) -> IRect {
        if self.ink { data.ink.get() } else { data.extent.get() }
    }

    /// In its parent's frame.
    fn rect_in(&self, data: &Node) -> IRect {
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
fn all_of(rects: &[IRect]) -> u64 {
    if rects.len() >= 64 { u64::MAX } else { (1u64 << rects.len()) - 1 }
}

/// The node's place on a walk's stack (the top), its data when it shows,
/// and whether its device extent meets `rects`.
fn hits_in(places: &[Place], rects: &[IRect], el: ElView<'_>) -> bool {
    let (Some(place), Some(data)) = (places.last(), el.context()) else { return false };
    Graph::visible(data) && meeting(rects, all_of(rects), &place.device(data.extent_in())) != 0
}

/// The node's children that may meet `rects`, in paint order (the top of
/// `places` is their place).
fn kids_in<'a>(tree: &'a Elements, places: &[Place], rects: &[IRect], el: ElView<'a>) -> Vec<ElView<'a>> {
    let mut out = Vec::new();
    if let (Some(place), Some(data)) = (places.last(), el.context()) {
        children_meeting(tree, el, data, rows_of(rects, all_of(rects), place.shift), &mut out);
    }
    out
}

/// Finding what the flat frame shows behind a scroll container's children
/// inside its scrollport (`port`), in paint order: the color of the last
/// opaque unit covering all of it, if every unit meeting it since is one;
/// and whether anything painted after its children meets it (`clean`
/// otherwise). The children themselves are cut from the scope.
pub(crate) struct BackdropWalk<'a> {
    tree: &'a Elements,
    scale: f32,
    port: [IRect; 1],
    target: El,
    color: Option<u32>,
    clean: bool,
    reached: bool,
    places: Vec<Place>,
    scope: &'a WalkScope,
    /// The outermost elements painted after the children that reach into
    /// the port (their subtrees are not entered).
    late: Vec<El>,
}

impl<'a> BackdropWalk<'a> {
    pub(crate) fn new(tree: &'a Elements, scale: f32, port: IRect, target: El, start: u32, scope: &'a WalkScope, canvas: IRect) -> Self {
        Self { tree, scale, port: [port], target, color: Some(start), clean: true, reached: false, places: vec![scope.first_place(canvas)], scope, late: Vec::new() }
    }

    /// The color, and whether nothing after the children meets the port.
    pub(crate) fn result(&self) -> (Option<u32>, bool) {
        (self.color, self.clean && self.reached)
    }

    /// Whether the children were reached, and the outermost elements
    /// painted after them that reach into the port.
    pub(crate) fn late(&self) -> (bool, &[El]) {
        (self.reached, &self.late)
    }
}

impl<'a> crate::walk::Walk for BackdropWalk<'a> {
    type Id = ElView<'a>;

    fn hits(&self, el: ElView<'a>) -> bool {
        !self.scope.hides(el.id()) && (self.scope.opens(el.id()) || hits_in(&self.places, &self.port, el))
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
        let (bounds, offset) = view_placed(el, place.origin);
        let own = own_place(&entered(data, &place), data, bounds, self.scale);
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

    fn leave(&mut self, _: ElView<'a>) {
        self.places.pop();
    }
}

/// Ordering effect layer candidates (elements to composite with their
/// opacity) in paint order, and finding which of them something painted
/// later meets (those must paint flat). Candidates are not entered.
pub(crate) struct OrderWalk<'a> {
    tree: &'a Elements,
    scale: f32,
    places: Vec<Place>,
    candidates: &'a [(El, IRect)],
    rects: Vec<IRect>,
    /// Each candidate's place in paint order, once reached.
    pub reached: Vec<Option<usize>>,
    /// Whether nothing painted after it meets it.
    pub clean: Vec<bool>,
    next: usize,
    /// The candidates' ancestors, always entered: a subtree mounted this
    /// frame has no extent yet to find its candidates by.
    above: Vec<El>,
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

    fn candidate(&self, el: El) -> Option<usize> {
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
    fn opens(&self, el: El) -> bool {
        crate::layer_routing::opens(self.skip_own, el == self.start)
    }

    /// Whether `el`'s children paint in another layer.
    fn cuts(&self, el: El) -> bool {
        crate::layer_routing::cuts(self.opens(el), !self.cut.is_empty() && self.cut.contains(&el))
    }

    /// Whether `el` and its subtree paint in another layer.
    fn hides(&self, el: El) -> bool {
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
struct EmitWalk<'a> {
    tree: &'a Elements,
    scale: f32,
    damage: &'a [IRect],
    passes: &'a mut [Scene],
    open: Vec<PaintOp>,
    places: Vec<Place>,
    /// For each node entered, the passes its clip opened in and how many
    /// operations it opened (a shift and the clip).
    clipped: Vec<Option<(u64, usize)>>,
    /// Each pass's shift so far (`None`: unknown, set it again).
    shifts: Vec<Option<(i32, i32)>>,
    /// For each node entered, the passes its layer opened in.
    layered: Vec<Option<u64>>,
    /// For each node entered, the passes its rotation opened in.
    transformed: Vec<Option<u64>>,
    scope: &'a WalkScope,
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
                    append_op(pass, segment, index, at);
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

/// Finding covers for occlusion: in paint order (`crate::walk`), where each
/// candidate's element comes (arming it) and the opaque units of elements
/// neither recomputed nor moved this frame.
struct OccludeWalk<'a> {
    tree: &'a Elements,
    scale: f32,
    frame: u64,
    rects: &'a [IRect],
    owners: Vec<El>,
    armed: &'a mut [usize],
    covers: &'a mut Vec<crate::plan::Cover>,
    places: Vec<Place>,
    moved: Vec<bool>,
    scope: &'a WalkScope,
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
struct CollectWalk<'a> {
    tree: &'a Elements,
    text: &'a mut TextSystem,
    scale: f32,
    canvas: IRect,
    rects: &'a [IRect],
    shapes: Vec<crate::plan::Shape>,
    sane: bool,
    places: Vec<Place>,
    scope: &'a WalkScope,
}

impl CollectWalk<'_> {
    fn push(&mut self, shape: IRect, flat: [IRect; 2]) {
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
    fn settled(&self, shape: &IRect) -> bool {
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

/// A parent's children in paint order with their extents' vertical spans,
/// for finding the few that meet a band without visiting them all: in
/// runs of about `RUN` children, each with the span all of its children's
/// may reach. Kept as children come (`index_insert`), go (`index_remove`)
/// and change extent (`index_note`), so that a long list's index is not
/// built again for a row added or moved; rebuilt after the children's
/// order changes (`Graph::drop_index`).
pub(crate) struct ChildIndex {
    runs: core::cell::RefCell<Vec<Rc<Run>>>,
    /// Which index its runs are of (`Run::owner`).
    id: u64,
    /// In the order of the children's links, so kept as they change:
    /// else (z-indexed children) dropped at any change.
    linked: bool,
}

/// A run of a `ChildIndex`'s children. Its children's offsets (`Node::at`)
/// are their own plus `shift`, which moves them all at once.
pub(crate) struct Run {
    pub(crate) shift: core::cell::Cell<(i32, i32)>,
    owner: u64,
    rows: core::cell::RefCell<Rows>,
}

/// A run's children and their extents' spans, less the run's shift; and
/// bounds on those (not tight once a child's extent shrinks, until the run
/// is next read through).
#[derive(Default)]
struct Rows {
    children: Vec<El>,
    tops: Vec<i32>,
    bottoms: Vec<i32>,
    /// Whether each moves with a shift of its run alone (`plain`).
    plain: Vec<bool>,
    /// How many are not.
    odd: u32,
    top_min: i32,
    bottom_max: i32,
}

impl Rows {
    fn span(data: &Node) -> (i32, i32) {
        let extent = moved_rect(data.extent.get(), data.own_at());
        if damage::is_empty(&extent) { (i32::MAX, i32::MIN) } else { (extent.y0, extent.y1) }
    }

    /// Whether what paint keeps of a child moves with its offset alone, as
    /// `slide` moves a row: no clip, effect, rotation or z-order of its
    /// own, and its segment local (or waiting).
    fn plain(data: &Node) -> bool {
        !clips(data) && !data.effect_root && !rotates(data) && data.z_children == 0 && (data.segment.local().is_some() || data.stale)
    }

    fn set_plain(&mut self, k: usize, plain: bool) {
        if self.plain[k] != plain {
            self.plain[k] = plain;
            if plain { self.odd -= 1 } else { self.odd += 1 }
        }
    }

    fn widen(&mut self, (top, bottom): (i32, i32)) {
        self.top_min = self.top_min.min(top);
        self.bottom_max = self.bottom_max.max(bottom);
    }
}

crate::local::window_local! {
    // Child indexes made so far: each one's `id`.
    static INDEXES: core::cell::Cell<u64> = core::cell::Cell::new(0);
}

/// Children are indexed from this many on; fewer are just visited.
const INDEX_FROM: usize = 64;

/// Children in a run, about (a run splits at twice as many).
const RUN: usize = 64;

impl ChildIndex {
    /// The index of `children` (in paint order), taking each into its
    /// run: its offset is folded into its own.
    fn build(children: &[ElView<'_>], linked: bool) -> ChildIndex {
        let mut runs = Vec::with_capacity(children.len() / RUN + 1);
        let id = INDEXES.with(|n| { let id = n.get() + 1; n.set(id); id });
        for chunk in children.chunks(RUN) {
            let run = Rc::new(Run { shift: core::cell::Cell::new((0, 0)), owner: id, rows: core::cell::RefCell::new(Rows { top_min: i32::MAX, bottom_max: i32::MIN, ..Rows::default() }) });
            {
                let mut rows = run.rows.borrow_mut();
                for child in chunk {
                    let Some(data) = child.context() else { continue };
                    let at = data.at();
                    data.set_run(Some(run.clone()));
                    data.at.set(at);
                    data.set_run_at(rows.children.len() as u32);
                    let span = Rows::span(data);
                    rows.children.push(child.id());
                    rows.tops.push(span.0);
                    rows.bottoms.push(span.1);
                    let plain = Rows::plain(data);
                    rows.plain.push(plain);
                    rows.odd += u32::from(!plain);
                    rows.widen(span);
                }
            }
            runs.push(run);
        }
        ChildIndex { runs: core::cell::RefCell::new(runs), id, linked }
    }

    /// The children whose extents may meet device rows `rows`, in order.
    fn meeting<'a>(&self, tree: &'a Elements, rows: (i32, i32), out: &mut Vec<ElView<'a>>) {
        for run in self.runs.borrow().iter() {
            let dy = run.shift.get().1;
            let mut r = run.rows.borrow_mut();
            if r.children.is_empty() || r.bottom_max.saturating_add(dy) <= rows.0 || r.top_min.saturating_add(dy) >= rows.1 {
                continue;
            }
            // Read through: its bounds made tight again.
            let (mut top_min, mut bottom_max) = (i32::MAX, i32::MIN);
            let Rows { children, tops, bottoms, .. } = &*r;
            for k in 0..children.len() {
                let (top, bottom) = (tops[k], bottoms[k]);
                top_min = top_min.min(top);
                bottom_max = bottom_max.max(bottom);
                if bottom.saturating_add(dy) > rows.0 && top.saturating_add(dy) < rows.1 && let Some(view) = tree.view(children[k]) {
                    out.push(view);
                }
            }
            r.top_min = top_min;
            r.bottom_max = bottom_max;
        }
    }

    /// Where `el` is: its run and its place in it, if it is in this index.
    fn find(&self, el: El, data: &Node) -> Option<(Rc<Run>, usize)> {
        let run = data.run()?;
        if run.owner != self.id {
            return None;
        }
        let at = data.run_at() as usize;
        let rows = run.rows.borrow();
        let k = if rows.children.get(at) == Some(&el) { at } else { rows.children.iter().position(|&c| c == el)? };
        drop(rows);
        Some((run, k))
    }
}

impl Graph<'_> {
    /// `el`'s parent's child index, if it keeps one.
    fn index_of_parent(&self, el: El) -> Option<(El, Rc<ChildIndex>)> {
        let parent = self.parent(el)?;
        let data = self.data(parent)?;
        let index = data.child_index();
        Some((parent, index?))
    }

    /// `el`'s extent or offset changed: its parent's index follows.
    pub(crate) fn index_note(&self, el: El) {
        let Some((parent, index)) = self.index_of_parent(el) else { return };
        let Some(data) = self.data(el) else { return };
        let Some((run, k)) = index.find(el, data) else {
            self.drop_index(parent);
            return;
        };
        let span = Rows::span(data);
        let mut rows = run.rows.borrow_mut();
        rows.tops[k] = span.0;
        rows.bottoms[k] = span.1;
        rows.set_plain(k, Rows::plain(data));
        rows.widen(span);
    }

    /// `el` was just linked under its parent: its parent's index takes it
    /// after its previous sibling.
    pub(crate) fn index_insert(&self, el: El) {
        let Some((parent, index)) = self.index_of_parent(el) else { return };
        let Some(data) = self.data(el) else { return };
        if !index.linked {
            self.drop_index(parent);
            return;
        }
        let place = match self.tree.prev_sibling(el) {
            None => index.runs.borrow().first().map(|run| (run.clone(), 0)),
            Some(prev) => self.data(prev).and_then(|p| index.find(prev, p)).map(|(run, k)| (run, k + 1)),
        };
        let Some((run, k)) = place else {
            self.drop_index(parent);
            return;
        };
        let at = data.at();
        data.set_run(Some(run.clone()));
        data.set_at(at);
        let span = Rows::span(data);
        {
            let mut rows = run.rows.borrow_mut();
            rows.children.insert(k, el);
            rows.tops.insert(k, span.0);
            rows.bottoms.insert(k, span.1);
            let plain = Rows::plain(data);
            rows.plain.insert(k, plain);
            rows.odd += u32::from(!plain);
            rows.widen(span);
        }
        self.rehint(&run, k);
        if run.rows.borrow().children.len() >= 2 * RUN {
            self.split_run(&index, &run);
        }
    }

    /// `el` is about to go: its parent's index lets it go.
    pub(crate) fn index_remove(&self, el: El) {
        let Some((parent, index)) = self.index_of_parent(el) else { return };
        let Some(data) = self.data(el) else { return };
        if !index.linked {
            self.drop_index(parent);
            return;
        }
        let Some((run, k)) = index.find(el, data) else {
            self.drop_index(parent);
            return;
        };
        let at = data.at();
        data.set_run(None);
        data.at.set(at);
        let empty = {
            let mut rows = run.rows.borrow_mut();
            rows.children.remove(k);
            rows.tops.remove(k);
            rows.bottoms.remove(k);
            if !rows.plain.remove(k) { rows.odd -= 1; }
            rows.children.is_empty()
        };
        if empty {
            index.runs.borrow_mut().retain(|r| !Rc::ptr_eq(r, &run));
        } else {
            self.rehint(&run, k);
        }
    }

    /// The children of `run` from `from` on learn their places again.
    fn rehint(&self, run: &Rc<Run>, from: usize) {
        let rows = run.rows.borrow();
        for (k, &child) in rows.children.iter().enumerate().skip(from) {
            if let Some(data) = self.data(child) {
                data.set_run_at(k as u32);
            }
        }
    }

    /// Halve `run`, grown to twice its length.
    fn split_run(&self, index: &ChildIndex, run: &Rc<Run>) {
        let half = Rc::new(Run { shift: core::cell::Cell::new(run.shift.get()), owner: run.owner, rows: core::cell::RefCell::new(Rows::default()) });
        {
            let mut rows = run.rows.borrow_mut();
            let mid = rows.children.len() / 2;
            let mut back = half.rows.borrow_mut();
            back.children = rows.children.split_off(mid);
            back.tops = rows.tops.split_off(mid);
            back.bottoms = rows.bottoms.split_off(mid);
            back.plain = rows.plain.split_off(mid);
            back.odd = back.plain.iter().filter(|p| !**p).count() as u32;
            rows.odd -= back.odd;
            back.top_min = rows.top_min;
            back.bottom_max = rows.bottom_max;
            for (k, &child) in back.children.iter().enumerate() {
                if let Some(data) = self.data(child) {
                    data.set_run(Some(half.clone()));
                    data.set_run_at(k as u32);
                }
            }
        }
        let mut runs = index.runs.borrow_mut();
        if let Some(at) = runs.iter().position(|r| Rc::ptr_eq(r, run)) {
            runs.insert(at + 1, half);
        }
    }
}

/// `el`'s children in paint order whose extents may meet device rows
/// `rows` (in the children's space), into `out`.
fn children_meeting<'a>(tree: &'a Elements, el: ElView<'a>, data: &Node, rows: (i32, i32), out: &mut Vec<ElView<'a>>) {
    out.clear();
    // A kept index: only the children in the window, without listing them
    // all first.
    if let Some(index) = data.child_index() {
        index.meeting(tree, rows, out);
        return;
    }
    let linked = data.z_children == 0;
    if !linked {
        // Rare: reorder by z-index with the handle sort paint order uses,
        // rather than instantiate another sort for views.
        let mut ordered = Vec::new();
        Graph::paint_order(tree, el.id(), data, &mut ordered);
        out.extend(ordered.iter().filter_map(|&child| tree.view(child)));
    } else {
        out.extend(el.children());
    }
    if out.len() < INDEX_FROM {
        return;
    }
    let index = Rc::new(ChildIndex::build(out, linked));
    data.set_child_index(Some(index.clone()));
    out.clear();
    index.meeting(tree, rows, out);
}

/// The device rows the rectangles of `mask` span, moved into a space
/// `shift` from the canvas.
fn rows_of(damage: &[IRect], mask: u64, shift: (i32, i32)) -> (i32, i32) {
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
struct Recompute {
    el: El,
    segment: Segment,
    /// Its segment waits (`Graph::culled`): how far outside the demand.
    stale: Option<i64>,
    /// Its extent so far: its own, and its unclipped children's.
    extent: IRect,
    /// Its ink so far: its drawn rectangle and what its children need.
    ink: IRect,
    clipping: bool,
    /// What its children inherit, and where they land.
    inherited: Inherited,
    place: Place,
    /// The layer its children paint in.
    layer: Option<usize>,
    /// Its children's place in a dormant scroll layer's space, when they
    /// lie in one (`Graph::dormant`).
    dormant: Option<(usize, Place)>,
    children: Vec<El>,
    next: usize,
    subtree: bool,
    /// Its children wait unbuilt (`Node::below_waits`).
    below_waits: bool,
    /// Its corner less its parent's (`offset_px`): what it keeps is from
    /// its corner, its children's rectangles from theirs moved by theirs.
    offset: (i32, i32),
}

impl Recompute {
    /// A child's extent and ink: clipped children stay within the bounds,
    /// in another space when scrolled.
    fn absorb(&mut self, (extent, ink): (IRect, IRect)) {
        self.extent = crate::extent::absorb(&self.extent, &extent, self.clipping, &self.segment.bounds);
        self.ink = crate::extent::absorb(&self.ink, &ink, self.clipping, &self.segment.bounds);
    }
}

#[derive(Default)]
struct Scratch {
    /// A full repaint: no diffs.
    full: bool,
    /// The queued element being recomputed: its own visit may reuse its
    /// segment (`moved_segment`), not its descendants'.
    entry: Option<El>,
    /// What each ancestor passes down this frame (`Graph::context_memo`).
    contexts: ContextMemo,
    lists: Vec<Vec<El>>,
    units: (Vec<Unit>, Vec<Unit>),
    pieces: Vec<IRect>,
    /// Update flashes are on somewhere: visits note what repainted.
    flash: bool,
}

/// The rectangles of `mask` that `rect` meets.
fn meeting(damage: &[IRect], mask: u64, rect: &IRect) -> u64 {
    let mut out = 0;
    for (r, d) in damage.iter().enumerate().take(64) {
        if mask & (1 << r) != 0 && damage::intersects(d, rect) {
            out |= 1 << r;
        }
    }
    out
}

fn for_each_rect(mask: u64, mut f: impl FnMut(usize)) {
    let mut rest = mask;
    while rest != 0 {
        let r = rest.trailing_zeros() as usize;
        f(r);
        rest &= rest - 1;
    }
}

/// Count a stored style with a transform in (`on`) or out.
pub(crate) fn count_transformed(on: bool) {
    TRANSFORMED.with(|count| count.set(if on { count.get() + 1 } else { count.get().saturating_sub(1) }));
}
