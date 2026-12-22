//! Settling on several threads: `Cx::<Shared>::settle`.
//!
//! Derived cells are brought up to date in levels. A level is every slot of
//! a derived family marked dirty or check, gathered a word of 64 at a time;
//! threads claim whole blocks of 64 slots (one line of marks; values from a
//! line's start, 64 slots of at least a byte: 64 bytes or more), so no two
//! threads write one cache line. While they run nothing shared is written
//! but the claimed slots' values: marks, sources and readers stay as they
//! are, so a thread sees which of a slot's sources are not fresh yet (the
//! slot waits for a later level, not run), and compares a rule's reads with
//! its sources (the same, as most are: nothing to keep). The level is
//! committed after, on one thread, a block at a time: three words of marks
//! for 64 slots, then the readers of the values that changed, and the
//! sources of the slots that read something else this time.
//!
//! A rule reading a missing key or a whole collection becomes its reader at
//! the commit. A rule that would refresh a cell (one it never read before:
//! a first run has no sources yet) stops: it keeps what it read so far and
//! that cell as its sources, and stays dirty, so a later level runs it once
//! they are fresh. One that would make a family member, or whose source is
//! a sum not fresh, runs alone after the commit. Family members settle as
//! derived cells do (their rule is shared: `Sync`).

use crate::*;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::boxed::Box;
use core::mem::ManuallyDrop;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// A thread's state while it runs rules: its reads, rule after rule (the
/// current one's from `start`), whole-collection reads, the running slot
/// and the cell it stopped at.
/// No destructor (`ManuallyDrop`): an access is an address, with no check
/// that the thread's value is alive (`Ends` frees it).
/// `untracking`: the slot (`current`) an untrack block is cutting the reads
/// of (`NONE`: none); `kept`: reads of track blocks inside it, put
/// back after its cut (as `Graph`'s, for the thread).
/// `reads` is a stack: a rule's reads from `start`, and a rule it pulls
/// (runs inline, `pull`) reads above them. `round`: the round this thread
/// works in. What the thread did, kept here so a pull deep in a rule can
/// add to it: `blocks`, `odd` (slots to commit one by one, their reads in
/// `odd_reads`), `ready` (slots made ready), `panic`; `stack`: the slots
/// this thread is running, outermost first. `fell`: the rule that panicked
/// with a new value kept (`PAR` until its slot is known).
struct Tls {
    reads: ManuallyDrop<Vec<Id>>, start: usize, untracking: Id, kept: ManuallyDrop<Vec<Id>>, current: Id, waits: Id, round: *const Round,
    blocks: ManuallyDrop<Vec<Block>>, odd: ManuallyDrop<Odd>, odd_reads: ManuallyDrop<Vec<Id>>, ready: ManuallyDrop<Vec<Id>>,
    panic: ManuallyDrop<Option<Box<dyn core::any::Any + Send>>>, fell: Id, stack: ManuallyDrop<Vec<Id>>,
    runs: ManuallyDrop<Vec<Live>>,
    /// The running rule was stopped (`conflict`): if it returns all the
    /// same (it caught the unwinding), what it gives is not its value.
    stopped: bool,
    /// Which of the round's threads this is.
    me: usize,
}

/// A thread that has long waited in `pull`: the slot it waits for, if it
/// still does, and the slots it is running (blocks' places and bits).
struct Waits { on: Option<(usize, u64)>, held: Vec<(usize, u64)> }

/// This thread's entry in the round's `waits`, while it waits.
struct Waiting<'a>(&'a std::sync::Mutex<Waits>);

impl<'a> Waiting<'a> {
    #[cold]
    fn new(rd: &'a Round, at: usize, bit: u64) -> Self {
        let t = unsafe { &*tls() };
        // (Those pulled may be looking at their sources, not in a run yet.)
        let held = t.runs.iter().map(|l| (l.at as usize, l.started & !l.done))
            .chain(t.stack.iter().filter_map(|&x| Some((rd.place(x)?, 1 << (slot_of(x) & 63))))).collect();
        let mine = &rd.waits[t.me];
        *mine.lock().unwrap() = Waits { on: Some((at, bit)), held };
        Waiting(mine)
    }
}

impl Drop for Waiting<'_> { fn drop(&mut self) { self.0.lock().unwrap().on = None; } }

/// A block's run in progress on this thread (`drive`), innermost last:
/// its place; the slots it holds (`taken` for it), of those started; the
/// slots settled and changed, told to the round (`fresh`, `chgd`) once,
/// when it ends, or before this thread waits (`publish`).
struct Live { at: u32, owned: u64, started: u64, done: u64, changed: u64 }

std::thread_local! {
    /// A settle's round, kept for the next on this thread.
    static ROUND: core::cell::Cell<Option<Round>> = const { core::cell::Cell::new(None) };
}

std::thread_local! {
    static TLS: UnsafeCell<Tls> = const { UnsafeCell::new(Tls::new()) };
}

impl Tls {
    const fn new() -> Tls {
        Tls {
            reads: ManuallyDrop::new(Vec::new()), start: 0, untracking: NONE, kept: ManuallyDrop::new(Vec::new()), current: NONE, waits: NONE, round: core::ptr::null(),
            blocks: ManuallyDrop::new(Vec::new()), odd: ManuallyDrop::new(Vec::new()), odd_reads: ManuallyDrop::new(Vec::new()), ready: ManuallyDrop::new(Vec::new()),
            panic: ManuallyDrop::new(None), fell: NONE, stack: ManuallyDrop::new(Vec::new()), runs: ManuallyDrop::new(Vec::new()), stopped: false, me: 0,
        }
    }
}

/// The thread's state put aside while it works in another round below a
/// rule of the first: the rule settles a context of its own, or waits for
/// the pool, and the thread takes another context's round. Back when dropped.
struct Aside(ManuallyDrop<Tls>);

impl Aside {
    #[cold]
    fn new() -> Aside { Aside(ManuallyDrop::new(unsafe { core::ptr::replace(tls(), Tls::new()) })) }
}

impl Drop for Aside {
    fn drop(&mut self) {
        // SAFETY: taken once, here.
        let inner = unsafe { core::ptr::replace(tls(), ManuallyDrop::take(&mut self.0)) };
        inner.free();
    }
}

impl Tls {
    /// Frees its lists: their destructors do not run by themselves.
    fn free(mut self) {
        // SAFETY: `self` goes, so each is dropped once.
        unsafe {
            for v in [&mut self.reads, &mut self.kept, &mut self.odd_reads, &mut self.ready, &mut self.stack] { ManuallyDrop::drop(v); }
            ManuallyDrop::drop(&mut self.blocks);
            ManuallyDrop::drop(&mut self.odd);
            ManuallyDrop::drop(&mut self.runs);
            ManuallyDrop::drop(&mut self.panic);
        }
    }
}

/// Frees the thread's state when the thread ends, where it has worked in a
/// round (`work` makes this).
struct Ends;
impl Drop for Ends {
    // SAFETY: the thread is in no round any more.
    fn drop(&mut self) { unsafe { core::ptr::replace(tls(), Tls::new()) }.free() }
}
std::thread_local! { static ENDS: Ends = const { Ends }; }

const _: () = assert!(!core::mem::needs_drop::<Tls>());

/// The thread's state. No reference to it is held across a call into a
/// rule (`untracked` reads `untracked` before and after).
#[inline(always)]
fn tls() -> *mut Tls { TLS.with(|t| t.get()) }

/// A rule met what threads may not do: stopped.
struct Conflict;

/// Whether this thread runs a rule for a settle of the context at `cx`.
pub(crate) fn settling(cx: usize) -> bool {
    let round = unsafe { (*tls()).round };
    // SAFETY: a round outlives its threads' work in it.
    !round.is_null() && unsafe { (*round).of == cx }
}

/// The rule running on this thread kept its new value and panics.
#[cold]
pub(crate) fn kept_as_it_fell() { unsafe { (*tls()).fell = PAR; } }

/// Stops the running rule (its thread catches it; no panic message).
#[cold]
pub(crate) fn conflict() -> ! {
    unsafe { (*tls()).stopped = true };
    crate::trace::stop(Box::new(Conflict))
}

/// On a thread of `settle`, the rule that ran returned: one that caught
/// its stop is stopped again here, before what it gave is kept.
#[inline(always)]
pub(crate) fn returned() { if unsafe { (*tls()).stopped } { conflict() } }

/// Whether `p` is a conflict's stop.
pub(crate) fn is_conflict(p: &crate::tasks::Caught) -> bool { p.is::<Conflict>() }

/// Stops the running rule: it read `x`, which is not fresh.
#[cold]
pub(crate) fn wait_for(x: Id) -> ! {
    unsafe { (*tls()).waits = x };
    conflict()
}

/// The running rule read `target`.
#[inline]
pub(crate) fn record(target: Id) {
    let t = unsafe { &mut *tls() };
    let srcs = &t.reads[t.start..];
    if srcs.len() <= SMALL && srcs.contains(&target) { return; }
    t.reads.push(target);
}

/// `Cx::untrack` on a thread of `settle`: the rule's reads in `f` are cut
/// when it ends (unwinding too); those of track blocks in it come back.
pub(crate) fn untrack<R>(f: impl FnOnce() -> R) -> R {
    let t = unsafe { &mut *tls() };
    let (frame, len, kept) = (t.current, t.reads.len(), t.kept.len());
    let outer = core::mem::replace(&mut t.untracking, frame);
    struct Back { outer: Id, frame: Id, len: usize, kept: usize }
    impl Drop for Back {
        fn drop(&mut self) {
            let t = unsafe { &mut *tls() };
            t.untracking = self.outer;
            t.reads.truncate(self.len);
            // The outermost untrack block of the frame: its track blocks'
            // reads come back.
            if self.outer != self.frame {
                while t.kept.len() > self.kept {
                    let x = t.kept.pop().unwrap();
                    if !t.reads[t.start..].contains(&x) { t.reads.push(x); }
                }
            }
        }
    }
    let _back = Back { outer, frame, len, kept };
    f()
}

/// `Cx::track` on a thread of `settle`: inside an untrack block of the
/// rule, `f`'s reads are kept (outside one, it is `f`).
pub(crate) fn track<R>(f: impl FnOnce() -> R) -> R {
    let t = unsafe { &mut *tls() };
    if t.untracking != t.current { return f(); }
    let start = t.reads.len();
    let outer = core::mem::replace(&mut t.untracking, NONE);
    struct Back { outer: Id, start: usize }
    impl Drop for Back {
        fn drop(&mut self) {
            let t = unsafe { &mut *tls() };
            t.untracking = self.outer;
            for i in self.start..t.reads.len() { let x = t.reads[i]; t.kept.push(x); }
        }
    }
    let _back = Back { outer, start };
    f()
}

