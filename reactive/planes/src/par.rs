//! Settling on several threads: `Cx::<Shared>::settle`.
//!
//! Derived cells are brought up to date level by level. A level is every
//! dirty slot of a derived family whose sources are all fresh; its rules
//! run on several threads, each thread claiming whole blocks of 64 slots
//! (one line of marks; values from a line's start, 64 slots of at least a
//! byte: 64 bytes or more), so no two threads write one cache line. While
//! they run nothing shared is written but the claimed slots' values: marks,
//! sources and readers are left as they are, each thread keeps its rules'
//! reads in its own list, and the level is committed after, on one thread,
//! as a run on one thread would have (cleared marks, edges reconciled,
//! readers of changed values marked). A rule reading a missing key or a
//! whole collection becomes its reader at the commit. A rule that would
//! refresh a cell (a cell of the same level, or one it never read before:
//! a first run has no sources yet) stops: it keeps what it read so far and
//! that cell as its sources, and stays dirty, so a later level runs it
//! again once they are fresh. One that would make a family member stops,
//! and runs again alone after the commit.

use crate::*;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicUsize, Ordering};
use std::boxed::Box;
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

std::thread_local! {
    /// The running thread's reads, rule after rule; the current rule's
    /// from `START`.
    static READS: RefCell<Vec<Id>> = const { RefCell::new(Vec::new()) };
    static START: Cell<usize> = const { Cell::new(0) };
    static UNTRACKED: Cell<bool> = const { Cell::new(false) };
    /// The running slot, and the cell it stopped at (`NONE`: none).
    static CURRENT: Cell<Id> = const { Cell::new(NONE) };
    static WAITS: Cell<Id> = const { Cell::new(NONE) };
    /// Whole-collection reads: (reader, collection family).
    static WHOLE: RefCell<Vec<(Id, u32)>> = const { RefCell::new(Vec::new()) };
}

/// A rule met what threads may not do: stopped, to run again alone.
struct Conflict;

/// Stops the running rule (its thread catches it; no panic message).
#[cold]
pub(crate) fn conflict() -> ! { resume_unwind(Box::new(Conflict)) }

/// Stops the running rule: it read `x`, which is not fresh.
#[cold]
pub(crate) fn wait_for(x: Id) -> ! {
    WAITS.set(x);
    conflict()
}

/// The running rule read the whole of collection family `f` (a missing key).
#[cold]
pub(crate) fn whole(f: u32) {
    if UNTRACKED.get() { return; }
    WHOLE.with_borrow_mut(|w| w.push((CURRENT.get(), f)));
}

/// The running rule read `target`.
pub(crate) fn record(target: Id) {
    if UNTRACKED.get() { return; }
    READS.with_borrow_mut(|r| {
        let start = START.get();
        if r.len() - start <= SMALL && r[start..].contains(&target) { return; }
        r.push(target);
    })
}

/// Runs `f` reading untracked.
pub(crate) fn untracked<R>(f: impl FnOnce() -> R) -> R {
    let was = UNTRACKED.replace(true);
    let r = f();
    UNTRACKED.set(was);
    r
}

/// Rules run on threads, and of those stopped to run alone: for tests.
static RAN: AtomicUsize = AtomicUsize::new(0);
static STOPS: AtomicUsize = AtomicUsize::new(0);
static WAITED: AtomicUsize = AtomicUsize::new(0);

/// Since the process started: rules run on threads, of which stopped to
/// run alone, and stopped to wait for a later level.
#[doc(hidden)]
pub fn __parallel_runs() -> (usize, usize, usize) { (RAN.load(Ordering::Relaxed), STOPS.load(Ordering::Relaxed), WAITED.load(Ordering::Relaxed)) }

/// Fewer slots than this in a level run on the calling thread.
const LEAST: usize = 256;

/// A level's work: a derived family's block, and the slots to run there.
#[derive(Clone, Copy)]
struct Work { fam: u32, block: u32, bits: u64 }

