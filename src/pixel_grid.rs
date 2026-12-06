//! Snapping layout edges to the device pixel grid, in integers.
//!
//! An edge `e` (in units) at `scale` device pixels per pixel lands on device
//! pixel `round(e · scale)` (ties away from zero), and snaps back to that
//! pixel's position in units, rounded half to even. Both steps are exact in
//! `i128`.

use crate::units::{Factor, Lu};

/// The scale prepared once for a placement pass.
pub(crate) struct Snapper {
    scale: Factor,
}

impl Snapper {
    pub(crate) fn new(scale: Factor) -> Self {
        Self { scale }
    }

    /// The device pixel `edge` lands on.
    #[inline]
    pub(crate) fn device(&self, edge: Lu) -> Option<i128> {
        if !edge.is_finite() || self.scale.units() <= 0 { return None; }
        // e · s / (units per pixel · units per one), ties away from zero.
        let product = edge.units() as i128 * self.scale.units() as i128;
        let denominator = Lu::PER_PX as i128 * Factor::PER_ONE as i128;
        let (magnitude, negative) = (product.unsigned_abs(), product < 0);
        let pixel = ((magnitude + denominator as u128 / 2) / denominator as u128) as i128;
        Some(if negative { -pixel } else { pixel })
    }

    #[inline]
    pub(crate) fn snap_edge(&self, edge: Lu) -> Lu {
        let Some(pixel) = self.device(edge) else { return edge };
        // pixel · units per pixel · units per one / s, rounded half to even.
        let numerator = pixel * Lu::PER_PX as i128 * Factor::PER_ONE as i128;
        let s = self.scale.units() as i128;
        let (q, r) = (numerator.div_euclid(s), numerator.rem_euclid(s));
        let q = if 2 * r > s || (2 * r == s && q % 2 != 0) { q + 1 } else { q };
        Lu::from_units(q.clamp(-(i64::MAX as i128 - 1), i64::MAX as i128 - 1) as i64)
    }

    #[inline]
    pub(crate) fn snap(&self, edges: [Lu; 4]) -> [Lu; 4] {
        edges.map(|edge| self.snap_edge(edge))
    }

    #[inline]
    pub(crate) fn prefers_batch(&self) -> bool {
        false
    }

    #[inline]
    pub(crate) fn snap_many(&self, rects: &mut [[Lu; 4]]) {
        for rect in rects.iter_mut() { *rect = self.snap(*rect); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_snap_to_device_pixels() {
        let tenth = Snapper::new(Factor::whole(10));
        // 0.3 px at scale 10 is device pixel 3, exactly 0.3 px within a unit.
        let snapped = tenth.snap_edge(Lu::from_px(0.3));
        assert_eq!(tenth.device(snapped), Some(3));
        assert!((snapped.to_px() - 0.3).abs() < 1.0 / Lu::PER_PX as f64);
        // Ties go away from zero: 0.25 px at scale 2 is device pixel 0.5 → 1.
        let double = Snapper::new(Factor::whole(2));
        assert_eq!(double.snap_edge(Lu::from_px(0.25)), Lu::HALF);
        assert_eq!(double.snap_edge(Lu::from_px(-0.25)), Lu::from_px(-0.5));
        // Snapping is idempotent.
        let odd = Snapper::new(Factor::from_f64(1.25));
        let once = odd.snap_edge(Lu::from_px(7.3));
        assert_eq!(odd.snap_edge(once), once);
        assert_eq!(odd.snap_edge(Lu::INFINITY), Lu::INFINITY);
    }
}