/// Rules run on threads, of those stopped to run alone, and stopped to
/// wait for a later level: for tests.
static RAN: AtomicUsize = AtomicUsize::new(0);
static STOPS: AtomicUsize = AtomicUsize::new(0);
static WAITED: AtomicUsize = AtomicUsize::new(0);

/// Since the process started: rules run on threads, of which stopped to
/// run alone, and stopped to wait for a later level.
#[doc(hidden)]
pub fn __parallel_runs() -> (usize, usize, usize) { (RAN.load(Ordering::Relaxed), STOPS.load(Ordering::Relaxed), WAITED.load(Ordering::Relaxed)) }

/// Fewer slots than this to settle: settled by reads on this thread.
const LEAST: usize = 256;

/// Every large level on threads, not looked at first: for tests of them.
static ALWAYS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[doc(hidden)]
pub fn __always_on_threads() { ALWAYS.store(true, Ordering::Relaxed) }

/// Work for this thread, by the clock: less than this left, and waking the
/// pool costs more than it saves.
const LITTLE_NS: u64 = 60_000;
/// A cell waiting on others costs the threads some 100 ns more than a read
/// would (its count, its hand over, its commit). A rule cheaper than this
/// is not worth sharing.
const CHEAP_NS: u64 = 250;
/// The same where only a few cells are ready at a time: most threads wait.
const CHEAP_NARROW_NS: u64 = 2_500;

pub(crate) use crate::level_cuts::Work;

/// Threads for `settle`, made once and handed in. Thread `i` owns the `i`th
/// of as many equal runs of a context's blocks (by place, not by level):
/// the same blocks go to the same thread settle after settle, their
/// columns warm in its core's cache. A thread done with its run takes
/// blocks from the others' (each run's cursor on its own cache line).
pub struct Pool { pool: rayon_core::ThreadPool, threads: usize }

impl Pool {
    /// A pool of `threads` threads.
    pub fn new(threads: usize) -> Pool {
        let threads = threads.max(1);
        let pool = rayon_core::ThreadPoolBuilder::new().num_threads(threads).thread_name(|i| std::format!("settle-{i}")).build().expect("settle's threads");
        Pool { pool, threads }
    }

    /// A pool on threads the caller made: where `std::thread::spawn` is
    /// not there (wasm, whose threads are Web Workers the host starts), a
    /// `rayon_core::ThreadPoolBuilder` with its own `spawn_handler`.
    pub fn from_rayon(pool: rayon_core::ThreadPool) -> Pool {
        let threads = pool.current_num_threads().max(1);
        Pool { pool, threads }
    }

    /// How many threads.
    pub fn threads(&self) -> usize { self.threads }

    /// `f(k)` for each `k` of `0..runs`, over the pool's threads (each run a
    /// task), returning once every one has: work another crate splits
    /// itself (craft_flat's levels). A run's panic is the call's.
    pub fn run(&self, runs: usize, f: &(dyn Fn(usize) + Sync)) {
        if self.threads < 2 || runs < 2 {
            for k in 0..runs { f(k); }
            return;
        }
        self.pool.scope(|s| for k in 0..runs { s.spawn(move |_| f(k)); });
    }

    /// The process's pool of `threads` threads, made at first use (the one
    /// `settle_on(threads)` settles on).
    pub fn of(threads: usize) -> &'static Pool { Pool::shared(threads) }

    /// The index of the pool thread this runs on (`0..threads`), if on one.
    pub fn worker() -> Option<usize> { rayon_core::current_thread_index() }

    /// The process's pool of one thread per core.
    pub fn machine() -> &'static Pool { Pool::shared(std::thread::available_parallelism().map_or(1, |n| n.get())) }

    /// `f` of each of `items`, in order: in runs of at least `least` items
    /// over the pool's threads (on this thread, when there are fewer than
    /// two runs' worth or one thread). Pure work, for a rule to split what
    /// it computes from values it read: `f` reads no cell (a context is
    /// not `Sync`, so `f` cannot hold one).
    pub fn map<T: Sync, R: Send>(&self, items: &[T], least: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
        let runs = self.runs(items.len(), least);
        if runs < 2 {
            return items.iter().map(f).collect();
        }
        let per = items.len().div_ceil(runs);
        let mut out: Vec<R> = Vec::with_capacity(items.len());
        let f = &f;
        self.pool.scope(|s| {
            // The spare capacity in runs of `per`, as `items` is: run `k`
            // writes every place of its part (the zip is as long as both).
            for (ins, outs) in items.chunks(per).zip(out.spare_capacity_mut()[..items.len()].chunks_mut(per)) {
                s.spawn(move |_| for (i, o) in ins.iter().zip(outs) { o.write(f(i)); });
            }
        });
        // SAFETY: the parts are `items.len()` places in all, each written
        // by its run, and the scope returned: every run ended. A run that
        // panicked made the scope panic before this (what the others
        // wrote then leaks, never read).
        unsafe { out.set_len(items.len()) };
        out
    }

    /// [`map`](Self::map) with state per run: `init` makes it once per
    /// run (a buffer, a parser), and `f` takes it with each item, so a run
    /// allocates once, not once per item.
    pub fn map_with<T: Sync, S, R: Send>(&self, items: &[T], least: usize, init: impl Fn() -> S + Sync, f: impl Fn(&mut S, &T) -> R + Sync) -> Vec<R> {
        let runs = self.runs(items.len(), least);
        if runs < 2 {
            let mut state = init();
            return items.iter().map(|i| f(&mut state, i)).collect();
        }
        let per = items.len().div_ceil(runs);
        let lengths: Vec<usize> = items.chunks(per).map(|c| c.len()).collect();
        let mut out = Vec::with_capacity(items.len());
        self.fill(&mut out, &lengths, |k, part| {
            let mut state = init();
            for i in &items[k * per..k * per + lengths[k]] { part.push(f(&mut state, i)); }
        });
        out
    }

    /// Tasks of uneven sizes on the pool's threads: `f` spawns them on
    /// the [`Spawner`] it is handed (each may spawn more), and the call
    /// returns when every one has. They may borrow what outlives the call
    /// (disjoint `&mut` parts of one slice, each moved into its task). A
    /// task's panic is the call's.
    pub fn scope<'s, R: Send>(&self, f: impl FnOnce(&Spawner<'_, 's>) -> R + Send) -> R {
        self.pool.scope(|s| f(&Spawner { scope: s }))
    }

    /// Appends to `out`, in parallel, a part per entry of `lengths`, in
    /// order: run `k` fills part `k`, room for exactly `lengths[k]` values,
    /// with [`Part::push`]. Each run writes its own range of `out`, with no
    /// copy after and no unsafe code at the caller. A part left short (or
    /// pushed past) panics, once every run is done, and `out` is as it
    /// was (a part left short has its values dropped; a run that panics
    /// drops its own, and the others' leak).
    pub fn fill<T: Send>(&self, out: &mut Vec<T>, lengths: &[usize], f: impl Fn(usize, &mut Part<'_, T>) + Sync) {
        let total: usize = lengths.iter().sum();
        out.reserve(total);
        let base = out.len();
        let mut filled = alloc::vec![0usize; lengths.len()];
        {
            let mut rest = &mut out.spare_capacity_mut()[..total];
            let mut parts = Vec::with_capacity(lengths.len());
            for &n in lengths {
                let (a, b) = core::mem::take(&mut rest).split_at_mut(n);
                parts.push(Part { room: a, len: 0 });
                rest = b;
            }
            let f = &f;
            if self.threads < 2 || lengths.len() < 2 {
                for ((k, mut part), done) in parts.into_iter().enumerate().zip(filled.iter_mut()) {
                    f(k, &mut part);
                    *done = part.len;
                    core::mem::forget(part);
                }
            } else {
                self.pool.scope(|s| {
                    for ((k, mut part), done) in parts.into_iter().enumerate().zip(filled.iter_mut()) {
                        s.spawn(move |_| {
                            // A panicking run drops what it wrote (the
                            // part's own drop); the scope then panics.
                            f(k, &mut part);
                            *done = part.len;
                            core::mem::forget(part);
                        });
                    }
                });
            }
        }
        if filled.iter().zip(lengths).any(|(a, b)| a != b) {
            // Drop what was written, part by part, then fail.
            let mut at = base;
            for (&n, &w) in lengths.iter().zip(&filled) {
                for slot in &mut out.spare_capacity_mut()[at - base..at - base + w] {
                    // SAFETY: the run wrote its part's first `w` places.
                    unsafe { slot.assume_init_drop() }
                }
                at += n;
            }
            panic!("Pool::fill: a part was not filled to its length");
        }
        // SAFETY: every part was filled to its length (checked above), and
        // the parts are the `total` places after `base`, in order.
        unsafe { out.set_len(base + total) };
    }

    /// How many runs `n` items of at least `least` each make on this pool:
    /// below two, they are done on the calling thread.
    fn runs(&self, n: usize, least: usize) -> usize {
        if self.threads < 2 { return 1; }
        (n / least.max(1)).min(self.threads * 4)
    }

    /// `f(slot, &mut out[slot])` for each of `slots`, which go up strictly,
    /// in runs over the pool: `out` cut where a run's slots begin
    /// (`split_at_mut`), so each run holds the part its slots are in. No
    /// unsafe code: slots that do not go up, or past `out`, panic.
    ///
    /// For a level of a slot column (a tree's depth, gathered in slot
    /// order) written in place: no values gathered and written after.
    pub fn each_sorted<T: Send>(&self, slots: &[u32], out: &mut [T], least: usize, f: impl Fn(u32, &mut T) + Sync) {
        let runs = self.runs(slots.len(), least);
        if runs < 2 {
            for &s in slots { f(s, &mut out[s as usize]); }
            return;
        }
        let per = slots.len().div_ceil(runs);
        let f = &f;
        self.pool.scope(|sc| {
            let mut rest = out;
            // Where `rest` starts in `out`.
            let mut at = 0usize;
            for run in slots.chunks(per) {
                let first = run[0] as usize;
                let end = run[run.len() - 1] as usize + 1;
                let skip = first.checked_sub(at).expect("slots go up");
                let (_, tail) = core::mem::take(&mut rest).split_at_mut(skip);
                let (part, tail) = tail.split_at_mut(end.checked_sub(first).expect("slots go up"));
                rest = tail;
                at = end;
                sc.spawn(move |_| for &s in run { f(s, &mut part[(s as usize).checked_sub(first).expect("slots go up")]); });
            }
        });
    }

    /// `f(slot, &mut out[slot])` for each of `slots`, in any order, in runs
    /// over the pool: each run writes through `out`'s address. Each slot is
    /// checked to be in `out`.
    ///
    /// # Safety
    ///
    /// `slots` are pairwise distinct. Then no two runs, nor two calls of
    /// one run, are handed the same place: the runs are a partition of
    /// `slots`' positions, and distinct positions hold distinct slots
    /// (`verus/scatter.rs`, `distinct_runs_disjoint`). A slot twice would
    /// hand two threads one `&mut`.
    pub unsafe fn each_distinct<T: Send>(&self, slots: &[u32], out: &mut [T], least: usize, f: impl Fn(u32, &mut T) + Sync) {
        let runs = self.runs(slots.len(), least);
        let len = out.len();
        if runs < 2 {
            for &s in slots { f(s, &mut out[s as usize]); }
            return;
        }
        let per = slots.len().div_ceil(runs);
        let base = Places(out.as_mut_ptr());
        let f = &f;
        self.pool.scope(|sc| {
            for run in slots.chunks(per) {
                sc.spawn(move |_| {
                    let base = base;
                    for &s in run {
                        assert!((s as usize) < len, "slot {s} past the column ({len})");
                        // SAFETY: in `out` (checked); `out` is borrowed
                        // mutably for the whole call, and no other run nor
                        // call is handed `s` (the caller's distinct slots).
                        f(s, unsafe { &mut *base.0.add(s as usize) });
                    }
                });
            }
        });
    }

    /// [`Pool::each_distinct`] with its condition checked first (a bit per
    /// place of `out`): `false`, doing nothing, where a slot repeats or is
    /// past `out`.
    pub fn each_distinct_checked<T: Send>(&self, slots: &[u32], out: &mut [T], least: usize, f: impl Fn(u32, &mut T) + Sync) -> bool {
        let mut seen = alloc::vec![0u64; out.len().div_ceil(64)];
        for &s in slots {
            let (w, b) = (s as usize / 64, 1u64 << (s % 64));
            if s as usize >= out.len() || seen[w] & b != 0 { return false; }
            seen[w] |= b;
        }
        // SAFETY: each slot was seen once (the bits above).
        unsafe { self.each_distinct(slots, out, least, f) };
        true
    }

    /// A pool of `threads` threads for the process, made at first use: one
    /// per size, found by the size (no lock once made).
    fn shared(threads: usize) -> &'static Pool {
        const SIZES: usize = 256;
        static POOLS: [std::sync::OnceLock<Pool>; SIZES] = [const { std::sync::OnceLock::new() }; SIZES];
        let threads = threads.clamp(1, SIZES - 1);
        POOLS[threads].get_or_init(|| Pool::new(threads))
    }
}


