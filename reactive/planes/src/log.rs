//! A collection's change log ([`Cx::changed_since`], [`Draft::changed`]):
//! made at the first ask, from a rule too, as a sink on the collection's
//! `notify` list (a sum's place: each write notes its entry). Each change
//! is appended, in count order; an entry's latest count says which of its
//! changes stands, so each entry is listed once, at its latest change. The
//! list is compacted to the standing changes when they are under half.

use super::*;
use core::cell::Cell;

/// The log: a change count, the changes, and each entry's latest.
struct LogCol {
    count: Cell<u64>,
    /// The changes as (count, entry), in count order; one stands where it
    /// is its entry's latest (`at`).
    changes: UnsafeCell<Vec<(u64, u32)>>,
    /// Each entry's latest change count (0: none).
    at: UnsafeCell<Vec<u64>>,
    /// The entries changed at least once: the standing changes.
    live: Cell<usize>,
}

impl<M: Mode, B: Brand> Ops<M, B> for LogCol {
    fn vals(&self) -> *const () { core::ptr::null() }
    fn note(&self, s: u32, _: Option<*const ()>) {
        let n = self.count.get() + 1;
        self.count.set(n);
        // SAFETY: only the graph's thread writes the log.
        let (at, changes) = unsafe { (&mut *self.at.get(), &mut *self.changes.get()) };
        if at.len() <= s as usize { at.resize(s as usize + 1, 0); }
        if at[s as usize] == 0 { self.live.set(self.live.get() + 1); }
        at[s as usize] = n;
        changes.push((n, s));
        // Mostly superseded: keep the standing ones, in order.
        if changes.len() > 2 * self.live.get() + 64 { changes.retain(|&(n, s)| at[s as usize] == n); }
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// Collection family `f`'s log, made if need be (its count starts at 1).
    fn log_of(&self, f: u32) -> &LogCol {
        let l = match self.gr().logs.get(&f) {
            Some(&l) => l,
            None => {
                #[cfg(feature = "std")]
                if self.gr().running == PAR { par::conflict() }
                let g = self.g();
                g.fams.push(Fam::new(Kind::Sum, erase(Box::new(LogCol { count: Cell::new(1), changes: UnsafeCell::new(Vec::new()), at: UnsafeCell::new(Vec::new()), live: Cell::new(0) }))));
                let l = g.fams.len() as u32 - 1;
                g.fams[l as usize].slot();
                g.fams[f as usize].notify.push(id(l, 0));
                g.logs.insert(f, l);
                l
            }
        };
        // SAFETY: a log family's column is a `LogCol`.
        unsafe { &*(self.gr().fams[l as usize].ops as *const dyn Ops<M, B> as *const LogCol) }
    }

    /// The keys of collection `c` changed since `since`, and the change
    /// count now (pass it as `since` next time). `None` when the changes
    /// since then are not known (the first call, with `since` 0): read the
    /// whole collection then. A removed key is listed too (`get` says it is
    /// gone). Tracks every change, as `iter` does, but costs what changed:
    /// for code that keeps its own index of a collection.
    pub fn changed_since<C: Collection<B>>(&self, c: C, since: u64) -> (Option<Vec<C::K>>, u64) where C::K: Ord + Clone {
        let f = c.fam_in(self);
        if C::PRODUCED { self.fetch(project::producer(f)); }
        self.read_whole(f);
        let log = self.log_of(f);
        let now = log.count.get();
        if since == 0 || since > now { return (None, now); }
        let keys = &self.keyed_ref::<C::K, ()>(f).keys;
        // SAFETY: read on the graph's thread.
        let (changes, at) = unsafe { (&*log.changes.get(), &*log.at.get()) };
        let from = changes.partition_point(|&(n, _)| n <= since);
        (Some(changes[from..].iter().filter(|&&(n, s)| at[s as usize] == n).map(|&(_, s)| keys[s as usize].clone()).collect()), now)
    }
}
