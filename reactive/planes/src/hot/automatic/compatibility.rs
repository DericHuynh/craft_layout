//! Compatibility requires identical residual Rust and identical ordered sites.
//! Keep the site stream lossless. A delimiter or a hash could conflate edits.
#![allow(unexpected_cfgs)]

use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result <==> old@ == new@ && before@ == after@,
))]
pub(super) fn compatible(old: &[u8], new: &[u8], before: &[u8], after: &[u8]) -> bool {
    same_bytes(old, new) && same_bytes(before, after)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result <==> left@ == right@,
))]
fn same_bytes(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= left.len() == right.len(),
            forall|j: int| 0 <= j < i ==> left@[j] == right@[j],
        decreases left.len() - i,
    ))]
    while i < left.len() {
        if left[i] != right[i] {
            return false;
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(left@ =~= right@); }
    true
}

/// Append one site with a fixed-width trailer. Its last 17 bytes delimit
/// the name even when a name contains zero bytes or another site's encoding.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures final(out)@ == append(old(out)@, name@, index, variant),
))]
pub(super) fn push_site(out: &mut Vec<u8>, name: &[u8], index: usize, variant: u8) {
    out.extend_from_slice(name);
    push_word(out, name.len());
    push_word(out, index);
    out.push(variant);
}

// Spell out the bytes because Verus has no executable contract for
// u64::to_le_bytes. Both builds run this same implementation.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures final(out)@ == old(out)@ + word(value as u64),
))]
fn push_word(out: &mut Vec<u8>, value: usize) {
    let n = value as u64;
    let bytes = [
        n as u8,
        (n >> 8) as u8,
        (n >> 16) as u8,
        (n >> 24) as u8,
        (n >> 32) as u8,
        (n >> 40) as u8,
        (n >> 48) as u8,
        (n >> 56) as u8,
    ];
    #[cfg(verus_keep_ghost)]
    proof! { assert(bytes@ =~= word(n)); }
    out.extend_from_slice(&bytes);
}

#[cfg(verus_keep_ghost)]
verus! {

pub(super) open spec fn word(n: u64) -> Seq<u8> {
    seq![n as u8, (n >> 8) as u8, (n >> 16) as u8, (n >> 24) as u8,
         (n >> 32) as u8, (n >> 40) as u8, (n >> 48) as u8, (n >> 56) as u8]
}

pub(super) open spec fn append(prefix: Seq<u8>, name: Seq<u8>, index: usize, variant: u8) -> Seq<u8> {
    (prefix + name + word(name.len() as u64) + word(index as u64)).push(variant)
}

}

#[cfg(all(test, not(verus_keep_ghost)))]
mod tests {
    use super::*;

    #[test]
    fn ordered_sites_have_unambiguous_boundaries() {
        let mut sites = Vec::new();
        push_site(&mut sites, b"a\0b", usize::MAX, 3);
        push_site(&mut sites, b"", 0, 0);
        let mut expected = b"a\0b".to_vec();
        expected.extend_from_slice(&3u64.to_le_bytes());
        expected.extend_from_slice(&(usize::MAX as u64).to_le_bytes());
        expected.push(3);
        expected.extend_from_slice(&[0; 17]);
        assert_eq!(sites, expected);

        let mut reordered = Vec::new();
        push_site(&mut reordered, b"", 0, 0);
        push_site(&mut reordered, b"a\0b", usize::MAX, 3);
        assert!(!compatible(b"", b"", &sites, &reordered));
    }

    #[test]
    fn rejects_each_byte_change_and_strict_prefix_in_either_stream() {
        let mut bytes = Vec::new();
        push_site(&mut bytes, b"my_view", 255, 2);
        let unchanged = |other: &[u8]| {
            [
                compatible(&bytes, other, &bytes, &bytes),
                compatible(other, &bytes, &bytes, &bytes),
                compatible(&bytes, &bytes, &bytes, other),
                compatible(&bytes, &bytes, other, &bytes),
            ]
        };
        assert_eq!(unchanged(&bytes), [true; 4]);
        for i in 0..bytes.len() {
            assert_eq!(unchanged(&bytes[..i]), [false; 4]);
            let mut changed = bytes.clone();
            changed[i] ^= 1;
            assert_eq!(unchanged(&changed), [false; 4]);
        }
    }
}
