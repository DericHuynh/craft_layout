//! A collection's change log ([`Cx::changed_since`], [`Draft::changed`]):
//! made at the first ask, from a rule too, as a sink on the collection's
//! `notify` list (a sum's place: each write notes its entry). Each change
//! is appended, in count order; an entry's latest count says which of its
//! changes stands, so each entry is listed once, at its latest change. The
//! list is compacted to the standing changes when they are under half.
//!
//! A change names its entry's slot. When a removed entry's slot goes to
//! another key, the log keeps the key it had (`gone`), up to a limit: a
//! reader who last looked before a key it has dropped is told to read the
//! whole collection.

use super::*;
use core::cell::Cell;

/// Keys gone kept by a log, at least.
const GONE: usize = 1024;

/// The log: a change count, the changes, and each entry's latest.
/// (`repr(C)`: the count is read whatever the keys, `Cx::end_log`.)
#[repr(C)]
struct LogCol<K> {
    count: Cell<u64>,
    /// The changes as (count, entry), in count order; one stands where it
    /// is its entry's latest (`at`).
    changes: UnsafeCell<Vec<(u64, u32)>>,
    /// Each entry's latest change count (0: none).
    at: UnsafeCell<Vec<u64>>,
    /// The entries changed at least once: the standing changes.
    live: Cell<usize>,
    /// The keys whose slots are others' now, by their removal's count.
    gone: UnsafeCell<BTreeMap<u64, K>>,
    /// The latest count dropped from `gone`: changes from before it are
    /// not all known.
    from: Cell<u64>,
}

impl<M: Mode, B: Brand, K: Clone> Ops<M, B> for LogCol<K> {
    fn vals(&self) -> *const () { core::ptr::null() }
    fn clear(&mut self, _: &Plane, _: &Plane) {
        self.changes.get_mut().clear();
        self.at.get_mut().clear();
        self.gone.get_mut().clear();
        self.live.set(0);
    }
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
    fn leaves(&self, s: u32, col: *const ()) {
        // SAFETY: as `note`; the collection's keys are `K`s (`log_of`).
        let (at, gone, keys) = unsafe { (&mut *self.at.get(), &mut *self.gone.get(), &(*(col as *const KeyedData<K, ()>)).keys) };
        let Some(n) = at.get_mut(s as usize).filter(|n| **n != 0) else { return };
        // Cloned first: a clone that panics leaves the slot's change listed.
        let key = keys[s as usize].clone();
        let n = core::mem::take(n);
        self.live.set(self.live.get() - 1);
        gone.insert(n, key);
        if gone.len() > GONE.max(2 * self.live.get()) {
            let later = gone.split_off(&gone.keys().nth(gone.len() / 2).copied().expect("half of them"));
            self.from.set(self.from.get().max(*gone.last_key_value().expect("the other half").0));
            *gone = later;
        }
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// Collection family `f`'s log, made if need be. Its count starts past
    /// those of the logs that ended, none of whose changes it knows.
    fn log_of<K: Clone>(&self, f: u32) -> &LogCol<K> {
        let l = match self.gr().logs.get(&f) {
            Some(&l) => l,
            None => {
                #[cfg(feature = "std")]
                if self.gr().running == PAR { par::conflict() }
                let first = self.gr().logs_ended + 1;
                let col = LogCol::<K> { count: Cell::new(first), changes: UnsafeCell::new(Vec::new()), at: UnsafeCell::new(Vec::new()), live: Cell::new(0), gone: UnsafeCell::new(BTreeMap::new()), from: Cell::new(first) };
                let l = self.place_fam(Kind::Sum, Box::new(col));
                let g = self.g();
                g.fams[l as usize].slot();
                g.fams[f as usize].notify.push(id(l, 0));
                g.logs.insert(f, l);
                self.fam_over(l, &[f]);
                l
            }
        };
        // SAFETY: a log family's column is a `LogCol` of its collection's
        // keys' type.
        unsafe { &*(self.gr().fams[l as usize].ops as *const dyn Ops<M, B> as *const LogCol<K>) }
    }

    /// Collection family `f` ends: its log's family, if it has one, to end
    /// with it.
    pub(crate) fn end_log(&mut self, f: u32) -> Option<u32> {
        let g = self.g.get_mut();
        let l = g.logs.remove(&f)?;
        // SAFETY: a `LogCol` of some key type: `count` is its first field.
        let count = unsafe { (*(g.fams[l as usize].ops as *const dyn Ops<M, B> as *const Cell<u64>)).get() };
        g.logs_ended = g.logs_ended.max(count);
        Some(l)
    }

    /// The keys of collection `c` changed since `since`, and the change
    /// count now (pass it as `since` next time). `None` when the changes
    /// since then are not known (the first call, with `since` 0, or one
    /// after more removals than are kept, or of a collection whose scope
    /// ended): read the whole collection then.
    /// A removed key is listed too (`get` says it is gone). Tracks every
    /// change, as `iter` does, but costs what changed: for code that keeps
    /// its own index of a collection.
    pub fn changed_since<C: Collection<B>>(&self, c: C, since: u64) -> (Option<Vec<C::K>>, u64) where C::K: Ord + Clone {
        let f = c.fam_in(self);
        if C::PRODUCED { self.fetch(project::producer(f)); }
        self.read_whole(f);
        // Of a collection that ended nothing is logged: a log made now
        // would have no owner to end it, and keep the collection's place.
        if self.gr().fams[f as usize].ended != Ended::No { return (None, 0); }
        let log = self.log_of::<C::K>(f);
        let now = log.count.get();
        if since == 0 || since > now || since < log.from.get() { return (None, now); }
        let col = self.keyed_ref::<C::K, ()>(f);
        // SAFETY: read on the graph's thread.
        let (changes, at, gone) = unsafe { (&*log.changes.get(), &*log.at.get(), &*log.gone.get()) };
        let from = changes.partition_point(|&(n, _)| n <= since);
        let standing = changes[from..].iter().filter(|&&(n, s)| at[s as usize] == n).map(|&(n, s)| (n, &col.keys[s as usize]));
        let mut left = gone.range(since + 1..).map(|(&n, k)| (n, k)).peekable();
        if left.peek().is_none() { return (Some(standing.map(|(_, k)| k.clone()).collect()), now); }
        // Each key once, at its latest change: one gone may be back, or
        // gone again, at another slot.
        let mut latest: BTreeMap<&C::K, u64> = BTreeMap::new();
        for (n, k) in left.chain(standing) { let e = latest.entry(k).or_insert(n); *e = n.max(*e); }
        let mut keys: Vec<_> = latest.into_iter().collect();
        keys.sort_unstable_by_key(|&(_, n)| n);
        (Some(keys.into_iter().map(|(k, _)| k.clone()).collect()), now)
    }
}
