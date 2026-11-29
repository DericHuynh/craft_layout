//! Bulk kernels for glyph placement: they append to the scene's glyph
//! planes. Plain iterator code: LLVM vectorizes it with WebAssembly SIMD
//! (`-C target-feature=+simd128`, see `wasm-demo/.cargo/config.toml`). It
//! measured the same as hand-written `v128` kernels with raw loads and
//! stores (`wasm-bench`, November 2026), so no `unsafe` is needed.

#[allow(unused_imports)]
use crate::alloc_prelude::*;

// The kernels are plain iterator code: `Vec::extend` from a slice iterator
// knows its length, so it reserves once and LLVM vectorizes the loop with
// simd128 where the build enables it.

/// Append `src[i] + add` for each element.
#[inline]
pub(crate) fn extend_offset(dst: &mut Vec<f32>, src: &[f32], add: f32) {
    dst.extend(src.iter().map(|&value| value + add));
}

/// Append `add + a[i] + b[i] * scale` for each element of `a` and `b`
/// (the same length).
#[inline]
pub(crate) fn extend_mul_add(dst: &mut Vec<f32>, a: &[f32], b: &[f32], scale: f32, add: f32) {
    debug_assert_eq!(a.len(), b.len());
    dst.extend(a.iter().zip(b).map(|(&x, &offset)| add + x + offset * scale));
}

/// Append `add + src[i] * scale` for each element.
#[inline]
pub(crate) fn extend_scale_add(dst: &mut Vec<f32>, src: &[f32], scale: f32, add: f32) {
    dst.extend(src.iter().map(|&value| add + value * scale));
}

/// Append `count` copies of `value`.
#[inline]
pub(crate) fn extend_fill(dst: &mut Vec<f32>, value: f32, count: usize) {
    dst.extend(core::iter::repeat_n(value, count));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernels_match_their_definitions_at_every_length() {
        for n in 0..19 {
            let a: Vec<f32> = (0..n).map(|i| i as f32 * 1.25 - 3.0).collect();
            let b: Vec<f32> = (0..n).map(|i| (i % 5) as f32 * -0.5).collect();
            let mut out = vec![9.0];
            extend_offset(&mut out, &a, 2.5);
            assert_eq!(out[1..], a.iter().map(|x| x + 2.5).collect::<Vec<_>>()[..]);
            let mut out = vec![9.0];
            extend_mul_add(&mut out, &a, &b, 16.0, 7.0);
            assert_eq!(out[1..], a.iter().zip(&b).map(|(x, y)| 7.0 + x + y * 16.0).collect::<Vec<_>>()[..]);
            let mut out = vec![9.0];
            extend_scale_add(&mut out, &b, -16.0, 7.0);
            assert_eq!(out[1..], b.iter().map(|y| 7.0 + y * -16.0).collect::<Vec<_>>()[..]);
            let mut out = vec![9.0];
            extend_fill(&mut out, 4.5, n);
            assert_eq!(out.len(), n + 1);
            assert!(out[1..].iter().all(|&v| v == 4.5));
        }
    }
}
