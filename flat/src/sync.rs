//! What lets a solve run on several threads: its caches behind locks a
//! thread holds for a read or a write (never across a call that could take
//! the same one), the hook a host gives its threads through ([`Split`]),
//! and the marks a worker thread keeps (`std`): that it is one, and that
//! the rule it runs needed what only the calling thread may do (a measure
//! bound to it, a hypothetical layout), so the rule's value is dropped and
//! the rule runs again on the calling thread.

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, Ordering};

/// A value behind a spin lock: a cache that whichever thread runs a rule
/// reads or fills. Held only for the read or the write (`with`), so a hold
/// is short and never nested in another of the same lock.
#[derive(Default)]
pub struct Lock<T> { busy: AtomicBool, value: UnsafeCell<T> }

// SAFETY: the value is reached only while `busy` is held (`with`), or
// through `&mut self` (`get_mut`), so one thread at a time.
unsafe impl<T: Send> Sync for Lock<T> {}

impl<T> Lock<T> {
    pub const fn new(value: T) -> Self { Lock { busy: AtomicBool::new(false), value: UnsafeCell::new(value) } }

    /// `f` of the value, the lock held while it runs. `f` must not take
    /// this lock again (it would spin forever).
    #[inline]
    pub fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        while self.busy.compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
            while self.busy.load(Ordering::Relaxed) { core::hint::spin_loop(); }
        }
        struct Release<'a>(&'a AtomicBool);
        impl Drop for Release<'_> { fn drop(&mut self) { self.0.store(false, Ordering::Release); } }
        let _release = Release(&self.busy);
        // SAFETY: `busy` is held until `_release` drops, after `f`.
        f(unsafe { &mut *self.value.get() })
    }

    #[inline]
    pub fn get_mut(&mut self) -> &mut T { self.value.get_mut() }

    #[cfg(feature = "std")]
    pub(crate) fn into_inner(self) -> T { self.value.into_inner() }
}

impl<T: Copy> Lock<T> {
    #[inline]
    pub fn get(&self) -> T { self.with(|v| *v) }
}

impl<T> Lock<T> {
    /// Puts `value` in, dropping what was there.
    #[inline]
    pub fn set(&self, value: T) { self.with(|v| *v = value) }
}

impl<T: Default> Lock<T> {
    /// The value, left default (a buffer taken while in use: a call within
    /// one makes its own).
    #[inline]
    pub fn take(&self) -> T { self.with(core::mem::take) }
}

/// A host's threads, for a solve to run its levels on (`Tree::set_split`).
pub trait Split: Send + Sync {
    /// How many threads it runs on.
    fn threads(&self) -> usize;
    /// `f(k)` for each `k` of `0..runs`, on its threads, returning once
    /// every one has. A run's panic is the call's.
    fn run(&self, runs: usize, f: &(dyn Fn(usize) + Sync));
}

#[cfg(feature = "std")]
std::thread_local! {
    static READS: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
    static WORKER: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
    static MISSED: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

/// Whether this thread runs rules for a solve on another (a worker): what
/// only the solve's own thread may do is not done here.
#[inline]
pub(crate) fn on_worker() -> bool {
    #[cfg(feature = "std")]
    { WORKER.with(|w| w.get()) }
    #[cfg(not(feature = "std"))]
    { false }
}

/// Marks the rule this worker runs as needing the solve's own thread: its
/// value is dropped, and nothing it computes from here is kept.
#[inline]
pub(crate) fn miss() {
    #[cfg(feature = "std")]
    MISSED.with(|m| m.set(true));
}

/// Whether the rule running here missed (see [`miss`]): from then on its
/// values are not kept in a cache.
#[inline]
pub(crate) fn missed() -> bool {
    #[cfg(feature = "std")]
    { MISSED.with(|m| m.get()) }
    #[cfg(not(feature = "std"))]
    { false }
}

/// `f` as a worker's rule: on a worker, with the miss mark cleared before
/// and read after (`true`: it missed, drop what it gave).
#[cfg(feature = "std")]
#[inline]
pub(crate) fn as_worker<R>(f: impl FnOnce() -> R) -> (R, bool) {
    struct Restore(bool);
    impl Drop for Restore { fn drop(&mut self) { WORKER.with(|w| w.set(self.0)); MISSED.with(|m| m.set(false)); } }
    let _restore = Restore(WORKER.with(|w| w.replace(true)));
    MISSED.with(|m| m.set(false));
    let r = f();
    (r, MISSED.with(|m| m.get()))
}

/// A split on scoped threads made for each call: for tests and checks
/// (`CRAFT_FLAT_SPLIT=<threads>`: every tree made splits so, every level of
/// two slots or more).
#[cfg(feature = "std")]
pub(crate) struct Scoped(pub usize);

#[cfg(feature = "std")]
impl Split for Scoped {
    fn threads(&self) -> usize { self.0 }
    fn run(&self, runs: usize, f: &(dyn Fn(usize) + Sync)) {
        let threads = self.0.min(runs).max(1);
        std::thread::scope(|scope| {
            for t in 0..threads {
                scope.spawn(move || { let mut k = t; while k < runs { f(k); k += threads; } });
            }
        });
    }
}

/// The split every tree is made with (`CRAFT_FLAT_SPLIT`), read once.
#[cfg(feature = "std")]
pub(crate) fn default_split() -> Option<(alloc::sync::Arc<dyn Split>, usize)> {
    static THREADS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let threads = *THREADS.get_or_init(|| std::env::var("CRAFT_FLAT_SPLIT").ok().and_then(|v| v.parse().ok()).unwrap_or(0));
    (threads > 1).then(|| (alloc::sync::Arc::new(Scoped(threads)) as alloc::sync::Arc<dyn Split>, 1))
}

/// Counts a solved length a min-content read on this thread: where a
/// computation counted none, it read declarations and texts alone (pure).
#[inline]
pub(crate) fn count_read() {
    #[cfg(feature = "std")]
    READS.with(|r| r.set(r.get() + 1));
    #[cfg(not(feature = "std"))]
    NO_STD_READS.fetch_add(1, Ordering::Relaxed);
}

/// The count of [`count_read`] on this thread.
#[inline]
pub(crate) fn reads() -> u64 {
    #[cfg(feature = "std")]
    { READS.with(|r| r.get()) }
    #[cfg(not(feature = "std"))]
    { NO_STD_READS.load(Ordering::Relaxed) }
}

/// Without threads, one count.
#[cfg(not(feature = "std"))]
static NO_STD_READS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
