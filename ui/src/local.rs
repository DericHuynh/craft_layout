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

/// A value a window owns: moved out of its slot when another window
/// becomes current, and back when this one does (`window::Window::enter`).
/// Implemented by the cells window-local statics hold.
pub(crate) trait Exchange: Sized + 'static {
    /// Put `other`'s contents in `self`; what `self` held, as a value.
    fn exchange(&self, other: Self) -> Self;
}

impl<T: 'static> Exchange for core::cell::Cell<T> {
    fn exchange(&self, other: Self) -> Self { core::cell::Cell::new(self.replace(other.into_inner())) }
}

impl<T: 'static> Exchange for core::cell::RefCell<T> {
    fn exchange(&self, other: Self) -> Self { core::cell::RefCell::new(self.replace(other.into_inner())) }
}

/// A window-local static's storage: its value, and whether the window
/// system has it on its list yet.
pub(crate) struct Pair<T> {
    seen: core::cell::Cell<bool>,
    value: T,
}

impl<T> Pair<T> {
    pub(crate) const fn new(value: T) -> Self { Pair { seen: core::cell::Cell::new(false), value } }
}

#[cfg(feature = "std")]
pub(crate) type Store<T> = std::thread::LocalKey<T>;
#[cfg(not(feature = "std"))]
pub(crate) type Store<T> = Local<T>;

/// A static each window has its own copy of ([`window_local`]). It joins
/// the window system's list on first use, so switching windows moves it
/// with no list kept by hand.
pub(crate) struct WindowKey<T: Exchange> {
    store: &'static Store<Pair<T>>,
    init: fn() -> T,
    /// An app-wide setting ([`app_local`]), not a window's.
    app: bool,
}

impl<T: Exchange> WindowKey<T> {
    pub(crate) const fn new(store: &'static Store<Pair<T>>, init: fn() -> T) -> Self { WindowKey { store, init, app: false } }
    pub(crate) const fn app(store: &'static Store<Pair<T>>, init: fn() -> T) -> Self { WindowKey { store, init, app: true } }

    /// As [`with`](Self::with), but `None` once the thread's statics are
    /// torn down (a value dropped as the thread ends).
    pub(crate) fn try_with<R>(&'static self, f: impl FnOnce(&T) -> R) -> Option<R> {
        #[cfg(feature = "std")]
        if self.store.try_with(|_| ()).is_err() { return None; }
        Some(self.with(f))
    }

    /// Call `f` with the current window's value.
    #[inline(always)]
    pub(crate) fn with<R>(&'static self, f: impl FnOnce(&T) -> R) -> R {
        // SAFETY: the thread's value lives until the thread ends, so past
        // `f`, which runs on this thread.
        f(unsafe { &*self.value() })
    }

    /// The current window's value: one copy of the thread-local access
    /// per static, not one per call of `with`.
    #[inline(never)]
    fn value(&'static self) -> *const T {
        self.store.with(|pair| {
            if !pair.seen.get() {
                self.first_use(pair);
            }
            &pair.value as *const T
        })
    }

    /// Join the window system's list: once per thread.
    #[cold]
    #[inline(never)]
    fn first_use(&'static self, pair: &Pair<T>) {
        pair.seen.set(true);
        if self.app { crate::window::register_app(self) } else { crate::window::register(self) }
    }
}

/// A window-local static, its type erased, as the window system moves it.
pub(crate) trait Slot {
    /// Load `incoming` (or the initial value when `None`); the value it
    /// replaced.
    fn swap(&'static self, incoming: Option<Box<dyn core::any::Any>>) -> Box<dyn core::any::Any>;
}

impl<T: Exchange> Slot for WindowKey<T> {
    fn swap(&'static self, incoming: Option<Box<dyn core::any::Any>>) -> Box<dyn core::any::Any> {
        let new = match incoming {
            Some(value) => *value.downcast::<T>().unwrap_or_else(|_| unreachable!("a slot holds its own type")),
            None => (self.init)(),
        };
        Box::new(self.store.with(|pair| pair.value.exchange(new)))
    }
}

/// Declare statics each window has its own copy of (its graph, reactive
/// root, clock, pointer state): like [`ui_local`], but switching windows
/// (`window::Window::enter`) moves them. The type is a `Cell`, a `RefCell`
/// or another [`Exchange`] type.
macro_rules! window_local {
    ($($(#[$meta:meta])* $vis:vis static $name:ident: $ty:ty = $init:expr;)*) => {$(
        $(#[$meta])*
        $vis static $name: $crate::local::WindowKey<$ty> = {
            $crate::local::ui_local! {
                static STORE: $crate::local::Pair<$ty> = $crate::local::Pair::new($init);
            }
            $crate::local::WindowKey::new(&STORE, || $init)
        };
    )*};
}

pub(crate) use window_local;

/// Declare app-wide settings (theme, keymap, locale, reduced motion, the
/// renderer's switches): one value for every window, as [`ui_local`], but
/// [`window::apart`](crate::window::apart) runs code as a new app on the
/// thread would, with them at their defaults, and puts them back after (a
/// test run inside a running app). The type is a `Cell`, a `RefCell` or
/// another [`Exchange`] type.
macro_rules! app_local {
    ($($(#[$meta:meta])* $vis:vis static $name:ident: $ty:ty = $init:expr;)*) => {$(
        $(#[$meta])*
        $vis static $name: $crate::local::WindowKey<$ty> = {
            $crate::local::ui_local! {
                static STORE: $crate::local::Pair<$ty> = $crate::local::Pair::new($init);
            }
            $crate::local::WindowKey::app(&STORE, || $init)
        };
    )*};
}

pub(crate) use app_local;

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
    /// Create a global that runs `init` on the first call to [`with`](Self::with).
    pub const fn new(init: fn() -> T) -> Self {
        Self { cell: core::cell::OnceCell::new(), init }
    }

    /// Call `f` with the value. Panics when called again inside `f`.
    pub fn with<R>(&'static self, f: impl FnOnce(&mut T) -> R) -> R {
        f(&mut self.cell.get_or_init(|| core::cell::RefCell::new((self.init)())).borrow_mut())
    }
}
