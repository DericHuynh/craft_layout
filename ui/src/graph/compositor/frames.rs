//! Each layer's frame: its tiles, damage, occlusion and passes, from the same
//! walks as the canvas's, scoped to the layer (`frame::WalkScope`).
//!
//! Invariants:
//! - A layer's damage is in its own space (the canvas's with the composited
//!   scrolls around it at zero).
//! - Tiles are kept and retiled by `crate::tiles::retile` (verified); a full
//!   frame, or a solid layer, starts its tiles over.

use super::*;

pub(super) fn shifted(r: &IRect, (dx, dy): (i32, i32)) -> IRect {
    crate::space::shifted(&crate::space::bounded(r), dx, dy)
}

impl Graph<'_> {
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
pub(super) fn disjoint(rects: Vec<IRect>) -> Vec<IRect> {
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
