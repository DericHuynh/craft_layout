//! Row tables and their sites (docs/history/FAMILIES_UI.md §4.1): the bindings of a
//! template's rows as families keyed by row. A template's site is one
//! family whose compute, delivery and what the site resolves against are
//! held once; a row is a slot, the same in every site family of its
//! table, and a member there holds only its target (and its value, where
//! the site keeps one).
//!
//! What a row reads of its own (its entry) is one edge, the table's slot
//! for the row: when it changes, the row's slot of every site family is
//! raised (`Cx::fan_out`), and the members' own sources leave it out. A
//! row costs its targets, not an edge per member to its entry.
//!
//! A row ends whole (`end_row`): its slot in each family goes; the table
//! reuses it for a later row once it is buried.

use super::*;

/// A row table's column: no values; its slots are edges.
struct FanCol;

impl<M: Mode, B: Brand> Ops<M, B> for FanCol {
    fn vals(&self) -> *const () { core::ptr::null() }
}

/// A site family's column: the compute and the delivery, once; each slot's
/// target, and its value where kept (else a value computed waits in
/// `stash` for its delivery, which follows its run in the same round).
struct SiteCol<M: Mode, B: Brand, T, D> {
    fam: core::cell::Cell<u32>,
    table: u32,
    compute: Box<dyn Fn(&Cx<M, B>, u32, &D) -> T>,
    deliver: Box<dyn Fn(&mut Cx<M, B>, &mut D, &T)>,
    targets: Chunks<MaybeUninit<D>>,
    keep: bool,
    vals: Chunks<MaybeUninit<T>>,
    stash: core::cell::UnsafeCell<Stash<T>>,
    /// The slots holding a target.
    held: core::cell::UnsafeCell<Plane>,
}

/// Values computed, waiting for their deliveries, by slot. Mostly one at a
/// time (a member's delivery follows its run); a whole round's where
/// effects it left pending go first.
struct Stash<T> { one: Option<(u32, T)>, more: alloc::collections::BTreeMap<u32, T> }

impl<T> Stash<T> {
    fn new() -> Self { Stash { one: None, more: Default::default() } }
    /// Slot `s`'s latest value (one before it, not delivered, is stale).
    fn put(&mut self, s: u32, v: T) {
        let _stale = if self.one.as_ref().is_none_or(|e| e.0 == s) && !self.more.contains_key(&s) { self.one.replace((s, v)).map(|e| e.1) } else { self.more.insert(s, v) };
    }
    fn take(&mut self, s: u32) -> Option<T> {
        if self.one.as_ref().is_some_and(|e| e.0 == s) { return self.one.take().map(|e| e.1); }
        self.more.remove(&s)
    }
}

impl<M: Mode, B: Brand, T: PartialEq, D> Ops<M, B> for SiteCol<M, B, T, D> {
    #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
    fn reloadable(&self) -> bool { true }
    fn vals(&self) -> *const () { &self.vals as *const _ as *const () }
    fn run(&self, cx: &Cx<M, B>, s: u32, at: (usize, usize), had: bool, _: bool) -> bool {
        // SAFETY: a placed slot holds its target.
        let target = unsafe { (*self.targets.at_in(at)).assume_init_ref() };
        let v = (self.compute)(cx, s, target);
        // What the row's slot in the table reads is not this member's: a
        // change there raises it through the table.
        {
            let Graph { fams, reads, running_from, .. } = cx.g();
            // (A table that ended has no rows.)
            let row = if (s as usize) < fams[self.table as usize].sources.len() { Cx::<M, B>::sources_in(fams, id(self.table, s)) } else { &[] };
            if !row.is_empty() {
                let mut k = *running_from;
                for i in *running_from..reads.len() { if !row.contains(&reads[i]) { reads[k] = reads[i]; k += 1; } }
                reads.truncate(k);
            }
        }
        if self.keep { return keep(cx, unsafe { &mut *self.vals.at_in(at) }, v, had); }
        // SAFETY: on the graph's thread, no delivery under way.
        unsafe { (*self.stash.get()).put(s, v) };
        true
    }
    fn apply(&self, cx: &mut Cx<M, B>, s: u32) {
        if cx.effects_pending() { return cx.repend(id(self.fam.get(), s)); }
        // SAFETY: a delivered slot holds its target (and its value, kept).
        let target = unsafe { (*self.targets.at(s)).assume_init_mut() };
        if self.keep {
            let v = unsafe { (*self.vals.at(s)).assume_init_ref() };
            return (self.deliver)(cx, target, v);
        }
        // SAFETY: taken out before the delivery, which may run others.
        let Some(v) = (unsafe { (*self.stash.get()).take(s) }) else { return };
        (self.deliver)(cx, target, &v);
    }
    fn release(&mut self, present: &Plane, _: &Plane) { self.drop_all(present) }
    fn clear(&mut self, present: &Plane, _: &Plane) {
        self.drop_all(present);
        self.targets.empty();
        self.vals.empty();
    }
    fn free(&self, s: u32, present: bool) {
        // SAFETY: a placed slot holds its target; under `&mut Cx` (bury).
        unsafe {
            if !(*self.held.get()).remove(s) { return; }
            (*self.targets.at(s)).assume_init_drop();
            if self.keep && present { (*self.vals.at(s)).assume_init_drop() }
            drop((*self.stash.get()).take(s));
        }
    }
}

