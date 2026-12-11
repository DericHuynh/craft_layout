//! Boxes kept for reuse: what an element boxes (its `Extra`, its
//! `TextPart`) goes back to a pool of its type when the element goes,
//! emptied, and the next element takes it. Unmounting many elements is
//! then a push each, not a free; mounting them again, a pop, not an
//! allocation.

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::RefCell;

/// A type with a pool of spare boxes.
pub(crate) trait Recycle: Default + 'static {
    /// Runs `f` on the pool, if it can be reached (not while the thread
    /// ends).
    fn pool(f: impl FnOnce(&mut Vec<Box<Self>>));
}

/// Spare boxes kept per type, at most: past it, they are freed.
const KEEP: usize = 1 << 16;

/// A box from its type's pool, or none: back to the pool when dropped.
/// One pointer, as an `Option<Box<T>>` is.
pub(crate) struct Pooled<T: Recycle>(Option<Box<T>>);

impl<T: Recycle> Pooled<T> {
    /// No box.
    #[inline]
    pub(crate) const fn none() -> Self { Pooled(None) }

    #[inline]
    pub(crate) fn is_some(&self) -> bool { self.0.is_some() }

    /// The value, if boxed.
    #[inline(always)]
    pub(crate) fn get(&self) -> Option<&T> { self.0.as_deref() }

    #[inline(always)]
    pub(crate) fn get_mut(&mut self) -> Option<&mut T> { self.0.as_deref_mut() }

    /// The value, boxed first (a spare from the pool, empty as it was put
    /// back, or a new one) if none is.
    #[inline]
    pub(crate) fn get_or_default(&mut self) -> &mut T {
        self.0.get_or_insert_with(|| {
            let mut spare = None;
            T::pool(|pool| spare = pool.pop());
            spare.unwrap_or_default()
        })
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
