//! Lift the maximal contiguous static tail of a builder, all or nothing.
//! Both the macro and the watcher use this loop. Verus checks this file too.
#![allow(unexpected_cfgs)]

use std::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A parser may leave a method in Rust, lift it at the cost of a given
/// number of nodes, or refuse the whole edit. Never inspect past a barrier.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(super) enum Step<U> {
    Keep,
    Lift(U, usize),
    Reject,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires pure(classify),
    ensures correct(input@, parsed(classify, input@), limit as int, result),
))]
pub(super) fn split_tail<T: Copy, U, F: Fn(T) -> Step<U>>(
    input: Vec<T>,
    limit: usize,
    classify: F,
) -> Option<(Vec<T>, Vec<U>)> {
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost source = input@;
        let ghost steps = parsed(classify, source);
    }
    let mut methods = input;
    let mut remaining = limit;
    let mut children = Vec::new();
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            pure(classify),
            source == input@,
            forall|j:int| methods.len() <= j < steps.len() ==> #[trigger] steps[j] is Lift,
            steps == parsed(classify, source),
            methods@ == source.take(methods.len() as int),
            methods.len() + children.len() == source.len(),
            remaining + work(steps, methods.len() as int) == limit,
            forall|j:int| 0 <= j < children.len() ==>
                lifted(steps[source.len() - 1 - j], #[trigger] children@[j]),
        ensures methods.len() == 0 || steps[methods.len() - 1] is Keep,
        decreases methods.len(),
    ))]
    while !methods.is_empty() {
        let i = methods.len() - 1;
        let step = classify(methods[i]);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(methods@[i as int] == source[i as int]);
            assert(step == steps[i as int]);
        }
        match step {
            Step::Keep => break,
            Step::Reject => {
                #[cfg(verus_keep_ghost)]
                proof! { impossible(steps, limit as int, i as int); }
                return None;
            }
            Step::Lift(node, cost) => {
                if cost > remaining {
                    #[cfg(verus_keep_ghost)]
                    proof! { impossible(steps, limit as int, i as int); }
                    return None;
                }
                remaining -= cost;
                methods.pop();
                children.push(node);
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(methods@ =~= source.take(i as int));
                    assert forall|j:int| methods.len() <= j < steps.len() implies #[trigger] steps[j] is Lift by {
                        if j == i { assert(steps[j] is Lift); }
                    }
                    assert forall|j:int| 0 <= j < children.len() implies
                        lifted(steps[source.len() - 1 - j], #[trigger] children@[j]) by {
                        if j == children.len() - 1 {
                            assert(source.len() - 1 - j == i);
                        }
                    }
                }
            }
        }
    }
    children.reverse();
    #[cfg(verus_keep_ghost)]
    proof! {
        let cut = methods.len() as int;
        assert(cut == 0 || steps[cut - 1] is Keep);
        assert(legal(steps, limit as int, cut));
        assert forall|j:int| 0 <= j < children.len() implies
            lifted(steps[cut + j], #[trigger] children@[j]) by {
            assert(source.len() - 1 - (children.len() - 1 - j) == cut + j);
        }
    }
    Some((methods, children))
}

