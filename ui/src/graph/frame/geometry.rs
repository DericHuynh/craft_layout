//! Device-pixel geometry: the scale frames are counted in, element bounds
//! and offsets in whole device pixels and remainders, and transforms.
//!
//! Invariants:
//! - Offsets split into whole device pixels and a remainder
//!   (`split_px`): a move by whole pixels keeps every remainder, so what
//!   was built at it stays valid.
//! - While any stored style has a transform (`TRANSFORMED` above 0),
//!   every frame is the window's (corners at 0), since transforms compose
//!   in window coordinates; `paint_frame` repaints everything when that
//!   changes (`framed`).

use super::*;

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

// The scale frames are counted in (`Graph::scale`), set as it changes.
crate::local::window_local! {
    pub(super) static FRAME_SCALE: core::cell::Cell<f32> = core::cell::Cell::new(1.0);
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
pub(super) fn corner_of(rect: &XyRect, scale: f32) -> (i32, i32) {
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
pub(super) fn device_f64(v: Lu, scale: f32) -> f64 {
    v.units() as f64 * f64::from(scale) / Lu::PER_PX as f64
}

/// `rect` as bounds in logical pixels, in the frame whose corner is
/// `frame` device pixels (the window's while frames are not kept). Where
/// it is not the window's, the corner is taken off in device pixels
/// before rounding to `f32`: what is left is the same wherever the
/// rectangle moves by whole device pixels.
#[inline]
pub(super) fn framed_bounds(rect: &XyRect, frame: (i32, i32)) -> Bounds {
    let (width, height) = (crate::math::px(rect.x[1] - rect.x[0]), crate::math::px(rect.y[1] - rect.y[0]));
    if frame == (0, 0) || !framed() {
        return Bounds::new(crate::math::px(rect.x[0]), crate::math::px(rect.y[0]), width, height);
    }
    let scale = FRAME_SCALE.with(core::cell::Cell::get);
    let at = |v: Lu, f: i32| {
        // Use the same whole-pixel tolerance as corner_of and split_px.
        // A snapped edge can round-trip through layout units just below
        // zero. Flooring that residual adds a pixel to the clip alone.
        let rest = device_f64(v, scale) - f64::from(f);
        if rest.abs() < 1.0 / 1024.0 { 0.0 } else { (rest / f64::from(scale)) as f32 }
    };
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
pub(super) fn same_size(tree: &Elements, el: El, key: Option<[u32; 5]>) -> bool {
    match (tree.local_rect(el), key) {
        (Some(rect), Some(key)) => crate::math::px(rect.x[1] - rect.x[0]).to_bits() == key[2] && crate::math::px(rect.y[1] - rect.y[0]).to_bits() == key[3],
        _ => false,
    }
}


/// `v` logical pixels at `scale`: the whole device pixel at or below it,
/// or the one above when within 1/1024 of it, and what is left in logical
/// pixels. `None` past ±2^30 device pixels.
pub(super) fn split_px(v: f32, scale: f32) -> Option<(i32, f32)> {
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
pub(crate) fn whole_px(by: (craft_flat::declare::Lu, craft_flat::declare::Lu)) -> Option<(i32, i32)> {
    if !framed() {
        return None;
    }
    let scale = FRAME_SCALE.with(core::cell::Cell::get);
    // Exactly whole where the scale multiplies layout units exactly: a
    // subtree carried keeps what is left of each corner, so a move a unit
    // short of a pixel (rounding in a flex share) is not one.
    let exact = exact_scale(scale);
    let whole = |v: craft_flat::declare::Lu| -> Option<i32> {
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
pub(super) fn view_placed(el: ElView<'_>, frame: (i32, i32)) -> (Option<Bounds>, (i32, i32)) {
    let Some(rect) = el.layout() else { return (None, (0, 0)) };
    if !framed() {
        return (Some(transform_of(el).rect(&framed_bounds(&rect, (0, 0)))), (0, 0));
    }
    debug_assert!(frame == el.parent().map_or((0, 0), view_origin), "a place's origin is its element's corner");
    let own = corner_of(&rect, FRAME_SCALE.with(core::cell::Cell::get));
    (Some(transform_of(el).rect(&framed_bounds(&rect, own))), (own.0 - frame.0, own.1 - frame.1))
}

/// `origin_px` for a view.
pub(super) fn view_origin(el: ElView<'_>) -> (i32, i32) {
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
    pub(super) fn after(self, inner: Affine2) -> Affine2 {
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
    pub(super) fn length(&self) -> f32 {
        self.sx.abs().min(self.sy.abs())
    }
}

// How many stored styles have a transform: none means no element needs
// its ancestors walked.
crate::local::window_local! {
    pub(super) static TRANSFORMED: core::cell::Cell<usize> = core::cell::Cell::new(0);
}

/// `style`'s own transform for an element laid out at `bounds`, in layout
/// coordinates: about its origin, scale then translation.
pub(super) fn local_transform(style: &crate::style::Style, bounds: &Bounds) -> Affine2 {
    local_transform_of(style, bounds, false)
}

/// `local_transform`, or none for a composited effect root (`as_layer`):
/// the compositor moves and scales the layer instead (an effect root does
/// not rotate).
pub(super) fn local_transform_of(style: &crate::style::Style, bounds: &Bounds, as_layer: bool) -> Affine2 {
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
pub(super) enum Own {
    None,
    Local(Affine2),
    Sticky(Affine2, (f32, f32)),
}

impl Own {
    pub(super) fn of(view: ElView<'_>) -> Own {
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

    pub(super) fn apply(self, total: Affine2) -> Affine2 {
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
pub(super) fn transform_walk(el: ElView<'_>) -> Affine2 {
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

/// Count a stored style with a transform in (`on`) or out.
pub(crate) fn count_transformed(on: bool) {
    TRANSFORMED.with(|count| count.set(if on { count.get() + 1 } else { count.get().saturating_sub(1) }));
}
