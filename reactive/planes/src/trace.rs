//! Which rules a panic came through. Every run of a rule, an effect's
//! compute and an effect's apply keeps a guard; when a panic unwinds
//! through it, the guard writes the rule's site (its closure's type: the
//! function that made it) to stderr, innermost first, after the panic's
//! own message:
//!
//! ```text
//! thread 'main' panicked at src/app.rs:42:9: index out of bounds
//! craft_planes: unwound through the rule made in app::totals::{{closure}}
//! craft_planes: unwound through the effect made in app::view::{{closure}}
//! ```
//!
//! A stop unwinds too (a rule that read an async cell before it answered,
//! or met what other threads may not do), and quietly: stops are raised
//! with [`stop`] and caught here, and the thread is marked while one is on
//! its way. Without `std` nothing unwinds and the guard is nothing.

use crate::{Brand, Mode, Ops};

#[cfg(feature = "std")]
std::thread_local! {
    /// A stop is unwinding (not a panic).
    static STOPPING: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

/// Unwinds with `payload`, a stop: the guards it passes stay quiet.
#[cfg(feature = "std")]
#[cold]
pub(crate) fn stop(payload: crate::tasks::Caught) -> ! {
    STOPPING.with(|s| s.set(true));
    std::panic::resume_unwind(payload)
}

/// Whether what was caught is a stop, not a panic.
#[cfg(feature = "std")]
pub(crate) fn is_stop(payload: &crate::tasks::Caught) -> bool { payload.is::<crate::NotReady>() || payload.is::<crate::cycle::Thrown>() || crate::par::is_conflict(payload) }

/// Unwinds on with what was caught: quietly when it is a stop.
#[cfg(feature = "std")]
#[cold]
pub(crate) fn rethrow(payload: crate::tasks::Caught) -> ! {
    let stopping = is_stop(&payload);
    STOPPING.with(|s| s.set(stopping));
    std::panic::resume_unwind(payload)
}

/// Whether a panic (not a stop) is unwinding this thread: for a guard of
/// its own, in a crate built on this one, that names what it unwound
/// through as these do.
#[cfg(feature = "std")]
pub fn panicking() -> bool { std::thread::panicking() && !STOPPING.with(|s| s.get()) }

/// An unwind was caught: it is over.
#[cfg(feature = "std")]
#[inline]
pub(crate) fn caught() { STOPPING.with(|s| s.set(false)) }

/// Names `what` and its rule's site when a panic unwinds through it.
pub(crate) struct Through<'a, M: Mode, B: Brand> {
    #[cfg(feature = "std")]
    ops: &'a dyn Ops<M, B>,
    #[cfg(feature = "std")]
    what: &'static str,
    #[cfg(not(feature = "std"))]
    _ops: core::marker::PhantomData<&'a dyn Ops<M, B>>,
}

impl<'a, M: Mode, B: Brand> Through<'a, M, B> {
    #[inline(always)]
    #[cfg_attr(not(feature = "std"), allow(unused_variables))]
    pub(crate) fn new(ops: &'a dyn Ops<M, B>, what: &'static str) -> Self {
        #[cfg(feature = "std")]
        { Through { ops, what } }
        #[cfg(not(feature = "std"))]
        { Through { _ops: core::marker::PhantomData } }
    }
}

#[cfg(feature = "std")]
impl<M: Mode, B: Brand> Drop for Through<'_, M, B> {
    #[inline]
    fn drop(&mut self) {
        if std::thread::panicking() { self.report() }
    }
}

#[cfg(feature = "std")]
impl<M: Mode, B: Brand> Through<'_, M, B> {
    #[cold]
    fn report(&self) {
        if panicking() {
            std::eprintln!("craft_planes: unwound through the {} made in {}", self.what, self.ops.site());
        }
    }
}