/// Where [`Pool::scope`]'s tasks are spawned.
pub struct Spawner<'p, 's> { scope: &'p rayon_core::Scope<'s> }

impl<'s> Spawner<'_, 's> {
    /// Runs `f` on the pool, before the scope's call returns.
    pub fn spawn(&self, f: impl FnOnce(&Spawner<'_, 's>) + Send + 's) {
        self.scope.spawn(move |s| f(&Spawner { scope: s }))
    }
}

/// A run's part of [`Pool::fill`]: room for a fixed number of values,
/// filled in order.
pub struct Part<'a, T> { room: &'a mut [core::mem::MaybeUninit<T>], len: usize }

impl<T> Part<'_, T> {
    /// Puts `v` next. Past the part's room, panics.
    #[inline]
    pub fn push(&mut self, v: T) {
        assert!(self.len < self.room.len(), "Pool::fill: pushed past a part's length");
        self.room[self.len].write(v);
        self.len += 1;
    }
    /// How many values it holds.
    pub fn len(&self) -> usize { self.len }
    /// Whether it holds none.
    pub fn is_empty(&self) -> bool { self.len == 0 }
    /// How many values it takes.
    pub fn capacity(&self) -> usize { self.room.len() }
    fn drop_written(&mut self) {
        for slot in &mut self.room[..self.len] {
            // SAFETY: the first `len` places were written by `push`.
            unsafe { slot.assume_init_drop() }
        }
        self.len = 0;
    }
}

/// A part dropped by a panicking run drops what it wrote; a run that
/// returns forgets its part (`fill` keeps or drops its values).
impl<T> Drop for Part<'_, T> {
    fn drop(&mut self) { self.drop_written() }
}

/// A column's address, handed to the runs of [`Pool::each_distinct`].
struct Places<T>(*mut T);
impl<T> Clone for Places<T> { fn clone(&self) -> Self { *self } }
impl<T> Copy for Places<T> {}
// SAFETY: a run reaches only the places of its own slots through it (see
// `each_distinct`), of a `T: Send` column borrowed mutably by the call.
unsafe impl<T: Send> Send for Places<T> {}
unsafe impl<T: Send> Sync for Places<T> {}

/// A run's cursor, alone on its cache line.
#[repr(align(64))]
struct Cursor(AtomicUsize);

/// A block done: slots settled (`done`: their dirty and check marks to
/// clear), of which run (`ran`: they hold a value), of which changed with
/// readers to tell (`tell`; of an effect family, changed: to deliver).
/// `changed`: all that changed, for the diagnostics.
struct Block { fam: u32, block: u32, done: u64, ran: u64, tell: u64, #[cfg(feature = "diagnostics")] changed: u64 }

/// A claimed block's run: the slots left (`todo`), and those settled,
/// run, and changed with readers to tell (`Block`); kept across a stop.
pub(crate) struct Run {
    todo: u64, done: u64, ran: u64, changed: u64, dirty: u64, present: u64,
    /// Slots whose one source is in a family always fresh (inputs, state,
    /// collections): ready, and the same sources if they read just it.
    fresh: u64,
    /// The block's sources words (`fresh`'s), when it is whole.
    srcs: *const [u64; 64],
    /// Slots known ready though a source is still marked (settled this
    /// round), or to run regardless (pulled).
    known: u64,
    /// Slots this run has taken (claimed in the round).
    taken: u64,
}

/// The bits of `words` for which `f(hi, lo)` holds, `f` of a word's halves:
/// 32-bit compares, which every x86-64 has in vectors (64-bit ones need
/// SSE4.1), eight words at a time into a byte, no branch.
#[inline(always)]
fn mask(words: &[u64; 64], f: impl Fn(u32, u32) -> bool) -> u64 {
    let mut m = 0u64;
    for (k, eight) in words.chunks_exact(8).enumerate() {
        let mut b = 0u8;
        for (j, &w) in eight.iter().enumerate() { b |= (f((w >> 32) as u32, w as u32) as u8) << j; }
        m |= (b as u64) << (k * 8);
    }
    m
}

/// A whole block's 64 words of a per-slot column, if the block is whole.
#[inline(always)]
fn words(col: &Col<u64>, block: u32) -> Option<&[u64; 64]> {
    let base = (block as usize) << 6;
    col.0.get(base..base + 64).map(|w| w.try_into().expect("64 words"))
}

/// The slots of a claimed block to commit one by one.
pub(crate) type Odd = Vec<(Id, u8, u32)>;

/// A slot to commit one by one: its outcome and where its reads end.
const NEW_SOURCES: u8 = 0;
/// Stopped at a cell not fresh: its reads so far and that cell kept.
const WAITS_FOR: u8 = 1;
/// To run alone after the commit.
const STOPPED: u8 = 2;

/// What a thread did.
struct Done { blocks: Vec<Block>, odd: Vec<(Id, u8, u32)>, reads: Vec<Id>, panic: Option<Box<dyn core::any::Any + Send>>, fell: Id }

/// The context, to hand to threads: they only read the graph (`gr`), and
/// write the values of the blocks they claim.
struct Shares<B: Brand>(*const Cx<Shared, B>);
// SAFETY: a `Cx<Shared>` holds `Send + Sync` values and `Send` rules (one
// thread runs a slot's rule); while threads hold this, `settle` keeps the
// graph from being written (`running == PAR`).
unsafe impl<B: Brand> Send for Shares<B> {}
unsafe impl<B: Brand> Sync for Shares<B> {}

impl<B: Brand> Shares<B> {
    /// The context. SAFETY: as `Shares`': while threads hold it, the graph
    /// is not written.
    fn get(&self) -> &Cx<Shared, B> { unsafe { &*self.0 } }
}

/// What a settle is to bring up to date.
#[derive(Clone, Copy)]
enum Settle<'a> {
    /// Every derived cell and member.
    All,
    /// The effects waiting, and what they read.
    Effects,
    /// These, and what they read.
    These(&'a [Id]),
}

/// How a level is best settled (`look`): on the threads, or on this one, a
/// block of slots at a time or by reads.
enum How { Threads, Blocks, Reads }

impl<B: Brand> Cx<Shared, B> {
    /// Brings every derived cell up to date (those no one has read yet as
    /// well: cells are pure, so only work is wasted), running each level's
    /// rules on the machine's threads. Values are those reads would give.
    /// Effects are not delivered (`flush`). For what the effects need, and
    /// no more, [`flush_in`](Self::flush_in); for what some cells do,
    /// [`settle_for`](Self::settle_for).
    ///
    /// The threads help where there are many cells, and heavy or
    /// independent ones. A few rules are timed first: too little to do, or
    /// cheap rules that wait on each other, and this thread does it alone.
    pub fn settle(&mut self) {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        self.settle_on(threads);
    }

    /// `settle` on `threads` threads: a pool of that many for the process
    /// (one: this thread).
    pub fn settle_on(&mut self, threads: usize) { self.settle_with(Self::pool_of(threads), LEAST, Settle::All) }

    /// `settle` on `pool`'s threads.
    pub fn settle_in(&mut self, pool: &Pool) { self.settle_with(Some(pool), LEAST, Settle::All) }

    /// Brings `cells` up to date on `pool`'s threads, and what they read, and
    /// nothing else: where [`settle_in`](Self::settle_in) would compute cells
    /// nobody is about to read.
    ///
    /// ```
    /// use craft_planes::{Pool, root_shared};
    /// root_shared(|cx| {
    ///     let x = cx.input(2u64);
    ///     let parts: Vec<_> = (0..1000).map(|i| cx.derive(move |cx| cx[x] * i)).collect();
    ///     let (of, unused) = (parts.clone(), cx.derive(move |cx| -> u64 { panic!("nobody asked: {}", cx[x]) }));
    ///     let total = cx.derive(move |cx| of.iter().map(|p| cx[*p]).sum::<u64>());
    ///     cx.settle_for(&Pool::new(4), [total]);
    ///     assert_eq!(cx[total], 2 * 499_500);
    /// #   let _ = unused;
    /// });
    /// ```
    pub fn settle_for<T, H: Under<B>>(&mut self, pool: &Pool, cells: impl IntoIterator<Item = Derived<T, H>>) {
        let cells: Vec<Id> = cells.into_iter().map(|c| c.of(self)).collect();
        self.settle_with(Some(pool), LEAST, Settle::These(&cells));
        // (Few, or stopped: what is left is a read's to do.)
        for x in cells { if !self.held_outside(x) { self.settle_one(x); } }
    }

