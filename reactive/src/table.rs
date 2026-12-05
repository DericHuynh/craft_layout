//! A table the graph indexes by id: a `Vec` that never shrinks, so an id it
//! handed out stays in bounds for the table's life. Indexing skips the
//! bounds check in release builds and keeps it in debug builds (tests,
//! fuzzers, Miri), which check every index the engine makes.

use alloc::vec::Vec;
use core::ops::{Deref, Index, IndexMut};

pub(crate) struct Table<T>(Vec<T>);

impl<T> Table<T> {
    pub(crate) fn with_capacity(capacity: usize) -> Self { Table(Vec::with_capacity(capacity)) }
    #[inline]
    pub(crate) fn push(&mut self, item: T) { self.0.push(item) }
    pub(crate) fn reserve_exact(&mut self, more: usize) { self.0.reserve_exact(more) }
    pub(crate) fn iter_mut(&mut self) -> core::slice::IterMut<'_, T> { self.0.iter_mut() }
}

impl<T> Index<usize> for Table<T> {
    type Output = T;
    #[inline(always)]
    fn index(&self, i: usize) -> &T {
        debug_assert!(i < self.0.len(), "id {i} out of a table of {}", self.0.len());
        // SAFETY: ids index a table only after it made them, and a table
        // never shrinks (the module docs); debug builds check it.
        unsafe { self.0.get_unchecked(i) }
    }
}

impl<T> IndexMut<usize> for Table<T> {
    #[inline(always)]
    fn index_mut(&mut self, i: usize) -> &mut T {
        debug_assert!(i < self.0.len(), "id {i} out of a table of {}", self.0.len());
        // SAFETY: as in `index`.
        unsafe { self.0.get_unchecked_mut(i) }
    }
}

/// Reading is a `Vec`'s; only the methods above change a table.
impl<T> Deref for Table<T> {
    type Target = Vec<T>;
    #[inline(always)]
    fn deref(&self) -> &Vec<T> { &self.0 }
}

