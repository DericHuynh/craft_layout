//! A verified todo model: every dependency goes to a lower rank, so the
//! program has no cycles. `tests/verus_todo.rs` runs the same code.
use vstd::prelude::*;
use crate::spec::{Cx, Derived, Input, Keyed, Projection, Reader};

verus! {

pub struct Todo<'s> {
    pub done: Input<'s, Vec<bool>>,
    pub show_done: Input<'s, bool>,
    pub remaining: Derived<'s, u64>,
    pub label: Derived<'s, u64>,
}

/// How many entries are not done.
fn count_remaining(done: &Vec<bool>) -> (n: u64)
    ensures n <= done.len(),
{
    let mut n: u64 = 0;
    let mut i: usize = 0;
    while i < done.len()
        invariant i <= done.len(), n <= i,
        decreases done.len() - i,
    {
        if !done[i] { n = n + 1; }
        i = i + 1;
    }
    n
}

pub fn build<'a, 's, 'env>(cx: &mut Cx<'a, 's, 'env>, done: Vec<bool>) -> Todo<'s> {
    let done = cx.input(done);
    let show_done = cx.input(false);
    let remaining = cx.derive(Ghost(1), move |r: &Reader<'_, 's, 'env>| -> (n: u64)
        requires r.rank@ == 1
    { count_remaining(r.input(done)) });
    // Reads an input and a rank-1 cell, so rank 2.
    let label = cx.derive(Ghost(2), move |r: &Reader<'_, 's, 'env>| -> (n: u64)
        requires r.rank@ == 2
    {
        let all = r.input(done).len() as u64;
        if *r.input(show_done) { all } else { *r.get(remaining) }
    });
    Todo { done, show_done, remaining, label }
}

/// Open tasks in a collection, counted incrementally.
pub fn open_count<'a, 's, 'env>(cx: &mut Cx<'a, 's, 'env>, tasks: Keyed<'s, u32, bool>) -> Derived<'s, u64> {
    cx.fold(tasks, |_id: &u32, done: &bool| -> u64 { if *done { 0 } else { 1 } })
}

/// The open tasks, mapped entry by entry (rank 1), counted at rank 2.
pub fn open_tasks<'a, 's, 'env>(cx: &mut Cx<'a, 's, 'env>, tasks: Keyed<'s, u32, bool>) -> Derived<'s, bool> {
    let open = cx.filter_map(Ghost(1), tasks, move |r: &Reader<'_, 's, 'env>, id: &u32, done: &bool| -> Option<()>
        requires r.rank@ == 1
    { if *done { None } else { Some(()) } });
    cx.derive(Ghost(2), move |r: &Reader<'_, 's, 'env>| -> bool
        requires r.rank@ == 2
    { r.projected(open, &1).is_some() })
}

/// Whether task 1 is open, as a projection (rank 1) read at rank 2.
pub fn first_open<'a, 's, 'env>(cx: &mut Cx<'a, 's, 'env>, tasks: Keyed<'s, u32, bool>) -> Derived<'s, bool> {
    let open = cx.project(Ghost(1), move |r: &Reader<'_, 's, 'env>| -> Vec<(u32, ())>
        requires r.rank@ == 1
    {
        let mut out: Vec<(u32, ())> = Vec::new();
        match r.entry(tasks, &1) { Some(done) => if !*done { out.push((1, ())); }, None => {} }
        out
    });
    cx.derive(Ghost(2), move |r: &Reader<'_, 's, 'env>| -> bool
        requires r.rank@ == 2
    { r.projected(open, &1).is_some() })
}

/// A cycle attempt: a rule at rank 1 reading a rank-1 cell. Rejected.
#[cfg(feature = "cycle")]
pub fn same_rank<'a, 's, 'env>(cx: &mut Cx<'a, 's, 'env>, t: Todo<'s>) {
    let rem = t.remaining;
    let again = cx.derive(Ghost(1), move |r: &Reader<'_, 's, 'env>| -> u64
        requires r.rank@ == 1
    { *r.get(rem) });
}

/// A handle fetched from a cell: its rank is unknown, so the read is
/// rejected.
#[cfg(feature = "slot")]
pub fn via_slot<'a, 's, 'env>(cx: &mut Cx<'a, 's, 'env>, t: Todo<'s>) {
    let slot: Input<'s, Option<Derived<'s, u64>>> = cx.input(None);
    let a = cx.derive(Ghost(1), move |r: &Reader<'_, 's, 'env>| -> u64
        requires r.rank@ == 1
    { match *r.input(slot) { Some(h) => *r.get(h), None => 0 } });
}

} // verus!
