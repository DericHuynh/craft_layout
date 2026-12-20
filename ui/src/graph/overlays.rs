//! Overlays: anchoring to a trigger or a point, and what dismisses them.

#[allow(unused_imports)]
use super::*;

impl Graph<'_> {
    pub(crate) fn set_anchor(&mut self, el: El, anchor: Option<AnchorSpec>) {
        if let Some(data) = self.data_mut(el) {
            if let Some(extra) = data.extra_for(anchor.is_some()) {
                extra.anchor = anchor;
                if anchor.is_none() {
                    extra.anchor_position = None;
                }
            }
            if anchor.is_some() && !self.overlays.anchored.contains(&el) {
                self.overlays.anchored.push(el);
            }
            self.layout_dirty = true;
        }
    }

    pub(super) fn place_anchored(&mut self) {
        let anchored: Vec<(El, AnchorSpec)> = self.overlays.anchored.iter().filter_map(|&el| self.data(el).and_then(|data| data.anchor()).map(|anchor| (el, anchor))).collect();
        for (el, spec) in anchored {
            let Some(own) = self.layout_rect(el) else { continue };
            let target = match (spec.point, spec.to) {
                (Some((x, y)), _) => Bounds::new(x, y, 0.0, 0.0),
                (None, Some(to)) => match self.bounds(to) {
                    Some(bounds) => bounds,
                    None => continue,
                },
                (None, None) => Bounds::new(0.0, 0.0, self.viewport.x, self.viewport.y),
            };
            let (w, h) = (own.width, own.height);
            let (vw, vh) = (self.viewport.x, self.viewport.y);
            let gap = spec.gap;
            let below = target.bottom() + gap;
            let above = target.y - gap - h;
            let (mut x, mut y) = match spec.placement {
                Placement::Bottom => (target.x + (target.width - w) / 2.0, below),
                Placement::BottomStart => (target.x, below),
                Placement::BottomEnd => (target.right() - w, below),
                Placement::Top => (target.x + (target.width - w) / 2.0, above),
                Placement::TopStart => (target.x, above),
                Placement::TopEnd => (target.right() - w, above),
                Placement::Left => (target.x - gap - w, target.y + (target.height - h) / 2.0),
                Placement::LeftStart => (target.x - gap - w, target.y),
                Placement::Right => (target.right() + gap, target.y + (target.height - h) / 2.0),
                Placement::RightStart => (target.right() + gap, target.y),
                Placement::Center => ((vw - w) / 2.0, (vh - h) / 2.0),
                Placement::OutlineTopLeft | Placement::OutlineTopRight | Placement::OutlineBottomRight | Placement::OutlineBottomLeft => {
                    let (dx, dy) = match spec.placement {
                        Placement::OutlineTopLeft => (-1.0, -1.0),
                        Placement::OutlineTopRight => (1.0, -1.0),
                        Placement::OutlineBottomRight => (1.0, 1.0),
                        _ => (-1.0, 1.0),
                    };
                    // On the trigger's outline in its own frame (its radii
                    // as drawn), mapped to the window through its
                    // transforms and the rotations around it: a rotated
                    // trigger's corner, not its bounding box's.
                    let local = spec.to.and_then(|to| Some((self.data(to)?, self.layout_rect(to)?, self.window_map(to)?)));
                    let (px, py, nx, ny) = match local {
                        Some((data, rect, map)) => {
                            let shape = crate::shape::Shape::new([0.0, 0.0, rect.width, rect.height], frame::sided(data).radius).with_corners(data.style.corners);
                            let (lx, ly) = shape.boundary(dx, dy);
                            let (px, py) = map.apply(lx, ly);
                            // The outward direction, through the map's linear part.
                            let (nx, ny) = (map.a * dx + map.c * dy, map.b * dx + map.d * dy);
                            let length = libm::sqrtf(nx * nx + ny * ny);
                            if length > 0.0 { (px, py, nx / length, ny / length) } else { (px, py, 0.0, 0.0) }
                        }
                        None => (target.x + target.width * (dx + 1.0) / 2.0, target.y + target.height * (dy + 1.0) / 2.0, dx * core::f32::consts::FRAC_1_SQRT_2, dy * core::f32::consts::FRAC_1_SQRT_2),
                    };
                    (px + nx * gap - w / 2.0, py + ny * gap - h / 2.0)
                }
            };
            // Flip to the other side when there is no room, then clamp.
            let vertical = matches!(spec.placement, Placement::Bottom | Placement::BottomStart | Placement::BottomEnd | Placement::Top | Placement::TopStart | Placement::TopEnd);
            if vertical && y + h > vh && above >= 0.0 && y == below {
                y = above;
            } else if vertical && y < 0.0 && below + h <= vh {
                y = below;
            }
            // The same sideways: a submenu at the window's right edge opens
            // to its parent's left instead of covering it.
            let (right, left) = (target.right() + gap, target.x - gap - w);
            let sideways = matches!(spec.placement, Placement::Right | Placement::RightStart | Placement::Left | Placement::LeftStart);
            if sideways && x == right && x + w > vw && left >= 0.0 {
                x = left;
            } else if sideways && x == left && x < 0.0 && right + w <= vw {
                x = right;
            }
            x = x.clamp(0.0, (vw - w).max(0.0));
            y = y.clamp(0.0, (vh - h).max(0.0));
            let position = Some((crate::math::round(x), crate::math::round(y)));
            if self.data(el).is_some_and(|data| data.anchor_position() != position) {
                if let Some(data) = self.data_mut(el)
                    && let Some(extra) = data.extra_for(position.is_some())
                {
                    extra.anchor_position = position;
                }
                self.refresh_params(el);
            }
        }
    }

    /// The dismissable layers that show, oldest first.
    pub(crate) fn dismissable(&self) -> Vec<(El, Held<crate::events::DismissHandler>)> {
        self.overlays.dismissable
            .iter()
            .filter(|&&el| self.layout_rect(el).is_some())
            // A leaving overlay is no longer dismissed: it is going.
            .filter(|&&el| !self.path(el).iter().any(|&at| self.data(at).is_some_and(|data| data.inert)))
            .filter_map(|&el| self.data(el).and_then(|data| data.dismiss()).map(|dismiss| (el, dismiss)))
            .collect()
    }
}
