//! A collection's change log ([`Cx::changed_since`], [`Draft::changed`]):
//! made at the first ask, from a rule too, as a sink on the collection's
//! `notify` list (a sum's place: each write notes its entry). Each entry
//! is listed once, at its latest change.

use super::*;
use core::cell::Cell;

/// The log: a change count, each entry's latest, and the entries by it.
struct LogCol { count: Cell<u64>, by_count: UnsafeCell<BTreeMap<u64, u32>>, at: UnsafeCell<Vec<u64>> }

impl<M: Mode, B: Brand> Ops<M, B> for LogCol {
    fn vals(&self) -> *const () { core::ptr::null() }
    fn note(&self, s: u32, _: Option<*const ()>) {
        let n = self.count.get() + 1;
        self.count.set(n);
        // SAFETY: only the graph's thread writes the log.
        let (at, by) = unsafe { (&mut *self.at.get(), &mut *self.by_count.get()) };
        if at.len() <= s as usize { at.resize(s as usize + 1, 0); }
        if at[s as usize] != 0 { by.remove(&at[s as usize]); }
        by.insert(n, s);
        at[s as usize] = n;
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
                g.fams.push(Fam::new(Kind::Sum, erase(Box::new(LogCol { count: Cell::new(1), by_count: UnsafeCell::new(BTreeMap::new()), at: UnsafeCell::new(Vec::new()) }))));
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
        let by = unsafe { &*log.by_count.get() };
        (Some(by.range(since + 1..).map(|(_, &s)| keys[s as usize].clone()).collect()), now)
    }
}
