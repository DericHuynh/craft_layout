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
use core::sync::atomic::{AtomicUsize, Ordering};
use std::boxed::Box;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

/// A thread's state while it runs rules: its reads, rule after rule (the
/// current one's from `start`), whole-collection reads, the running slot
/// and the cell it stopped at.
struct Tls { reads: Vec<Id>, start: usize, untracked: bool, current: Id, waits: Id, whole: Vec<(Id, u32)> }

std::thread_local! {
    static TLS: UnsafeCell<Tls> = const { UnsafeCell::new(Tls { reads: Vec::new(), start: 0, untracked: false, current: NONE, waits: NONE, whole: Vec::new() }) };
}

/// The thread's state. No reference to it is held across a call into a
/// rule (`untracked` reads `untracked` before and after).
#[inline(always)]
fn tls() -> *mut Tls { TLS.with(|t| t.get()) }

/// A rule met what threads may not do: stopped.
struct Conflict;

/// Stops the running rule (its thread catches it; no panic message).
#[cold]
pub(crate) fn conflict() -> ! { resume_unwind(Box::new(Conflict)) }

/// Stops the running rule: it read `x`, which is not fresh.
#[cold]
pub(crate) fn wait_for(x: Id) -> ! {
    unsafe { (*tls()).waits = x };
    conflict()
}

/// The running rule read the whole of collection family `f` (a missing key).
#[cold]
pub(crate) fn whole(f: u32) {
    let t = unsafe { &mut *tls() };
    if t.untracked { return; }
    t.whole.push((t.current, f));
}

/// The running rule read `target`.
#[inline]
pub(crate) fn record(target: Id) {
    let t = unsafe { &mut *tls() };
    if t.untracked { return; }
    let srcs = &t.reads[t.start..];
    if srcs.len() <= SMALL && srcs.contains(&target) { return; }
    t.reads.push(target);
}

/// Runs `f` reading untracked.
pub(crate) fn untracked<R>(f: impl FnOnce() -> R) -> R {
    let was = core::mem::replace(unsafe { &mut (*tls()).untracked }, true);
    let r = f();
    unsafe { (*tls()).untracked = was };
    r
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

/// A level's work: a derived family's block, and its slots dirty or check;
/// `at`, the block's place among all blocks of derived families (which
/// thread owns it).
#[derive(Clone, Copy)]
struct Work { fam: u32, block: u32, at: u32, bits: u64 }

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

    /// How many threads.
    pub fn threads(&self) -> usize { self.threads }

    /// A pool of `threads` threads for the process, made at first use: one
    /// per size, found by the size (no lock once made).
    fn shared(threads: usize) -> &'static Pool {
        const SIZES: usize = 256;
        static POOLS: [std::sync::OnceLock<Pool>; SIZES] = [const { std::sync::OnceLock::new() }; SIZES];
        let threads = threads.clamp(1, SIZES - 1);
        POOLS[threads].get_or_init(|| Pool::new(threads))
    }
}

/// A run's cursor, alone on its cache line.
#[repr(align(64))]
struct Cursor(AtomicUsize);

/// A block done: slots settled (`done`: their dirty and check marks to
/// clear), of which run (`ran`: they hold a value), of which changed with
/// readers to tell (`tell`; of an effect family, changed: to deliver).
struct Block { fam: u32, block: u32, done: u64, ran: u64, tell: u64 }

/// A slot to commit one by one: its outcome and where its reads end.
const NEW_SOURCES: u8 = 0;
/// Stopped at a cell not fresh: its reads so far and that cell kept.
const WAITS_FOR: u8 = 1;
/// To run alone after the commit.
const STOPPED: u8 = 2;

/// What a thread did.
struct Done { blocks: Vec<Block>, odd: Vec<(Id, u8, u32)>, reads: Vec<Id>, whole: Vec<(Id, u32)>, panic: Option<Box<dyn core::any::Any + Send>> }

/// The context, to hand to threads: they only read the graph (`gr`), and
/// write the values of the blocks they claim.
struct Shares<B: Brand>(*const Cx<Shared, B>);
// SAFETY: a `Cx<Shared>` holds `Send + Sync` values and `Send` rules (one
// thread runs a slot's rule); while threads hold this, `settle` keeps the
// graph from being written (`running == PAR`).
unsafe impl<B: Brand> Send for Shares<B> {}
unsafe impl<B: Brand> Sync for Shares<B> {}

