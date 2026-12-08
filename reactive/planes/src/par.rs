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
use core::mem::ManuallyDrop;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

/// A thread's state while it runs rules: its reads, rule after rule (the
/// current one's from `start`), whole-collection reads, the running slot
/// and the cell it stopped at.
/// No destructor (`ManuallyDrop`): an access is an address, with no check
/// that the thread's value is alive (a pool's threads keep theirs).
/// `untracking`: the slot (`current`) an untrack block is cutting the reads
/// of (`NONE`: none); `kept`: reads of track blocks inside it, put
/// back after its cut (as `Graph`'s, for the thread).
/// `past`: the slot a followed chain link may read though its marks say
/// stale (this thread settled it this level: `follow`).
struct Tls { reads: ManuallyDrop<Vec<Id>>, start: usize, untracking: Id, kept: ManuallyDrop<Vec<Id>>, current: Id, waits: Id, past: Id }

std::thread_local! {
    static TLS: UnsafeCell<Tls> = const { UnsafeCell::new(Tls { reads: ManuallyDrop::new(Vec::new()), start: 0, untracking: NONE, kept: ManuallyDrop::new(Vec::new()), current: NONE, waits: NONE, past: NONE }) };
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

/// Whether `x`, marked stale, is the slot this thread settled and is
/// following past (fresh to the rule running).
#[inline(always)]
pub(crate) fn past(x: Id) -> bool { unsafe { (*tls()).past == x } }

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

    /// A pool of `threads` threads for the process, made at first use: one
    /// per size, found by the size (no lock once made).
    fn shared(threads: usize) -> &'static Pool {
        const SIZES: usize = 256;
        static POOLS: [std::sync::OnceLock<Pool>; SIZES] = [const { std::sync::OnceLock::new() }; SIZES];
        let threads = threads.clamp(1, SIZES - 1);
        POOLS[threads].get_or_init(|| Pool::new(threads))
    }
}

/// `frontier`'s scratch: each family's first block's place (and the
/// total), a word per block of readers found, the places touched.
#[derive(Default)]
struct Front { base: Vec<u32>, words: Vec<u64>, touched: Vec<u32> }

/// A run's cursor, alone on its cache line.
#[repr(align(64))]
struct Cursor(AtomicUsize);

/// A block done: slots settled (`done`: their dirty and check marks to
/// clear), of which run (`ran`: they hold a value), of which changed with
/// readers to tell (`tell`; of an effect family, changed: to deliver).
struct Block { fam: u32, block: u32, done: u64, ran: u64, tell: u64 }

