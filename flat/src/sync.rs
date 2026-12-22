//! What lets a solve run on several threads: its caches behind locks a
//! thread holds for a read or a write (never across a call that could take
//! the same one), the hook a host gives its threads through ([`Split`]),
//! and the marks a worker thread keeps (`std`): that it is one, and that
//! the rule it runs needed what only the calling thread may do (a measure
//! bound to it, a hypothetical layout), so the rule's value is dropped and
//! the rule runs again on the calling thread.

#[cfg(feature = "std")]
use alloc::vec::Vec;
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
    /// Whether run `k` of a call of `threads()` runs always runs on the
    /// same thread: work is then cut by [`owner`](Split::owner), one run a
    /// thread, so a slot's work stays on one core call after call.
    fn owns(&self) -> bool { false }
    /// The thread that owns slot `slot`'s work: slots in blocks of
    /// [`OWN_BLOCK`], dealt round the threads (a subtree, made together,
    /// mostly in one block; the blocks even over threads).
    fn owner(&self, slot: u32) -> usize { (slot as usize / OWN_BLOCK) % self.threads().max(1) }
}

/// The slots a block of [`Split::owner`] holds.
pub const OWN_BLOCK: usize = 256;

/// Items `0..n` cut into runs for `split`: by the owner of each one's slot
/// (`slot(i)`), one run a thread, where it [`owns`](Split::owns); else in
/// order, runs of at least `least`, up to four a thread. The items in run
/// order, and each run's range of them.
#[cfg(feature = "std")]
pub(crate) fn runs_of(split: &dyn Split, n: usize, least: usize, slot: impl Fn(usize) -> u32) -> (Vec<u32>, Vec<core::ops::Range<usize>>) {
    if split.owns() {
        let threads = split.threads().max(1);
        let owner: Vec<u32> = (0..n).map(|i| split.owner(slot(i)) as u32).collect();
        let mut start = alloc::vec![0usize; threads + 1];
        for &o in &owner { start[o as usize + 1] += 1; }
        for t in 1..=threads { start[t] += start[t - 1]; }
        let mut at = start.clone();
        let mut order = alloc::vec![0u32; n];
        for (i, &o) in owner.iter().enumerate() { order[at[o as usize]] = i as u32; at[o as usize] += 1; }
        return (order, (0..threads).map(|t| start[t]..start[t + 1]).collect());
    }
    let runs = (n / least.max(1)).clamp(1, split.threads() * 4);
    let per = n.div_ceil(runs);
    ((0..n as u32).collect(), (0..runs).map(|k| (k * per).min(n)..((k + 1) * per).min(n)).collect())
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

/// A split on threads that stay: made once, each waiting (spinning a
/// while, then parked) for the next call. Run `k` of a call goes to thread
/// `k % threads`, the calling thread being thread 0, so a split that cuts
/// its work the same way each time (a level's subtrees, in order) gives
/// each thread the same subtrees, their tables warm in its core's cache.
/// A call costs a store and a wake where a thread parked (about a
/// microsecond when every one is spinning), not a fork and join. No run
/// moves between threads: an uneven cut waits for its longest share.
#[cfg(feature = "std")]
pub struct Owned { shared: std::sync::Arc<OwnedShared>, threads: usize, handles: std::vec::Vec<std::thread::Thread> }

#[cfg(feature = "std")]
struct OwnedShared {
    /// Bumped once per call; a worker runs the job of each one it sees.
    call: core::sync::atomic::AtomicU64,
    /// The call's work: its runs and `f`, lifetime erased (the call
    /// returns only once every worker is done with it).
    job: UnsafeCell<(usize, *const (dyn Fn(usize) + Sync))>,
    /// Workers done with the current call.
    done: core::sync::atomic::AtomicUsize,
    panicked: AtomicBool,
    stop: AtomicBool,
    /// One call at a time (a call from inside a run runs on its thread).
    busy: AtomicBool,
}

// SAFETY: `job` is written by the calling thread only while no worker
// reads it (before `call` is bumped, after every worker reported done for
// the last call) and read by workers only between those points.
#[cfg(feature = "std")]
unsafe impl Sync for OwnedShared {}
#[cfg(feature = "std")]
unsafe impl Send for OwnedShared {}

/// How long a worker spins for the next call before it parks.
#[cfg(feature = "std")]
const OWNED_SPIN: std::time::Duration = std::time::Duration::from_micros(50);

#[cfg(feature = "std")]
impl Owned {
    /// `threads` threads in all, the caller's among them (`threads - 1`
    /// made).
    pub fn new(threads: usize) -> Owned {
        let threads = threads.max(1);
        let noop: &(dyn Fn(usize) + Sync) = &|_| {};
        let shared = std::sync::Arc::new(OwnedShared {
            call: Default::default(),
            job: UnsafeCell::new((0, noop as *const _)),
            done: Default::default(),
            panicked: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            busy: AtomicBool::new(false),
        });
        let handles = (1..threads).map(|i| {
            let shared = shared.clone();
            std::thread::Builder::new().name(std::format!("flat-{i}")).spawn(move || Owned::work(&shared, i, threads)).expect("a split thread").thread().clone()
        }).collect();
        Owned { shared, threads, handles }
    }

    fn work(shared: &OwnedShared, me: usize, threads: usize) {
        let mut seen = 0u64;
        loop {
            // The next call: spun for a while, then parked (an unpark from
            // the caller, or a spurious wake, looks again).
            let since = std::time::Instant::now();
            let mut spins = 0u32;
            let call = loop {
                let call = shared.call.load(Ordering::Acquire);
                if call != seen || shared.stop.load(Ordering::Acquire) { break call; }
                spins = spins.wrapping_add(1);
                if spins % 64 != 0 || since.elapsed() < OWNED_SPIN { core::hint::spin_loop(); } else { std::thread::park(); }
            };
            if shared.stop.load(Ordering::Acquire) { return; }
            seen = call;
            // SAFETY: the caller wrote the job before bumping `call` and
            // waits for this thread's `done` before writing it again.
            let (runs, f) = unsafe { *shared.job.get() };
            let f = unsafe { &*f };
            let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut k = me;
                while k < runs { f(k); k += threads; }
            }));
            if ok.is_err() { shared.panicked.store(true, Ordering::Release); }
            shared.done.fetch_add(1, Ordering::AcqRel);
        }
    }
}