impl<M: Mode, B: Brand, T, D> SiteCol<M, B, T, D> {
    fn drop_all(&mut self, present: &Plane) {
        let held = core::mem::take(self.held.get_mut());
        for (w, &word) in held.words.iter().enumerate() {
            let mut b = word;
            while b != 0 {
                let s = (w as u32) << 6 | b.trailing_zeros();
                b &= b - 1;
                // SAFETY: a held slot's target is in place.
                unsafe {
                    (*self.targets.at(s)).assume_init_drop();
                    if self.keep && present.contains(s) { (*self.vals.at(s)).assume_init_drop() }
                }
            }
        }
        *self.stash.get_mut() = Stash::new();
    }
}

/// A row table ([`Cx::row_table`]): its rows are slots, each one edge to
/// what the row reads of its own.
pub struct RowTable<B: Brand = Dynamic> { fam: u32, stamp: B::Stamp }
impl<B: Brand> Clone for RowTable<B> { fn clone(&self) -> Self { *self } }
impl<B: Brand> Copy for RowTable<B> {}

/// A site of a row table ([`Cx::site`]): a binding family whose members
/// are placed at their rows' slots.
pub struct Site<T, D, B: Brand = Dynamic> { fam: u32, stamp: B::Stamp, _t: PhantomData<fn((T, D)) -> (T, D)> }
impl<T, D, B: Brand> Clone for Site<T, D, B> { fn clone(&self) -> Self { *self } }
impl<T, D, B: Brand> Copy for Site<T, D, B> {}
impl<T, D, B: Brand> crate::Fenced<B> for Site<T, D, B> { fn fam<M: Mode>(&self, cx: &Cx<M, B>) -> u32 { cx.check_at(self.stamp, id(self.fam, WHOLE)); self.fam } }

impl<'r, 's, 'p> RowTable<Fresh<'r, 's, 'p>> {
    /// This table as one of a scope within its own.
    #[inline(always)]
    pub fn within<'t, 'q>(self) -> RowTable<Fresh<'r, 't, 'q>> where 's: 't { RowTable { fam: self.fam, stamp: () } }
}
impl<'r, 's, 'p, T, D> Site<T, D, Fresh<'r, 's, 'p>> {
    /// This site as one of a scope within its own.
    #[inline(always)]
    pub fn within<'t, 'q>(self) -> Site<T, D, Fresh<'r, 't, 'q>> where 's: 't { Site { fam: self.fam, stamp: (), _t: PhantomData } }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// A table of rows, ending with the scope being built (and its sites).
    pub fn row_table(&mut self) -> RowTable<B> {
        self.before_write();
        let col: Box<dyn Ops<M, B> + '_> = Box::new(FanCol);
        let fam = self.new_fam(Kind::Fan, col);
        RowTable { fam, stamp: self.stamp_at(id(fam, WHOLE)) }
    }

    /// A site of `table`: members computing `compute(cx, row, target)`,
    /// delivered by `deliver(cx, target, value)` when they change (each
    /// time they run, unless `keep`: a delivery that compares for itself
    /// keeps no copy of the value).
    pub fn site<T: PartialEq + Shares<M> + Outlives<B>, D: Holds<M> + Outlives<B>>(
        &mut self,
        table: RowTable<B>,
        keep: bool,
        compute: impl Fn(&Cx<M, B>, u32, &D) -> T + Holds<M> + Outlives<B>,
        deliver: impl Fn(&mut Cx<M, B>, &mut D, &T) + Holds<M> + Outlives<B>,
    ) -> Site<T, D, B> {
        self.check_at(table.stamp, id(table.fam, WHOLE));
        self.before_write();
        let compute: Box<dyn Fn(&Cx<M, B>, u32, &D) -> T + '_> = Box::new(move |cx, row, target| hot::call(|| compute(cx, row, target)));
        let deliver: Box<dyn Fn(&mut Cx<M, B>, &mut D, &T) + '_> = Box::new(move |cx, target, value| hot::call(|| deliver(cx, target, value)));
        // SAFETY: they outlive the brand (`Outlives<B>`); only the bound
        // changes.
        let compute = unsafe { core::mem::transmute::<Box<dyn Fn(&Cx<M, B>, u32, &D) -> T + '_>, Box<dyn Fn(&Cx<M, B>, u32, &D) -> T>>(compute) };
        let deliver = unsafe { core::mem::transmute::<Box<dyn Fn(&mut Cx<M, B>, &mut D, &T) + '_>, Box<dyn Fn(&mut Cx<M, B>, &mut D, &T)>>(deliver) };
        let col: Box<dyn Ops<M, B> + '_> = Box::new(SiteCol::<M, B, T, D> {
            fam: core::cell::Cell::new(0), table: table.fam, compute, deliver, targets: Chunks::new(), keep, vals: Chunks::new(),
            stash: core::cell::UnsafeCell::new(Stash::new()), held: core::cell::UnsafeCell::new(Plane::default()),
        });
        let fam = self.new_fam(Kind::Effect, col);
        let g = self.g.get_mut();
        // SAFETY: just made, a `SiteCol<M, B, T, D>`.
        unsafe { (*(g.fams[fam as usize].ops as *const SiteCol<M, B, T, D>)).fam.set(fam) };
        g.fams[fam as usize].placed = true;
        g.fams[table.fam as usize].fan_to.push(fam);
        self.fam_over(fam, &[table.fam]);
        Site { fam, stamp: self.stamp_at(id(fam, WHOLE)), _t: PhantomData }
    }

