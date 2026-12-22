//! Which layers a frame wants: the choice, made from the element tree alone.
//!
//! Invariants:
//! - A scroll container composites only when its layer's frame equals the
//!   flat frame pixel for pixel (`eligible`, `scroll_layer`): a solid
//!   backdrop behind its children, a scrollport clipped by rectangles alone,
//!   no rotation, group opacity, hidden ancestor or effect root above it,
//!   and no sibling layer it overlaps. Anything else paints flat (`Choice`).
//! - Effect layers are chosen first (`choose_layers`); a scroll container
//!   under an effect root paints flat inside that effect layer.
//! - The choice reads; it changes no state. `update_layers`
//!   (`bookkeeping`) applies it.

use super::*;

/// Whether a scroll container composites (`Graph::eligible`).
pub(super) enum Choice {
    Layer(Layer),
    /// Only these elements, painted over its scrollport, keep it flat.
    Covered(Overlap),
    Flat,
}

/// What the flat frame shows behind a container's children (`Graph::backdrop`).
pub(super) enum Backdrop {
    /// One opaque color, and nothing painted after them reaches into the
    /// scrollport.
    Clean(Rgba),
    /// One opaque color, but these elements painted after them reach into it.
    Covered(Overlap),
    None,
}

#[derive(Default)]
pub(super) struct Overlap {
    elements: Vec<El>,
    groups: Vec<El>,
}

fn extend_unique(elements: &mut Vec<El>, more: Vec<El>) {
    for el in more {
        if !elements.contains(&el) {
            elements.push(el);
        }
    }
}

pub(super) fn roots_of(layers: &[Layer]) -> Vec<El> {
    layers.iter().map(|layer| layer.el).collect()
}

/// What an ancestor does to the place of what lies inside it
/// (`Graph::place_through`).
pub(super) enum Through {
    /// It cannot be composited across.
    Refuse,
    /// Its children's place.
    Pass,
    /// A layer starts at it: this place.
    Into(Place),
}

/// An ancestor a layer can lie under: shown, not rotated, no group opacity.
pub(super) fn flat(data: &Node) -> bool {
    !frame::rotates(data) && data.style.opacity >= 1.0 && Graph::visible(data)
}

