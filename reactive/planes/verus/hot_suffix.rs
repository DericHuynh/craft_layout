//! Verify the shipped static layout suffix extraction, for any pure parser.
//! Parsing syn syntax and recognizing constructors are outside this boundary.
#![allow(unexpected_cfgs, dead_code)]
#![feature(proc_macro_hygiene)]

#[path = "../../macros/src/auto_suffix.rs"]
mod suffix;

use suffix::*;
use vstd::prelude::*;

verus! {

// Model opaque methods as their original Rust syntax. A literal produces
// the classified node, whether built by Rust in the retained prefix or
// supplied as patch data at the end.
enum Item<T, U> {
    Rust(T),
    Node(U),
}

spec fn fresh<T, U>(source: Seq<T>, steps: Seq<Step<U>>) -> Seq<Item<T, U>> {
    Seq::new(source.len(), |i:int| match steps[i] {
        Step::Lift(node, _) => Item::Node(node),
        _ => Item::Rust(source[i]),
    })
}

spec fn patch<T, U>(old: Seq<Item<T, U>>, prefix: int, tail: Seq<U>) -> Seq<Item<T, U>> {
    old.take(prefix) + Seq::new(tail.len(), |i:int| Item::Node(tail[i]))
}

// A successful split has only one possible cut. In particular, an
// oversized static tail cannot be silently shortened to fit the budget.
proof fn unique_cut<U>(s: Seq<Step<U>>, limit: int, a: int, b: int)
    requires legal(s, limit, a), legal(s, limit, b),
    ensures a == b,
{
    if a < b { assert(s[b - 1] is Lift); }
    if b < a { assert(s[a - 1] is Lift); }
}

// Same compiled Rust prefix, arbitrary edits to the static children. Reuse
// the prefix's old output and append the new payload. Compare *all* output
// positions with classifying the complete new source from scratch.
proof fn incremental_equals_fresh<T, U, F: Fn(T) -> Step<U>>(
    f: F, before: Seq<T>, after: Seq<T>, limit: int,
    prefix: Vec<T>, previous: Vec<U>, replacement: Vec<U>,
)
    requires
        correct(before, parsed(f, before), limit, Some((prefix, previous))),
        correct(after, parsed(f, after), limit, Some((prefix, replacement))),
    ensures
        patch(fresh(before, parsed(f, before)), prefix@.len() as int, replacement@)
            == fresh(after, parsed(f, after)),
{
    let cut = prefix@.len() as int;
    let updated = patch(fresh(before, parsed(f, before)), cut, replacement@);
    let rebuilt = fresh(after, parsed(f, after));
    assert forall|i:int| 0 <= i < rebuilt.len() implies updated[i] == rebuilt[i] by {
        if i < cut {
            assert(before[i] == prefix@[i]);
            assert(after[i] == prefix@[i]);
            assert(parsed(f, before)[i] == parsed(f, after)[i]);
        } else {
            assert(lifted(parsed(f, after)[i], replacement@[i - cut]));
        }
    }
    assert(updated =~= rebuilt);
}

// Exercise the generic entry point with a concrete, total classifier.
// Every sequence of tags and every budget are quantified, including
// opaque children, repeated literals and refusals behind an opaque child.
spec fn tag(t: u8) -> Step<u8> {
    if t == 0 { Step::Keep }
    else if t == 255 { Step::Reject }
    else { Step::Lift(t, t as usize) }
}

fn classify(t: u8) -> (r: Step<u8>)
    ensures r == tag(t),
{
    if t == 0 { Step::Keep }
    else if t == 255 { Step::Reject }
    else { Step::Lift(t, t as usize) }
}

fn exercise(source: Vec<u8>, limit: usize) -> (r: Option<(Vec<u8>, Vec<u8>)>)
    ensures correct(source@, Seq::new(source@.len(), |i:int| tag(source@[i])), limit as int, r),
{
    proof {
        assert forall|t:u8| value(classify, t) == tag(t) by {
            assert(classify.ensures((t,), tag(t)));
            assert(classify.ensures((t,), value(classify, t)));
        }
        assert(pure(classify));
        assert(parsed(classify, source@) =~= Seq::new(source@.len(), |i:int| tag(source@[i])));
    }
    split_tail(source, limit, classify)
}

}
