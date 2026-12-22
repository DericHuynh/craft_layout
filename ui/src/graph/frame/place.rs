//! Places: where an element's content space lands on the canvas (a whole
//! device-pixel shift, or a matrix under a transform) and the clips of the
//! ancestors around it; child places, shown shapes and corners, outlines
//! and gap rules.
//!
//! Invariants:
//! - A child's place derives only from its parent's (`child_place`): the
//!   parent's scroll offset, its own clip and its rotation. Paint, damage
//!   and hit testing (`shown_shape_in`, `device_bounds_in`) use this one
//!   mapping, so what is hit is what is drawn.

use super::*;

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
    pub(super) fn logical(self, scale: f32) -> Mat {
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
    pub(super) fn offset(&self, scale: f32) -> (f32, f32) {
        (self.shift.0 as f32 / scale, self.shift.1 as f32 / scale)
    }
}

/// Radii drawn on a box after a transform scaled lengths by `k`, on the
/// box it shows as (`shown`): one rule for quads, clips and hit testing.
pub(super) fn shown_radii(radius: &[f32; 4], k: f32, shown: &Bounds) -> [f32; 4] {
    crate::paint::corner_radii(shown.width, shown.height, radius.map(|r| r * k))
}

/// The box `el` shows as and the corner radii it is drawn and clipped
/// with, in logical pixels, in the frame whose corner is `frame`
/// (`device_bounds_in`): exactly its quad's and its clip's (the same
/// `corner_radii` in its own space, then through its transforms). Hit
/// testing tests this shape.
pub(crate) fn shown_shape_in(tree: &Elements, el: El, frame: (i32, i32)) -> Option<(Bounds, [f32; 4])> {
    let bounds = framed_bounds(&tree.layout(el)?, frame);
    let view = tree.view(el)?;
    let radius = sided(view.context()?).radius;
    Some(shape_of(&bounds, radius, &transform_of(view)))
}

/// A box laid out at `bounds` asking for `radius`, shown through `shown`:
/// where it shows and its corner radii there, as its quad is painted
/// (radii from `corner_radii`, then `mapped` when there is a transform).
pub(super) fn shape_of(bounds: &Bounds, radius: [f32; 4], shown: &Affine2) -> (Bounds, [f32; 4]) {
    let local = crate::paint::corner_radii(bounds.width, bounds.height, radius);
    if shown.is_identity() {
        return (*bounds, local);
    }
    let rect = shown.rect(bounds);
    (rect, shown_radii(&local, shown.length(), &rect))
}

/// `op` through `a`: positions and sizes through the map, widths and radii
/// by its smaller scale. Glyph positions move with their planes.
pub(super) fn mapped(op: &PaintOp, a: Affine2) -> PaintOp {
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
        // The renderer scales the icon's 24-unit view box, stroke included.
        PaintOp::Icon { bounds, data, color, stroke_width, fill, opacity } => {
            PaintOp::Icon { bounds: a.rect(bounds), data, color: *color, stroke_width: *stroke_width, fill: *fill, opacity: *opacity }
        }
        PaintOp::Image { bounds, image, opacity } => PaintOp::Image { bounds: a.rect(bounds), image: *image, opacity: *opacity },
        PaintOp::PushClip { bounds, radius, corners } => PaintOp::PushClip { bounds: a.rect(bounds), radius: shown_radii(radius, k, &a.rect(bounds)), corners: *corners },
        PaintOp::PushTransform { matrix } => {
            // Points in a replay have already moved through the inset map A.
            // Conjugate each nested transform M so M'(A(p)) = A(M(p)).
            let [xx, yx, xy, yy, x, y] = *matrix;
            let xy = if a.sy != 0.0 { xy * (a.sx / a.sy) } else { 0.0 };
            let yx = if a.sx != 0.0 { yx * (a.sy / a.sx) } else { 0.0 };
            PaintOp::PushTransform { matrix: [
                xx, yx, xy, yy,
                a.sx * x + a.tx - xx * a.tx - xy * a.ty,
                a.sy * y + a.ty - yx * a.tx - yy * a.ty,
            ] }
        }
        other => other.clone(),
    }
}

/// `el`'s layout bounds in device pixels of its content space (the pixels
/// they touch), as its segment records them.
#[cfg(feature = "std")]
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
pub(super) fn is_local(data: &Node, shown: &Affine2) -> bool {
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
    let layout = layout.map(|l| [l.a, l.b, l.c, l.d].map(crate::math::ratio));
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
/// Whether any element has a transform: without one, nothing rotates or
/// moves at paint time.
pub(crate) fn transformed() -> bool {
    TRANSFORMED.with(core::cell::Cell::get) != 0
}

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
pub(super) fn child_place_from(at: &Placed, data: &Node, place: &Place, scale: f32) -> Place {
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
pub(super) fn child_place_within(bounds: Option<Bounds>, offset: (i32, i32), data: &Node, place: &Place, scale: f32) -> Place {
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
pub(super) fn child_place_at(bounds: Option<Bounds>, data: &Node, place: &Place, scale: f32) -> Place {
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
pub(super) fn gap_rules(tree: &Elements, el: El, style: &crate::style::Style, opacity: f32, ops: &mut Vec<PaintOp>) {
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
pub(super) fn gap_rules_in_window(tree: &Elements, el: El, style: &crate::style::Style, opacity: f32, ops: &mut Vec<PaintOp>) {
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
        let x_main = matches!(geometry.main_axis, craft_flat::declare::Axis::X);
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
                let at = (across[gap - 1][1] + across[gap][0]) / craft_flat::declare::Lu::px(2);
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
    let main = if axis == craft_flat::declare::Axis::X { 0 } else { 1 };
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
