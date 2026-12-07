//! Where a slot's value is: chunks of 16, 16, 32, 64, 128, … slots,
//! starting at slots 0, 16, 32, 64, 128, …: from 64 on, a chunk starts at
//! a multiple of 64 slots, so a block of marks (64 slots) never straddles
//! two chunks, and its values start on a cache line.
//!
//! Verified as shipped (`verus/shipped.rs` includes this file): every slot
//! has a place, inside its chunk, the chunk's first slot plus the offset
//! being the slot (so no two slots share one); a block of 64 slots from
//! slot 64 on is in one chunk, at an offset that is a multiple of 64; and
//! `chunk_len` is each chunk's length.
#![allow(unexpected_cfgs)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
#[cfg(verus_keep_ghost)]
use vstd::std_specs::bits::*;

/// Slot `s`'s chunk and its place there.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures r.0 == chunk(s) as usize, r.1 == off(s) as usize,
        chunk(s) <= 28, off(s) < len(chunk(s)), first(chunk(s)) + off(s) == s,
        r.1 < chunk_len_spec(r.0 as int),
))]
pub(crate) fn locate(s: u32) -> (usize, usize) {
    #[cfg(verus_keep_ghost)]
    proof! { lemma_top(s); lemma_place(s); lemma_len(chunk(s)); }
    let l = 31 - (s | 15).leading_zeros();
    ((l - 3) as usize, (s - ((1u32 << l) & !15)) as usize)
}

/// Chunk `c`'s slots.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires c <= 28,
    ensures r as int == chunk_len_spec(c as int), r as int == len(c as u32) as int,
))]
pub(crate) fn chunk_len(c: usize) -> usize {
    #[cfg(verus_keep_ghost)]
    proof! { lemma_len(c as u32); }
    1 << (c + 3).max(4)
}

