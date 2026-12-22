//! Looking at a graph: what a computation reads (`trace`), what a cell
//! read (`dependencies`), rules checked against their values (`__audit`),
//! live cells by kind (`__census`); a flush's round limit.

use super::*;

/// A frame that records reads with no cell running: `trace`'s.
pub(crate) const TRACE: Id = PAR - 2;

/// What a computation read ([`Cx::trace`], [`Cx::dependencies`]): the
/// cells, in the order first read (a long list sorted).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Trace { ids: Vec<Id>, root: u64 }

impl Trace {
    fn new(ids: Vec<Id>, root: u64) -> Self {
        // Empty traces remain equal to Trace::default().
        if ids.is_empty() { Self::default() } else { Self { ids, root } }
    }

    /// Whether it read cell `h`.
    pub fn reads<B: Brand, H: Handle<B>>(&self, h: H) -> bool {
        if self.ids.is_empty() { return false; }
        h.__check_root(self.root);
        self.ids.contains(&h.raw())
    }
    /// How many cells it read.
    pub fn len(&self) -> usize { self.ids.len() }
    /// Whether it read none.
    pub fn is_empty(&self) -> bool { self.ids.is_empty() }
}

/// A rule whose value is not what it gives now (`Cx::__audit`, feature `audit`): it read
/// something the graph did not track, or is not deterministic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mismatch {
    /// The rule's type: which code made it.
    pub site: &'static str,
    /// The rule's family.
    pub family: u32,
    /// Its place in the family.
    pub slot: u32,
}

/// Live cells by kind, derived cells by the type of their rule.
#[derive(Debug, Clone, Default)]
pub struct Census {
    /// How many inputs there are.
    pub inputs: usize,
    /// How many effects.
    pub effects: usize,
    /// How many derived cells of each rule type.
    pub derived: Vec<(&'static str, usize)>,
}

/// Flush rounds before effects that keep writing what they read are a
/// bug (a panic), unless [`Cx::set_round_limit`] says otherwise.
pub const DEFAULT_ROUND_LIMIT: u32 = 64;

impl<M: Mode, B: Brand> Cx<M, B> {
    /// Runs `f` and gives what it read: the cells, outside any rule (one it
    /// brings up to date runs as usual). Subscribes to nothing: the
    /// dependencies a rule with `f`'s code would have. Inside a rule, its
    /// reads are the rule's, and the trace is empty.
    pub fn trace<T>(&self, f: impl FnOnce(&Self) -> T) -> (T, Trace) {
        if !outside(self.gr().running) { return (f(self), Trace::default()); }
        let top = self.gr().running;
        let g = self.g();
        let start = g.reads.len();
        (g.running, g.running_from) = (TRACE, start);
        // A panic resets the frames (and `running`).
        let guard = FrameGuard(self as *const Self);
        let out = f(self);
        core::mem::forget(guard);
        let g = self.g();
        let mut ids: Vec<Id> = g.reads.drain(start..).collect();
        // Past a few, each read was noted (`record_in`): as a rule's run.
        if ids.len() > SMALL {
            ids.sort_unstable();
            ids.dedup();
        }
        (g.running, g.running_from) = (top, 0);
        (out, Trace::new(ids, g.root))
    }

