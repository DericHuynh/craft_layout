//! The graph's cell. In debug builds (tests, fuzzing, Miri) it is a
//! `RefCell`, so a borrow that overlaps another panics; in release builds a
//! borrow is a plain reference, with no flag to set and reset. The engine
//! borrows the graph only for short stretches that call no rule and no
//! other borrower, so no two overlap: the debug builds check that on every
//! borrow the tests and fuzzers make, and Miri checks the release cell's
//! aliasing on the same runs by building it too (`cfg(miri)`).

#[cfg(all(debug_assertions, not(miri)))]
pub(crate) use core::cell::RefCell as GraphCell;

#[cfg(any(not(debug_assertions), miri))]
pub(crate) use unchecked::GraphCell;

#[cfg(any(not(debug_assertions), miri))]
mod unchecked {
    use core::cell::UnsafeCell;
    use core::ops::{Deref, DerefMut};

    pub(crate) struct GraphCell<T> {
        value: UnsafeCell<T>,
    }

    /// A shared borrow: the graph, read.
    pub(crate) struct Shared<'a, T>(&'a T);
    /// An exclusive borrow: the graph, written.
    pub(crate) struct Exclusive<'a, T>(&'a mut T);

    impl<T> GraphCell<T> {
        pub(crate) const fn new(value: T) -> Self { GraphCell { value: UnsafeCell::new(value) } }

        #[inline(always)]
        pub(crate) fn borrow(&self) -> Shared<'_, T> {
            // SAFETY: no exclusive borrow is alive (module docs).
            Shared(unsafe { &*self.value.get() })
        }

        #[inline(always)]
        pub(crate) fn borrow_mut(&self) -> Exclusive<'_, T> {
            // SAFETY: no other borrow is alive (module docs).
            Exclusive(unsafe { &mut *self.value.get() })
        }

        /// Only while unwinding a panic: the frames that held a borrow are
        /// gone by then.
        #[inline(always)]
        pub(crate) fn try_borrow_mut(&self) -> Result<Exclusive<'_, T>, ()> { Ok(self.borrow_mut()) }

        #[inline(always)]
        pub(crate) fn get_mut(&mut self) -> &mut T { self.value.get_mut() }
    }

    impl<T> Deref for Shared<'_, T> {
        type Target = T;
        #[inline(always)]
        fn deref(&self) -> &T { self.0 }
    }

    impl<T> Deref for Exclusive<'_, T> {
        type Target = T;
        #[inline(always)]
        fn deref(&self) -> &T { self.0 }
    }

    impl<T> DerefMut for Exclusive<'_, T> {
        #[inline(always)]
        fn deref_mut(&mut self) -> &mut T { self.0 }
    }
}
