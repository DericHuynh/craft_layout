use super::text_scan::{text_avx2_supported, whitespace_bytes, windows::{TextAvx2, partition_windows, short_ascii_width}};
use super::text_scan::windows::native::load_sse2;
use core::arch::x86_64::*;

mod avx2;

const WIDTH: usize = 16;

#[inline(always)]
pub(super) fn width(bytes: &[u8]) -> Option<usize> {
    if let Some(last) = bytes.last_chunk::<32>() && text_avx2_supported(TextAvx2::AsciiOrSvg) {
        // SAFETY: The detector checks both CPU support and saved vector state.
        return unsafe { avx2::normalized_width(bytes, last) };
    }
    if let Some(last) = bytes.last_chunk::<WIDTH>() {
        // SAFETY: SSE2 is part of the x86-64 baseline.
        return unsafe { normalized_width(bytes, last) };
    }
    if bytes.len() >= 4 {
        // SAFETY: SSE2 is part of the x86-64 baseline.
        return unsafe { short_width(bytes) };
    }

    short_ascii_width(bytes)
}

// A short label is packed as its first and last 4 or 8 bytes. Keep the
// prefix and the portion of the last chunk that extends past it.
const fn short_window_masks() -> [[u8; WIDTH]; WIDTH] {
    let mut masks = [[0; WIDTH]; WIDTH];
    let mut len = 4;
    while len < WIDTH {
        let half = if len >= 8 { 8 } else { 4 };
        let first_new = 3 * half - len;
        let mut lane = 0;
        while lane < 2 * half {
            if lane < half || lane >= first_new { masks[len][lane] = 255; }
            lane += 1;
        }
        len += 1;
    }
    masks
}

static SHORT_WINDOW_MASKS: [[u8; WIDTH]; WIDTH] = short_window_masks();

/// Count a label between four and fifteen bytes in a single vector.
#[inline]
#[target_feature(enable = "sse2")]
fn short_width(bytes: &[u8]) -> Option<usize> {
    // Short loads are expressed as checked array references. The mask row
    // always supplies 16 bytes.
    {
        let input = if let Some(first) = bytes.first_chunk::<8>() {
            let low = i64::from_ne_bytes(*first);
            let high = i64::from_ne_bytes(*bytes.last_chunk()?);
            _mm_set_epi64x(high, low)
        } else {
            let low = u64::from(u32::from_ne_bytes(*bytes.first_chunk()?));
            let high = u64::from(u32::from_ne_bytes(*bytes.last_chunk()?));
            _mm_cvtsi64_si128(((high << 32) | low) as i64)
        };
        // Overlap is harmless for validation and the unused lanes are zero.
        if _mm_movemask_epi8(input) != 0 { return None; }
        let white = whitespace_bytes(input);
        let previous = _mm_or_si128(_mm_slli_si128::<1>(white), _mm_cvtsi32_si128(255));
        let valid = load_sse2(SHORT_WINDOW_MASKS.get(bytes.len())?);
        let zero = _mm_setzero_si128();
        let counts = _mm_sub_epi8(zero, _mm_and_si128(negative_width(white, previous), valid));
        let sums = _mm_sad_epu8(counts, zero);
        let count = _mm_add_epi64(sums, _mm_srli_si128::<8>(sums));
        Some(_mm_cvtsi128_si32(_mm_subs_epu16(count, _mm_cvtsi32_si128(1))) as usize)
    }
}