#[cfg(verus_keep_ghost)]
verus! {

broadcast use axiom_u32_leading_zeros;

pub open spec fn top(s: u32) -> u32 { (31 - u32_leading_zeros(s | 15)) as u32 }
pub open spec fn chunk(s: u32) -> u32 { (top(s) - 3) as u32 }
pub open spec fn off(s: u32) -> u32 { sub(s, (1u32 << top(s)) & !15u32) }
/// Chunk `c`'s first slot and its length.
pub open spec fn first(c: u32) -> u32 { if c == 0 { 0 } else { 1u32 << (c + 3) } }
pub open spec fn len(c: u32) -> u32 { if c == 0 { 16 } else { 1u32 << (c + 3) } }
/// `chunk_len`'s value: `2^max(c + 3, 4)`.
pub open spec fn chunk_len_spec(c: int) -> int { if c <= 1 { 16 } else { pow2_int((c + 3) as nat) } }
pub open spec fn pow2_int(k: nat) -> int decreases k { if k == 0 { 1 } else { 2 * pow2_int((k - 1) as nat) } }

/// The top bit of `s | 15`: set, nothing above it.
proof fn lemma_top(s: u32)
    ensures
        3 <= top(s) <= 31,
        ((s | 15) >> top(s)) & 1 == 1,
        top(s) < 31 ==> (s | 15) >> ((top(s) + 1) as u32) == 0,
{
    let x = s | 15;
    assert(x != 0) by (bit_vector) requires x == s | 15;
    let lz = u32_leading_zeros(x);
    let t = (31 - lz) as u32;
    assert(t < 31 ==> x >> ((t + 1) as u32) == 0) by { assert(sub(32, lz as u32) == t + 1); }
    assert((x >> t) & 1 == 1) by (bit_vector) requires (x >> t) & 1u32 != 0u32;
    assert(3 <= t) by (bit_vector) requires x == s | 15, t <= 31, (t < 31 ==> x >> ((t + 1) as u32) == 0), (x >> t) & 1 == 1;
}

/// Every slot has a place: inside its chunk, the chunk's first slot plus
/// the offset being the slot.
proof fn lemma_place(s: u32)
    ensures
        chunk(s) <= 28,
        ((1u32 << top(s)) & !15u32) <= s,
        off(s) < len(chunk(s)),
        first(chunk(s)) + off(s) == s,
{
    lemma_top(s);
    let t = top(s);
    let x = s | 15;
    if t == 3 {
        assert(s < 16 && ((1u32 << t) & !15u32) == 0) by (bit_vector) requires t == 3, x == s | 15, x >> ((t + 1) as u32) == 0;
    } else {
        assert(4 <= t <= 31);
        assert(((1u32 << t) & !15u32) == (1u32 << t) && (1u32 << t) <= s && sub(s, 1u32 << t) < (1u32 << t)) by (bit_vector)
            requires 4 <= t <= 31, x == s | 15, (x >> t) & 1 == 1, (t < 31 ==> x >> ((t + 1) as u32) == 0);
        assert(chunk(s) + 3 == t);
    }
}

/// From slot 64 on, a block of 64 slots is in one chunk, at an offset
/// that is a multiple of 64.
pub proof fn lemma_block(s: u32)
    requires 64 <= s,
    ensures
        chunk(s & !63u32) == chunk(s),
        off(s) == add(off(s & !63u32), s & 63u32),
        off(s & !63u32) & 63u32 == 0,
{
    let b = s & !63u32;
    lemma_top(s);
    lemma_top(b);
    let (t, u) = (top(s), top(b));
    let (x, y) = (s | 15, b | 15);
    assert(t == u) by (bit_vector)
        requires
            64 <= s, b == s & !63u32, x == s | 15, y == b | 15, 3 <= t <= 31, 3 <= u <= 31,
            (x >> t) & 1 == 1, (t < 31 ==> x >> ((t + 1) as u32) == 0),
            (y >> u) & 1 == 1, (u < 31 ==> y >> ((u + 1) as u32) == 0);
    assert(6 <= t) by (bit_vector) requires 64 <= s, x == s | 15, t <= 31, (t < 31 ==> x >> ((t + 1) as u32) == 0);
    assert(((1u32 << t) & !15u32) == (1u32 << t) && (1u32 << t) <= b
        && sub(s, 1u32 << t) == add(sub(b, 1u32 << t), s & 63u32)
        && sub(b, 1u32 << t) & 63u32 == 0) by (bit_vector)
        requires 6 <= t <= 31, 64 <= s, b == s & !63u32, y == b | 15, (y >> t) & 1 == 1;
}

/// `chunk_len` (as `usize`) is chunk `c`'s length, for the chunks that
/// exist (`c <= 28`).
proof fn lemma_len(c: u32)
    requires c <= 28,
    ensures len(c) as int == chunk_len_spec(c as int), (1usize << (if (c as usize) + 3 > 4 { (c as usize) + 3 } else { 4 })) as int == chunk_len_spec(c as int),
{
    lemma_pow2_shift((c + 3) as nat);
    if c <= 1 {
        assert((1usize << 4usize) == 16) by (bit_vector);
        if c == 1 { assert((1u32 << 4u32) == 16) by (bit_vector); }
    }
}

/// `1 << k` is `2^k` (`k <= 31`), as `u32` and as `usize`.
proof fn lemma_pow2_shift(k: nat)
    requires k <= 31,
    ensures (1u32 << (k as u32)) as int == pow2_int(k), (1usize << (k as usize)) as int == pow2_int(k),
    decreases k
{
    if k == 0 {
        assert((1u32 << 0u32) == 1) by (bit_vector);
        assert((1usize << 0usize) == 1) by (bit_vector);
    } else {
        lemma_pow2_shift((k - 1) as nat);
        let j = (k - 1) as u32;
        assert((1u32 << ((j + 1) as u32)) == 2 * (1u32 << j)) by (bit_vector) requires j < 31;
        let ju = (k - 1) as usize;
        assert((1usize << ((ju + 1) as usize)) == 2 * (1usize << ju)) by (bit_vector) requires ju < 31;
    }
}

} // verus!