impl<B: Brand> Cx<Shared, B> {
    /// Brings every derived cell up to date (those no one has read yet as
    /// well: cells are pure, so only work is wasted), running each level's
    /// rules on the machine's threads. Values are those reads would give.
    /// Effects are not delivered (`flush`).
    pub fn settle(&mut self) {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        self.settle_on(threads);
    }

    /// `settle` on `threads` threads: a pool of that many for the process
    /// (one: this thread).
    pub fn settle_on(&mut self, threads: usize) { self.settle_with(Self::pool_of(threads), LEAST, false) }

    /// `settle` on `pool`'s threads.
    pub fn settle_in(&mut self, pool: &Pool) { self.settle_with(Some(pool), LEAST, false) }

    /// `flush` with the effects' computes on `pool`'s threads: each round
    /// settles the derived cells and the pending effects there (an effect's
    /// compute is pure, as a rule), then delivers on this thread, in
    /// creation order, as `flush` does. Nothing is written between the
    /// computes and the deliveries: the same deliveries as `flush`.
    pub fn flush_in(&mut self, pool: &Pool) { self.flush_with(Some(pool), LEAST) }

    /// `settle_on`, levels of `least` slots or more on threads: for tests.
    #[doc(hidden)]
    pub fn __settle_with(&mut self, threads: usize, least: usize) { self.settle_with(Self::pool_of(threads), least, false) }

    /// `flush_in`, levels of `least` slots or more on threads: for tests.
    #[doc(hidden)]
    pub fn __flush_with(&mut self, threads: usize, least: usize) { self.flush_with(Self::pool_of(threads), least) }

    fn pool_of(threads: usize) -> Option<&'static Pool> { (threads > 1).then(|| Pool::shared(threads)) }

    fn flush_with(&mut self, pool: Option<&Pool>, least: usize) {
        self.receive();
        for rounds in 0.. {
            assert!(rounds < 100_000, "effects keep writing what they read");
            self.settle_with(pool, least, true);
            if !self.deliver_round() { break; }
        }
    }

    fn settle_with(&mut self, pool: Option<&Pool>, least: usize, effects: bool) {
        let mut level = Vec::new();
        loop {
            level.clear();
            let (n, blocks) = self.level(&mut level, effects);
            if n == 0 { break; }
            if n < least {
                // Few: reads settle them, each pulling what it needs.
                for w in &level {
                    let mut b = w.bits;
                    while b != 0 {
                        let s = w.block << 6 | b.trailing_zeros();
                        b &= b - 1;
                        self.refresh(id(w.fam, s));
                    }
                }
                break;
            }
            if !self.run_level(&level, blocks, pool) {
                // Nothing moved (slots waiting on each other: a cycle a
                // read will report): left to reads.
                break;
            }
        }
    }

    /// Gathers every derived slot and member (and with `effects`, effect)
    /// marked dirty or check, a word at a time: how many, and how many
    /// blocks there are in all.
    fn level(&self, level: &mut Vec<Work>, effects: bool) -> (usize, u32) {
        let (mut n, mut at) = (0, 0u32);
        let g = self.gr();
        for f in 0..g.fams.len() as u32 {
            let fam = &g.fams[f as usize];
            if !(matches!(fam.kind, Kind::Derived | Kind::Member) || effects && fam.kind == Kind::Effect) { continue; }
            for (w, b) in fam.marks.blocks.iter().enumerate() {
                let bits = b[DIRTY] | b[CHECK];
                if bits != 0 {
                    n += bits.count_ones() as usize;
                    level.push(Work { fam: f, block: w as u32, at: at + w as u32, bits });
                }
            }
            at += fam.marks.blocks.len() as u32;
        }
        (n, at)
    }

