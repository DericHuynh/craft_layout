//! The typed unaligned reads used by the native text classifiers.
//!
//! The vectors are built from the arrays' little-endian 64-bit words with
//! safe intrinsics; LLVM folds them back into one unaligned load each
//! (`proofs/text_intrinsics.py` checks the lowering).

use core::arch::x86_64::{__m128i, __m256i, _mm_set_epi64x, _mm256_set_epi64x, _pext_u32};

/// The low and high 64-bit words of 16 little-endian bytes.
#[inline(always)]
fn words(bytes: [u8; 16]) -> (i64, i64) {
    let value = u128::from_le_bytes(bytes);
    (value as i64, (value >> 64) as i64)
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn load_sse2(bytes: &[u8; 16]) -> __m128i {
    let (low, high) = words(*bytes);
    _mm_set_epi64x(high, low)
}

/// The 32 bytes as one vector. Calling it needs AVX on the executing CPU
/// and operating system (it is a `target_feature` function).
#[inline]
#[target_feature(enable = "avx")]
pub(crate) fn load_avx(bytes: &[u8; 32]) -> __m256i {
    let [b0, b1, b2, b3, b4, b5, b6, b7, b8, b9, b10, b11, b12, b13, b14, b15,
         b16, b17, b18, b19, b20, b21, b22, b23, b24, b25, b26, b27, b28, b29, b30, b31] = *bytes;
    _mm256_set_epi64x(
        i64::from_le_bytes([b24, b25, b26, b27, b28, b29, b30, b31]),
        i64::from_le_bytes([b16, b17, b18, b19, b20, b21, b22, b23]),
        i64::from_le_bytes([b8, b9, b10, b11, b12, b13, b14, b15]),
        i64::from_le_bytes([b0, b1, b2, b3, b4, b5, b6, b7]),
    )
}

/// Pack the marked bits into the low lanes selected by `positions`.
#[inline]
#[target_feature(enable = "bmi2")]
pub(crate) fn pack_lanes(mask: u32, positions: u32) -> u32 {
    _pext_u32(mask, positions)
}