    /// `flush` with the effects' computes on `pool`'s threads: each round
    /// settles the pending effects there, and the derived cells they read (an
    /// effect's compute is pure, as a rule), then delivers on this thread, in
    /// creation order, as `flush` does. Nothing is written between the
    /// computes and the deliveries. An effect whose source a delivery of the
    /// round before its own wrote back may be given the value it has once
    /// more, where `flush` would pass over it; otherwise the deliveries are
    /// `flush`'s.
    pub fn flush_in(&mut self, pool: &Pool) { self.flush_with(Some(pool), LEAST) }

    /// `settle_on`, levels of `least` slots or more on threads: for tests.
    #[doc(hidden)]
    pub fn __settle_with(&mut self, threads: usize, least: usize) { self.settle_with(Self::pool_of(threads), least, Settle::All) }

    /// `flush_in`, levels of `least` slots or more on threads: for tests.
    #[doc(hidden)]
    pub fn __flush_with(&mut self, threads: usize, least: usize) { self.flush_with(Self::pool_of(threads), least) }

    fn pool_of(threads: usize) -> Option<&'static Pool> { (threads > 1).then(|| Pool::shared(threads)) }

    fn flush_with(&mut self, pool: Option<&Pool>, least: usize) {
        #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
        self.reload_at_boundary();
        #[cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]
        self.auto_boundary();
        // A cell whose rule panics on a thread is left as it was: an effect
        // reading it panics when it is delivered, as `flush`'s would.
        // A resource about to ask holds the cells over its question from then
        // on: a round with one is `flush`'s, so that they keep their values.
        self.flush_rounds(|cx| if !cx.asks() && catch_unwind(AssertUnwindSafe(|| cx.settle_with(pool, least, Settle::Effects))).is_err() { cx.reset_frames(); });
    }

    /// Whether a resource may ask in the round to come.
    fn asks(&mut self) -> bool {
        let g = self.g.get_mut();
        g.tasks.drivers.iter().any(|&x| { let m = &g.fams[fam_of(x) as usize].marks; m.get(DIRTY, slot_of(x)) || m.get(CHECK, slot_of(x)) })
    }

    fn settle_with(&mut self, pool: Option<&Pool>, least: usize, what: Settle<'_>) {
        self.unlend();
        // A parallel flush already polled before its first round. Standalone
        // settling must also install queued patches before workers start.
        #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
        if !matches!(what, Settle::Effects) { self.reload_at_boundary(); }
        #[cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]
        if !matches!(what, Settle::Effects) { self.auto_boundary(); }
        let mut level = Vec::new();
        let mut settled = Vec::new();
        // The last settle's round, its words all back to zero: kept, so a
        // flush does not allocate and zero a word per slot again. (One a
        // panic left is dropped with it.)
        let mut round = ROUND.take().unwrap_or_else(Round::new);
        // Tests that name a least level want the threads.
        let mut look = least == LEAST && !ALWAYS.load(Ordering::Relaxed);
        // In a rule of another context on a thread of its settle: on this
        // thread (the pool's others may be waiting for that rule).
        let mut pool = pool.filter(|_| unsafe { (*tls()).round }.is_null());
        // Each round takes every marked slot: slots run as their sources in
        // the round settle, a rule reading one not settled yet runs it there
        // (`pull`). What stops (a read of another kind of cell, a rule that
        // made a member) is left for the next round.
        let mut moves = 0;
        loop {
            // A `which` whose choice moved marks its two members first, as
            // a read from outside rules would. (More rounds of that than
            // there are choices: they move each other. Left to reads.)
            if self.settle_whiches() { moves += 1; }
            if moves > self.gr().whiches.len() + 1 { break; }
            level.clear();
            let (mut n, _) = self.level(&mut level, what);
            if self.gr().has_async && self.holds_open() { n = self.leave_held(&mut level); }
            if n == 0 { break; }
            if n < least {
                // Few: reads settle them, each pulling what it needs.
                self.settle_by_reads(&level);
                break;
            }
            if look && pool.is_some() {
                look = false;
                match self.look(&mut level, n) {
                    How::Threads => {}
                    How::Blocks => pool = None,
                    How::Reads => { self.settle_by_reads(&level); break; }
                }
                // A rule run while looking settled the cells it read as well.
                // They leave the level: a round settles what is stale at its
                // start (one that is not has no place in its readers' counts).
                let g = self.gr();
                level.retain_mut(|w| {
                    let b = &g.fams[w.fam as usize].marks.blocks[w.block as usize];
                    w.bits &= b[DIRTY] ^ b[CHECK];
                    w.bits != 0
                });
                if level.is_empty() { continue; }
            }
            settled.clear();
            // Nothing moved (slots waiting on each other: a cycle a read
            // will report): left to reads.
            if !self.run_level(&level, pool, &mut settled, &mut round) { break; }
        }
        ROUND.set(Some(round));
    }

    /// Takes the cells under an open hold off a level, those with a value:
    /// it is what they show until the hold ends. How many are left.
    #[cold]
    fn leave_held(&self, level: &mut Vec<Work>) -> usize {
        let under = self.under_holds();
        let g = self.gr();
        level.retain_mut(|w| {
            visit_bits(w.block, w.bits & g.fams[w.fam as usize].marks.blocks[w.block as usize][PRESENT], |s| if under.contains(&id(w.fam, s)) { w.bits &= !(1 << (s & 63)); });
            w.bits != 0
        });
        level.iter().map(|w| w.bits.count_ones() as usize).sum()
    }

    /// Settles a level on this thread, a read at a time.
    fn settle_by_reads(&mut self, level: &[Work]) {
        for w in level {
            let mut b = w.bits;
            while b != 0 {
                let s = w.block << 6 | b.trailing_zeros();
                b &= b - 1;
                self.settle_one(id(w.fam, s));
            }
        }
    }

    /// How a level of `n` slots is best settled. Runs a few of those ready on
    /// this thread, on the clock (they leave the level): what is left is
    /// worth the threads if there is enough of it, and, where slots wait on
    /// each other, if a rule costs more than handing it over does.
    fn look(&mut self, level: &mut [Work], n: usize) -> How {
        let start = std::time::Instant::now();
        let (mut ran, mut ready_now, mut looked) = (0u64, 0u64, 0u64);
        // The clock when it was last read, and how many had run.
        let (mut ns, mut timed) = (0u64, 1u64);
        // Ones ready past the first few are only counted.
        const RUN: u64 = 64;
        const WIDE: u64 = 256;
        'slots: for w in level.iter_mut() {
            let mut b = w.bits;
            while b != 0 {
                let bit = b & b.wrapping_neg();
                b &= b - 1;
                let x = id(w.fam, w.block << 6 | bit.trailing_zeros());
                looked += 1;
                if ready(self.gr(), x) == Some(true) {
                    if ran < RUN && ns < LITTLE_NS / 4 {
                        self.settle_one(x);
                        w.bits &= !bit;
                        ran += 1;
                        // The clock at 1, 2, 4, …: a look at it costs a cheap rule.
                        if ran.is_power_of_two() { (ns, timed) = (start.elapsed().as_nanos() as u64, ran); }
                    } else { ready_now += 1; }
                }
                if ready_now >= WIDE || looked >= 4 * (RUN + WIDE) { break 'slots; }
            }
        }
        // (None ready: the threads find out why.)
        if ran == 0 { return How::Threads; }
        let cost = ns / timed;
        // Whether slots wait on each other: some from all over the level (its
        // start may be a wide first layer).
        let (g, mut ready_there, mut seen) = (self.gr(), 0u64, 0u64);
        for w in level.iter().step_by(level.len().div_ceil(64)) {
            let mut b = w.bits;
            for _ in 0..8 {
                if b == 0 { break; }
                seen += 1;
                ready_there += (ready(g, id(w.fam, w.block << 6 | b.trailing_zeros())) == Some(true)) as u64;
                b &= b - 1;
            }
        }
        let waits = ready_there * 2 < seen;
        if cost * (n as u64 - ran) < LITTLE_NS { return if waits { How::Reads } else { How::Blocks }; }
        // Mostly ready: blocks of slots, a thread each.
        if !waits { return How::Threads; }
        if cost < if ready_now < 16 { CHEAP_NARROW_NS } else { CHEAP_NS } { How::Reads } else { How::Threads }
    }

    /// Brings slot `x` up to date on this thread; whether it is now. A rule
    /// that stops (an async cell with no answer) stays dirty; an effect
    /// waits for an answer.
    fn settle_one(&mut self, x: Id) -> bool {
        if !self.g.get_mut().has_async { self.refresh(x); return true; }
        if self.try_read(|cx| cx.refresh(x)).is_some() { return true; }
        if self.gr().fams[fam_of(x) as usize].kind == Kind::Effect { self.effect_waits(x, false); }
        false
    }

    /// Gathers every derived slot and member marked dirty or check, a word
    /// at a time (or only what effects or some cells wait for, and those):
    /// how many, and how many blocks there are in all.
    fn level(&self, level: &mut Vec<Work>, what: Settle<'_>) -> (usize, u32) {
        match what {
            Settle::All => {}
            Settle::Effects => return self.wanted(level, None),
            Settle::These(cells) => return self.wanted(level, Some(cells)),
        }
        let (mut n, mut at) = (0, 0u32);
        let g = self.gr();
        for f in 0..g.fams.len() as u32 {
            let fam = &g.fams[f as usize];
            if !matches!(fam.kind, Kind::Derived | Kind::Member) { continue; }
            for (w, b) in fam.marks.blocks.iter().enumerate() {
                // Dirty or check, not both (dead).
                let bits = (b[DIRTY] | b[CHECK]) & !(b[DIRTY] & b[CHECK]);
                if bits != 0 {
                    n += bits.count_ones() as usize;
                    level.push(Work { fam: f, block: w as u32, at: at + w as u32, bits });
                }
            }
            at += fam.marks.blocks.len() as u32;
        }
        (n, at)
    }

