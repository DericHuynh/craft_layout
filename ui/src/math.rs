//! Float functions that `core` lacks, from `libm`, so `no_std` builds need
//! no platform math library.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
#[inline(always)]
pub(crate) fn sin(x: f32) -> f32 {
    libm::sinf(x)
}

#[inline(always)]
pub(crate) fn cos(x: f32) -> f32 {
    libm::cosf(x)
}

#[inline(always)]
#[allow(dead_code)]
pub(crate) fn floor(x: f32) -> f32 {
    libm::floorf(x)
}

/// `x` modulo `m`, never negative (an angle wrapped into `0..m`):
/// `f32::rem_euclid` is `std`'s.
#[inline(always)]
pub(crate) fn rem_euclid(x: f32, m: f32) -> f32 {
    let r = x % m;
    if r < 0.0 { r + m } else { r }
}

#[inline(always)]
pub(crate) fn ceil(x: f32) -> f32 {
    libm::ceilf(x)
}

#[inline(always)]
pub(crate) fn round(x: f32) -> f32 {
    libm::roundf(x)
}

#[inline(always)]
#[allow(dead_code)] // For the slider and color components.
pub(crate) fn sqrt(x: f32) -> f32 {
    libm::sqrtf(x)
}

#[inline(always)]
#[allow(dead_code)] // For the slider and color components.
pub(crate) fn atan2(y: f32, x: f32) -> f32 {
    libm::atan2f(y, x)
}


#[inline(always)]
pub(crate) fn cos64(x: f64) -> f64 {
    libm::cos(x)
}

/// A UI length (pixels, as the style and paint code keep them) as a layout
/// length, at the nearest unit; NaN is zero.
#[inline(always)]
pub(crate) fn lu(px: f32) -> craft_flat::declare::Lu {
    craft_flat::declare::Lu::from_px(px as f64)
}

/// A UI length as craft_flat's units (a [`craft_flat::Len`]), at the
/// nearest unit; NaN is zero.
#[inline(always)]
pub(crate) fn len(px: f32) -> craft_flat::Len {
    lu(px).units()
}

/// A layout length in UI pixels.
#[inline(always)]
pub(crate) fn px(length: craft_flat::declare::Lu) -> f32 {
    length.to_px() as f32
}

/// A UI factor (a fraction, ratio, weight, scale or angle) as a layout
/// factor, at the nearest unit; NaN is zero.
#[inline(always)]
pub(crate) fn factor(value: f32) -> craft_flat::declare::Factor {
    craft_flat::declare::Factor::from_f64(value as f64)
}

/// A ratio in craft_flat's units (of 65536, a [`craft_flat::Len`]) as a
/// UI number.
#[inline(always)]
pub(crate) fn ratio(units: craft_flat::Len) -> f32 {
    craft_flat::declare::Factor::from_units(units).to_f64() as f32
}