/// Count whitespace preceded by whitespace. A virtual space before byte zero
/// includes all leading spaces in that count. Subtract it and a trailing
/// separator from the input length to get the normalized width.
#[target_feature(enable = "sse2")]
fn normalized_width(bytes: &[u8], last: &[u8; WIDTH]) -> Option<usize> {
    // Leave the final window to the same masked operation at every length.
    let (prefix, tail) = partition_windows::<WIDTH>(bytes, true);
    let (blocks, _) = prefix.as_chunks::<WIDTH>();
    let final_lanes = tail.len();
    // Every load reads exactly one complete WIDTH-byte array.
    {
        let zero = _mm_setzero_si128();
        let mut sums = zero;
        // Treat the byte preceding the input as whitespace.
        let mut carry = _mm_cvtsi32_si128(255);
        // Each byte slot accumulates at most one per block.
        for group in blocks.chunks(255) {
            let mut counts = zero;
            for block in group {
                let data = load_sse2(block);
                if _mm_movemask_epi8(data) != 0 { return None; }
                let white = whitespace_bytes(data);
                let previous = _mm_or_si128(_mm_slli_si128::<1>(white), carry);
                carry = _mm_srli_si128::<15>(white);
                counts = _mm_sub_epi8(counts, _mm_and_si128(white, previous));
            }
            sums = _mm_add_epi64(sums, _mm_sad_epu8(counts, zero));
        }
        let data = load_sse2(last);
        if _mm_movemask_epi8(data) != 0 { return None; }
        let white = whitespace_bytes(data);
        // The carry matters for lane zero only when the entire window is new.
        // An overlapping window masks out that lane and other duplicate bytes.
        let previous = _mm_or_si128(_mm_slli_si128::<1>(white), carry);
        let lanes = _mm_setr_epi8(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15);
        let new_lanes = _mm_cmpgt_epi8(lanes, _mm_set1_epi8(WIDTH as i8 - 1 - final_lanes as i8));
        let paired = _mm_and_si128(white, previous);
        let counts = _mm_sub_epi8(zero, _mm_and_si128(paired, new_lanes));
        sums = _mm_add_epi64(sums, _mm_sad_epu8(counts, zero));
        Some(finish_width(bytes.len(), sums, _mm_srli_si128::<15>(white)))
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn finish_width(len: usize, sums: __m128i, last_white: __m128i) -> usize {
    {
        let count = _mm_add_epi64(sums, _mm_srli_si128::<8>(sums));
        let trailing = _mm_and_si128(last_white, _mm_cvtsi32_si128(1));
        let removed = _mm_add_epi64(count, trailing);
        let width = _mm_sub_epi64(_mm_cvtsi64_si128(len as i64), removed);
        // Only all-whitespace labels underflow. Their normalized width is zero.
        let underflow = _mm_srai_epi32::<31>(_mm_shuffle_epi32::<0x55>(width));
        _mm_cvtsi128_si64(_mm_andnot_si128(underflow, width)) as usize
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn negative_width(white: __m128i, previous: __m128i) -> __m128i {
    {
        // Each text byte contributes one, with an extra one at word starts.
        // Subtract byte values 0xff or 0xfe to add one or two respectively.
        _mm_andnot_si128(white, _mm_add_epi8(previous, _mm_set1_epi8(-1)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The SSE2 kernels, entered as `width` enters them.
    fn normalized(bytes: &[u8], last: &[u8; WIDTH]) -> Option<usize> {
        // SAFETY: SSE2 is part of the x86-64 baseline.
        unsafe { normalized_width(bytes, last) }
    }

    fn short(bytes: &[u8]) -> Option<usize> {
        // SAFETY: SSE2 is part of the x86-64 baseline.
        unsafe { short_width(bytes) }
    }

    #[test]
    fn counts_words_across_full_overlapping_and_accumulator_boundaries() {
        let text = b"\tABC\r \x0b12\x0cN\n   xyz\0".repeat(230);
        for start in 0..16 {
            for end in (start + 16..start + 96).chain(start + 4064..start + 4128) {
                let bytes = &text[start..end];
                let expected = core::str::from_utf8(bytes).unwrap().split_whitespace()
                    .map(str::len).reduce(|a, b| a + 1 + b).unwrap_or(0);
                assert_eq!(normalized(bytes, bytes.last_chunk().unwrap()), Some(expected), "{start}..{end}");
            }
        }
        for byte in *b" A" {
            let bytes = [byte; 4097];
            let expected = if byte == b' ' { 0 } else { bytes.len() };
            assert_eq!(normalized(&bytes, bytes.last_chunk().unwrap()), Some(expected));
        }
    }

    #[test]
    fn short_registers_keep_only_input_bytes_and_real_word_starts() {
        for len in 4..16 {
            let mut bytes = [b'A'; 16];
            for pattern in 0..1u16 << len {
                for (index, byte) in bytes[..len].iter_mut().enumerate() {
                    *byte = if pattern >> index & 1 != 0 { b'\t' } else { b'A' };
                }
                let text = core::str::from_utf8(&bytes[..len]).unwrap();
                let expected = text.split_whitespace().map(str::len)
                    .reduce(|a, b| a + 1 + b).unwrap_or(0);
                assert_eq!(short(text.as_bytes()), Some(expected), "{len}, mask {pattern}");
            }
        }
    }

    #[test]
    fn fused_validation_rejects_non_ascii_in_every_lane_and_tail() {
        let mut bytes = [b'A'; 4129];
        for len in [1, 3, 4, 7, 8, 15, 16, 17, 31, 32, 33, 63, 64, 65, 128, 129, bytes.len()] {
            for offset in 0..len {
                bytes[offset] = if offset % 2 == 0 { 0x80 } else { 0xff };
                assert_eq!(width(&bytes[..len]), None, "length {len}, invalid byte {offset}");
                bytes[offset] = b'A';
            }
        }
    }
}