impl Graph<'_> {
    /// This frame's scroll layers and effect layers. Effect layers are the
    /// fading elements that can composite, and overlap layers: elements
    /// painted after a top-level scroll container that reach into its
    /// scrollport, which would otherwise keep it flat (phase C). Last
    /// frame's overlap layers are tried first; when containers are still
    /// kept flat only by elements painted over them, those join, and the
    /// choice with more scroll layers wins. An overlap layer stays only
    /// while it meets a scroll layer's scrollport.
    pub(super) fn choose_layers(&self) -> (Vec<Layer>, Vec<Layer>) {
        let prior: Vec<El> = self.compositor.overlaps.clone();
        let mut effects = self.effect_candidates(&prior);
        let (mut scrolls, late) = self.choose_scrolls(&roots_of(&effects));
        if !late.elements.is_empty() {
            let mut wanted = prior;
            extend_unique(&mut wanted, late.elements);
            let more = self.effect_candidates(&wanted);
            let (with, remaining) = self.choose_scrolls(&roots_of(&more));
            if with.len() > scrolls.len() {
                scrolls = with;
                effects = more;
            }
            // An overlapping child can be unable to composite by itself
            // when a sibling paints over its ink. Try their whole group
            // when that subtree paints after the scroll content.
            if !remaining.groups.is_empty() {
                extend_unique(&mut wanted, remaining.groups);
                let grouped = self.effect_candidates(&wanted);
                let (with, _) = self.choose_scrolls(&roots_of(&grouped));
                if with.len() > scrolls.len() {
                    scrolls = with;
                    effects = grouped;
                }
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
    pub(super) fn choose_scrolls(&self, effects: &[El]) -> (Vec<Layer>, Overlap) {
        let mut containers: Vec<(usize, El)> = self.scrolled.iter().map(|&el| (self.depth(el), el)).collect();
        containers.sort_by_key(|&(depth, _)| depth);
        let mut scrolls: Vec<Layer> = Vec::new();
        let mut late = Overlap::default();
        for (_, el) in containers {
            match self.eligible(el, &scrolls, effects) {
                Choice::Layer(layer) => scrolls.push(layer),
                Choice::Covered(over) => {
                    extend_unique(&mut late.elements, over.elements);
                    extend_unique(&mut late.groups, over.groups);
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
    pub(super) fn set_effect_root(&mut self, el: El, on: bool) {
        if let Some(data) = self.data_mut(el)
            && data.effect_root != on
        {
            data.effect_root = on;
            self.invalidate_with(el, dirty::OWN | dirty::SUBTREE);
        }
    }

    pub(super) fn depth(&self, el: El) -> usize {
        let mut depth = 0;
        let mut at = self.parent(el);
        while let Some(p) = at {
            depth += 1;
            at = self.parent(p);
        }
        depth
    }

    /// The ancestors of `el`, outermost first.
    pub(in crate::graph) fn chain(&self, el: El) -> Vec<El> {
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
    pub(super) fn effect_candidates(&self, overlaps: &[El]) -> Vec<Layer> {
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
    pub(super) fn motion_of(&self, el: El, data: &Node, shift: (i32, i32)) -> Option<((i32, i32), Option<LayerTransform>)> {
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
    pub(super) fn eligible(&self, el: El, chosen: &[Layer], effects: &[El]) -> Choice {
        match self.scroll_layer(el, chosen, effects) {
            Ok(layer) => Choice::Layer(layer),
            Err(over) => over.map_or(Choice::Flat, Choice::Covered),
        }
    }

    /// `eligible`, with `Err(Some(overlap))` when only those elements,
    /// painted after its children and reaching into its scrollport, keep a
    /// top-level container flat.
    pub(super) fn scroll_layer(&self, el: El, chosen: &[Layer], effects: &[El]) -> Result<Layer, Option<Overlap>> {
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
        // Keep tiles in the scroll container's own coordinates. The
        // children's shift includes the container's corner and its scroll.
        // Moving either changes where cached pixels land, not their keys.
        let (offset, clip) = match parent {
            Some(i) => {
                let p = &chosen[i];
                let offset = (p.offset.0.checked_add(kids.shift.0).ok_or(None)?, p.offset.1.checked_add(kids.shift.1).ok_or(None)?);
                (offset, damage::intersection(&shifted(&kids.clip, p.offset), &p.clip))
            }
            None => (kids.shift, kids.clip),
        };
        // A sibling layer it overlaps would have to composite in paint
        // order; keep it flat instead.
        if chosen.iter().any(|other| other.parent() == parent && damage::intersects(&other.clip, &clip)) {
            return Err(None);
        }
        // Keep the layout origin for computing descendant offsets.
        // The entire translation is applied at composite time above.
        let mut base = Graph::layer_place(&kids);
        base.shift = (0, 0);
        let kind = LayerKind::Scroll(ScrollLayer { backdrop, parent, axes: (scroll.x, scroll.y) });
        Ok(Layer::new(el, offset, clip, 1.0, base, kind))
    }

    /// `el`'s color and device rectangle, if it paints one solid square box
    /// with whole-pixel edges and nothing else, and has no children.
    pub(super) fn solid_of(&self, el: El, place: &Place) -> Option<(Rgba, IRect)> {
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
    pub(super) fn backdrop(&self, el: El, parent: Option<usize>, chosen: &[Layer], effects: &[El], port: &IRect, start: Rgba) -> Backdrop {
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
                (true, elements, groups) if !elements.is_empty() => Backdrop::Covered(Overlap { elements: elements.to_vec(), groups: groups.to_vec() }),
                _ => Backdrop::None,
            };
        }
        let channel = |shift: u32| ((color >> shift) & 0xff) as f32 / 255.0;
        Backdrop::Clean(Rgba { r: channel(24), g: channel(16), b: channel(8), a: 1.0 })
    }
}
