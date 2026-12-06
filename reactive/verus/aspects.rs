//! Leaf sets, the change action of models (`Aspects`, FAMILIES.md §3.5):
//! the word below leaf 63 is a set of leaves as bits, and the operations
//! the engine uses on it are the set operations. Proved, for that word:
//!
//! - `bits(start, end)` holds exactly the leaves `start..min(end, 63)`;
//! - a union is `|` and an intersection `&`, so meeting distributes over
//!   union: a reader of `a ∪ b` is reached by a write exactly when a reader
//!   of `a` or of `b` would be (no over- or under-marking from joining
//!   reads);
//! - joining is a join-semilattice (commutative, associative, idempotent,
//!   the empty set its identity), which is what lets a rule's reads of one
//!   cell be folded into one set in any order.
//!
//! Past leaf 63 a set is a range and a union the covering range: proved to
//! contain both (`lemma_cover`), so a write is never missed.
use vstd::prelude::*;

verus! {

/// Bit `i` of `w`.
pub open spec fn has(w: u64, i: u64) -> bool { (w >> i) & 1 == 1 }

/// `bits` in the engine: leaves `start..end` below 63.
pub open spec fn bits_spec(start: u64, end: u64) -> u64 {
    let e = if end > 63 { 63u64 } else { end };
    if start >= e { 0u64 } else { (((1u64 << e) - 1) as u64) & !(((1u64 << start) - 1) as u64) }
}

/// The engine's `bits`, as written.
pub fn bits(start: u64, end: u64) -> (r: u64)
    requires start <= 63,
    ensures r == bits_spec(start, end),
{
    let e = if end > 63 { 63u64 } else { end };
    if start >= e { return 0; }
    assert(1u64 << e >= 1) by (bit_vector) requires e <= 63;
    assert(1u64 << start >= 1) by (bit_vector) requires start <= 63;
    ((1u64 << e) - 1) & !((1u64 << start) - 1)
}

/// The leaves of `bits(start, end)` are exactly `start..min(end, 63)`.
pub proof fn lemma_bits(start: u64, end: u64, i: u64)
    requires start <= 63, i < 64,
    ensures has(bits_spec(start, end), i) <==> (start <= i && i < end && i < 63),
{
    let e = if end > 63 { 63u64 } else { end };
    if start >= e {
        assert(has(0u64, i) == false) by (bit_vector) requires i < 64;
    } else {
        assert(start < e && e <= 63);
        assert(has((((1u64 << e) - 1) as u64) & !(((1u64 << start) - 1) as u64), i) <==> (start <= i && i < e)) by (bit_vector)
            requires start < e, e <= 63, i < 64;
    }
}

/// Meeting distributes over union: `(a | b)` meets `c` exactly when `a`
/// or `b` does.
pub proof fn lemma_meets_union(a: u64, b: u64, c: u64)
    ensures ((a | b) & c != 0) <==> (a & c != 0 || b & c != 0),
{
    assert(((a | b) & c != 0) <==> (a & c != 0 || b & c != 0)) by (bit_vector);
}

/// A leaf is in a union exactly when it is in either.
pub proof fn lemma_union(a: u64, b: u64, i: u64)
    requires i < 64,
    ensures has(a | b, i) <==> (has(a, i) || has(b, i)),
{
    assert(has(a | b, i) <==> (has(a, i) || has(b, i))) by (bit_vector) requires i < 64;
}

/// A leaf is in an intersection exactly when it is in both.
pub proof fn lemma_intersection(a: u64, b: u64, i: u64)
    requires i < 64,
    ensures has(a & b, i) <==> (has(a, i) && has(b, i)),
{
    assert(has(a & b, i) <==> (has(a, i) && has(b, i))) by (bit_vector) requires i < 64;
}

/// Joining reads is a join-semilattice with the empty set as identity.
pub proof fn lemma_semilattice(a: u64, b: u64, c: u64)
    ensures
        a | b == b | a,
        (a | b) | c == a | (b | c),
        a | a == a,
        a | 0 == a,
{
    assert(a | b == b | a) by (bit_vector);
    assert((a | b) | c == a | (b | c)) by (bit_vector);
    assert(a | a == a) by (bit_vector);
    assert(a | 0 == a) by (bit_vector);
}

/// Past leaf 63, the covering range of two ranges contains both: a leaf
/// read by either is read by the join.
pub proof fn lemma_cover(s1: u32, e1: u32, s2: u32, e2: u32, i: u32)
    requires (s1 <= i && i < e1) || (s2 <= i && i < e2),
    ensures (if s1 < s2 { s1 } else { s2 }) <= i && i < (if e1 > e2 { e1 } else { e2 }),
{
}

/// The covering range is exact when the two meet or touch.
pub proof fn lemma_cover_exact(s1: u32, e1: u32, s2: u32, e2: u32, i: u32)
    requires s1 < e1, s2 < e2, s1 <= e2, s2 <= e1,
        (if s1 < s2 { s1 } else { s2 }) <= i && i < (if e1 > e2 { e1 } else { e2 }),
    ensures (s1 <= i && i < e1) || (s2 <= i && i < e2),
{
}

} // verus!
