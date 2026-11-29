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
pub(crate) fn fract64(x: f64) -> f64 {
    x - libm::floor(x)
}

#[inline(always)]
pub(crate) fn cos64(x: f64) -> f64 {
    libm::cos(x)
}