/// What a thread did: its reads, and per slot run (slot, outcome, where
/// its reads end).
struct Done { reads: Vec<Id>, runs: Vec<(Id, u8, u32)>, whole: Vec<(Id, u32)>, panic: Option<Box<dyn core::any::Any + Send>> }

/// A run's outcome: 0 the same value, 1 changed (`bool as u8`), or:
const STOPPED: u8 = 2;
/// Stopped at a cell not fresh: its reads so far and that cell kept.
const WAITS_FOR: u8 = 3;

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

    /// `settle` on `threads` threads (this one among them).
    pub fn settle_on(&mut self, threads: usize) { self.settle_with(threads, LEAST) }

    /// `settle_on`, levels of `least` slots or more in parallel: for tests.
    #[doc(hidden)]
    pub fn __settle_with(&mut self, threads: usize, least: usize) { self.settle_with(threads, least) }

    fn settle_with(&mut self, threads: usize, least: usize) {
        let mut level = Vec::new();
        loop {
            level.clear();
            let n = self.level(&mut level);
            if n == 0 { break; }
            if threads <= 1 || n < least || level.len() < 2 {
                for w in &level {
                    let mut b = w.bits;
                    while b != 0 {
                        let s = w.block << 6 | b.trailing_zeros();
                        b &= b - 1;
                        self.refresh(id(w.fam, s));
                    }
                }
            } else {
                self.run_level(&level, threads);
            }
        }
    }

    /// Gathers the next level into `level`: dirty slots of derived families
    /// whose sources are all fresh (sources of other kinds, members and
    /// sums, are refreshed here, on this thread). A slot marked check whose
    /// sources are all fresh is clean: one that changed would have made it
    /// dirty. How many slots.
    fn level(&mut self, level: &mut Vec<Work>) -> usize {
        let mut n = 0;
        let fams = self.gr().fams.len();
        for f in 0..fams as u32 {
            if self.gr().fams[f as usize].kind != Kind::Derived { continue; }
            let blocks = self.gr().fams[f as usize].marks.blocks.len();
            for w in 0..blocks {
                let b = &self.gr().fams[f as usize].marks.blocks[w];
                let mut todo = b[DIRTY] | b[CHECK];
                let mut ready = 0u64;
                while todo != 0 {
                    let bit = todo & todo.wrapping_neg();
                    todo &= todo - 1;
                    let x = id(f, (w as u32) << 6 | bit.trailing_zeros());
                    let mut waits = false;
                    let mut k = 0;
                    while let Some(&src) = Self::sources_of(self.gr(), x).get(k) {
                        k += 1;
                        let sf = &self.gr().fams[fam_of(src) as usize];
                        match sf.kind {
                            Kind::Derived => waits |= sf.marks.get(DIRTY, slot_of(src)) || sf.marks.get(CHECK, slot_of(src)),
                            Kind::Member | Kind::Sum => self.refresh(src),
                            _ => {}
                        }
                    }
                    if waits { continue; }
                    let marks = &mut self.g.get_mut().fams[f as usize].marks;
                    if marks.get(DIRTY, slot_of(x)) { ready |= bit; } else { marks.clear(CHECK, slot_of(x)); }
                }
                if ready != 0 {
                    n += ready.count_ones() as usize;
                    level.push(Work { fam: f, block: w as u32, bits: ready });
                }
            }
        }
        n
    }

    /// Runs a level's rules on `threads` threads, then commits it.
    fn run_level(&mut self, level: &[Work], threads: usize) {
        let outer = core::mem::replace(&mut self.g.get_mut().running, PAR);
        let next = AtomicUsize::new(0);
        let cx = Shares(self as *const Self);
        let threads = threads.min(level.len());
        // The pool's threads, kept between levels; this thread waits in it.
        let done = std::sync::Mutex::new(Vec::with_capacity(threads));
        rayon_core::scope(|scope| {
            let (cx, next, done) = (&cx, &next, &done);
            for _ in 1..threads { scope.spawn(move |_| { let d = work(cx, level, next); done.lock().unwrap_or_else(|p| p.into_inner()).push(d); }); }
            let d = work(cx, level, next);
            done.lock().unwrap_or_else(|p| p.into_inner()).push(d);
        });
        let done = done.into_inner().unwrap_or_else(|p| p.into_inner());
        self.g.get_mut().running = outer;
        // The commit: what a run on this thread does after the rule.
        let mut stopped = Vec::new();
        let mut waited = 0;
        let mut panic = None;
        for d in done {
            let mut from = 0usize;
            for &(x, outcome, end) in &d.runs {
                let reads = &d.reads[from..end as usize];
                from = end as usize;
                if outcome == STOPPED { stopped.push(x); continue; }
                let g = self.g.get_mut();
                let start = g.reads.len();
                g.reads.extend_from_slice(reads);
                if outcome == WAITS_FOR {
                    // Still dirty, now reading what it waits for.
                    self.reconcile(x, start);
                    waited += 1;
                    continue;
                }
                let (b, bit) = g.fams[fam_of(x) as usize].marks.block(slot_of(x));
                b[DIRTY] &= !bit;
                b[CHECK] &= !bit;
                b[PRESENT] |= bit;
                self.reconcile(x, start);
                if outcome == 1 { self.changed(x); }
            }
            for &(reader, f) in &d.whole {
                let whole = &mut self.g.get_mut().fams[f as usize].whole;
                if !whole.contains(&(reader, false)) { whole.push((reader, false)); }
            }
            if panic.is_none() { panic = d.panic; }
        }
        if let Some(p) = panic { resume_unwind(p) }
        RAN.fetch_add(level.iter().map(|w| w.bits.count_ones() as usize).sum(), Ordering::Relaxed);
        STOPS.fetch_add(stopped.len(), Ordering::Relaxed);
        WAITED.fetch_add(waited, Ordering::Relaxed);
        // Stopped rules run alone, after every value of the level is in.
        for x in stopped { self.refresh(x); }
    }
}

