//! Prove the watcher compares exact residual bytes and ordered site identities.
//! Parsing and choosing a distinct tag for each edit kind remain the caller's job.
#![allow(unexpected_cfgs, dead_code)]
#![feature(proc_macro_hygiene)]
#![no_std]
extern crate alloc;

#[path = "../src/hot/automatic/compatibility.rs"]
mod compatibility;

use alloc::vec::Vec;
use compatibility::{append, word};
use vstd::prelude::*;

verus! {

type Site = (Seq<u8>, usize, u8);

/// A Rust slice length always fits in usize.
spec fn valid(sites: Seq<Site>) -> bool {
    forall|i: int| 0 <= i < sites.len() ==> sites[i].0.len() <= usize::MAX
}

spec fn encode(sites: Seq<Site>) -> Seq<u8>
    decreases sites.len(),
{
    if sites.len() == 0 { Seq::empty() } else {
        let (name, index, tag) = sites.last();
        append(encode(sites.drop_last()), name, index, tag)
    }
}

proof fn word_injective(a: u64, b: u64)
    requires word(a) == word(b),
    ensures a == b,
{
    assert(a == b) by(bit_vector)
        requires
            a as u8 == b as u8,
            (a >> 8) as u8 == (b >> 8) as u8,
            (a >> 16) as u8 == (b >> 16) as u8,
            (a >> 24) as u8 == (b >> 24) as u8,
            (a >> 32) as u8 == (b >> 32) as u8,
            (a >> 40) as u8 == (b >> 40) as u8,
            (a >> 48) as u8 == (b >> 48) as u8,
            (a >> 56) as u8 == (b >> 56) as u8;
}

proof fn split(x: Seq<u8>, a: Seq<u8>, y: Seq<u8>, b: Seq<u8>)
    requires x + a == y + b, a.len() == b.len(),
    ensures x == y, a == b,
{
    assert(x =~= (x + a).take(x.len() as int));
    assert(y =~= (y + b).take(y.len() as int));
    assert(a =~= (x + a).skip(x.len() as int));
    assert(b =~= (y + b).skip(y.len() as int));
}

/// Recover the last record, then the exact stream that preceded it.
proof fn decode_tail(x: Seq<u8>, a: Site, y: Seq<u8>, b: Site)
    requires
        a.0.len() <= usize::MAX, b.0.len() <= usize::MAX,
        append(x, a.0, a.1, a.2) == append(y, b.0, b.1, b.2),
    ensures x == y, a == b,
{
    let ax = x + a.0 + word(a.0.len() as u64);
    let by = y + b.0 + word(b.0.len() as u64);
    let left = ax + word(a.1 as u64);
    let right = by + word(b.1 as u64);
    assert(left.push(a.2).last() == right.push(b.2).last());
    assert(left =~= left.push(a.2).drop_last());
    assert(right =~= right.push(b.2).drop_last());
    split(ax, word(a.1 as u64), by, word(b.1 as u64));
    word_injective(a.1 as u64, b.1 as u64);
    split(x + a.0, word(a.0.len() as u64), y + b.0, word(b.0.len() as u64));
    word_injective(a.0.len() as u64, b.0.len() as u64);
    split(x, a.0, y, b.0);
}

proof fn injective(a: Seq<Site>, b: Seq<Site>)
    requires valid(a), valid(b), encode(a) == encode(b),
    ensures a == b,
    decreases a.len(),
{
    if a.len() == 0 || b.len() == 0 {
        assert(encode(a).len() == 0 <==> a.len() == 0);
        assert(encode(b).len() == 0 <==> b.len() == 0);
        assert(a =~= b);
    } else {
        assert(a.last().0.len() <= usize::MAX);
        assert(b.last().0.len() <= usize::MAX);
        decode_tail(encode(a.drop_last()), a.last(), encode(b.drop_last()), b.last());
        injective(a.drop_last(), b.drop_last());
        assert(a =~= a.drop_last().push(a.last()));
        assert(b =~= b.drop_last().push(b.last()));
    }
}

spec fn identities(rows: Seq<(&[u8], usize, u8)>) -> Seq<Site> {
    rows.map_values(|r: (&[u8], usize, u8)| (r.0@, r.1, r.2))
}

/// The proof consumes arbitrary ordered visits, independent of map internals.
fn serialize(rows: &[(&[u8], usize, u8)]) -> (out: Vec<u8>)
    ensures
        valid(identities(rows@)),
        out@ == encode(identities(rows@)),
{
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < rows.len()
        invariant
            i <= rows.len(),
            valid(identities(rows@).take(i as int)),
            out@ == encode(identities(rows@).take(i as int)),
        decreases rows.len() - i,
    {
        let (name, index, tag) = rows[i];
        let len = name.len();
        compatibility::push_site(&mut out, name, index, tag);
        proof {
            let all = identities(rows@);
            let next = all.take(i + 1);
            assert(next.last() == (name@, index, tag));
            assert(next.drop_last() =~= all.take(i as int));
            assert(name@.len() == len);
            assert(valid(next));
        }
        i += 1;
    }
    assert(identities(rows@).take(i as int) =~= identities(rows@));
    out
}

/// The production decision accepts exactly equal residuals and equal lists
/// of (name bytes, index, tag), regardless of delimiters or repeated names.
fn gate(old: &[u8], new: &[u8], before: &[(&[u8], usize, u8)], after: &[(&[u8], usize, u8)])
    -> (accepted: bool)
    ensures accepted <==> old@ == new@ && identities(before@) == identities(after@),
{
    let a = serialize(before);
    let b = serialize(after);
    let accepted = compatibility::compatible(old, new, &a, &b);
    if accepted {
        proof { injective(identities(before@), identities(after@)); }
    }
    accepted
}

}
