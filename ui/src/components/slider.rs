//! A slider's arithmetic: the value under the pointer and snapping to the
//! step grid, for the single-thumb and range controls.

use crate::events::Key;
use crate::keymap::KitAction;

/// `value` within `[min, max]`, on the step grid from `min`.
pub(crate) fn snap(value: f32, min: f32, max: f32, step: f32) -> f32 {
    let (low, high) = if min <= max { (min, max) } else { (max, min) };
    if value.is_nan() {
        return low;
    }
    let value = value.clamp(low, high);
    if step > 0.0 {
        let steps = crate::math::round((value - low) / step);
        (low + steps * step).clamp(low, high)
    } else {
        value
    }
}

/// The value at a fraction `t` (0 at the left end) of the track.
pub(crate) fn value_at(t: f32, min: f32, max: f32, step: f32) -> f32 {
    let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
    snap(min + (max - min) * t, min, max, step)
}

pub(crate) fn page_step(span: f32, step: f32) -> f32 {
    if step > 0.0 { (crate::math::round(span / 10.0 / step) * step).max(step) } else { 0.0 }
}

/// Computes the proposed value. The caller snaps it and applies its bounds.
pub(crate) fn key_value(key: Key, action: Option<KitAction>, current: f32, bounds: (f32, f32), step: f32, page: f32) -> Option<f32> {
    Some(match key {
        Key::PageUp => current + page,
        Key::PageDown => current - page,
        _ => match action? {
            KitAction::Left | KitAction::Down => current - step,
            KitAction::Right | KitAction::Up => current + step,
            KitAction::First => bounds.0,
            KitAction::Last => bounds.1,
            _ => return None,
        },
    })
}

/// As many decimals as `step` has, up to three: a step of 0.25 shows two.
pub(crate) fn decimals(step: f32) -> usize {
    (0..3).find(|&digits| {
        let scaled = step * libm::powf(10.0, digits as f32);
        (scaled - libm::roundf(scaled)).abs() < 1e-4
    }).unwrap_or(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_snap_to_the_step_grid_within_range() {
        assert_eq!(snap(47.0, 0.0, 100.0, 5.0), 45.0);
        assert_eq!(snap(48.0, 0.0, 100.0, 5.0), 50.0);
        assert_eq!(snap(-3.0, 0.0, 100.0, 5.0), 0.0);
        assert_eq!(snap(130.0, 0.0, 100.0, 5.0), 100.0);
        assert_eq!(snap(f32::NAN, 10.0, 20.0, 1.0), 10.0);
        assert_eq!(value_at(0.5, 0.0, 10.0, 1.0), 5.0);
        assert_eq!(value_at(2.0, 0.0, 10.0, 1.0), 10.0);
        assert_eq!(value_at(f32::NAN, 0.0, 10.0, 1.0), 0.0);
    }
}
