//! Each layer's frame: its tiles, damage, occlusion and passes, from the same
//! walks as the canvas's, scoped to the layer (`frame::WalkScope`).
//!
//! Invariants:
//! - A layer's damage is in its own space, before the composite offset.
//! - Tiles are kept and retiled by `crate::tiles::retile` (verified); a full
//!   frame, or a solid layer, starts its tiles over.

use super::*;

pub(super) fn shifted(r: &IRect, (dx, dy): (i32, i32)) -> IRect {
    crate::space::shifted(&crate::space::bounded(r), dx, dy)
}

/// Remove shared edges without adding a pixel. Join rows first so a grid
/// of fresh tiles becomes one pass. Canvas draws that pass once,
/// while the GPU encodes the whole pass separately for each tile it meets.
/// In the latter case join only within one tile along the growing axis.
fn join_adjacent(rects: &mut Vec<IRect>, per_tile: bool) {
    if rects.len() < 2 { return; }
    let fits = |lo: i32, hi: i32| !per_tile || lo.div_euclid(crate::tiles::TILE) == (hi - 1).div_euclid(crate::tiles::TILE);
    rects.sort_unstable_by_key(|r| (r.y0, r.y1, r.x0));
    rects.dedup_by(|next, prev| {
        if prev.y0 == next.y0 && prev.y1 == next.y1 && prev.x1 == next.x0 && fits(prev.x0, next.x1) {
            prev.x1 = next.x1;
            true
        } else {
            false
        }
    });
    rects.sort_unstable_by_key(|r| (r.x0, r.x1, r.y0));
    rects.dedup_by(|next, prev| {
        if prev.x0 == next.x0 && prev.x1 == next.x1 && prev.y1 == next.y0 && fits(prev.y0, next.y1) {
            prev.y1 = next.y1;
            true
        } else {
            false
        }
    });
}

impl Graph<'_> {
    /// After the layers' damage is in: their tiles (new ones in view are
    /// damaged whole, ones far out of view are dropped), their passes, and
    /// where the canvas must be composited again (`root_damage`, the
    /// canvas's own repaint, included).
    pub(crate) fn layer_frames(&mut self, root_damage: &[IRect], full: bool) -> (Vec<LayerFrame>, Vec<IRect>) {
        let canvas = self.viewport_px();
        let clips_cut = self.clips_cut;
        let mut composite = core::mem::take(&mut self.compositor.damage);
        if full {
            composite = vec![canvas];
        }
        for r in root_damage {
            damage::add_damage::<crate::memory::Heap>(&mut composite, *r);
        }
        let mut out: Vec<LayerFrame> = Vec::new();
        for i in 0..self.compositor.layers.len() {
            let before = self.compositor.shown.get(&self.compositor.layers[i].id).copied();
            let layer = &mut self.compositor.layers[i];
            let (offset, clip, bounds, transform) = (layer.offset, layer.clip, layer.bounds(), layer.transform);
            let shown = damage::intersection(&damage::intersection(&clip, &canvas), &layer.to_canvas(&bounds));
            let view = damage::intersection(&layer.from_canvas(&shown), &bounds);
            // A changing scrollport width can reflow all its rows. Avoid
            // rasterizing speculative rows on every resize. Evict them
            // too so the next scroll cannot reveal stale prefetched ink.
            // A rasterizer that changes antialiasing at a cut needs the
            // same backing edges as a full paint, even outside the view.
            let resizing = !clips_cut && layer.is_scroll() && !layer.damage.is_empty() && before.is_some_and(|b|
                b.clip.x1 - b.clip.x0 != clip.x1 - clip.x0 || b.clip.y1 - b.clip.y0 != clip.y1 - clip.y0);
            let (ax, ay) = if resizing { (0, 0) } else { layer.ahead(&view) };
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
            let mut damage_rects = core::mem::take(&mut layer.damage);
            // For a renderer whose clips cut shapes inexactly: grown, like
            // the canvas's, until no rectangle cuts a shape's antialiased
            // edge, within the tiles it holds. A new tile's damage is the
            // tile, whose edges cut whatever crosses them.
            let held = layer.tiles.iter().fold(IRect::default(), |acc, &t| damage::union(&acc, &tile_rect(t)));
            // Retiling drops a rectangle only if it misses every tile. A
            // long list can damage many rows beyond the last held tile,
            // where culled rows have no paint to replay. Only emit the
            // part we store. A newly acquired tile is damaged in full.
            damage_rects.retain_mut(|rect| {
                *rect = damage::intersection(rect, &held);
                !damage::is_empty(rect)
            });
            let (id, clear, alpha) = (layer.id, layer.clear(), layer.alpha);
            join_adjacent(&mut damage_rects, !self.clips_cut);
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
            let moved = full || fresh || before.is_none_or(|b| b.offset != offset || b.alpha != alpha
                || b.transform != transform || b.solid != solid || (!layer.is_scroll() && b.clip != clip));
            if moved {
                for r in [shown, before.map_or(IRect::default(), |b| b.at)] {
                    if !damage::is_empty(&r) {
                        damage::add_damage::<crate::memory::Heap>(&mut composite, r);
                    }
                }
            } else {
                // The overlap of a stationary scrollport's old and new
                // clips already shows the same tiles. Only exposure and
                // actual edits inside the new clip need compositing.
                if let Some(b) = before && layer.is_scroll() && b.at != shown {
                    for r in damage::partition::clip_changes::<crate::memory::Heap>(b.at, shown) {
                        damage::add_damage::<crate::memory::Heap>(&mut composite, r);
                    }
                }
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
            self.compositor.shown.insert(id, Shown { offset, clip, alpha, transform, solid, at: shown });
            let scope = self.scope_of(Some(i));
            let passes = self.emit_in(&damage_rects, &scope, frame::UNCLIPPED);
            out.push(LayerFrame { id, clear, evict, tiles, damage: damage_rects, passes, offset, clip, composite: how });
        }
        let mut composite: Vec<IRect> = composite.into_iter().map(|r| damage::intersection(&r, &canvas)).filter(|r| !damage::is_empty(r)).collect();
        // The final composite targets a single canvas on both renderers.
        join_adjacent(&mut composite, false);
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
        let composite = damage::partition::disjoint::<crate::memory::Heap>(&composite);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiles::TILE;

    #[test]
    fn fresh_tiles_join_only_for_a_single_raster_target() {
        let mut tiles = vec![tile_rect((1, 1)), tile_rect((0, 0)), tile_rect((0, 1)), tile_rect((1, 0))];
        join_adjacent(&mut tiles, true);
        assert_eq!(tiles.len(), 4);
        join_adjacent(&mut tiles, false);
        assert_eq!(tiles, [IRect { x0: 0, y0: 0, x1: 2 * TILE, y1: 2 * TILE }]);
    }

    #[test]
    fn tile_local_joins_preserve_gaps_and_partial_edges() {
        let square = |x, y| IRect { x0: x, y0: y, x1: x + 10, y1: y + 10 };
        let mut rects = vec![square(20, 0), square(0, 10), square(10, 0), square(0, 0), square(40, 0)];
        join_adjacent(&mut rects, true);
        assert_eq!(rects.len(), 3);
        assert!(rects.contains(&IRect { x0: 0, y0: 0, x1: 30, y1: 10 }));
        assert!(rects.contains(&square(0, 10)));
        assert!(rects.contains(&square(40, 0)));
    }
}