#[cfg(verus_keep_ghost)]
verus! {

#[verifier::prophetic]
pub(super) open spec fn value<T, U, F: Fn(T) -> Step<U>>(f: F, t: T) -> Step<U> {
    choose|v: Step<U>| f.ensures((t,), v)
}

#[verifier::prophetic]
pub(super) open spec fn pure<T, U, F: Fn(T) -> Step<U>>(f: F) -> bool {
    &&& forall|t:T| #[trigger] f.requires((t,))
    &&& forall|t:T, v:Step<U>| #[trigger] f.ensures((t,), v) ==> v == value(f, t)
}

#[verifier::prophetic]
pub(super) open spec fn parsed<T, U, F: Fn(T) -> Step<U>>(f: F, ts: Seq<T>) -> Seq<Step<U>> {
    Seq::new(ts.len(), |i:int| value(f, ts[i]))
}

pub(super) open spec fn lifted<U>(step: Step<U>, node: U) -> bool {
    match step { Step::Lift(v, _) => v == node, _ => false }
}

pub(super) open spec fn work<U>(s: Seq<Step<U>>, i: int) -> nat
    decreases s.len() - i
{
    if 0 <= i < s.len() {
        let n = match s[i] { Step::Lift(_, c) => c as nat, _ => 0nat };
        n + work(s, i + 1)
    } else { 0 }
}

// A cut is legal iff it is just after the last opaque method, all
// subsequent methods are liftable, and the whole subtree budget fits.
pub(super) open spec fn legal<U>(s: Seq<Step<U>>, limit: int, cut: int) -> bool {
    &&& 0 <= cut <= s.len()
    &&& cut == 0 || s[cut - 1] is Keep
    &&& forall|i:int| cut <= i < s.len() ==> #[trigger] s[i] is Lift
    &&& work(s, cut) <= limit
}

pub(super) open spec fn correct<T, U>(
    source: Seq<T>, s: Seq<Step<U>>, limit: int, result: Option<(Vec<T>, Vec<U>)>,
) -> bool {
    match result {
        None => !exists|cut:int| legal(s, limit, cut),
        Some((prefix, tail)) => {
            let cut = prefix@.len() as int;
            &&& legal(s, limit, cut)
            &&& prefix@ == source.take(cut)
            &&& cut + tail@.len() == source.len()
            &&& forall|j:int| 0 <= j < tail@.len() ==>
                lifted(s[cut + j], #[trigger] tail@[j])
        },
    }
}

proof fn monotone<U>(s: Seq<Step<U>>, i: int, j: int)
    requires 0 <= i <= j <= s.len(),
    ensures work(s, i) >= work(s, j),
    decreases j - i,
{
    if i < j { monotone(s, i + 1, j); }
}

proof fn impossible<U>(s: Seq<Step<U>>, limit: int, i: int)
    requires
        0 <= i < s.len(),
        !(s[i] is Keep),
        s[i] is Reject || work(s, i) > limit,
        forall|j:int| i < j < s.len() ==> #[trigger] s[j] is Lift,
    ensures !exists|cut:int| legal(s, limit, cut),
{
    assert forall|cut:int| !legal(s, limit, cut) by {
        if legal(s, limit, cut) {
            if cut <= i {
                assert(s[i] is Lift);
                monotone(s, cut, i);
            } else {
                assert(s[cut - 1] is Keep);
            }
        }
    }
}

}

#[cfg(all(test, not(verus_keep_ghost)))]
mod tests {
    use super::{Step, split_tail};
    use std::prelude::v1::*;

    #[test]
    fn all_short_chains_match_a_forward_reference() {
        // 0 is opaque, 1 and 2 are subtree sizes, 3 is a refusal. A
        // refusal before the last opaque method stays untouched Rust.
        for len in 0..=5 {
            for bits in 0..4usize.pow(len) {
                let methods: Vec<_> = (0..len).map(|i| (bits >> (2 * i)) & 3).collect();
                let cut = methods.iter().rposition(|&n| n == 0).map_or(0, |i| i + 1);
                let (prefix, suffix) = methods.split_at(cut);
                for limit in 0..=10 {
                    let expected = (!suffix.contains(&3) && suffix.iter().sum::<usize>() <= limit)
                        .then(|| (prefix.to_vec(), suffix.to_vec()));
                    let actual = split_tail(methods.clone(), limit, |n| match n {
                        0 => Step::Keep,
                        3 => Step::Reject,
                        _ => Step::Lift(n, n),
                    });
                    assert_eq!(actual, expected, "methods {methods:?} limit {limit}");
                }
            }
        }
    }
}