#[cfg(feature = "std")]
impl Drop for Owned {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        for t in &self.handles { t.unpark(); }
    }
}

#[cfg(feature = "std")]
impl Split for Owned {
    fn threads(&self) -> usize { self.threads }
    fn owns(&self) -> bool { true }
    fn run(&self, runs: usize, f: &(dyn Fn(usize) + Sync)) {
        let shared = &*self.shared;
        // Alone (one thread, one run, or a call made from inside a run).
        if self.threads < 2 || runs < 2 || shared.busy.swap(true, Ordering::Acquire) {
            for k in 0..runs { f(k); }
            return;
        }
        struct Free<'a>(&'a AtomicBool);
        impl Drop for Free<'_> { fn drop(&mut self) { self.0.store(false, Ordering::Release); } }
        let _free = Free(&shared.busy);
        // SAFETY: every worker is done with the last call (`done` was
        // waited for), so none reads the job; this call waits for every
        // worker before returning, so `f` outlives each use.
        unsafe {
            let f: *const (dyn Fn(usize) + Sync + '_) = f;
            *shared.job.get() = (runs, core::mem::transmute::<*const (dyn Fn(usize) + Sync + '_), *const (dyn Fn(usize) + Sync + 'static)>(f));
        }
        shared.done.store(0, Ordering::Relaxed);
        shared.panicked.store(false, Ordering::Relaxed);
        shared.call.fetch_add(1, Ordering::AcqRel);
        for t in &self.handles { t.unpark(); }
        let mine = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut k = 0;
            while k < runs { f(k); k += self.threads; }
        }));
        let workers = self.threads - 1;
        let mut spins = 0u32;
        while shared.done.load(Ordering::Acquire) < workers {
            spins = spins.wrapping_add(1);
            if spins < 4096 { core::hint::spin_loop(); } else { std::thread::yield_now(); }
        }
        if let Err(e) = mine { std::panic::resume_unwind(e); }
        if shared.panicked.load(Ordering::Acquire) { panic!("a run on a split thread panicked"); }
    }
}