    /// A new row of `table`: its slot, its edge what `reads` reads (the
    /// row's own values: its entry).
    pub fn add_row(&mut self, table: RowTable<B>, reads: impl FnOnce(&Self)) -> u32 {
        self.check_at(table.stamp, id(table.fam, WHOLE));
        let g = self.g.get_mut();
        let fam = &mut g.fams[table.fam as usize];
        let s = match fam.free.pop() {
            Some(s) => { fam.marks.revive(s); s }
            None => { let s = fam.readers.len() as u32; fam.slot(); s }
        };
        let x = id(table.fam, s);
        let g = self.g();
        let start = g.reads.len();
        let outer = (core::mem::replace(&mut g.running, x), core::mem::replace(&mut g.running_from, start));
        // One that panics: its frames reset.
        self.outermost(|| reads(self));
        let g = self.g();
        (g.running, g.running_from) = outer;
        self.reconcile(x, start);
        s
    }

    /// Places `target` as row `row`'s member of `site`: its first value is
    /// delivered when this transaction ends (now, outside one), later ones
    /// when it changes. It ends with its row.
    pub fn put_member<T: PartialEq + 'static, D: 'static>(&mut self, site: Site<T, D, B>, row: u32, target: D) {
        self.check_at(site.stamp, id(site.fam, WHOLE));
        self.transaction(|cx| {
            let f = site.fam;
            let g = cx.g.get_mut();
            let made = LATE | g.made;
            g.made += 1;
            let fam = &mut g.fams[f as usize];
            // SAFETY: the family's column is a `SiteCol<M, B, T, D>`.
            let col = unsafe { &*(fam.ops as *const dyn Ops<M, B> as *const SiteCol<M, B, T, D>) };
            // Slots up to the row's, none placed yet: dead (a binding made
            // late, as the family's others, so the flush counts them so).
            while fam.readers.len() as u32 <= row {
                let s = col.targets.push(MaybeUninit::uninit());
                if col.keep { col.vals.push(MaybeUninit::uninit()); }
                fam.slot();
                fam.made.push(LATE);
                fam.marks.set(DEAD, s);
            }
            assert!(fam.marks.get(DEAD, row), "a row's member placed twice");
            // SAFETY: a dead slot's target is gone (or never was).
            unsafe {
                (*col.targets.at(row)).write(target);
                (*col.held.get()).insert(row);
            }
            fam.marks.revive(row);
            fam.made[row as usize] = made;
            fam.reused = true;
            fam.marks.set(DIRTY, row);
            fam.marks.pend(row);
            effect_bits::enqueue_family(&mut fam.queued, &mut g.pending, f);
            fam.fresh |= fam.fenced;
        })
    }

    /// Row `row` of `table` now reads what `reads` reads (another entry: a
    /// windowed list's row reused for another key). Its edge follows, and
    /// every member of the row runs again, as when its entry changes; its
    /// targets stay.
    pub fn rekey_row(&mut self, table: RowTable<B>, row: u32, reads: impl FnOnce(&Self)) {
        self.check_at(table.stamp, id(table.fam, WHOLE));
        self.transaction(|cx| {
            let x = id(table.fam, row);
            let g = cx.g();
            let start = g.reads.len();
            let outer = (core::mem::replace(&mut g.running, x), core::mem::replace(&mut g.running_from, start));
            cx.outermost(|| reads(cx));
            let g = cx.g();
            (g.running, g.running_from) = outer;
            cx.reconcile(x, start);
            Self::fan_out(cx.g.get_mut(), table.fam, row);
        })
    }

    /// Ends row `row` of `table`: its members in every site, and its edge.
    pub fn end_row(&mut self, table: RowTable<B>, row: u32) {
        // A table ended already (its scope's end) took its rows with it.
        if !self.alive_at(table.stamp, id(table.fam, WHOLE)) { return; }
        let g = self.g.get_mut();
        let fam = &g.fams[table.fam as usize];
        if row as usize >= fam.readers.len() || fam.marks.get(DEAD, row) { return; }
        for k in 0..fam.fan_to.len() {
            let g = self.g.get_mut();
            let t = g.fams[table.fam as usize].fan_to[k];
            let site = &g.fams[t as usize];
            if row as usize >= site.readers.len() || site.marks.get(DEAD, row) { continue; }
            self.retire_cell(id(t, row));
        }
        self.retire_cell(id(table.fam, row));
        if self.g.get_mut().sc.flushing == 0 { self.bury(); }
    }
}