/// A thread's share of a level: blocks claimed one at a time.
fn work<B: Brand>(cx: &Shares<B>, level: &[Work], next: &AtomicUsize) -> Done {
    // SAFETY: the context outlives the threads (`scope`), see `Shares`.
    let cx = unsafe { &*cx.0 };
    let mut reads = READS.take();
    reads.clear();
    READS.set(reads);
    WHOLE.with_borrow_mut(|w| w.clear());
    let mut runs = Vec::new();
    let mut panic = None;
    'claim: loop {
        let i = next.fetch_add(1, Ordering::Relaxed);
        let Some(w) = level.get(i) else { break };
        let fam = &cx.gr().fams[w.fam as usize];
        let ops: *const dyn Ops<Shared, B> = fam.ops;
        let mut b = w.bits;
        while b != 0 {
            let s = w.block << 6 | b.trailing_zeros();
            b &= b - 1;
            let had = fam.marks.get(PRESENT, s);
            let start = READS.with_borrow(|r| r.len());
            START.set(start);
            UNTRACKED.set(false);
            CURRENT.set(id(w.fam, s));
            WAITS.set(NONE);
            // SAFETY: slot `s` is this thread's (its block was claimed), a
            // derived slot whose rule writes only its own value.
            let r = catch_unwind(AssertUnwindSafe(|| unsafe { (*ops).run(cx, s, had, false) }));
            let outcome = match r {
                Ok(changed) => changed as u8,
                Err(p) if p.is::<Conflict>() => match WAITS.get() {
                    NONE => { READS.with_borrow_mut(|r| r.truncate(start)); STOPPED }
                    x => { READS.with_borrow_mut(|r| if !r[start..].contains(&x) { r.push(x) }); WAITS_FOR }
                },
                Err(p) => {
                    READS.with_borrow_mut(|r| r.truncate(start));
                    panic = Some(p);
                    break 'claim;
                }
            };
            runs.push((id(w.fam, s), outcome, READS.with_borrow(|r| r.len()) as u32));
        }
    }
    Done { reads: READS.take(), runs, whole: WHOLE.take(), panic }
}
