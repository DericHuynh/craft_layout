//! A node's edges: its readers or its sources, in the node itself while
//! they fit (four reader ids, or one source), on the heap past that. A
//! cell and its first few readers then allocate nothing for the edges
//! between them. The list is the size of a `Vec` (24 bytes): two `u32`
//! counts and 16 bytes holding either the items or a pointer to them.

use alloc::alloc::{alloc, dealloc, handle_alloc_error, Layout};
use alloc::vec::Vec;
use core::mem::{ManuallyDrop, MaybeUninit};
use core::ops::{Deref, DerefMut};

/// The 16 bytes: the first items, or where they all are.
union Room<T: Copy, const N: usize> {
    inline: ManuallyDrop<[MaybeUninit<T>; N]>,
    heap: *mut T,
}

/// Up to `N` `Copy` items in place, then on the heap. Holds them inline
/// while `cap <= N`.
pub(crate) struct Edges<T: Copy, const N: usize> {
    len: u32,
    cap: u32,
    room: Room<T, N>,
}

impl<T: Copy, const N: usize> Default for Edges<T, N> {
    fn default() -> Self {
        Edges { len: 0, cap: N as u32, room: Room { inline: ManuallyDrop::new([const { MaybeUninit::uninit() }; N]) } }
    }
}

impl<T: Copy, const N: usize> Edges<T, N> {
    #[inline]
    fn on_heap(&self) -> bool { self.cap as usize > N }

    #[inline]
    fn ptr(&self) -> *const T {
        // SAFETY: `cap` says which field of the union is in use.
        unsafe { if self.on_heap() { self.room.heap } else { self.room.inline.as_ptr() as *const T } }
    }

    #[inline]
    fn ptr_mut(&mut self) -> *mut T {
        // SAFETY: as in `ptr`.
        unsafe { if self.on_heap() { self.room.heap } else { (*self.room.inline).as_mut_ptr() as *mut T } }
    }

    #[inline]
    pub(crate) fn push(&mut self, item: T) {
        if self.len == self.cap { self.grow(); }
        // SAFETY: `len < cap`, so the slot is within the room.
        unsafe { self.ptr_mut().add(self.len as usize).write(item) };
        self.len += 1;
    }

    /// Room for twice as many, on the heap.
    #[cold]
    fn grow(&mut self) {
        let cap = (self.cap as usize * 2).max(N + 1).max(4);
        let layout = Layout::array::<T>(cap).expect("an edge list's size fits");
        // SAFETY: `cap > 0` and `T` is not zero-sized (ids, aspect masks).
        let fresh = unsafe { alloc(layout) } as *mut T;
        if fresh.is_null() { handle_alloc_error(layout) }
        // SAFETY: the old room holds `len` items; the new one has room for more.
        unsafe { core::ptr::copy_nonoverlapping(self.ptr(), fresh, self.len as usize) };
        self.free();
        self.room = Room { heap: fresh };
        self.cap = cap as u32;
    }

    /// Frees the heap room, if any (its items are `Copy`).
    fn free(&mut self) {
        if self.on_heap() {
            // SAFETY: allocated by `grow` with this capacity.
            unsafe { dealloc(self.room.heap as *mut u8, Layout::array::<T>(self.cap as usize).expect("as allocated")) };
        }
    }

    #[inline]
    pub(crate) fn pop(&mut self) -> Option<T> {
        if self.len == 0 { return None; }
        self.len -= 1;
        // SAFETY: slot `len` held an item.
        Some(unsafe { self.ptr().add(self.len as usize).read() })
    }

    pub(crate) fn clear(&mut self) { self.len = 0; }

    /// Keeps the items `keep` holds, in order.
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        let mut kept = 0;
        for i in 0..self.len as usize {
            let item = self[i];
            if keep(&item) { self[kept] = item; kept += 1; }
        }
        self.len = kept as u32;
    }

    /// Moves the items from `at` on to the end of `out`, keeping the rest.
    pub(crate) fn move_tail(&mut self, at: usize, out: &mut Vec<T>) {
        if at < self.len as usize {
            out.extend_from_slice(&self[at..]);
            self.len = at as u32;
        }
    }

}

impl<T: Copy, const N: usize> Drop for Edges<T, N> {
    fn drop(&mut self) { self.free() }
}

impl<T: Copy, const N: usize> Deref for Edges<T, N> {
    type Target = [T];
    #[inline]
    fn deref(&self) -> &[T] {
        // SAFETY: the first `len` slots hold items.
        unsafe { core::slice::from_raw_parts(self.ptr(), self.len as usize) }
    }
}

impl<T: Copy, const N: usize> DerefMut for Edges<T, N> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [T] {
        let len = self.len as usize;
        // SAFETY: as in `deref`, exclusively.
        unsafe { core::slice::from_raw_parts_mut(self.ptr_mut(), len) }
    }
}

#[cfg(test)]
mod tests {
    use super::Edges;
    use alloc::vec::Vec;

    /// The same answers as a `Vec` through growth, shrinking, retain and
    /// moving a tail, in place and on the heap; the size of a `Vec`.
    #[test]
    fn edges_behave_as_a_vec() {
        assert_eq!(size_of::<Edges<u32, 4>>(), size_of::<Vec<u32>>());
        assert_eq!(size_of::<Edges<(u32, u64), 1>>(), size_of::<Vec<u32>>());
        let mut e: Edges<u32, 4> = Edges::default();
        let mut v: Vec<u32> = Vec::new();
        for i in 0..40u32 {
            e.push(i); v.push(i);
            assert_eq!(&*e, &v[..]);
        }
        e.retain(|x| x % 3 != 0); v.retain(|x| x % 3 != 0);
        assert_eq!(&*e, &v[..]);
        let (mut a, mut b) = (Vec::new(), Vec::new());
        e.move_tail(2, &mut a); b.extend(v.drain(2..));
        assert_eq!((&*e, a), (&v[..], b));
        assert_eq!(e.pop(), v.pop());
        let mut one: Edges<(u32, u64), 1> = Edges::default();
        one.push((1, 9));
        one[0].1 |= 6;
        assert_eq!(&*one, &[(1, 15)]);
        one.push((2, 1));
        one.push((3, 1));
        assert_eq!(&*one, &[(1, 15), (2, 1), (3, 1)]);
        one.clear();
        assert!(one.is_empty() && one.pop().is_none());
    }
}
