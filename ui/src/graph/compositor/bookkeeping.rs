//! The compositor's state between frames: applying a frame's choice
//! (`update_layers`), sleeping layers, fading elements and the scopes the
//! frame's walks run in.
//!
//! Invariants:
//! - Which layers carry over, wake, enter or go is decided by
//!   `crate::layer_change::between` (verified) from the last frame's layers and
//!   this frame's choice alone (`Layer::key`); a layer that carries over or
//!   wakes keeps its tiles.
//! - At most `SLEEPERS` scroll layers sleep; damage to a sleeping layer is
//!   kept (`add_dormant_damage`) so it wakes correct.
//! - An effect layer lingers `LINGER` frames after its opacity last changed,
//!   then paints flat again.

use super::*;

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
    pub(super) fn layer_place(place: &Place) -> Place {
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
    pub(super) fn place_through(&self, el: El, start: Place, mut step: impl FnMut(El, &Node) -> Through) -> Option<Place> {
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
            // A translated ancestor changes where an overlay lands, not
            // its content. Keep the previous raster origin (including any
            // queued damage), and only move the composite. The current
            // layout origin still resolves each descendant's local offset.
            for layer in &mut chosen {
                if !matches!(layer.kind, LayerKind::Effect(EffectLayer { overlap: true, .. }))
                    || layer.settled() || !frame::framed() { continue; }
                let Some(prev) = self.compositor.effect_of(layer.el).map(|i| &self.compositor.layers[i]) else { continue };
                if prev.settled() || !matches!(prev.kind, LayerKind::Effect(EffectLayer { overlap: true, .. })) { continue; }
                let (x, y) = layer.place.shift;
                let (px, py) = prev.place.shift;
                if (x, y) == (px, py) { continue; }
                let (Some(dx), Some(dy)) = (x.checked_sub(px), y.checked_sub(py)) else { continue };
                let Some(data) = self.data(layer.el) else { continue };
                layer.place.shift = (px, py);
                layer.offset = (dx, dy);
                if let LayerKind::Effect(effect) = &mut layer.kind {
                    effect.bounds = layer.place.device(data.ink_in());
                }
            }
        }
        self.compositor.overlaps = chosen.iter().filter(|layer| matches!(layer.kind, LayerKind::Effect(EffectLayer { overlap: true, .. }))).map(|layer| layer.el).collect();
        let keys = |layers: &[Layer]| -> Vec<Key> { layers.iter().map(Layer::key).collect() };
        // The ids of the layers the frame's candidates name by index.
        let ids: Vec<u32> = self.compositor.layers.iter().map(|layer| layer.id).collect();
        let (sources, gone) = between(&keys(&self.compositor.layers), &keys(&self.compositor.dormant), &keys(&chosen));
        // Each layer keeps its id, and its tiles and damage while its space
        // is the same; a dormant scroll layer coming back keeps the tiles
        // it slept with and the damage it gathered meanwhile.
        let compositor = &mut self.compositor;
        let mut entered = Vec::new();
        let mut woken = Vec::new();
        for (i, (layer, source)) in chosen.iter_mut().zip(&sources).enumerate() {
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
        let gone: Vec<Layer> = gone.iter().map(|&i| compositor.layers[i].clone()).collect();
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
        // A newly active scroll layer draws ahead of the visible canvas.
        // Its newly acquired tiles can include previously culled glyphs.
        // Their distances were measured in the old canvas space.
        if entered.iter().any(|&i| chosen[i].is_scroll()) {
            self.stale.invalidate_distances();
        }
        self.compositor.layers = chosen;
        // A scrollport may grow past its opaque backdrop and demote in
        // the same solve. Its previous footprint restores only the old
        // area. Paint the newly flat children through their current clip
        // too, even if none of their own segments changed.
        for layer in gone.iter().filter(|layer| layer.is_scroll()) {
            let el = layer.el;
            let Some(data) = self.data(el).filter(|data| Graph::visible(data) && data.scroll().is_some()) else { continue };
            let (_, parent, owner) = self.context_at(el);
            let clip = frame::child_place(&self.tree, el, data, &parent, self.scale).clip;
            if !damage::is_empty(&clip) {
                self.add_layer_damage(owner, clip);
                if self.flash_active() { self.flash_paint.push((el, clip)); }
            }
        }
        // Chosen again after the recompute (`backdrops_changed`): its
        // candidates follow their layer to its new index, or its tiles to
        // sleep. A layer that went damages where it showed instead.
        for mut candidate in core::mem::take(&mut self.candidates) {
            let Some(id) = candidate.layer.and_then(|i| ids.get(i as usize).copied()) else {
                self.candidates.push(candidate);
                continue;
            };
            if let Some(i) = self.compositor.layers.iter().position(|layer| layer.id == id) {
                candidate.layer = Some(i as u16);
                self.candidates.push(candidate);
            } else if let Some(d) = self.compositor.dormant.iter().position(|layer| layer.id == id) {
                self.add_dormant_damage(d, candidate.rect);
            }
        }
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
    pub(super) fn in_open_overlay(&self, el: El) -> bool {
        if self.focus.modals.is_empty() {
            return false;
        }
        let roots: Vec<El> = self.focus.modals.iter().map(|m| m.0).collect();
        roots.contains(&el) || self.chain(el).iter().any(|a| roots.contains(a))
    }

    /// For a settled effect layer: its root's opaque interiors (layer space)
    /// and the rest of `rects`, cut into disjoint pieces.
    pub(super) fn interior_and_rim(&self, i: usize, rects: &[IRect]) -> (Vec<IRect>, Vec<IRect>) {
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
            let mut bounds = layer.place.device(data.ink_in());
            let solid = if overlap { None } else { self.solid_of(el, &layer.place) };
            let layer = &mut self.compositor.layers[i];
            // The tile allocator starts at zero. New ink on the negative
            // side of the old anchor may now be visible. Return to canvas
            // coordinates and let retile paint every required tile afresh.
            if overlap && ((layer.offset.0 > 0 && bounds.x0 < 0) || (layer.offset.1 > 0 && bounds.y0 < 0)) {
                bounds = layer.to_canvas(&bounds);
                layer.place.shift = (layer.place.shift.0 + layer.offset.0, layer.place.shift.1 + layer.offset.1);
                layer.offset = (0, 0);
                layer.tiles.clear();
                layer.damage.clear();
            }
            layer.kind = LayerKind::Effect(EffectLayer { bounds, solid, overlap });
        }
    }

    /// Whether choosing the layers now, from this frame's segments, gives
    /// other scroll containers, other backdrops or other effect layers
    /// than the current choice: an element that mounted over an effect
    /// layer this frame (a popover opened in a sheet) had no ink when the
    /// layers were chosen, and compositing the layer over it would hide it.
    pub(crate) fn backdrops_changed(&self) -> bool {
        let (scrolls, effects) = self.choose_layers();
        let current = self.compositor.layers.iter().filter(|layer| layer.is_scroll());
        !scrolls.iter().map(|l| (l.el, l.clear())).eq(current.map(|l| (l.el, l.clear())))
            || !effects.iter().map(|l| l.el).eq(self.compositor.layers.iter().filter(|layer| !layer.is_scroll()).map(|l| l.el))
    }
}
