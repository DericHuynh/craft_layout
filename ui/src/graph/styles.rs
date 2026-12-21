//! Style storage: interned styles and layer lists, style writes and kept
//! (hidden but alive) elements.
//!
//! Invariants:
//! - Equal styles share one `Rc` (`Styles::intern`): the fingerprint only
//!   narrows the comparison; styles with one fingerprint are compared in full.
//! - A style write notes the change classes it touches (`style_classes`,
//!   `invalidation::class`); the frame's invalidation reads nothing else.
//! - A kept element is out of layout, paint, hit testing and reading, as if
//!   hidden, and keeps its subtree, state and records.

use super::*;

/// Hash-consed styles (`docs/history/FRAMEWORK.md` §8.4): equal styles share one `Rc`,
/// found by a fingerprint, so interning compares a new style only with the
/// few live styles that have the same fingerprint.
/// An element's style layers and what each sets (the inspector's).
pub(crate) type Layers = Rc<[(String, Vec<&'static str>)]>;

/// Layer lists in use, each once.
#[derive(Default)]
pub(super) struct LayerLists { set: hashbrown::HashSet<Layers>, kept: usize }

impl LayerLists {
    pub(super) fn intern(&mut self, layers: Vec<(String, Vec<&'static str>)>) -> Layers {
        if let Some(shared) = self.set.get(&layers[..]) { return shared.clone(); }
        // Grown to twice what was kept: lists no element holds go.
        if self.set.len() >= 2 * self.kept.max(64) {
            self.set.retain(|l| Rc::strong_count(l) > 1);
            self.kept = self.set.len();
        }
        let shared: Layers = layers.into();
        self.set.insert(shared.clone());
        shared
    }
}

#[derive(Default)]
pub(super) struct Styles {
    pub(super) table: hashbrown::HashMap<u64, Vec<alloc::sync::Weak<Style>>>,
    /// Interns since the last sweep of dead entries.
    pub(super) since_sweep: usize,
    pub(super) default: Option<Arc<Style>>,
}

impl Styles {
    /// Sweep dead entries every this many interns.
    const SWEEP: usize = 4096;

    pub(super) fn intern(&mut self, style: Style) -> Arc<Style> {
        let print = fingerprint(&style);
        self.since_sweep += 1;
        if self.since_sweep >= Self::SWEEP {
            self.since_sweep = 0;
            self.table.retain(|_, bucket| {
                bucket.retain(|weak| weak.strong_count() > 0);
                !bucket.is_empty()
            });
        }
        let bucket = self.table.entry(print).or_default();
        bucket.retain(|weak| weak.strong_count() > 0);
        for weak in bucket.iter() {
            if let Some(shared) = weak.upgrade()
                && *shared == style
            {
                return shared;
            }
        }
        let shared = Arc::new(style);
        bucket.push(Arc::downgrade(&shared));
        shared
    }

    /// The default style, shared.
    pub(super) fn default_style(&mut self) -> Arc<Style> {
        if let Some(shared) = &self.default {
            return shared.clone();
        }
        let shared = self.intern(Style::default());
        self.default = Some(shared.clone());
        shared
    }
}

/// A fingerprint of a style that equal styles share (numbers by value, with
/// both zeros alike; enums by variant; lists by length). It only narrows
/// the styles `Styles::intern` compares.
/// FxHash's mix, unseeded: the same words, the same hash.
pub(super) struct Fx(u64);

impl core::hash::Hasher for Fx {
    #[inline]
    fn finish(&self) -> u64 { self.0 }
    #[inline]
    fn write(&mut self, bytes: &[u8]) { for &b in bytes { self.write_u64(b as u64); } }
    #[inline]
    fn write_u8(&mut self, x: u8) { self.write_u64(x as u64) }
    #[inline]
    fn write_u16(&mut self, x: u16) { self.write_u64(x as u64) }
    #[inline]
    fn write_u32(&mut self, x: u32) { self.write_u64(x as u64) }
    #[inline]
    fn write_i32(&mut self, x: i32) { self.write_u64(x as u32 as u64) }
    #[inline]
    fn write_usize(&mut self, x: usize) { self.write_u64(x as u64) }
    #[inline]
    fn write_isize(&mut self, x: isize) { self.write_u64(x as u64) }
    #[inline]
    fn write_u64(&mut self, x: u64) { self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95); }
}

pub(super) fn fingerprint(style: &Style) -> u64 {
    use core::hash::{Hash, Hasher};
    use core::mem::discriminant;
    // A fixed hash: a fingerprint is compared across calls (a default
    // builder is seeded afresh each time, and equal styles never met).
    let mut h = Fx(0);
    let num = |h: &mut dyn Hasher, x: f32| h.write_u32(if x == 0.0 { 0 } else { x.to_bits() });
    for x in style.padding.iter().chain(&style.gap).chain(&style.border).chain(&style.radius).chain(&style.outline) {
        num(&mut h, *x);
    }
    for x in [style.grow, style.corners, style.outline_offset, style.opacity, style.hit_slop] {
        num(&mut h, x);
    }
    h.write_i32(style.order);
    h.write_i32(style.z);
    h.write_u16(style.col_span);
    h.write_u8(style.concentric);
    let flags = [style.reverse, style.wrap, style.lanes, style.subgrid_rows, style.dashed, style.contour_spacing, style.outline_dashed,
        style.clip, style.cursor_pointer, style.pointer_events, style.visible == Some(false), style.visible == Some(true), style.bg.is_some(), style.transform.is_some(),
        style.sticky.is_some(), style.layout.is_some(), style.grid_areas.is_some(), style.outline_color.is_some()];
    h.write_u32(flags.iter().fold(0u32, |acc, &f| (acc << 1) | f as u32));
    h.write_usize(style.shadows.len());
    // Text and color: the fields that tell a template row's text spans and
    // their states apart (bold or not, one color or another), so a bucket
    // holds styles that are likely equal rather than every span's.
    let rgba = |h: &mut dyn Hasher, c: Option<crate::style::Rgba>| match c {
        Some(c) => for x in [c.r, c.g, c.b, c.a] { num(h, x) },
        None => h.write_u8(0xff),
    };
    let text = &style.text;
    for x in [text.size, text.tracking, text.stretch] { num(&mut h, x.unwrap_or(f32::INFINITY)); }
    h.write_u32(text.weight.map_or(u32::MAX, u32::from));
    h.write_u32(text.font.map_or(u32::MAX, u32::from));
    h.write_u8(text.italic.map_or(2, u8::from) | text.no_wrap.map_or(2, u8::from) << 2 | text.ellipsis.map_or(2, u8::from) << 4);
    rgba(&mut h, text.color);
    if let Some(crate::style::Background::Solid(c)) = &style.bg { rgba(&mut h, Some(*c)); }
    for c in style.border_color { rgba(&mut h, c); }
    rgba(&mut h, style.outline_color);
    discriminant(&style.display).hash(&mut h);
    discriminant(&style.direction).hash(&mut h);
    discriminant(&style.position).hash(&mut h);
    discriminant(&style.width).hash(&mut h);
    discriminant(&style.height).hash(&mut h);
    h.finish()
}

/// Frames in a row with bounds changes left over before that is reported
/// as a feedback loop.

/// The z-index an element paints and is hit at: its own, or for a sticky
/// element without one 1, so it shows over the siblings scrolled under it
/// (as CSS paints a positioned box over its in-flow siblings).
pub(crate) fn paint_z(style: &Style) -> i32 {
    if style.z == 0 && style.sticky.is_some() { 1 } else { style.z }
}

/// Whether a style moves where its element shows at paint time (a
/// transform, or holding sticky): its ancestors are walked for it.
pub(super) fn moves(style: &Style) -> bool {
    style.transform.is_some() || style.sticky.is_some() || style.layout_linear.is_some()
}

/// Whether a style's lengths read the window size.
pub(super) fn reads_viewport(style: &Style) -> bool {
    use crate::style::Length::Screen;
    style.width == Screen
        || style.height == Screen
        || [style.min_w, style.min_h, style.max_w, style.max_h].contains(&Some(Screen))
}

impl Graph<'_> {
    /// `style`, shared with an equal one an element holds.
    pub(crate) fn intern_style(&mut self, style: Style) -> Arc<Style> { self.styles.intern(style) }

    /// The inspector's layers, shared with an equal list an element holds.
    pub(crate) fn intern_layers(&mut self, layers: Vec<(String, Vec<&'static str>)>) -> Layers { self.layer_lists.intern(layers) }

    /// The default style, interned.
    pub(crate) fn default_style(&mut self) -> Arc<Style> { self.styles.default_style() }
}

impl Graph<'_> {
    pub(crate) fn set_style(&mut self, el: El, style: Style) {
        if self.data(el).is_none() {
            return;
        }
        // Interned first: an unchanged style is then usually the same `Rc`;
        // an equal one held from before (another allocation) is no change
        // either.
        let shared = self.styles.intern(style);
        self.set_style_shared(el, shared);
    }

    /// [`set_style`](Self::set_style) with a style interned already
    /// ([`intern_style`](Self::intern_style)).
    pub(crate) fn set_style_shared(&mut self, el: El, shared: Arc<Style>) {
        // Kept: the style is its own for when it shows again; it shows
        // hidden meanwhile.
        let shared = match self.data_mut(el).and_then(|data| data.extra_for(false)).and_then(|extra| extra.kept.as_mut()) {
            Some(own) => {
                if Arc::ptr_eq(own, &shared) { return; }
                *own = shared.clone();
                self.hidden_style(&shared)
            }
            None => shared,
        };
        self.apply_style(el, shared);
    }

    /// `style` hidden, interned.
    pub(super) fn hidden_style(&mut self, style: &Style) -> Arc<Style> {
        let mut hidden = style.clone();
        hidden.display = Display::Hidden;
        self.styles.intern(hidden)
    }

    /// Keep `el` (`on`): it stays with its subtree, its state and its
    /// records, but hidden, out of layout, paint, hit testing and reading,
    /// as if its style hid it, until it is no longer kept and shows as its
    /// style says. A keyed list keeps the rows that leave so that they come
    /// back without being built again.
    pub(crate) fn set_kept(&mut self, el: El, on: bool) {
        let Some(style) = self.data(el).map(|data| data.style.clone()) else { return };
        if on {
            if self.is_kept(el) { return; }
            if let Some(data) = self.data_mut(el) { data.extra_mut().kept = Some(style.clone()); }
            let hidden = self.hidden_style(&style);
            self.apply_style(el, hidden);
        } else if let Some(own) = self.data_mut(el).and_then(|data| data.extra_for(false)).and_then(|extra| extra.kept.take()) {
            self.apply_style(el, own);
        }
    }

    /// Whether `el` is kept (`set_kept`).
    pub(crate) fn is_kept(&self, el: El) -> bool { self.data(el).and_then(|data| data.extra()).is_some_and(|extra| extra.kept.is_some()) }

    pub(super) fn apply_style(&mut self, el: El, mut shared: Arc<Style>) {
        // Cached styles can predate a direction change. Refresh the
        // scope before comparing, including when restoring a kept row.
        if let Some(scope) = shared.layout {
            let current = scope.current();
            if current != scope {
                let mut updated = (*shared).clone();
                updated.layout = Some(current);
                shared = self.styles.intern(updated);
            }
        }
        if self.data(el).is_some_and(|data| Arc::ptr_eq(&data.style, &shared) || **data.style == *shared) {
            return;
        }
        self.tree.touched.note(el.slot_index() as u32);
        let style = &*shared;
        let matrix = |s: &Style| s.layout_linear.is_some() || s.transform.is_some_and(|t| t.rotate != 0.0);
        if self.data(el).is_some_and(|data| matrix(&data.style) != matrix(style)) {
            if matrix(style) {
                self.rotations.push(el);
            } else {
                self.rotations.retain(|&r| r != el);
            }
        }
        // Only its opacity, translation, scale or rotation changed (a fade,
        // a slide, a zoom or a turn): it may composite as an effect layer, and while it does,
        // the compositor applies them and nothing repaints.
        let only_opacity = self.compositing
            && self.data(el).is_some_and(|data| {
                let motion = |s: &Style| s.transform.map(|t| (t.translate, t.scale, t.rotate));
                (data.style.opacity != style.opacity || motion(&data.style) != motion(style)) && {
                    let mut same = (**data.style).clone();
                    same.opacity = style.opacity;
                    match (&mut same.transform, style.transform) {
                        (Some(t), Some(new)) => {
                            t.translate = new.translate;
                            t.scale = new.scale;
                            t.rotate = new.rotate;
                        }
                        (None, Some(new)) => same.transform = Some(new),
                        // A slide, zoom or turn that ends by dropping its
                        // transform.
                        (Some(_), None) => same.transform = None,
                        _ => {}
                    }
                    same == *style
                }
            });
        if only_opacity {
            self.note_fading(el);
            if self.data(el).is_some_and(|data| data.effect_root) {
                if let Some(data) = self.data_mut(el) {
                    // Whether it has a transform can change here too (none
                    // to a translation): the count of transformed elements
                    // follows, or a later removal leaves it short and every
                    // other transform paints as none.
                    if moves(&data.style) != moves(style) {
                        frame::count_transformed(moves(style));
                    }
                    let change = data.style.set_as(shared.clone(), class::INHERITED);
                    let _ = change.classes();
                }
                // Its segment stays (the compositor applies the opacity),
                // but the opacity it shows at follows: a later layer choice
                // reads it as what the canvas showed.
                let (mut opacity, mut visible) = (1.0, true);
                for a in self.chain(el) {
                    if let Some(above) = self.data(a) {
                        if !above.effect_root { opacity *= above.style.opacity; }
                        visible &= Graph::visible(above);
                    }
                }
                if let Some(data) = self.data_mut(el) {
                    data.segment.shown_opacity = if visible && Graph::visible(data) { opacity * data.style.opacity } else { 0.0 };
                }
                self.paint_dirty = true;
                return;
            }
        }
        if style.concentric != 0 && !self.concentric.contains(&el) {
            self.concentric.push(el);
        }
        let was_sticky = self.data(el).is_some_and(|data| data.style.sticky.is_some());
        if was_sticky != style.sticky.is_some() {
            if style.sticky.is_some() {
                self.sticky.push(el);
            } else {
                self.sticky.retain(|&s| s != el);
            }
        }
        let Some(data) = self.data_mut(el) else { return };
        if moves(&data.style) != moves(style) {
            frame::count_transformed(moves(style));
        }
        let classes = style_classes(&data.style, &style);
        let z_change = (paint_z(&data.style) != 0) != (paint_z(style) != 0);
        let (old_z, new_z) = (paint_z(&data.style), paint_z(style));
        let order_change = data.style.order != style.order;
        let raised = paint_z(style) != 0;
        let screen_sized = reads_viewport(&style);
        let sets_text = style.text != crate::style::TextStyle::default();
        let mut change = data.style.set_as(shared.clone(), classes);
        if *data.sets_text != sets_text {
            change = change.and(data.sets_text.set(sets_text));
        }
        // Its inherited attributes follow the edit of its inputs (before
        // `note`, which may lower it): kept if its own value is unchanged,
        // else resolved again in its subtree (`style::attribute::edited`).
        // The scene resolves it from its style (`scene::Resolved`).
        self.tree.own_changed(el);
        self.layout_dirty = true;
        if screen_sized && !self.overlays.screen_sized.contains(&el) {
            self.overlays.screen_sized.push(el);
        }
        if old_z != new_z
            && let Some(parent) = self.parent(el)
        {
            self.drop_index(parent);
        }
        if z_change
            && let Some(parent) = self.parent(el)
            && let Some(parent) = self.data_mut(parent)
        {
            if raised {
                parent.z_children = parent.z_children.saturating_add(1);
            } else {
                parent.z_children = z_less(parent.z_children);
            }
        }
        self.note(el, change);
        if order_change && let Some(parent) = self.parent(el) {
            if self.reading(parent).is_none() {
                // Until now the layout order was the source order.
                let children = self.children(parent);
                if let Some(data) = self.data_mut(parent) { data.extra_mut().reading = Some(children); }
            }
            self.apply_order(parent);
        }
    }
}
