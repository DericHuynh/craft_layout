//! Global UI state. With `std` each thread has its own runtime
//! (`thread_local!`), which keeps parallel tests apart. Without `std` there
//! is one runtime in a static, which is sound on the single-threaded targets
//! this mode is for, such as `wasm32-unknown-unknown`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
/// A lazily initialized static for single-threaded `no_std` targets.
#[cfg(not(feature = "std"))]
pub(crate) struct Local<T: 'static> {
    cell: core::cell::OnceCell<T>,
    init: fn() -> T,
}

// SAFETY: `no_std` builds of this crate run on one thread; the UI runtime
// is never shared across threads.
#[cfg(not(feature = "std"))]
unsafe impl<T> Sync for Local<T> {}

#[cfg(not(feature = "std"))]
impl<T: 'static> Local<T> {
    pub(crate) const fn new(init: fn() -> T) -> Self {
        Self { cell: core::cell::OnceCell::new(), init }
    }

    #[inline]
    pub(crate) fn with<R>(&'static self, f: impl FnOnce(&T) -> R) -> R {
        f(self.cell.get_or_init(self.init))
    }
}

/// Declare UI-global statics: `thread_local!` with `std`, [`Local`] without.
macro_rules! ui_local {
    ($($(#[$meta:meta])* $vis:vis static $name:ident: $ty:ty = $init:expr;)*) => {
        #[cfg(feature = "std")]
        std::thread_local! {
            $($(#[$meta])* $vis static $name: $ty = $init;)*
        }
        $(
            #[cfg(not(feature = "std"))]
            $(#[$meta])*
            $vis static $name: $crate::local::Local<$ty> = $crate::local::Local::new(|| $init);
        )*
    };
}

pub(crate) use ui_local;

/// A global for a web app's exported functions (`wasm32` without threads,
/// so one thread): created by `init` on first use, reached mutably with
/// [`Global::with`]. For hosts and drivers that keep state between calls.
#[cfg(all(target_arch = "wasm32", not(target_feature = "atomics")))]
pub struct Global<T: 'static> {
    cell: core::cell::OnceCell<core::cell::RefCell<T>>,
    init: fn() -> T,
}

// SAFETY: wasm32 without the atomics feature has one thread, so the value
// is never reached from two threads.
#[cfg(all(target_arch = "wasm32", not(target_feature = "atomics")))]
unsafe impl<T> Sync for Global<T> {}

#[cfg(all(target_arch = "wasm32", not(target_feature = "atomics")))]
impl<T: 'static> Global<T> {
    pub const fn new(init: fn() -> T) -> Self {
        Self { cell: core::cell::OnceCell::new(), init }
    }

    /// Call `f` with the value. Panics when called again inside `f`.
    pub fn with<R>(&'static self, f: impl FnOnce(&mut T) -> R) -> R {
        f(&mut self.cell.get_or_init(|| core::cell::RefCell::new((self.init)())).borrow_mut())
    }
}