/// A claimed block's run: the slots left (`todo`), and those settled,
/// run, and changed with readers to tell (`Block`); kept across a stop.
pub(crate) struct Run {
    todo: u64, done: u64, ran: u64, changed: u64, dirty: u64, present: u64,
    /// Slots whose one source is in a family always fresh (inputs, state,
    /// collections): ready, and the same sources if they read just it.
    fresh: u64,
    /// The block's sources words (`fresh`'s), when it is whole.
    srcs: *const [u64; 64],
    /// Slots known ready though a source is still marked: one this thread
    /// settled this level (a chain followed).
    known: u64,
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
/// `raise`: followed readers marked check whose source changed, that
/// stopped: dirty at the commit (their sources may no longer link them).
struct Done { blocks: Vec<Block>, odd: Vec<(Id, u8, u32)>, reads: Vec<Id>, raise: Vec<Id>, panic: Option<Box<dyn core::any::Any + Send>> }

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
        self.g.get_mut().sc.flushing += 1;
        self.receive();
        for rounds in 0.. {
            assert!(rounds < 100_000, "effects keep writing what they read");
            self.settle_with(pool, least, true);
            if !self.deliver_round() { break; }
        }
        self.flushed();
    }

    fn settle_with(&mut self, pool: Option<&Pool>, least: usize, effects: bool) {
        let mut level = Vec::new();
        let mut settled = Vec::new();
        let mut front = Front::default();
        // The first level is every marked slot; each one after, the readers
        // of what the last one settled (a slot waiting on a source is looked
        // at again only once that source settles: a chain of depth d is d
        // levels of its width, not d of the whole graph). When that finds
        // nothing, or nothing moves, every marked slot once more.
        let mut full = true;
        loop {
            level.clear();
            let (n, blocks) = if full { self.level(&mut level, effects) } else { self.frontier(&settled, &mut front, &mut level, effects) };
            if n == 0 {
                if full { break; }
                full = true;
                continue;
            }
            if full && n < least {
                // Few: reads settle them, each pulling what it needs.
                for w in &level {
                    let mut b = w.bits;
                    while b != 0 {
                        let s = w.block << 6 | b.trailing_zeros();
                        b &= b - 1;
                        self.settle_one(id(w.fam, s));
                    }
                }
                break;
            }
            settled.clear();
            if !self.run_level(&level, blocks, if n < least { None } else { pool }, &mut settled) {
                // Nothing moved (slots waiting on each other: a cycle a
                // read will report): left to reads.
                if full { break; }
                full = true;
                continue;
            }
            full = false;
        }
    }

    /// The next level: the slots marked dirty or check (and of a family
    /// `level` would take) that read a slot of `settled`, by rising place;
    /// how many, and how many blocks in all. None (a full gather instead)
    /// when walking big reader sets would cost more than one.
    fn frontier(&self, settled: &[(u32, u32, u64)], front: &mut Front, level: &mut Vec<Work>, effects: bool) -> (usize, u32) {
        let g = self.gr();
        // Places afresh (a stopped rule run alone may have made members);
        // the words are all zero between calls.
        front.base.clear();
        let mut at = 0u32;
        for f in 0..g.fams.len() { front.base.push(at); at += g.fams[f].marks.blocks.len() as u32; }
        front.base.push(at);
        if front.words.len() < at as usize { front.words.resize(at as usize, 0); }
        let total = *front.base.last().unwrap();
        let mut budget = total as usize + 64;
        let Front { base, words, touched } = front;
        let mut add = |rf: u32, wi: u32, bits: u64| {
            let at = (base[rf as usize] + wi) as usize;
            if words[at] == 0 { touched.push(at as u32); }
            words[at] |= bits;
        };
        let mut over = false;
        'all: for &(f, block, mut bits) in settled {
            let fam = &g.fams[f as usize];
            while bits != 0 {
                let s = block << 6 | bits.trailing_zeros();
                bits &= bits - 1;
                let w = fam.readers[s as usize];
                if w == NONE { continue; }
                if w & OVER == 0 { add(fam_of(w), slot_of(w) >> 6, 1 << (slot_of(w) & 63)); continue; }
                for (rf, set) in &fam.readers_over[(w & !OVER) as usize] {
                    match set {
                        Set::Small(n, a) => for &rs in &a[..*n as usize] { add(*rf, rs >> 6, 1 << (rs & 63)); },
                        Set::Big(p) => {
                            budget = budget.saturating_sub(p.words.len());
                            if budget == 0 { over = true; break 'all; }
                            for (wi, &b) in p.words.iter().enumerate() { if b != 0 { add(*rf, wi as u32, b); } }
                        }
                    }
                }
            }
        }
        touched.sort_unstable();
        let mut n = 0;
        let mut f = 0usize;
        for &at in touched.iter() {
            let bits = core::mem::take(&mut words[at as usize]);
            if over { continue; }
            while base[f + 1] <= at { f += 1; }
            let fam = &g.fams[f];
            if !(matches!(fam.kind, Kind::Derived | Kind::Member) || effects && fam.kind == Kind::Effect) { continue; }
            let block = at - base[f];
            let b = &fam.marks.blocks[block as usize];
            let bits = bits & (b[DIRTY] | b[CHECK]) & !(b[DIRTY] & b[CHECK]);
            if bits != 0 {
                n += bits.count_ones() as usize;
                level.push(Work { fam: f as u32, block, at, bits });
            }
        }
        touched.clear();
        if over { level.clear(); return (0, total); }
        (n, total)
    }

    /// Brings slot `x` up to date on this thread; whether it is now. A rule
    /// that stops (an async cell with no answer) stays dirty; an effect
    /// waits for an answer.
    fn settle_one(&mut self, x: Id) -> bool {
        if !self.g.get_mut().has_async { self.refresh(x); return true; }
        if self.try_read(|cx| cx.refresh(x)).is_some() { return true; }
        if self.gr().fams[fam_of(x) as usize].kind == Kind::Effect { self.effect_waits(x); }
        false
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

    /// Runs a level on `pool`'s threads (on this one without), then commits
    /// it; whether anything was settled.
    fn run_level(&mut self, level: &[Work], blocks: u32, pool: Option<&Pool>, settled: &mut Vec<(u32, u32, u64)>) -> bool {
        let outer = core::mem::replace(&mut self.g.get_mut().running, PAR);
        let cx = Shares(self as *const Self);
        let threads = pool.map_or(1, |p| p.threads);
        // Thread `i`'s run: the level's blocks placed in the `i`th part.
        // Verified as shipped (`level_cuts`): rising, from 0 to the level's
        // length, each the first block of its part (`level` lists blocks
        // by rising place, each below `blocks`).
        debug_assert!(level.windows(2).all(|w| w[0].at <= w[1].at) && level.iter().all(|w| w.at < blocks));
        // Few blocks for the threads (heavy rules, as a rule): claims of
        // eight slots, so no thread is left with the last whole block.
        let split: Vec<Work>;
        let level = if threads > 1 && level.len() < threads * 8 {
            split = level.iter().flat_map(|w| {
                let mut b = w.bits;
                core::iter::from_fn(move || {
                    if b == 0 { return None; }
                    let mut piece = 0u64;
                    for _ in 0..8 { if b == 0 { break; } let low = b & b.wrapping_neg(); piece |= low; b &= b - 1; }
                    Some(Work { bits: piece, ..*w })
                })
            }).collect();
            &split[..]
        } else { level };
        let cuts: Vec<usize> = crate::level_cuts::cuts(level, blocks, threads);
        let cursors: Vec<Cursor> = cuts[..threads].iter().map(|&c| Cursor(AtomicUsize::new(c))).collect();
        let queues: Vec<std::sync::Mutex<Vec<Start>>> = (0..threads).map(|_| std::sync::Mutex::new(Vec::new())).collect();
        // Each thread's result, in thread order: the level's, recombined.
        let done = match pool {
            None => alloc::vec![work(&cx, level, &cuts, &cursors, &queues, 0)],
            Some(p) => p.pool.broadcast(|t| work(&cx, level, &cuts, &cursors, &queues, t.index())),
        };
        self.g.get_mut().running = outer;
        self.commit(done, settled)
    }

    /// Commits what the threads did, as runs on one thread would have.
    fn commit(&mut self, mut done: Vec<Done>, settled: &mut Vec<(u32, u32, u64)>) -> bool {
        let mut moved = false;
        let (mut ran, mut waited) = (0, 0);
        let mut stopped = Vec::new();
        let mut panic = None;
        for d in &mut done {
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
            for &y in &d.raise { Self::raise(self.g.get_mut(), fam_of(y), slot_of(y), true); }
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
        // Marks after the readers are told (a reader a thread followed and
        // settled was raised by its source's change: cleared here), a block at
        // a time.
        for d in &done {
            for b in &d.blocks {
                let blk = &mut self.g.get_mut().fams[b.fam as usize].marks.blocks[b.block as usize];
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
        if let Some(p) = panic { resume_unwind(p) }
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
pub(crate) fn run_block<M: Mode, B: Brand>(cx: &Cx<M, B>, w: Work, r: &mut Run, odd: &mut Odd, mut step: impl FnMut(u32, bool) -> bool) {
    let g = cx.gr();
    while r.todo != 0 {
        let bit = r.todo & r.todo.wrapping_neg();
        let s = w.block << 6 | bit.trailing_zeros();
        let x = id(w.fam, s);
        if r.fresh & bit == 0 && r.known & bit == 0 {
            match ready(g, x) {
                Some(true) => {}
                Some(false) => { r.todo &= !bit; continue; }
                None => { odd.push((x, STOPPED, unsafe { (*tls()).reads.len() } as u32)); r.todo &= !bit; continue; }
            }
        }
        if r.dirty & bit == 0 {
            // Marked check, its sources fresh: none changed.
            r.done |= bit;
            r.todo &= !bit;
            continue;
        }
        let start = {
            let t = unsafe { &mut *tls() };
            t.start = t.reads.len();
            t.untracking = NONE;
            t.current = x;
            t.waits = NONE;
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
        if same { t.reads.truncate(start); } else { odd.push((x, NEW_SOURCES, t.reads.len() as u32)); }
        r.done |= bit;
        r.ran |= bit;
        r.changed |= (changed as u64) << (s & 63);
        r.todo &= !bit;
    }
}

/// Runs the slots left in `r` of block `w` (a claimed one, or a reader
/// this thread may take), stops caught a slot at a time; false on a panic
/// (kept in `panic`), what was done kept in `r`.
fn drive<B: Brand>(cx: &Cx<Shared, B>, ops: *const dyn Ops<Shared, B>, w: Work, r: &mut Run, odd: &mut Odd, panic: &mut Option<Box<dyn core::any::Any + Send>>) -> bool {
    while r.todo != 0 {
        // One catch for the block: a stop resumes after its slot.
        // SAFETY: the block's slots left are this thread's (claimed, or
        // readers no other thread may take); their rules write only their
        // own values.
        let caught = catch_unwind(AssertUnwindSafe(|| unsafe { (*ops).run_block(cx, w, r, odd) }));
        if let Err(p) = caught {
            // The slot that stopped: the lowest left.
            let bit = r.todo & r.todo.wrapping_neg();
            r.todo &= !bit;
            let x = id(w.fam, w.block << 6 | bit.trailing_zeros());
            let t = unsafe { &mut *tls() };
            // An async cell with no answer: a stop like a conflict (it
            // runs alone after the commit, and stops there or waits).
            if !p.is::<Conflict>() && !p.is::<crate::NotReady>() {
                t.reads.truncate(t.start);
                *panic = Some(p);
                return false;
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
    true
}

/// Whether `y` could run were `x` fresh: every other source of it is.
#[inline(always)]
fn ready_but<M: Mode, B: Brand>(g: &Graph<M, B>, y: Id, x: Id) -> bool {
    for &src in Cx::<M, B>::sources_of(g, y) {
        if src == x { continue; }
        let sf = &g.fams[fam_of(src) as usize];
        if matches!(sf.kind, Kind::Input | Kind::State | Kind::Keyed) { continue; }
        let b = &sf.marks.blocks[(slot_of(src) >> 6) as usize];
        if (b[DIRTY] | b[CHECK]) >> (slot_of(src) & 63) & 1 != 0 { return false; }
    }
    true
}

/// A slot settled this level whose one reader is a derived cell: where a
/// chain may be followed from, and whether the slot changed.
type Start = (Id, bool);

/// The starts of block `w`'s slots settled (`done`; `tell`: those changed
/// with readers), onto `q`.
fn starts<M: Mode, B: Brand>(g: &Graph<M, B>, fam: u32, block: u32, done: u64, tell: u64, q: &mut Vec<Start>) {
    let f = &g.fams[fam as usize];
    if !matches!(f.kind, Kind::Derived | Kind::Member) { return; }
    let mut d = done;
    while d != 0 {
        let s = block << 6 | d.trailing_zeros();
        let bit = d & d.wrapping_neg();
        d &= d - 1;
        let w = f.readers[s as usize];
        if w == NONE || w & OVER != 0 { continue; }
        if !matches!(g.fams[fam_of(w) as usize].kind, Kind::Derived | Kind::Member) { continue; }
        q.push((id(fam, s), tell & bit != 0));
    }
}

/// Follows the chain down from `start`, settled this level: a derived
/// reader whose only source not fresh is the slot before it runs now, on
/// this thread, and so on down. No other thread takes such a reader: marks
/// stay as they are until the commit, so to every other thread it waits
/// on that source. The level's barriers were a chain's depth; here a
/// thread runs a chain's links back to back. False on a panic.
fn follow<B: Brand>(cx: &Cx<Shared, B>, start: Start, blocks: &mut Vec<Block>, odd: &mut Odd, raise: &mut Vec<Id>, panic: &mut Option<Box<dyn core::any::Any + Send>>) -> bool {
    let g = cx.gr();
    let first = blocks.len();
    // The link settled last, whether it changed, its entry if this
    // follow made it.
    let (mut x, mut told, mut e) = (start.0, start.1, usize::MAX);
    loop {
        let (f, s) = (fam_of(x), slot_of(x));
        let w = g.fams[f as usize].readers[s as usize];
        // One reader in place: a chain's next link (a list's readers
        // wait for the next level).
        if w == NONE || w & OVER != 0 { return true; }
        let (yf, ys) = (fam_of(w), slot_of(w));
        let yfam = &g.fams[yf as usize];
        if !matches!(yfam.kind, Kind::Derived | Kind::Member) { return true; }
        let yb = ys >> 6;
        let ybit = 1u64 << (ys & 63);
        let mark = &yfam.marks.blocks[yb as usize];
        let (dirty, check) = (mark[DIRTY] & ybit != 0, mark[CHECK] & ybit != 0);
        if dirty == check || !ready_but(g, w, x) { return true; }
        // Marked check, its source changed: it runs.
        let dirty_word = if told { mark[DIRTY] | ybit } else { mark[DIRTY] };
        let yw = Work { fam: yf, block: yb, at: 0, bits: ybit };
        let mut r = Run { todo: ybit, done: 0, ran: 0, changed: 0, dirty: dirty_word, present: mark[PRESENT], fresh: 0, srcs: core::ptr::null(), known: ybit };
        unsafe { (*tls()).past = x };
        let ok = drive(cx, yfam.ops, yw, &mut r, odd, panic);
        unsafe { (*tls()).past = NONE };
        if r.done == 0 {
            if check && told { raise.push(w); }
            return ok;
        }
        // Its one reader settled knowing: nothing to tell at the commit.
        if e != usize::MAX { blocks[e].tell &= !(1u64 << (s & 63)); }
        let has_readers = yfam.readers[ys as usize] != NONE;
        // Consecutive links share a block: one entry for them.
        e = match blocks.last() { Some(l) if blocks.len() > first && l.fam == yf && l.block == yb => blocks.len() - 1, _ => { blocks.push(Block { fam: yf, block: yb, done: 0, ran: 0, tell: 0 }); blocks.len() - 1 } };
        let l = &mut blocks[e];
        l.done |= r.done; l.ran |= r.ran;
        if has_readers { l.tell |= r.changed; }
        if !ok { return false; }
        (x, told) = (w, has_readers && r.changed != 0);
    }
}

/// Thread `me`'s share of a level: its own run's blocks, then the others',
/// claimed one at a time.
fn work<B: Brand>(cx: &Shares<B>, level: &[Work], cuts: &[usize], cursors: &[Cursor], queues: &[std::sync::Mutex<Vec<Start>>], me: usize) -> Done {
    // SAFETY: the context outlives the threads (`scope`), see `Shares`.
    let cx = unsafe { &*cx.0 };
    let g = cx.gr();
    {
        let t = unsafe { &mut *tls() };
        t.reads.clear();
    }
    let (mut blocks, mut odd, mut raise) = (Vec::new(), Vec::new(), Vec::new());
    let mut panic = None;
    let runs = cursors.len();
    let mut run = me;
    let mut left = runs;
    let mut found = Vec::new();
    // Starts first (this thread's, newest first: a chain warm in its
    // cache), then blocks to claim, then other threads' starts (the oldest,
    // half of them).
    'claim: loop {
        let start = queues[me].lock().unwrap().pop();
        if let Some(st) = start {
            if !follow(cx, st, &mut blocks, &mut odd, &mut raise, &mut panic) { break 'claim; }
            continue;
        }
        if left == 0 {
            let mut stolen = false;
            for k in 1..queues.len() {
                let mut q = queues[(me + k) % queues.len()].lock().unwrap();
                if q.is_empty() { continue; }
                let half = q.len().div_ceil(2);
                let taken: Vec<Start> = q.drain(..half).collect();
                drop(q);
                queues[me].lock().unwrap().extend(taken.into_iter().rev());
                stolen = true;
                break;
            }
            if stolen { continue; }
            break;
        }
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
        // A whole block's masks, a vector pass each over its 64 words: the
        // slots reading one cell always fresh; the slots with readers.
        let (fresh, srcs) = match words(&fam.sources, w.block) {
            Some(srcs) => {
                // The family of the block's first one-source slot, if always
                // fresh: the slots reading one cell of it (an id's upper half
                // is its family; a list's or none's has the top bit).
                let first = srcs.iter().find(|&&x| x & OVER == 0).copied();
                let fresh = match first {
                    Some(x) if matches!(g.fams[fam_of(x) as usize].kind, Kind::Input | Kind::State | Kind::Keyed) => { let f = (x >> 32) as u32; mask(srcs, |hi, _| hi == f) },
                    _ => 0,
                };
                (fresh, srcs as *const [u64; 64])
            }
            None => (0, core::ptr::null()),
        };
        let readers = if fam.kind == Kind::Effect { !0 } else {
            match words(&fam.readers, w.block) {
                Some(rs) => mask(rs, |hi, lo| hi & lo != u32::MAX),
                None => (0..64u32).fold(0, |m, o| m | (fam.readers.0.get(((w.block << 6) + o) as usize).is_some_and(|&y| y != NONE) as u64) << o),
            }
        };
        let mut r = Run { todo: w.bits, done: 0, ran: 0, changed: 0, dirty: mark[DIRTY], present: mark[PRESENT], fresh, srcs, known: 0 };
        if !drive(cx, ops, *w, &mut r, &mut odd, &mut panic) {
            blocks.push(Block { fam: w.fam, block: w.block, done: r.done, ran: r.ran, tell: r.changed & readers });
            break 'claim;
        }
        let (done, ran, tell) = (r.done, r.ran, r.changed & readers);
        if done != 0 {
            blocks.push(Block { fam: w.fam, block: w.block, done, ran, tell });
            // Down the chains from what this block settled: on this
            // thread's queue, where idle threads take from.
            starts(g, w.fam, w.block, done, tell, &mut found);
            if !found.is_empty() { queues[me].lock().unwrap().extend(found.drain(..).rev()); }
        }
    }
    let t = unsafe { &mut *tls() };
    Done { blocks, odd, reads: core::mem::take(&mut *t.reads), raise, panic }
}