    /// The level of a flush: the effects marked dirty or check (or, of
    /// `settle_for`, its `cells`), and what of their sources is, and theirs. A cell no effect reads is left for
    /// whoever reads it. (What an effect turns out to read besides is the
    /// next round's: it waits for it.)
    fn wanted(&self, level: &mut Vec<Work>, cells: Option<&[Id]>) -> (usize, u32) {
        let g = self.gr();
        let mut base = Vec::with_capacity(g.fams.len());
        let mut at = 0u32;
        for fam in g.fams.0.iter() { base.push(at); at += fam.marks.blocks.len() as u32; }
        let mut seen = alloc::vec![0u64; at as usize];
        let mut stack: Vec<Id> = Vec::new();
        for &x in cells.unwrap_or(&[]) {
            let (f, w, bit) = (fam_of(x), slot_of(x) >> 6, 1u64 << (slot_of(x) & 63));
            let b = &g.fams[f as usize].marks.blocks[w as usize];
            let word = &mut seen[(base[f as usize] + w) as usize];
            if (b[DIRTY] ^ b[CHECK]) & bit != 0 && *word & bit == 0 { *word |= bit; stack.push(x); }
        }
        for f in 0..if cells.is_some() { 0 } else { g.fams.len() as u32 } {
            let fam = &g.fams[f as usize];
            if fam.kind != Kind::Effect { continue; }
            for (w, b) in fam.marks.blocks.iter().enumerate() {
                let bits = b[DIRTY] ^ b[CHECK];
                seen[base[f as usize] as usize + w] = bits;
                visit_bits(w as u32, bits, |s| stack.push(id(f, s)));
            }
        }
        while let Some(x) = stack.pop() {
            for &src in Self::sources_of(g, x) {
                let (f, w, bit) = (fam_of(src), slot_of(src) >> 6, 1u64 << (slot_of(src) & 63));
                let b = &g.fams[f as usize].marks.blocks[w as usize];
                let word = &mut seen[(base[f as usize] + w) as usize];
                if (b[DIRTY] ^ b[CHECK]) & bit == 0 || *word & bit != 0 { continue; }
                *word |= bit;
                if (slot_of(src) as usize) < g.fams[f as usize].sources.len() { stack.push(src); }
            }
        }
        let mut n = 0;
        for f in 0..g.fams.len() as u32 {
            let fam = &g.fams[f as usize];
            if !matches!(fam.kind, Kind::Derived | Kind::Member | Kind::Effect) { continue; }
            for w in 0..fam.marks.blocks.len() as u32 {
                let at = base[f as usize] + w;
                let bits = seen[at as usize];
                if bits == 0 { continue; }
                n += bits.count_ones() as usize;
                level.push(Work { fam: f, block: w, at, bits });
            }
        }
        (n, at)
    }

    /// Runs a level on `pool`'s threads (on this one without), then commits
    /// it; whether anything was settled. A round: each slot of the level
    /// waits for its sources in the level, and runs once they are settled,
    /// on whichever thread settled the last (or one that steals it): no
    /// barrier between a slot and its readers.
    fn run_level(&mut self, level: &[Work], pool: Option<&Pool>, settled: &mut Vec<(u32, u32, u64)>, round: &mut Round) -> bool {
        let threads = pool.map_or(1, |p| p.threads);
        let (claims, alone, total) = self.prepare(level, round, pool, threads);
        round.of = (self as *const Self).addr();
        let outer = core::mem::replace(&mut self.g.get_mut().running, PAR);
        let cx = Shares(self as *const Self);
        // Few blocks for the threads (heavy rules, as a rule): claims of
        // eight slots, so no thread is left with the last whole block.
        let split: Vec<Work>;
        let claims = if threads > 1 && claims.len() < threads * 8 {
            split = claims.iter().flat_map(|w| {
                let mut b = w.bits;
                core::iter::from_fn(move || {
                    if b == 0 { return None; }
                    let mut piece = 0u64;
                    for _ in 0..8 { if b == 0 { break; } let low = b & b.wrapping_neg(); piece |= low; b &= b - 1; }
                    Some(Work { bits: piece, ..*w })
                })
            }).collect();
            split
        } else { claims };
        // Thread `i`'s run: the claims placed in the `i`th part. Verified
        // as shipped (`level_cuts`): rising, from 0 to the claims' length,
        // each the first of its part (claims by rising place, each below
        // `total`).
        debug_assert!(claims.windows(2).all(|w| w[0].at <= w[1].at) && claims.iter().all(|w| w.at < total));
        let cuts: Vec<usize> = crate::level_cuts::cuts(&claims, total, threads);
        let cursors: Vec<Cursor> = cuts[..threads].iter().map(|&c| Cursor(AtomicUsize::new(c))).collect();
        let r: &Round = round;
        // Each thread's result, in thread order: the round's, recombined.
        let done = match pool {
            None => alloc::vec![work(&cx, &claims, &cuts, &cursors, r, 0)],
            Some(p) => p.pool.broadcast(|t| work(&cx, &claims, &cuts, &cursors, r, t.index())),
        };
        self.g.get_mut().running = outer;
        let moved = self.commit(done, settled, round, level, alone);
        // The round's words back to zero, for the next.
        for w in level {
            let at = (round.base[w.fam as usize] + w.block) as usize;
            round.inlvl[at] = 0;
            *round.fresh[at].get_mut() = 0;
            *round.chg[at].get_mut() = 0;
            *round.taken[at].get_mut() = 0;
            *round.chgd[at].get_mut() = 0;
            *round.stuck[at].get_mut() = 0;
        }
        // Only the slots given a count (those ready at the start never are).
        for &(at, bits) in &round.counted {
            let mut b = bits;
            while b != 0 { *round.count[(at as usize) << 6 | b.trailing_zeros() as usize].get_mut() = 0; b &= b - 1; }
        }
        round.counted.clear();
        moved
    }

    /// A round's start: each family's place, the level's slots in the round,
    /// and each one's sources in the round still to settle. The slots with
    /// none, by block (the claims, by rising place); those to run alone
    /// (a source of another kind not fresh, or disposed); the blocks in
    /// all.
    fn prepare(&self, level: &[Work], round: &mut Round, pool: Option<&Pool>, threads: usize) -> (Vec<Work>, Vec<Id>, u32) {
        let g = self.gr();
        round.base.clear();
        let mut total = 0u32;
        for f in 0..g.fams.len() { round.base.push(total); total += g.fams[f].marks.blocks.len() as u32; }
        round.base.push(total);
        let t = total as usize;
        if round.inlvl.len() < t {
            round.inlvl.resize(t, 0);
            round.fresh.resize_with(t, || AtomicU64::new(0));
            round.chg.resize_with(t, || AtomicU64::new(0));
            round.count.resize_with(t << 6, || AtomicU32::new(0));
            round.taken.resize_with(t, || AtomicU64::new(0));
            round.chgd.resize_with(t, || AtomicU64::new(0));
            round.stuck.resize_with(t, || AtomicU64::new(0));
        }
        // One queue a thread (a kept round may have had more threads).
        round.queues.resize_with(threads, || std::sync::Mutex::new(Vec::new()));
        round.lens.clear();
        round.lens.resize_with(threads, || Cursor(AtomicUsize::new(0)));
        round.waits.resize_with(threads, || std::sync::Mutex::new(Waits { on: None, held: Vec::new() }));
        round.idle.clear();
        round.idle.resize_with(threads, || Cursor(AtomicUsize::new(1)));
        for w in level { round.inlvl[(round.base[w.fam as usize] + w.block) as usize] = w.bits; }
        // Each slot's sources in the round: on the pool's threads for a
        // large round (they only read the graph, and write the counts of
        // their own share), the shares' results in order.
        // The slots reading one cell of an always fresh family are ready, a
        // block at a time; the rest are counted, on the pool's threads if
        // many (they only read the graph, and write their own counts).
        let mut claims = Vec::new();
        let mut rest = Vec::new();
        let mut n = 0usize;
        for w in level {
            let fed = w.bits & fed(g, w);
            let at = round.base[w.fam as usize] + w.block;
            if fed != 0 { claims.push(Work { fam: w.fam, block: w.block, at, bits: fed }); }
            if w.bits & !fed != 0 { rest.push(Work { fam: w.fam, block: w.block, at, bits: w.bits & !fed }); n += (w.bits & !fed).count_ones() as usize; }
        }
        let r: &Round = round;
        let parts: Vec<(Vec<Work>, Vec<Id>, Vec<(u32, u64)>)> = match pool {
            Some(p) if n >= 4096 && threads > 1 => {
                let cx = Shares(self as *const Self);
                let rest = &rest;
                p.pool.broadcast(|t| {
                    let (lo, hi) = (rest.len() * t.index() / threads, rest.len() * (t.index() + 1) / threads);
                    // SAFETY: as `work`'s: the graph is only read.
                    count_sources(cx.get().gr(), r, &rest[lo..hi])
                })
            }
            _ => alloc::vec![count_sources(g, r, &rest)],
        };
        let mut alone = Vec::new();
        for (c, a, k) in parts { claims.extend(c); alone.extend(a); round.counted.extend(k); }
        claims.sort_unstable_by_key(|w| w.at);
        // A block both fed and counted: one claim (rising, distinct places).
        claims.dedup_by(|b, a| if a.at == b.at { a.bits |= b.bits; true } else { false });
        (claims, alone, total)
    }

