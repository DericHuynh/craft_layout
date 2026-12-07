//! craft_planes' value chunks (`src/lib.rs`: `locate`, `chunk_len`):
//! chunks of 16, 16, 32, 64, 128, … slots starting at slots 0, 16, 32, 64,
//! 128, …, so values never move as a column grows.
//!
//! Proved, of the engine's `locate` as written (leading zeros and shifts):
//! - every slot has a place: its chunk and an offset inside the chunk's
//!   length, the chunk's first slot plus the offset being the slot (so no
//!   two slots share a place);
//! - from slot 64 on, a block of 64 slots (what `settle` hands one thread)
//!   is in one chunk, at an offset that is a multiple of 64: no block
//!   straddles chunks, and a block's values start on a cache line.
use vstd::prelude::*;
use vstd::std_specs::bits::*;

verus! {

broadcast use axiom_u32_leading_zeros;

/// The engine's: slot `s`'s chunk and its place there.
pub fn locate(s: u32) -> (r: (u32, u32))
    ensures
        r == (chunk(s), off(s)),
{
    proof { lemma_top(s); lemma_place(s); }
    let l = 31 - (s | 15).leading_zeros();
    (l - 3, s - ((1u32 << l) & !15))
}

pub open spec fn top(s: u32) -> u32 { (31 - u32_leading_zeros(s | 15)) as u32 }
pub open spec fn chunk(s: u32) -> u32 { (top(s) - 3) as u32 }
pub open spec fn off(s: u32) -> u32 { sub(s, (1u32 << top(s)) & !15u32) }
/// Chunk `c`'s first slot and its length (the engine's `chunk_len`).
pub open spec fn first(c: u32) -> u32 { if c == 0 { 0 } else { 1u32 << (c + 3) } }
pub open spec fn len(c: u32) -> u32 { if c == 0 { 16 } else { 1u32 << (c + 3) } }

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
pub proof fn lemma_place(s: u32)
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

/// From slot 64 on, a block of 64 slots is in one chunk, at an offset that
/// is a multiple of 64.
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
    // The same top bit: bits from 6 up are the same in both.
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

} // verus!