    /// Direct reads so far in the current rule, as diagnostic (family, slot)
    /// coordinates. They are local to this graph, may be reused, and confer no
    /// access to the cells. Does not run a rule or subscribe to anything.
    #[doc(hidden)]
    pub fn running_sources(&self) -> Vec<(u32, u32)> {
        let g = self.gr();
        // A thread of `settle` keeps its rule's reads elsewhere.
        #[cfg(feature = "std")]
        if g.running == PAR { par::conflict() }
        if outside(g.running) { return Vec::new(); }
        let mut ids: Vec<_> = g.reads[g.running_from..].iter().map(|&id| (fam_of(id), slot_of(id))).collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// What cell `h` read in its last run (none for an input).
    pub fn dependencies<H: Handle<B>>(&self, h: H) -> Trace {
        let x = self.handle_id(h);
        let g = self.gr();
        if slot_of(x) as usize >= g.fams[fam_of(x) as usize].sources.len() { return Trace::default(); }
        Trace::new(Self::sources_of(g, x).to_vec(), g.root)
    }

    /// Checks each clean derived cell against its rule run now (rule 1 of
    /// "Build systems à la carte": a clean value is its rule's). A mismatch
    /// is a rule that read something the graph did not track (a
    /// thread-local, a clock) or that is not deterministic. A debugging aid
    /// (the `audit` feature): it runs every clean rule once, untracked, and
    /// changes nothing.
    #[cfg(feature = "audit")]
    #[doc(hidden)]
    pub fn __audit(&self) -> Vec<Mismatch> {
        let mut out = Vec::new();
        let n = self.gr().fams.len();
        for f in 0..n as u32 {
            let fam = &self.gr().fams[f as usize];
            if !matches!(fam.kind, Kind::Derived | Kind::Member) { continue; }
            let slots = fam.readers.len() as u32;
            let ops: *const dyn Ops<M, B> = fam.ops;
            for s in 0..slots {
                let marks = &self.gr().fams[f as usize].marks;
                if !marks.get(PRESENT, s) || marks.get(DIRTY, s) || marks.get(CHECK, s) { continue; }
                // Written by hand (`writable`): not its rule's to give.
                if fam.kind == Kind::Derived && marks.get(WRITTEN, s) { continue; }
                // Its rule run again in a frame of its own that records
                // nothing, its value compared, not kept.
                // SAFETY: the column lives with the graph.
                if self.trace(|cx| unsafe { (*ops).audit(cx, s, locate(s)) }).0 {
                    out.push(Mismatch { site: unsafe { (*ops).site() }, family: f, slot: s });
                }
            }
        }
        out
    }

    /// The Verus models' invariants, checked on this graph (the `oracle`
    /// feature, for the random tests): what each finds wrong. With no rule
    /// running:
    /// - no clean cell reads a source that is not clean (`pull.rs`'s `inv`;
    ///   a disposed source is passed over: reading it panics);
    /// - readers and sources agree (`edges.rs`);
    /// - each collection's key index is one-to-one with its slots' keys, and
    ///   the order its entries came in has each of them, once;
    /// - every clean derived cell is its rule run again (`__audit`: the
    ///   from-scratch value, `consistency.rs`).
    #[cfg(feature = "oracle")]
    #[doc(hidden)]
    pub fn __oracle(&self) -> Vec<alloc::string::String> {
        let mut bad = Vec::new();
        let g = self.gr();
        let dead = |x: Id| { let m = &g.fams[fam_of(x) as usize].marks; m.get(DEAD, slot_of(x)) };
        let clean = |x: Id| { let m = &g.fams[fam_of(x) as usize].marks; !m.get(DIRTY, slot_of(x)) && !m.get(CHECK, slot_of(x)) };
        let unmarked = |f: u32| matches!(g.fams[f as usize].kind, Kind::Input | Kind::State | Kind::Keyed);
        for f in 0..g.fams.len() as u32 {
            let fam = &g.fams[f as usize];
            if fam.kind == Kind::Keyed {
                // SAFETY: the column lives with the graph.
                let checked = unsafe { (*fam.ops).oracle_index().and_then(|()| (*(fam.vals as *const KeyedData<(), ()>)).came.check(&fam.marks.plane(PRESENT))) };
                if let Err(e) = checked { bad.push(alloc::format!("family {f}: {e}")); }
            }
            for s in 0..fam.readers.len() as u32 {
                let x = id(f, s);
                if dead(x) || s as usize >= fam.sources.len() { continue; }
                for &src in Self::sources_of(g, x) {
                    if dead(src) { continue; }
                    if !self.readers_list(src).contains(&x) { bad.push(alloc::format!("{x:#x} reads {src:#x}, not among its readers")); }
                    if clean(x) && !unmarked(fam_of(src)) && !clean(src) { bad.push(alloc::format!("{x:#x} clean over {src:#x}, not clean")); }
                }
                for r in self.readers_list(x) {
                    if dead(r) { continue; }
                    let rf = &g.fams[fam_of(r) as usize];
                    if slot_of(r) as usize >= rf.sources.len() || !Self::sources_of(g, r).contains(&x) { bad.push(alloc::format!("{r:#x} among {x:#x}'s readers, not reading it")); }
                }
            }
        }
        for m in self.__audit() { bad.push(alloc::format!("{} (family {}, slot {}): clean, not its rule's value", m.site, m.family, m.slot)); }
        bad
    }

    /// Live cells by kind.
    #[doc(hidden)]
    pub fn __census(&self) -> Census {
        let mut c = Census::default();
        for fam in self.gr().fams.0.iter() {
            // One that ended keeps its place (a sink's its slot) for the next.
            if fam.ended != Ended::No { continue; }
            // A place without its entry, or with none of a map's: not one.
            let there = matches!(fam.kind, Kind::Keyed | Kind::Member);
            let live = (0..fam.readers.len() as u32).filter(|&s| !fam.marks.get(DEAD, s) && (!there || fam.marks.get(PRESENT, s))).count();
            match fam.kind {
                Kind::Input | Kind::State | Kind::Keyed => c.inputs += live,
                Kind::Effect => c.effects += live,
                Kind::Derived | Kind::Member | Kind::Sum | Kind::MapFold | Kind::Project | Kind::Async => if live > 0 { c.derived.push((unsafe { (*fam.ops).site() }, live)) },
                _ => {}
            }
        }
        c
    }

    /// How many rounds a flush may take: effects that keep writing what
    /// they read past it are a bug, a panic ([`DEFAULT_ROUND_LIMIT`]
    /// unless set). Raise it where effects legitimately chain many rounds
    /// (an animation stepping through effects).
    pub fn set_round_limit(&mut self, rounds: u32) { self.g.get_mut().round_limit = rounds.max(1); }

    /// Past the round limit, the effects still pending wait for the next
    /// flush instead of panicking: a host that flushes once a frame (a UI)
    /// keeps a self-feeding effect from hanging it, each frame running it
    /// a bounded number of times.
    #[doc(hidden)]
    pub fn defer_past_round_limit(&mut self, defer: bool) { self.g.get_mut().round_defer = defer; }

    /// `hook` runs before each round of a flush, and before its end (a
    /// round with nothing pending): what it writes is delivered in that
    /// round, so a host can bring derived outside state up to date (a
    /// UI's layout, after the effects that edit its tree) and let the
    /// rules reading it run in the same flush.
    #[doc(hidden)]
    pub fn on_round(&mut self, hook: fn(&mut Self)) { self.g.get_mut().round_hook = Some(hook); }

    /// Whether a flush stopped at the round limit (effects left for the
    /// next) since this was last asked: the host's frame should end there.
    #[doc(hidden)]
    pub fn take_deferred(&mut self) -> bool { core::mem::take(&mut self.g.get_mut().deferred) }

    /// A flush reached its round limit: the effects still pending are
    /// brought up to date (a clean effect over a dirty cell would miss its
    /// next change) and not delivered, then it panics (the graph sound for
    /// whoever catches it).
    #[cold]
    pub(crate) fn rounds_exceeded(&mut self) -> ! {
        let mut dropped = Vec::new();
        let g = self.g.get_mut();
        let limit = g.round_limit;
        while let Some(f) = g.pending.pop() {
            let fam = &mut g.fams[f as usize];
            fam.queued = false;
            fam.marks.drain_words(|word, bits| dropped.push((bits, id(f, word))));
        }
        let mut count = 0usize;
        self.visit_snapshot(Delivery::Words(&dropped), |cx, x| {
            cx.outermost(|| cx.refresh(x));
            cx.g.get_mut().fams[fam_of(x) as usize].marks.clear(DELIVER, slot_of(x));
            count += 1;
        });
        panic!("effects keep writing what they read: {count} still pending after {limit} rounds (`set_round_limit` if they legitimately chain longer)")
    }
}
