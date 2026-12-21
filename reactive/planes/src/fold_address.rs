//! A midpoint at level k is (2*j+1) << k for logical position j.
//! Clear the current level bit, then set the next one. This is the
//! coordinate change from logical position j to its parent j/2.
#![allow(unexpected_cfgs)]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures r == (node & !stride) | (stride << 1),
))]
pub(crate) fn parent(node: u32, stride: u32) -> u32 {
    (node & !stride) | (stride << 1)
}

#[cfg(verus_keep_ghost)]
verus! {

/// All 32-bit indices, all valid levels. Casts denote bit-vector arithmetic.
proof fn midpoint_parent(j: u32, k: u32)
    requires k < 31,
    ensures
        ((((j << 1) | 1u32) << k) & !(1u32 << k)) | ((1u32 << k) << 1)
            == (((j & !1u32) | 1u32) << ((k+1) as u32)),
{
    assert(((((j << 1) | 1u32) << k) & !(1u32 << k)) | ((1u32 << k) << 1)
        == (((j & !1u32) | 1u32) << ((k+1) as u32))) by (bit_vector) requires k < 31;
}

proof fn first_parent(slot: u32)
    ensures (slot | 1u32) == (((slot / 2) << 1) | 1u32),
{
    assert((slot | 1u32) == (((slot / 2) << 1) | 1u32)) by (bit_vector);
}

/// At the first seven levels both child addresses are on the same
/// 256-entry page as their parent. This justifies a single page lookup.
proof fn local_pair(j: u32, k: u32, m: u32, offset: u32)
    requires k < 7, m == (((j << 1) | 1u32) << k),
        offset == (((m << 1) - 1) as u32) % 256,
    ensures (1u32 << k) <= offset, offset + (1u32 << k) < 256,
{
    assert((1u32 << k) <= offset && offset < ((256u32 - (1u32 << k)) as u32))
        by (bit_vector)
        requires k < 7, m == (((j << 1) | 1u32) << k),
            offset == (((m << 1) - 1) as u32) % 256;
}

/// Stride 128 joins two page roots. Higher joins operate exclusively
/// on packed summaries, preserving both child coordinates and order.
/// Addresses here are bit vectors, as in midpoint_parent above.
proof fn packed_addresses(j: u64, k: u64, i: u64, stride: u64)
    requires stride <= i, i + stride <= u64::MAX, 7 <= k < 32, stride == 1u64 << k,
        i == (((((j << 1) | 1u64) << k) << 1) - 1) as u64,
    ensures
        i % 256 == 255,
        k == 7 ==> ((i - stride) as u64) % 256 == 127 && ((i + stride) as u64) % 256 == 127,
        k > 7 ==> ((i - stride) as u64) % 256 == 255 && ((i + stride) as u64) % 256 == 255,
        k > 7 ==> ((i - stride) as u64) / 256 == ((i / 256 - stride / 256) as u64),
        k > 7 ==> ((i + stride) as u64) / 256 == ((i / 256 + stride / 256) as u64),
{
    assert(i % 256 == 255) by (bit_vector)
        requires 7 <= k < 32, i == (((((j << 1) | 1u64) << k) << 1) - 1) as u64;
    if k == 7 {
        assert(((i - stride) as u64) % 256 == 127 && ((i + stride) as u64) % 256 == 127)
            by (bit_vector) requires k == 7, stride == 1u64 << k, i % 256 == 255;
    } else {
        assert(((i - stride) as u64) % 256 == 255 && ((i + stride) as u64) % 256 == 255
            && ((i - stride) as u64) / 256 == ((i / 256 - stride / 256) as u64)
            && ((i + stride) as u64) / 256 == ((i / 256 + stride / 256) as u64))
            by (bit_vector) requires stride <= i, i <= ((u64::MAX - stride) as u64), k > 7, k < 32, stride == 1u64 << k, i % 256 == 255;
    }
}

} // verus!
