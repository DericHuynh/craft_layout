//! A slider's arithmetic: the value under the pointer and snapping to the
//! step grid, for `rx::components::Slider`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;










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
