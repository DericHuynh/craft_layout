//! Boxes kept for reuse: what an element boxes (its `Extra`, its
//! `TextPart`) goes back to a pool of its type when the element goes,
//! emptied, and the next element takes it. Unmounting many elements is
//! then a push each, not a free; mounting them again, a pop, not an
//! allocation.

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::ops::{Deref, DerefMut};

/// A type with a pool of spare boxes.
pub(crate) trait Recycle: Default + 'static {
    /// Runs `f` on the pool, if it can be reached (not while the thread
    /// ends).
    fn pool(f: impl FnOnce(&mut Vec<Box<Self>>));
}

/// Spare boxes kept per type, at most: past it, they are freed.
const KEEP: usize = 1 << 16;

/// A box from its type's pool, back to it when dropped.
pub(crate) struct Pooled<T: Recycle>(Option<Box<T>>);

impl<T: Recycle> Default for Pooled<T> {
    #[inline]
    fn default() -> Self {
        let mut spare = None;
        T::pool(|pool| spare = pool.pop());
        // A spare is empty (`T::default()`), as it was put back.
        Pooled(Some(spare.unwrap_or_default()))
    }
}

impl<T: Recycle> Drop for Pooled<T> {
    fn drop(&mut self) {
        let Some(mut boxed) = self.0.take() else { return };
        // Emptied first (what it held drops as before), outside the pool:
        // dropping it may reach a pool.
        *boxed = T::default();
        let mut boxed = Some(boxed);
        T::pool(|pool| if pool.len() < KEEP { pool.push(boxed.take().expect("once")) });
    }
}

impl<T: Recycle> Deref for Pooled<T> {
    type Target = T;
    #[inline(always)]
    fn deref(&self) -> &T { self.0.as_deref().expect("a pooled box holds its value until dropped") }
}

impl<T: Recycle> DerefMut for Pooled<T> {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut T { self.0.as_deref_mut().expect("a pooled box holds its value until dropped") }
}

/// Gives `$ty` a pool (a thread's own).
macro_rules! recycle {
    ($ty:ty, $pool:ident) => {
        crate::local::ui_local! {
            static $pool: core::cell::RefCell<alloc::vec::Vec<alloc::boxed::Box<$ty>>> = core::cell::RefCell::new(alloc::vec::Vec::new());
        }
        impl crate::graph::pool::Recycle for $ty {
            #[inline]
            fn pool(f: impl FnOnce(&mut alloc::vec::Vec<alloc::boxed::Box<Self>>)) {
                crate::graph::pool::reach(&$pool, f);
            }
        }
    };
}
pub(crate) use recycle;

/// `f` on a pool, when the thread's value can be reached.
#[cfg(feature = "std")]
#[inline]
pub(crate) fn reach<T: 'static>(key: &'static std::thread::LocalKey<RefCell<Vec<Box<T>>>>, f: impl FnOnce(&mut Vec<Box<T>>)) {
    let _ = key.try_with(|pool| if let Ok(mut pool) = pool.try_borrow_mut() { f(&mut pool) });
}

/// `f` on a pool (one thread, without `std`).
#[cfg(not(feature = "std"))]
#[inline]
pub(crate) fn reach<T: 'static>(key: &'static crate::local::Local<RefCell<Vec<Box<T>>>>, f: impl FnOnce(&mut Vec<Box<T>>)) {
    key.with(|pool| if let Ok(mut pool) = pool.try_borrow_mut() { f(&mut pool) });
}