    /// Commits what the threads did, as runs on one thread would have.
    fn commit(&mut self, mut done: Vec<Done>, settled: &mut Vec<(u32, u32, u64)>, round: &Round, level: &[Work], alone: Vec<Id>) -> bool {
        let mut moved = false;
        let (mut ran, mut waited) = (0, 0);
        let mut stopped = alone;
        let mut panic = None;
        for d in &mut done {
            // The slots whose sources change.
            let mut from = 0usize;
            for &(x, outcome, end) in &d.odd {
                let reads = &d.reads[from..end as usize];
                from = end as usize;
                // Started and stopped: it was to run (dirty, a source
                // changed, or pulled), and still is. Marked check, it could
                // pass for clean: its reads so far, which become its sources,
                // may hold a changed cell it never read before. (Marked, not
                // raised: an effect waiting for an answer, stopped again,
                // has no new turn.)
                self.g.get_mut().fams[fam_of(x) as usize].marks.dirty(slot_of(x));
                if outcome == STOPPED { stopped.push(x); continue; }
                let g = self.g.get_mut();
                let start = g.reads.len();
                g.reads.extend_from_slice(reads);
                self.reconcile(x, start);
                if outcome == WAITS_FOR { waited += 1; }
                moved = true;
            }
            // The readers of what changed; effects that changed, to deliver.
            for b in &d.blocks {
                // Changed with no reader to tell too.
                #[cfg(feature = "diagnostics")]
                visit_bits(b.block, b.changed, |s| self.g.get_mut().diagnostics.changed(id(b.fam, s)));
                if self.gr().fams[b.fam as usize].kind == Kind::Effect {
                    self.g.get_mut().fams[b.fam as usize].marks.blocks[b.block as usize][DELIVER] |= b.tell;
                    continue;
                }
                #[cfg(feature = "audit")]
                if self.gr().fams[b.fam as usize].kind == Kind::Derived { self.g.get_mut().fams[b.fam as usize].marks.blocks[b.block as usize][WRITTEN] &= !b.tell; }
                let mut t = b.tell;
                while t != 0 {
                    let s = b.block << 6 | t.trailing_zeros();
                    t &= t - 1;
                    self.changed(id(b.fam, s));
                }
            }
            if d.fell != NONE { self.kept_as_it_fell(d.fell); }
            if panic.is_none() { panic = d.panic.take(); }
        }
        // The slots of the round not settled a source of which changed:
        // dirty (their reads so far may have become their sources, without
        // that one).
        for w in level {
            let at = (round.base[w.fam as usize] + w.block) as usize;
            let mut b = round.chg[at].load(Ordering::Relaxed) & !round.fresh[at].load(Ordering::Relaxed) & w.bits;
            while b != 0 {
                let s = w.block << 6 | b.trailing_zeros();
                b &= b - 1;
                Self::raise(self.g.get_mut(), w.fam, s, true);
            }
        }
        // Marks after the readers are told (a reader settled in the round
        // may have been raised by its source's change: cleared here), a
        // block at a time.
        for d in &done {
            for b in &d.blocks {
                let g = self.g.get_mut();
                // (None of them probed: that does not run on a thread.)
                if !g.tasks.probes.is_empty() { visit_bits(b.block, b.done, |s| g.tasks.forget_probes(id(b.fam, s))); }
                let fam = &mut g.fams[b.fam as usize];
                let blk = &mut fam.marks.blocks[b.block as usize];
                if g.has_async { blk[tasks::suspended(fam.kind)] &= !b.done; }
                blk[DIRTY] &= !b.done;
                blk[CHECK] &= !b.done;
                blk[PRESENT] |= b.ran;
                moved |= b.done != 0;
                if b.done != 0 { settled.push((b.fam, b.block, b.done)); }
                ran += b.ran.count_ones() as usize;
            }
        }
        RAN.fetch_add(ran + waited + stopped.len(), Ordering::Relaxed);
        STOPS.fetch_add(stopped.len(), Ordering::Relaxed);
        WAITED.fetch_add(waited, Ordering::Relaxed);
        if let Some(p) = panic { crate::trace::rethrow(p) }
        // Stopped rules run alone, after every value of the level is in.
        for x in stopped {
            if self.settle_one(x) { moved = true; settled.push((fam_of(x), slot_of(x) >> 6, 1 << (slot_of(x) & 63))); }
        }
        moved
    }
}

/// Whether slot `x` can be settled on a thread now: `Some(true)` its
/// sources are fresh; `Some(false)` one is a derived cell or a member not
/// fresh (it waits for a later level); `None` one is a sum not fresh (it
/// runs alone, refreshing it).
#[inline(always)]
fn ready<M: Mode, B: Brand>(g: &Graph<M, B>, x: Id) -> Option<bool> {
    for &src in Cx::<M, B>::sources_of(g, x) {
        let sf = &g.fams[fam_of(src) as usize];
        if matches!(sf.kind, Kind::Input | Kind::State | Kind::Keyed) { continue; }
        let b = &sf.marks.blocks[(slot_of(src) >> 6) as usize];
        if (b[DIRTY] | b[CHECK]) >> (slot_of(src) & 63) & 1 != 0 {
            // A disposed source (dirty and check): run alone (it reads it
            // no more, or panics).
            if (b[DIRTY] & b[CHECK]) >> (slot_of(src) & 63) & 1 != 0 { return None; }
            return if matches!(sf.kind, Kind::Derived | Kind::Member) { Some(false) } else { None };
        }
    }
    Some(true)
}

/// Runs the slots left in `r.todo` of block `w`, `step(s, had)` running
/// slot `s`'s rule and keeping its value (whether it changed): the
/// column's loop, its step inlined. A stop unwinds out of it; `r` keeps
/// what was done, and the slot that stopped is the lowest left.
#[inline(always)]
pub(crate) fn run_block<M: Mode, B: Brand>(cx: &Cx<M, B>, w: Work, r: &mut Run, mut step: impl FnMut(u32, bool) -> bool) {
    let g = cx.gr();
    // An effect's slot is no rule's source: never pulled, and each is
    // handed to one thread once (a claim or its count's end), so a round
    // keeps no bits for it (taken, fresh, changed).
    let round = match unsafe { (*tls()).round } {
        r if !r.is_null() && g.fams[w.fam as usize].kind == Kind::Effect => core::ptr::null(),
        r => r,
    };
    while r.todo != 0 {
        let bit = r.todo & r.todo.wrapping_neg();
        let s = w.block << 6 | bit.trailing_zeros();
        let x = id(w.fam, s);
        // Taken by the run at its start (`drive`), unless given back since
        // (`publish`, before this thread waited): taken again, or skipped
        // if another thread took it. Started: not to give back.
        if !round.is_null() {
            let l = unsafe { (*tls()).runs.last_mut().unwrap_unchecked() };
            if l.owned & bit == 0 {
                let rd = unsafe { &*round };
                if rd.taken[l.at as usize].fetch_or(bit, Ordering::AcqRel) & bit != 0 { r.todo &= !bit; continue; }
                l.owned |= bit;
            }
            l.started |= bit;
        }
        if r.fresh & bit == 0 && r.known & bit == 0 {
            match ready(g, x) {
                Some(true) => {}
                Some(false) => { r.todo &= !bit; continue; }
                None => { let t = unsafe { &mut *tls() }; let end = t.odd_reads.len() as u32; t.odd.push((x, STOPPED, end)); stick(w, bit); r.todo &= !bit; continue; }
            }
        }
        if r.dirty & bit == 0 {
            // Marked check, its sources fresh: none changed.
            r.done |= bit;
            r.todo &= !bit;
            settled_here(round, bit, false);
            continue;
        }
        let start = {
            let t = unsafe { &mut *tls() };
            t.start = t.reads.len();
            t.untracking = NONE;
            t.current = x;
            t.waits = NONE;
            t.stopped = false;
            t.start
        };
        let changed = step(s, r.present & bit != 0);
        let t = unsafe { &mut *tls() };
        // SAFETY: `fresh` is set only with the block's words.
        let same = if r.fresh & bit != 0 {
            t.reads.len() == start + 1 && t.reads[start] == unsafe { (*r.srcs)[(s & 63) as usize] }
        } else {
            let (new, old) = (&t.reads[start..], Cx::<M, B>::sources_of(g, x));
            // Most read one cell, or a few: no call to `memcmp`.
            new.len() == old.len() && new.iter().zip(old).all(|(a, b)| a == b)
        };
        if !same {
            let Tls { reads, odd_reads, odd, .. } = t;
            odd_reads.extend_from_slice(&reads[start..]);
            odd.push((x, NEW_SOURCES, odd_reads.len() as u32));
        }
        t.reads.truncate(start);
        r.done |= bit;
        r.ran |= bit;
        r.changed |= (changed as u64) << (s & 63);
        r.todo &= !bit;
        settled_here(round, bit, changed);
    }
}

/// Slot `bit` of the innermost run settled (`changed`): its value is in
/// for reads on this thread at once (a later slot of the block may read
/// it); for others when the run ends or publishes.
#[inline(always)]
fn settled_here(round: *const Round, bit: u64, changed: bool) {
    if round.is_null() { return; }
    let l = unsafe { (*tls()).runs.last_mut().unwrap_unchecked() };
    l.done |= bit;
    if changed { l.changed |= bit; }
}

/// Before this thread waits for another: what its runs settled is told
/// (that one may be waiting for it), and the slots they hold and have not
/// started are given back (that one may need one): no two threads wait on
/// each other unless their rules read in a cycle.
fn publish(rd: &Round) {
    let t = unsafe { &mut *tls() };
    for l in t.runs.iter_mut() {
        let at = l.at as usize;
        if l.changed != 0 { rd.chgd[at].fetch_or(l.changed, Ordering::Release); }
        if l.done != 0 { rd.fresh[at].fetch_or(l.done, Ordering::Release); }
        let back = l.owned & !l.started;
        if back != 0 { rd.taken[at].fetch_and(!back, Ordering::AcqRel); l.owned &= !back; }
    }
}

/// Whether slot `bit` of block place `at` settled on this thread in a run
/// still going (told to no one yet); `changed` too, with `chg`.
#[inline(always)]
fn here(at: usize, bit: u64, chg: bool) -> bool {
    let t = unsafe { &*tls() };
    t.runs.iter().any(|l| l.at as usize == at && (if chg { l.changed } else { l.done }) & bit != 0)
}

/// Runs the slots left in `r` of block `w` (a claimed one, a ready one,
/// or one pulled), stops caught a slot at a time; false on a panic (kept
/// in the thread's state), what was done kept in `r`. The slots taken and
/// not settled are marked stuck: a reader waiting for one stops.
fn drive<M: Mode, B: Brand>(cx: &Cx<M, B>, ops: *const dyn Ops<M, B>, w: Work, r: &mut Run) -> bool {
    let mut ok = true;
    // The block's slots taken at once (an effect's need not be, see
    // `run_block`); those another thread took are its.
    let round = unsafe { (*tls()).round };
    let live = !round.is_null() && cx.gr().fams[w.fam as usize].kind != Kind::Effect;
    if live {
        let rd = unsafe { &*round };
        let at = (rd.base[w.fam as usize] + w.block) as usize;
        let want = r.todo & !r.taken;
        let mut owned = r.taken;
        if want != 0 {
            let had = rd.taken[at].fetch_or(want, Ordering::AcqRel) & want;
            owned |= want & !had;
            r.todo &= !had;
        }
        unsafe { (*tls()).runs.push(Live { at: at as u32, owned, started: 0, done: 0, changed: 0 }) };
    }
    while r.todo != 0 {
        // One catch for the block: a stop resumes after its slot.
        // SAFETY: the block's slots left are this thread's (taken); their
        // rules write only their own values.
        let caught = catch_unwind(AssertUnwindSafe(|| unsafe { crate::run_block(&*ops, cx, w, r) }));
        if let Err(p) = caught {
            crate::trace::caught();
            // The slot that stopped: the lowest left.
            let bit = r.todo & r.todo.wrapping_neg();
            r.todo &= !bit;
            let x = id(w.fam, w.block << 6 | bit.trailing_zeros());
            // Stuck now: a reader of it (on this thread too, later in the
            // block) must not wait for it.
            stick(w, bit);
            let t = unsafe { &mut *tls() };
            // An async cell with no answer: a stop like a conflict (it
            // runs alone after the commit, and stops there or waits).
            if !p.is::<Conflict>() && !p.is::<crate::NotReady>() {
                t.reads.truncate(t.start);
                *t.panic = Some(p);
                if t.fell == PAR { t.fell = x; }
                ok = false;
                break;
            }
            let start = t.start;
            if t.waits == NONE {
                let end = t.odd_reads.len() as u32;
                t.odd.push((x, STOPPED, end));
            } else {
                let at = t.waits;
                let Tls { reads, odd_reads, odd, .. } = t;
                odd_reads.extend_from_slice(&reads[start..]);
                if !reads[start..].contains(&at) { odd_reads.push(at); }
                odd.push((x, WAITS_FOR, odd_reads.len() as u32));
            }
            t.reads.truncate(start);
        }
    }
    if live {
        let rd = unsafe { &*round };
        let l = unsafe { (*tls()).runs.pop().unwrap_unchecked() };
        let at = l.at as usize;
        // Changed before fresh: a reader seeing it fresh sees whether.
        if l.changed != 0 { rd.chgd[at].fetch_or(l.changed, Ordering::Release); }
        if l.done != 0 { rd.fresh[at].fetch_or(l.done, Ordering::Release); }
        // Held and left (a panic broke the run off, or it waits for a
        // later round): stuck.
        let stuck = l.owned & !l.done;
        if stuck != 0 { stick(w, stuck); }
    }
    ok
}

/// Slots `bits` of block `w`, taken in the round, will not settle in it.
fn stick(w: Work, bits: u64) {
    let round = unsafe { (*tls()).round };
    if round.is_null() { return; }
    let rd = unsafe { &*round };
    rd.stuck[(rd.base[w.fam as usize] + w.block) as usize].fetch_or(bits, Ordering::Release);
}

/// On a thread of a round, a rule read `x`, marked stale and not settled
/// yet: runs it here, now, if no thread has taken it (as a read on one
/// thread would); else waits for the thread that has. Whether its value is
/// in. No: `x` is not in the round, or not to run on a thread, or stopped,
/// or (a cycle) is this thread's own. A thread waits only on one running a
/// slot its rule reads now, so waits follow the graph's edges: no two
/// threads wait on each other unless the rules read in a cycle.
pub(crate) fn pull<M: Mode, B: Brand>(cx: &Cx<M, B>, x: Id) -> bool {
    let round = unsafe { (*tls()).round };
    if round.is_null() { return false; }
    let rd = unsafe { &*round };
    let Some(at) = rd.in_round(x) else { return false };
    let (f, s) = (fam_of(x), slot_of(x));
    let bit = 1u64 << (s & 63);
    // To run alone (a source of another kind), or waiting on one not in the
    // round.
    // (Their count starts at u32::MAX; sources settling take from it.)
    if rd.count[at << 6 | (s & 63) as usize].load(Ordering::Relaxed) > u32::MAX / 2 { return false; }
    let mut spins = 0u32;
    let mut waiting = None;
    loop {
        if rd.fresh[at].load(Ordering::Acquire) & bit != 0 || here(at, bit, false) { return true; }
        if rd.stuck[at].load(Ordering::Acquire) & bit != 0 { return false; }
        if rd.taken[at].fetch_or(bit, Ordering::AcqRel) & bit == 0 { break; }
        // (A cycle: this thread is running it, further out.)
        let t = unsafe { &*tls() };
        if t.stack.contains(&x) || t.runs.iter().any(|l| l.at as usize == at && l.started & !l.done & bit != 0) { return false; }
        // About to wait: nothing of this thread's held back from others
        // (and one of its own runs' slots, not started, is free to take).
        if spins == 0 { publish(rd); spins = 1; continue; }
        spins += 1;
        if spins < 128 { core::hint::spin_loop(); }
        else if spins < 160 { std::thread::yield_now(); }
        else {
            // Threads that met on a cycle wait for each other: one that
            // finds it out stops, and so the others.
            if waiting.is_none() { waiting = Some(Waiting::new(rd, at, bit)); }
            if rd.loops(at, bit) { return false; }
            std::thread::sleep(core::time::Duration::from_micros(5));
        }
    }
    drop(waiting);
    // Run it here: the running rule's state kept, and back after.
    let g = cx.gr();
    let fam = &g.fams[f as usize];
    let (start, untracking, current, waits, stopped) = { let t = unsafe { &mut *tls() }; t.stack.push(x); (t.start, t.untracking, t.current, t.waits, t.stopped) };
    let mark = &fam.marks.blocks[(s >> 6) as usize];
    let w = Work { fam: f, block: s >> 6, at: at as u32, bits: bit };
    // Marked check: its sources settled first (pulled), as a read on one
    // thread checks them; it runs only if one changed.
    let mut dirty = (mark[DIRTY] | rd.chg[at].load(Ordering::Relaxed)) & bit != 0;
    let mut known = true;
    if !dirty {
        for &src in Cx::<M, B>::sources_of(g, x) {
            let sf = &g.fams[fam_of(src) as usize];
            if matches!(sf.kind, Kind::Input | Kind::State | Kind::Keyed) { continue; }
            let mb = &sf.marks.blocks[(slot_of(src) >> 6) as usize];
            if (mb[DIRTY] | mb[CHECK]) >> (slot_of(src) & 63) & 1 == 0 { continue; }
            if !(past(src) || crate::stack::deep(|| pull(cx, src))) { known = false; break; }
            let Some(sat) = rd.place(src) else { known = false; break };
            let sbit = 1u64 << (slot_of(src) & 63);
            if rd.chgd[sat].load(Ordering::Acquire) & sbit != 0 || here(sat, sbit, true) { dirty = true; break; }
        }
    }
    if !known {
        stick(w, bit);
        let t = unsafe { &mut *tls() };
        t.stack.pop();
        (t.start, t.untracking, t.current, t.waits, t.stopped) = (start, untracking, current, waits, stopped);
        return false;
    }
    let mut r = Run { todo: bit, done: 0, ran: 0, changed: 0, dirty: if dirty { bit } else { 0 }, present: mark[PRESENT], fresh: 0, srcs: core::ptr::null(), known: bit, taken: bit };
    let ok = drive(cx, fam.ops, w, &mut r);
    {
        let t = unsafe { &mut *tls() };
        t.stack.pop();
        (t.start, t.untracking, t.current, t.waits, t.stopped) = (start, untracking, current, waits, stopped);
    }
    if r.done != 0 { finish(g, rd, w.fam, w.block, r.done, r.ran, r.changed); }
    ok && r.done != 0
}

/// Slots of block (`fam`, `block`) settled by this thread: told to the
/// round (`settled`), recorded, their readers made ready queued here.
fn finish<M: Mode, B: Brand>(g: &Graph<M, B>, round: &Round, fam: u32, block: u32, done: u64, ran: u64, changed: u64) {
    let t = unsafe { &mut *tls() };
    let tell = settled(g, round, fam, block, done, changed, &mut t.ready);
    match t.blocks.last_mut() {
        Some(l) if l.fam == fam && l.block == block => {
            l.done |= done;
            l.ran |= ran;
            l.tell |= tell;
            #[cfg(feature = "diagnostics")]
            { l.changed |= changed; }
        }
        _ => t.blocks.push(Block { fam, block, done, ran, tell, #[cfg(feature = "diagnostics")] changed }),
    }
}

/// A round's shared state: each family's first block's place (and the
/// total); per block, the slots in the round, those settled (`fresh`:
/// their values in, for reads), those a source of which changed; per slot,
/// its sources in the round not settled yet (a slot runs when that is 0).
/// Each thread's queue of slots made ready.
pub(crate) struct Round {
    base: Vec<u32>,
    inlvl: Vec<u64>,
    fresh: Vec<AtomicU64>,
    chg: Vec<AtomicU64>,
    count: Vec<AtomicU32>,
    /// Slots a thread has started (or pulled), and of those, stopped.
    taken: Vec<AtomicU64>,
    /// Slots settled this round whose value changed (set before `fresh`).
    chgd: Vec<AtomicU64>,
    stuck: Vec<AtomicU64>,
    /// The blocks' slots given a count this round (to zero after).
    counted: Vec<(u32, u64)>,
    queues: Vec<std::sync::Mutex<Vec<Id>>>,
    /// Each queue's length, as last left (to skip empty ones unlocked).
    lens: Vec<Cursor>,
    /// What each thread waits for (`loops`).
    waits: Vec<std::sync::Mutex<Waits>>,
    /// The address of the context it settles.
    of: usize,
    /// Each thread's flag: out of work (its queue empty, nothing to claim),
    /// or not in the round yet. (The others end without one that comes late:
    /// it may be in another round, below a rule that waits for them.)
    idle: Vec<Cursor>,
}

impl Round {
    fn new() -> Round { Round { base: Vec::new(), inlvl: Vec::new(), fresh: Vec::new(), chg: Vec::new(), count: Vec::new(), taken: Vec::new(), chgd: Vec::new(), stuck: Vec::new(), counted: Vec::new(), queues: Vec::new(), lens: Vec::new(), waits: Vec::new(), of: 0, idle: Vec::new() } }

    /// Slot `x`'s block's place, if its family and block are in the round's
    /// span.
    #[inline(always)]
    fn place(&self, x: Id) -> Option<usize> {
        let f = fam_of(x) as usize;
        if f + 1 >= self.base.len() { return None; }
        let at = self.base[f] + (slot_of(x) >> 6);
        (at < self.base[f + 1]).then_some(at as usize)
    }

    /// This thread waits for slot `bit` of place `at` (`Waiting`): whether
    /// the thread running that waits, by others, for a slot this one runs.
    #[cold]
    fn loops(&self, at: usize, bit: u64) -> bool {
        let (me, mut on) = (unsafe { (*tls()).me }, (at, bit));
        for _ in 0..self.waits.len() {
            let holder = self.waits.iter().enumerate().find_map(|(k, w)| {
                let w = w.lock().unwrap();
                w.on.filter(|_| w.held.iter().any(|h| h.0 == on.0 && h.1 & on.1 != 0)).map(|next| (k, next))
            });
            match holder {
                Some((k, _)) if k == me => return true,
                Some((_, next)) => on = next,
                None => return false,
            }
        }
        false
    }

    /// Slot `x`'s place, if it is in the round.
    #[inline(always)]
    fn in_round(&self, x: Id) -> Option<usize> {
        self.place(x).filter(|&at| self.inlvl[at] >> (slot_of(x) & 63) & 1 != 0)
    }
}

/// Whether `x`, marked stale, was settled this round (its value is in): a
/// read of it on a thread of the round is fresh.
#[inline(always)]
pub(crate) fn past(x: Id) -> bool {
    let r = unsafe { (*tls()).round };
    if r.is_null() { return false; }
    let r = unsafe { &*r };
    match r.place(x) {
        Some(at) => { let bit = 1u64 << (slot_of(x) & 63); r.fresh[at].load(Ordering::Acquire) & bit != 0 || here(at, bit, false) }
        None => false,
    }
}

/// After settling `done` of block (`fam`, `block`), `changed` of them:
/// they are fresh for reads; each reader in the round learns whether a
/// source changed and has one source fewer to wait for, and runs when it
/// has none (onto `ready`). The slots with a reader not in the round (an
/// effect outside a settle, a sum) keep their change for the commit to
/// tell: the result.
fn settled<M: Mode, B: Brand>(g: &Graph<M, B>, round: &Round, fam: u32, block: u32, done: u64, changed: u64, ready: &mut Vec<Id>) -> u64 {
    // (Fresh already: told as its run ended, `drive`.)
    let f = &g.fams[fam as usize];
    if f.kind == Kind::Effect { return changed; }
    let mut tell = 0u64;
    let mut d = done;
    while d != 0 {
        let s = block << 6 | d.trailing_zeros();
        let bit = d & d.wrapping_neg();
        d &= d - 1;
        let ch = changed & bit != 0;
        let mut outside = false;
        let mut one = |y: Id| match round.in_round(y) {
            Some(yat) => {
                let ybit = 1u64 << (slot_of(y) & 63);
                if ch { round.chg[yat].fetch_or(ybit, Ordering::Relaxed); }
                if round.count[yat << 6 | (slot_of(y) & 63) as usize].fetch_sub(1, Ordering::AcqRel) == 1 { ready.push(y); }
            }
            None => outside = true,
        };
        let w = f.readers[s as usize];
        if w == NONE { continue; }
        if w & OVER == 0 { one(w); }
        else {
            f.readers_over[(w & !OVER) as usize].for_each(one);
        }
        if ch && outside { tell |= bit; }
    }
    tell
}

/// The sources in the round of `level`'s slots, each one's count stored:
/// the slots with none, by block (claims), and those to run alone.
fn count_sources<M: Mode, B: Brand>(g: &Graph<M, B>, round: &Round, level: &[Work]) -> (Vec<Work>, Vec<Id>, Vec<(u32, u64)>) {
    let (mut claims, mut alone, mut counted) = (Vec::new(), Vec::new(), Vec::new());
    for w in level {
        let at = (round.base[w.fam as usize] + w.block) as usize;
        let mut ready = 0u64;
        let mut b = w.bits;
        while b != 0 {
            let bit = b & b.wrapping_neg();
            b &= b - 1;
            let y = id(w.fam, w.block << 6 | bit.trailing_zeros());
            let (mut c, mut wait, mut lone) = (0u32, false, false);
            for &src in Cx::<M, B>::sources_of(g, y) {
                let sf = &g.fams[fam_of(src) as usize];
                if matches!(sf.kind, Kind::Input | Kind::State | Kind::Keyed) { continue; }
                let mb = &sf.marks.blocks[(slot_of(src) >> 6) as usize];
                let sbit = 1u64 << (slot_of(src) & 63);
                if (mb[DIRTY] | mb[CHECK]) & sbit == 0 { continue; }
                // A disposed source (dirty and check), or a sum not
                // fresh: run alone (it reads it no more, or panics; it
                // refreshes the sum).
                if mb[DIRTY] & mb[CHECK] & sbit != 0 || !matches!(sf.kind, Kind::Derived | Kind::Member) { lone = true; break; }
                if round.in_round(src).is_some() { c += 1 } else { wait = true; }
            }
            let n = &round.count[at << 6 | bit.trailing_zeros() as usize];
            if lone { alone.push(y); n.store(u32::MAX, Ordering::Relaxed); }
            else if wait { n.store(u32::MAX, Ordering::Relaxed); }
            else if c == 0 { ready |= bit; }
            else { n.store(c, Ordering::Relaxed); }
        }
        if ready != 0 { claims.push(Work { fam: w.fam, block: w.block, at: at as u32, bits: ready }); }
        if w.bits & !ready != 0 { counted.push((at as u32, w.bits & !ready)); }
    }
    (claims, alone, counted)
}

/// Block `w`'s slots reading one cell of an always fresh family (an
/// input, state or keyed): ready, whatever else is stale. A vector pass
/// over the block's source words.
#[inline]
fn fed<M: Mode, B: Brand>(g: &Graph<M, B>, w: &Work) -> u64 {
    match words(&g.fams[w.fam as usize].sources, w.block) {
        Some(srcs) => match srcs.iter().find(|&&x| x & OVER == 0).copied() {
            Some(x) if matches!(g.fams[fam_of(x) as usize].kind, Kind::Input | Kind::State | Kind::Keyed) => { let f = (x >> 32) as u32; mask(srcs, |hi, _| hi == f) }
            _ => 0,
        },
        None => 0,
    }
}

/// Thread `me`'s share of a round: slots made ready on this thread first
/// (newest first: a chain's next link, warm in cache), then blocks of the
/// slots ready at the start to claim (its own run's, then the others'),
/// then half of another thread's shared ready slots. The ready slots are
/// kept on its own stack; when its shared queue is empty it moves the
/// oldest half there, for others to steal. It ends when every thread is
/// out of work (an idle thread's queue is empty: only its owner fills it).
fn work<B: Brand>(cx: &Shares<B>, level: &[Work], cuts: &[usize], cursors: &[Cursor], round: &Round, me: usize) -> Done {
    // SAFETY: the context outlives the threads (`scope`), see `Shares`.
    let cx = unsafe { &*cx.0 };
    let g = cx.gr();
    let _aside = (!unsafe { (*tls()).round }.is_null()).then(Aside::new);
    // (An error: the thread is ending, and what this leaves is lost.)
    let _ = ENDS.try_with(|_| ());
    round.idle[me].0.store(0, Ordering::SeqCst);
    {
        let t = unsafe { &mut *tls() };
        t.reads.clear();
        t.round = round;
        t.me = me;
    }
    let runs = cursors.len();
    let mut run = me;
    let mut left = runs;
    let mut spins = 0u32;
    let mut mine: Vec<Id> = Vec::new();
    // Slots its runs made ready: onto its stack; the surplus shared.
    let publish = |mine: &mut Vec<Id>| {
        let t = unsafe { &mut *tls() };
        mine.extend(t.ready.drain(..));
        if mine.len() > 1 && round.lens[me].0.load(Ordering::Relaxed) == 0 {
            let half = mine.len() / 2;
            let mut q = round.queues[me].lock().unwrap();
            q.extend(mine.drain(..half));
            round.lens[me].0.store(q.len(), Ordering::Release);
        }
    };
    loop {
        let mut next = mine.pop();
        if next.is_none() && round.lens[me].0.load(Ordering::Acquire) != 0 {
            let mut q = round.queues[me].lock().unwrap();
            next = q.pop();
            round.lens[me].0.store(q.len(), Ordering::Release);
        }
        if let Some(x) = next {
            let (f, s) = (fam_of(x), slot_of(x));
            let (block, bit) = (s >> 6, 1u64 << (s & 63));
            let at = (round.base[f as usize] + block) as usize;
            // Pulled by a reader already: its to settle.
            if round.taken[at].fetch_or(bit, Ordering::AcqRel) & bit != 0 { continue; }
            let fam = &g.fams[f as usize];
            let mark = &fam.marks.blocks[block as usize];
            // Marked check, a source changed: it runs.
            let dirty = mark[DIRTY] | (round.chg[at].load(Ordering::Relaxed) & bit);
            let w = Work { fam: f, block, at: at as u32, bits: bit };
            let mut r = Run { todo: bit, done: 0, ran: 0, changed: 0, dirty, present: mark[PRESENT], fresh: 0, srcs: core::ptr::null(), known: bit, taken: bit };
            let ok = drive(cx, fam.ops, w, &mut r);
            if r.done != 0 { finish(g, round, f, block, r.done, r.ran, r.changed); }
            publish(&mut mine);
            // Stopped by a panic: out, idle for the rest to end.
            if !ok { round.idle[me].0.store(1, Ordering::SeqCst); break; }
            continue;
        }
        if left > 0 {
            let i = cursors[run].0.fetch_add(1, Ordering::Relaxed);
            if i >= cuts[run + 1] {
                run = (run + 1) % runs;
                left -= 1;
                continue;
            }
            let w = &level[i];
            let fam = &g.fams[w.fam as usize];
            let ops: *const dyn Ops<Shared, B> = fam.ops;
            let mark = &fam.marks.blocks[w.block as usize];
            // A whole block's sources, a vector pass over its 64 words: the
            // slots reading one cell always fresh (their sources compared
            // with one load).
            let (fresh, srcs) = match words(&fam.sources, w.block) {
                Some(srcs) => {
                    // The family of the block's first one-source slot, if
                    // always fresh: the slots reading one cell of it (an
                    // id's upper half is its family; a list's or none's has
                    // the top bit).
                    let first = srcs.iter().find(|&&x| x & OVER == 0).copied();
                    let fresh = match first {
                        Some(x) if matches!(g.fams[fam_of(x) as usize].kind, Kind::Input | Kind::State | Kind::Keyed) => { let f = (x >> 32) as u32; mask(srcs, |hi, _| hi == f) },
                        _ => 0,
                    };
                    (fresh, srcs as *const [u64; 64])
                }
                None => (0, core::ptr::null()),
            };
            // The claimed slots are ready (none of their sources is in the
            // round): no source changed. Each is taken as it runs.
            let mut r = Run { todo: w.bits, done: 0, ran: 0, changed: 0, dirty: mark[DIRTY], present: mark[PRESENT], fresh, srcs, known: w.bits, taken: 0 };
            let ok = drive(cx, ops, *w, &mut r);
            if r.done != 0 { finish(g, round, w.fam, w.block, r.done, r.ran, r.changed); }
            publish(&mut mine);
            // Stopped by a panic: out, idle for the rest to end.
            if !ok { round.idle[me].0.store(1, Ordering::SeqCst); break; }
            continue;
        }
        // Out of work: steal, or end when all are out.
        round.idle[me].0.store(1, Ordering::SeqCst);
        let mut stolen = false;
        for k in 1..round.queues.len() {
            let v = (me + k) % round.queues.len();
            if round.lens[v].0.load(Ordering::Acquire) == 0 { continue; }
            // Busy again before taking: no thread sees all idle while this
            // one holds work.
            round.idle[me].0.store(0, Ordering::SeqCst);
            let mut q = round.queues[v].lock().unwrap();
            let half = q.len().div_ceil(2);
            mine.extend(q.drain(..half));
            round.lens[v].0.store(q.len(), Ordering::Release);
            drop(q);
            if !mine.is_empty() { stolen = true; break; }
            round.idle[me].0.store(1, Ordering::SeqCst);
        }
        if stolen { spins = 0; continue; }
        if round.idle.iter().all(|f| f.0.load(Ordering::SeqCst) == 1) { break; }
        spins += 1;
        // Spin briefly, then give the core up for real: on wasm `yield_now`
        // is nothing, and with more threads than cores a spinning idle one
        // keeps out a thread that holds work.
        if spins < 64 { core::hint::spin_loop(); }
        else if spins < 96 { std::thread::yield_now(); }
        else { std::thread::sleep(core::time::Duration::from_micros(20)); }
    }
    let t = unsafe { &mut *tls() };
    t.round = core::ptr::null();
    Done {
        blocks: core::mem::take(&mut *t.blocks),
        odd: core::mem::take(&mut *t.odd),
        reads: core::mem::take(&mut *t.odd_reads),
        panic: t.panic.take(),
        fell: core::mem::replace(&mut t.fell, NONE),
    }
}
