//! Vectors at the standard library boundary, for the verified modules
//! (`damage`, `prune`, `plan`). As in craft_layout's `vec_memory`, the
//! contracts carry the allocation premise: growing a vector by one element
//! succeeds (sufficient addressable heap, and lengths far below
//! `isize::MAX`, which damage sets, child lists and unit lists are). Under
//! it, these operations do not unwind; the verified code is generic over
//! the trait, and `RustVec` implements it outside the Verus root.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub trait VecMemory {
    #[cfg_attr(verus_keep_ghost, verus_spec(items => ensures items@ == Seq::<T>::empty(), no_unwind))]
    fn empty<T: Copy>() -> Vec<T>;

    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures final(items)@ == old(items)@.push(item),
        no_unwind
    ))]
    fn append<T: Copy>(items: &mut Vec<T>, item: T);

    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures final(items)@ == old(items)@ + more@,
        no_unwind
    ))]
    fn extend<T: Copy>(items: &mut Vec<T>, more: &[T]);

    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires index < old(items)@.len(),
        ensures final(items)@ == old(items)@.update(index as int, item),
        no_unwind
    ))]
    fn replace<T: Copy>(items: &mut Vec<T>, index: usize, item: T);

    #[cfg_attr(verus_keep_ghost, verus_spec(last =>
        ensures
            old(items)@.len() == 0 ==> last is None && final(items)@ == old(items)@,
            old(items)@.len() > 0 ==> last == Some(old(items)@.last()) && final(items)@ == old(items)@.drop_last(),
        no_unwind
    ))]
    fn take_last<T: Copy>(items: &mut Vec<T>) -> Option<T>;

    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires len <= old(items)@.len(),
        ensures final(items)@ == old(items)@.take(len as int),
        no_unwind
    ))]
    fn cut<T: Copy>(items: &mut Vec<T>, len: usize);
}

/// `Vec` itself.
#[cfg(not(verus_keep_ghost))]
pub struct RustVec;

#[cfg(not(verus_keep_ghost))]
impl VecMemory for RustVec {
    #[inline(always)]
    fn empty<T: Copy>() -> Vec<T> {
        Vec::new()
    }

    #[inline(always)]
    fn append<T: Copy>(items: &mut Vec<T>, item: T) {
        items.push(item);
    }

    #[inline(always)]
    fn extend<T: Copy>(items: &mut Vec<T>, more: &[T]) {
        items.extend_from_slice(more);
    }

    #[inline(always)]
    fn replace<T: Copy>(items: &mut Vec<T>, index: usize, item: T) {
        items[index] = item;
    }

    #[inline(always)]
    fn take_last<T: Copy>(items: &mut Vec<T>) -> Option<T> {
        items.pop()
    }

    #[inline(always)]
    fn cut<T: Copy>(items: &mut Vec<T>, len: usize) {
        items.truncate(len);
    }
}

/// The vectors the frame code passes the verified modules.
#[cfg(not(verus_keep_ghost))]
pub type Heap = RustVec;