    /// Runs a level on `pool`'s threads (on this one without), then commits
    /// it; whether anything was settled.
    fn run_level(&mut self, level: &[Work], blocks: u32, pool: Option<&Pool>) -> bool {
        let outer = core::mem::replace(&mut self.g.get_mut().running, PAR);
        let cx = Shares(self as *const Self);
        let threads = pool.map_or(1, |p| p.threads);
        // Thread `i`'s run: the level's blocks placed in the `i`th part.
        let cuts: Vec<usize> = (0..=threads).map(|i| {
            let edge = (blocks as u64 * i as u64 / threads as u64) as u32;
            level.partition_point(|w| w.at < edge)
        }).collect();
        let cursors: Vec<Cursor> = cuts[..threads].iter().map(|&c| Cursor(AtomicUsize::new(c))).collect();
        // Each thread's result, in thread order: the level's, recombined.
        let done = match pool {
            None => alloc::vec![work(&cx, level, &cuts, &cursors, 0)],
            Some(p) => p.pool.broadcast(|t| work(&cx, level, &cuts, &cursors, t.index())),
        };
        self.g.get_mut().running = outer;
        self.commit(done)
    }

    /// Commits what the threads did, as runs on one thread would have.
    fn commit(&mut self, done: Vec<Done>) -> bool {
        let mut moved = false;
        let (mut ran, mut waited) = (0, 0);
        let mut stopped = Vec::new();
        let mut panic = None;
        // Marks first, a block at a time.
        for d in &done {
            for b in &d.blocks {
                let blk = &mut self.g.get_mut().fams[b.fam as usize].marks.blocks[b.block as usize];
                blk[DIRTY] &= !b.done;
                blk[CHECK] &= !b.done;
                blk[PRESENT] |= b.ran;
                moved |= b.done != 0;
                ran += b.ran.count_ones() as usize;
            }
        }
        for mut d in done {
            // The slots whose sources change.
            let mut from = 0usize;
            for &(x, outcome, end) in &d.odd {
                let reads = &d.reads[from..end as usize];
                from = end as usize;
                if outcome == STOPPED { stopped.push(x); continue; }
                let g = self.g.get_mut();
                let start = g.reads.len();
                g.reads.extend_from_slice(reads);
                self.reconcile(x, start);
                if outcome == WAITS_FOR { waited += 1; }
                moved = true;
            }
            for &(reader, f) in &d.whole {
                let whole = &mut self.g.get_mut().fams[f as usize].whole;
                if !whole.contains(&(reader, false)) { whole.push((reader, false)); }
            }
            // The readers of what changed; effects that changed, to deliver.
            for b in &d.blocks {
                if self.gr().fams[b.fam as usize].kind == Kind::Effect {
                    self.g.get_mut().fams[b.fam as usize].marks.blocks[b.block as usize][DELIVER] |= b.tell;
                    continue;
                }
                let mut t = b.tell;
                while t != 0 {
                    let s = b.block << 6 | t.trailing_zeros();
                    t &= t - 1;
                    self.changed(id(b.fam, s));
                }
            }
            if panic.is_none() { panic = d.panic.take(); }
        }
        RAN.fetch_add(ran + waited + stopped.len(), Ordering::Relaxed);
        STOPS.fetch_add(stopped.len(), Ordering::Relaxed);
        WAITED.fetch_add(waited, Ordering::Relaxed);
        if let Some(p) = panic { resume_unwind(p) }
        // Stopped rules run alone, after every value of the level is in.
        moved |= !stopped.is_empty();
        for x in stopped { self.refresh(x); }
        moved
    }
}

/// Whether slot `x` can be settled on a thread now: `Some(true)` its
/// sources are fresh; `Some(false)` one is a derived cell or a member not
/// fresh (it waits for a later level); `None` one is a sum not fresh (it
/// runs alone, refreshing it).
#[inline]
fn ready<B: Brand>(g: &Graph<Shared, B>, x: Id) -> Option<bool> {
    for &src in Cx::<Shared, B>::sources_of(g, x) {
        let sf = &g.fams[fam_of(src) as usize];
        if matches!(sf.kind, Kind::Input | Kind::State | Kind::Keyed) { continue; }
        let b = &sf.marks.blocks[(slot_of(src) >> 6) as usize];
        if (b[DIRTY] | b[CHECK]) >> (slot_of(src) & 63) & 1 != 0 {
            return if matches!(sf.kind, Kind::Derived | Kind::Member) { Some(false) } else { None };
        }
    }
    Some(true)
}

