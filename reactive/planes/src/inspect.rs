//! Looking at a graph: what a computation reads (`trace`), what a cell
//! read (`dependencies`), rules checked against their values (`__audit`),
//! live cells by kind (`__census`), and diagnostics (`take_diagnostics`).

use super::*;

/// A frame that records reads with no cell running: `trace`'s.
pub(crate) const TRACE: Id = PAR - 2;

/// What a computation read ([`Cx::trace`], [`Cx::dependencies`]): the
/// cells, in the order first read (a long list sorted).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Trace { ids: Vec<Id> }

impl Trace {
    /// Whether it read cell `h`.
    pub fn reads<B: Brand, H: Handle<B>>(&self, h: H) -> bool { self.ids.contains(&h.raw()) }
    /// How many cells it read.
    pub fn len(&self) -> usize { self.ids.len() }
    pub fn is_empty(&self) -> bool { self.ids.is_empty() }
}

/// A rule whose value is not what it gives now ([`Cx::__audit`]): it read
/// something the graph did not track, or is not deterministic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mismatch {
    /// The rule's type: which code made it.
    pub site: &'static str,
    pub family: u32,
    pub slot: u32,
}

/// Live cells by kind, derived cells by the type of their rule.
#[derive(Debug, Clone, Default)]
pub struct Census {
    pub inputs: usize,
    pub effects: usize,
    pub derived: Vec<(&'static str, usize)>,
}

/// Something the graph reports instead of failing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Diagnostic {
    /// Effects kept writing each other's sources for [`ROUND_LIMIT`]
    /// rounds in one flush: the effects still pending were brought up to
    /// date and not delivered.
    RoundLimit { effects: usize },
}

/// Flush rounds before effects that keep writing what they read are
/// dropped ([`Diagnostic::RoundLimit`]).
pub const ROUND_LIMIT: u32 = 64;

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
        let ids = g.reads.drain(start..).collect();
        (g.running, g.running_from) = (top, 0);
        (out, Trace { ids })
    }

    /// What cell `h` read in its last run (none for an input).
    pub fn dependencies<H: Handle<B>>(&self, h: H) -> Trace {
        let x = h.raw();
        let g = self.gr();
        if slot_of(x) as usize >= g.fams[fam_of(x) as usize].sources.len() { return Trace::default(); }
        Trace { ids: Self::sources_of(g, x).to_vec() }
    }

    /// Checks each clean derived cell against its rule run now (rule 1 of
    /// "Build systems à la carte": a clean value is its rule's). A mismatch
    /// is a rule that read something the graph did not track (a
    /// thread-local, a clock) or that is not deterministic. A debugging aid:
    /// it runs every clean rule once (untracked: nothing is recorded); a
    /// mismatched cell takes its rule's value, and its readers follow.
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
                // Its rule run again (through the column's `run`, its one
                // call site: a second would keep the rule from being inlined
                // there), in a frame of its own that records nothing.
                // SAFETY: the column lives with the graph.
                let changed = self.trace(|cx| unsafe { (*ops).run(cx, s, locate(s), true, false) }).0;
                if changed {
                    out.push(Mismatch { site: unsafe { (*ops).site() }, family: f, slot: s });
                    // It holds its rule's value now: its readers follow.
                    self.changed(id(f, s));
                }
            }
        }
        out
    }

    /// Live cells by kind.
    pub fn __census(&self) -> Census {
        let mut c = Census::default();
        for fam in self.gr().fams.0.iter() {
            let live = (0..fam.readers.len() as u32).filter(|&s| !fam.marks.get(DEAD, s)).count();
            match fam.kind {
                Kind::Input | Kind::State | Kind::Keyed => c.inputs += live,
                Kind::Effect => c.effects += live,
                Kind::Derived | Kind::Member | Kind::Sum | Kind::Project => if live > 0 { c.derived.push((unsafe { (*fam.ops).site() }, live)) },
                _ => {}
            }
        }
        c
    }

    /// Takes the diagnostics reported so far.
    pub fn take_diagnostics(&mut self) -> Vec<Diagnostic> { core::mem::take(&mut self.g.get_mut().diagnostics) }

    /// A flush reached [`ROUND_LIMIT`]: the effects still pending are
    /// brought up to date (a clean effect over a dirty cell would miss its
    /// next change) and not delivered.
    #[cold]
    pub(crate) fn round_limit(&mut self) {
        let mut dropped = Vec::new();
        let g = self.g.get_mut();
        while let Some(f) = g.pending.pop() {
            let fam = &mut g.fams[f as usize];
            fam.queued = false;
            for w in 0..fam.marks.blocks.len() {
                let mut b = core::mem::take(&mut fam.marks.blocks[w][PENDING]);
                while b != 0 { dropped.push(id(f, (w as u32) << 6 | b.trailing_zeros())); b &= b - 1; }
            }
        }
        for &x in &dropped {
            self.outermost(|| self.refresh(x));
            self.g.get_mut().fams[fam_of(x) as usize].marks.clear(DELIVER, slot_of(x));
        }
        self.g.get_mut().diagnostics.push(Diagnostic::RoundLimit { effects: dropped.len() });
    }
}
