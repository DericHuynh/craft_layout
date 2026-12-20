//! Where a root, a scope or a collection's place keeps what it makes:
//! values placed one after another in chunks it allocates, freed all at
//! once when it ends. A value that needs dropping is noted, and dropped
//! newest first before the chunks go, as the boxes it replaces were; one
//! that does not (a cell of a plain value, a rule capturing handles) costs
//! its size and nothing else: no allocation, no record.

use alloc::alloc::{alloc, dealloc, handle_alloc_error, Layout};
use alloc::vec::Vec;
use core::ptr;

/// A chunk's header, at its start: the chunk before it and its own layout.
#[repr(C)]
struct Chunk {
    prev: *mut Chunk,
    size: usize,
    align: usize,
}

/// A value to drop when the arena ends.
#[derive(Clone, Copy)]
struct Drop {
    ptr: *mut u8,
    drop: unsafe fn(*mut u8),
}

unsafe fn drop_in_place_erased<X>(ptr: *mut u8) {
    // SAFETY: `ptr` is an `X` this arena placed and has not dropped.
    unsafe { ptr::drop_in_place(ptr as *mut X) }
}

pub(crate) struct Arena {
    /// Free space in the newest chunk: `[cur, end)`.
    cur: *mut u8,
    end: *mut u8,
    last: *mut Chunk,
    /// The size of the next chunk (its first is `first`): it doubles up to
    /// `MAX_CHUNK`.
    next: usize,
    drops: Vec<Drop>,
}

/// The largest chunk the doubling reaches; a bigger value gets a chunk of
/// its own size.
const MAX_CHUNK: usize = 64 * 1024;

impl Arena {
    /// An empty arena whose first chunk holds `first` bytes (or the first
    /// value, if larger): small for a scope or a collection's place, which
    /// keep a few values each, larger for a root.
    pub(crate) const fn new(first: usize) -> Self {
        Arena { cur: ptr::null_mut(), end: ptr::null_mut(), last: ptr::null_mut(), next: first, drops: Vec::new() }
    }

    /// Places `value`, kept until the arena is cleared or dropped.
    #[inline]
    pub(crate) fn alloc<X>(&mut self, value: X) -> *mut X {
        let layout = Layout::new::<X>();
        let at = if layout.size() == 0 {
            ptr::NonNull::<X>::dangling().as_ptr()
        } else {
            self.place(layout) as *mut X
        };
        // SAFETY: `at` is fresh, aligned room for an `X` (or dangling for a
        // zero-sized one).
        unsafe { at.write(value) };
        if core::mem::needs_drop::<X>() {
            self.drops.push(Drop { ptr: at as *mut u8, drop: drop_in_place_erased::<X> });
        }
        at
    }

    /// Room for `layout`, aligned.
    #[inline]
    fn place(&mut self, layout: Layout) -> *mut u8 {
        let aligned = (self.cur as usize).wrapping_add(layout.align() - 1) & !(layout.align() - 1);
        if !self.cur.is_null() && aligned.checked_add(layout.size()).is_some_and(|e| e <= self.end as usize) {
            self.cur = (aligned + layout.size()) as *mut u8;
            return aligned as *mut u8;
        }
        self.grow(layout)
    }

    #[cold]
    fn grow(&mut self, layout: Layout) -> *mut u8 {
        let header = core::mem::size_of::<Chunk>();
        let align = layout.align().max(core::mem::align_of::<Chunk>());
        // The header, then the value at its alignment.
        let needed = (header + align - 1) / align * align + layout.size();
        let size = self.next.max(needed);
        self.next = (self.next * 2).min(MAX_CHUNK).max(self.next);
        let chunk_layout = Layout::from_size_align(size, align).expect("a chunk's size fits");
        // SAFETY: the size is at least the header's, so not zero.
        let start = unsafe { alloc(chunk_layout) };
        if start.is_null() { handle_alloc_error(chunk_layout) }
        // SAFETY: the chunk starts with room for its header, aligned.
        unsafe { (start as *mut Chunk).write(Chunk { prev: self.last, size, align }) };
        self.last = start as *mut Chunk;
        self.end = start.wrapping_add(size);
        self.cur = start.wrapping_add(header);
        let aligned = ((self.cur as usize) + layout.align() - 1) & !(layout.align() - 1);
        self.cur = (aligned + layout.size()) as *mut u8;
        aligned as *mut u8
    }

    /// Drops what it holds, newest first, then frees its chunks.
    pub(crate) fn clear(&mut self) {
        while let Some(d) = self.drops.pop() {
            // SAFETY: each was placed by `alloc` and is dropped once.
            unsafe { (d.drop)(d.ptr) };
        }
        let mut chunk = self.last;
        while !chunk.is_null() {
            // SAFETY: each chunk was allocated by `grow` with this layout,
            // and nothing placed in it is used any more.
            let Chunk { prev, size, align } = unsafe { chunk.read() };
            unsafe { dealloc(chunk as *mut u8, Layout::from_size_align_unchecked(size, align)) };
            chunk = prev;
        }
        self.cur = ptr::null_mut();
        self.end = ptr::null_mut();
        self.last = ptr::null_mut();
    }
}

impl core::ops::Drop for Arena {
    fn drop(&mut self) { self.clear() }
}

#[cfg(test)]
mod tests {
    use super::Arena;
    use alloc::rc::Rc;
    use alloc::vec::Vec;
    use core::cell::RefCell;

    /// Values of any size and alignment stay where they were placed, keep
    /// their contents, and are dropped newest first, once.
    #[test]
    fn values_stay_put_and_drop_newest_first() {
        let log = Rc::new(RefCell::new(Vec::new()));
        struct Note(u32, Rc<RefCell<Vec<u32>>>);
        impl Drop for Note { fn drop(&mut self) { self.1.borrow_mut().push(self.0); } }
        #[repr(align(64))]
        struct Wide([u8; 100]);
        let mut arena = Arena::new(32);
        let mut placed: Vec<(*mut u64, u64)> = Vec::new();
        for i in 0..2_000u64 {
            placed.push((arena.alloc(i * 7), i * 7));
            if i % 100 == 0 { arena.alloc(Note(i as u32, log.clone())); }
            if i % 333 == 0 { let w = arena.alloc(Wide([i as u8; 100])); assert_eq!(w as usize % 64, 0); }
        }
        arena.alloc(());
        let big = arena.alloc([5u8; 200_000]);
        // SAFETY: placed above and not freed.
        for &(p, v) in &placed { assert_eq!(unsafe { *p }, v); assert_eq!(p as usize % 8, 0); }
        assert_eq!(unsafe { (*big)[199_999] }, 5);
        assert!(log.borrow().is_empty());
        arena.clear();
        assert_eq!(*log.borrow(), (0..20).rev().map(|i| i * 100).collect::<Vec<u32>>());
        // Usable again after a clear.
        let p = arena.alloc(9u32);
        assert_eq!(unsafe { *p }, 9);
    }
}