/// Thread `me`'s share of a level: its own run's blocks, then the others',
/// claimed one at a time.
fn work<B: Brand>(cx: &Shares<B>, level: &[Work], cuts: &[usize], cursors: &[Cursor], me: usize) -> Done {
    // SAFETY: the context outlives the threads (`scope`), see `Shares`.
    let cx = unsafe { &*cx.0 };
    let g = cx.gr();
    {
        let t = unsafe { &mut *tls() };
        t.reads.clear();
        t.whole.clear();
    }
    let (mut blocks, mut odd) = (Vec::new(), Vec::new());
    let mut panic = None;
    let runs = cursors.len();
    let mut run = me;
    let mut left = runs;
    'claim: while left > 0 {
        let i = cursors[run].0.fetch_add(1, Ordering::Relaxed);
        if i >= cuts[run + 1] {
            run = (run + 1) % runs;
            left -= 1;
            continue;
        }
        let w = &level[i];
        let fam = &g.fams[w.fam as usize];
        let ops: *const dyn Ops<Shared, B> = fam.ops;
        let effect = fam.kind == Kind::Effect;
        let mark = &fam.marks.blocks[w.block as usize];
        let (dirty, present) = (mark[DIRTY], mark[PRESENT]);
        let mut todo = w.bits;
        let (mut done, mut ran, mut tell) = (0u64, 0u64, 0u64);
        while todo != 0 {
            // One catch for the block: a stop resumes after its slot.
            let r = catch_unwind(AssertUnwindSafe(|| {
                while todo != 0 {
                    let bit = todo & todo.wrapping_neg();
                    let s = w.block << 6 | bit.trailing_zeros();
                    let x = id(w.fam, s);
                    match ready(g, x) {
                        Some(true) => {}
                        Some(false) => { todo &= !bit; continue; }
                        None => { odd.push((x, STOPPED, unsafe { (*tls()).reads.len() } as u32)); todo &= !bit; continue; }
                    }
                    if dirty & bit == 0 {
                        // Marked check, its sources fresh: none changed.
                        done |= bit;
                        todo &= !bit;
                        continue;
                    }
                    let start = {
                        let t = unsafe { &mut *tls() };
                        t.start = t.reads.len();
                        t.untracked = false;
                        t.current = x;
                        t.waits = NONE;
                        t.start
                    };
                    // SAFETY: slot `s` is this thread's (its block was
                    // claimed), a derived slot whose rule writes only its
                    // own value.
                    let changed = unsafe { (*ops).run(cx, s, present & bit != 0, false) };
                    let t = unsafe { &mut *tls() };
                    let (new, old) = (&t.reads[start..], Cx::<Shared, B>::sources_of(g, x));
                    // Most read one cell, or a few: no call to `memcmp`.
                    if new.len() == old.len() && new.iter().zip(old).all(|(a, b)| a == b) { t.reads.truncate(start); }
                    else { odd.push((x, NEW_SOURCES, t.reads.len() as u32)); }
                    done |= bit;
                    ran |= bit;
                    if changed && (effect || fam.readers[s as usize] != NONE) { tell |= bit; }
                    todo &= !bit;
                }
            }));
            if let Err(p) = r {
                // The slot that stopped: the lowest left.
                let bit = todo & todo.wrapping_neg();
                todo &= !bit;
                let x = id(w.fam, w.block << 6 | bit.trailing_zeros());
                let t = unsafe { &mut *tls() };
                if !p.is::<Conflict>() {
                    t.reads.truncate(t.start);
                    panic = Some(p);
                    blocks.push(Block { fam: w.fam, block: w.block, done, ran, tell });
                    break 'claim;
                }
                if t.waits == NONE {
                    t.reads.truncate(t.start);
                    odd.push((x, STOPPED, t.reads.len() as u32));
                } else {
                    let at = t.waits;
                    if !t.reads[t.start..].contains(&at) { t.reads.push(at); }
                    odd.push((x, WAITS_FOR, t.reads.len() as u32));
                }
            }
        }
        if done != 0 { blocks.push(Block { fam: w.fam, block: w.block, done, ran, tell }); }
    }
    let t = unsafe { &mut *tls() };
    Done { blocks, odd, reads: core::mem::take(&mut t.reads), whole: core::mem::take(&mut t.whole), panic }
}
