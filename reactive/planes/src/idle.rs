//! Letting go of a family's members nothing reads ([`Cx::forget`],
//! [`Cx::forget_unread`], [`Cx::forget_when_unread`]), and naming one
//! member's or entry's cell ([`Cx::cell_of`]).
//!
//! A member is dropped only where no borrow of its value can live: in a
//! call that takes the context whole (`&mut`), or as disposed cells are, at
//! the end of a flush. One that loses its last reader in between waits on
//! its family's list, and is passed over if something reads it by then.

use super::*;

/// A family told to forget what nothing reads: the members nothing has read
/// since they were listed (each once: `FREED`), and how one is dropped (its
/// key and value types are known where the family is).
pub(crate) struct Idle<M: Mode, B: Brand> { pub(crate) list: Vec<u32>, forget: fn(&mut Cx<M, B>, u32, u32) -> bool }

impl<M: Mode, B: Brand> Cx<M, B> {
    /// Drops `key`'s member of family `h` when nothing reads it: its value
    /// goes, it stops reading its sources, and its slot is taken by a key
    /// read later. Whether it went (`false`: no member of `key`, or a rule
    /// reads it, as a rule that read it last run does until it runs
    /// again).
    ///
    /// For families keyed by what comes and goes (a parse's node ids, a
    /// document's lines): a key that will not be asked again need not keep
    /// its member. Read again, a forgotten key's member is made afresh.
    pub fn forget<K: Ord + Clone, V: PartialEq, H: Under<B>>(&mut self, h: Family<K, V, H>, key: &K) -> bool {
        let f = fam_of(h.of(self));
        let col = self.member_col::<K, V>(f);
        // SAFETY: no rule runs (`&mut self`): nothing else holds the index.
        let Some(s) = (unsafe { &*(*col).space.index.get() }).get(key) else { return false };
        self.forget_slot::<K, V>(f, s)
    }

    /// Drops every member of family `h` that nothing reads, and then those
    /// only they read; how many went. A family that something depends on as
    /// a whole ([`Cx::depend_on`]) keeps them all.
    ///
    /// ```
    /// craft_planes::root(|cx| {
    ///     let square = cx.family(|_, n: &u64| n * n);
    ///     let shown = cx.derive(move |cx| *cx.at(square, &3));
    ///     assert_eq!(cx[shown], 9);
    ///     for n in 0..100 { cx.at(square, &n); }
    ///     assert_eq!(cx.forget_unread(square), 99);
    /// });
    /// ```
    pub fn forget_unread<K: Ord + Clone, V: PartialEq, H: Under<B>>(&mut self, h: Family<K, V, H>) -> usize {
        let f = fam_of(h.of(self));
        /// The family's own policy back, unwinding too (a value's destructor
        /// may panic): it keeps those not looked at yet on its list.
        struct Back<'a, M: Mode, B: Brand> { cx: &'a mut Cx<M, B>, f: u32, transient: bool, idle: Option<Box<Idle<M, B>>> }
        impl<M: Mode, B: Brand> Drop for Back<'_, M, B> {
            fn drop(&mut self) {
                let fam = &mut self.cx.g.get_mut().fams[self.f as usize];
                let left = core::mem::replace(&mut fam.idle, self.idle.take());
                fam.transient = self.transient;
                if let (Some(idle), Some(left)) = (&mut fam.idle, left) { idle.list.extend(left.list); }
            }
        }
        let fam = &mut self.g.get_mut().fams[f as usize];
        // Those a dropped member read are listed as it goes.
        let (transient, idle) = (fam.transient, fam.idle.take());
        fam.transient = true;
        let list = (0..fam.readers.len() as u32).collect();
        fam.idle = Some(Box::new(Idle { list, forget: Self::forget_slot::<K, V> }));
        Back { cx: self, f, transient, idle }.cx.forget_idle(f)
    }

    /// From now on family `h` keeps only the members something reads. One
    /// nothing reads any more (its last reader ended, or did not read it in
    /// its last run), or read only from outside rules, is dropped at the end
    /// of the next flush, as [`forget`](Self::forget) would: a family over
    /// an endless run of keys then takes the memory of those in use. A
    /// member read again after that is computed again.
    pub fn forget_when_unread<K: Ord + Clone, V: PartialEq, H: Under<B>>(&mut self, h: Family<K, V, H>) {
        let f = fam_of(h.of(self));
        let g = self.g.get_mut();
        let fam = &mut g.fams[f as usize];
        if fam.idle.is_some() { return; }
        fam.transient = true;
        let list = (0..fam.readers.len() as u32).collect();
        fam.idle = Some(Box::new(Idle { list, forget: Self::forget_slot::<K, V> }));
        g.sc.idle.push(f);
    }

    /// The families told to forget what nothing reads do so.
    #[cold]
    pub(crate) fn forget_all_idle(&mut self) {
        for i in 0..self.g.get_mut().sc.idle.len() {
            let f = self.g.get_mut().sc.idle[i];
            self.forget_idle(f);
        }
    }

    fn forget_idle(&mut self, f: u32) -> usize {
        let mut n = 0;
        while let Some(idle) = &mut self.g.get_mut().fams[f as usize].idle && let Some(s) = idle.list.pop() {
            let forget = idle.forget;
            // Off the list, so on it again when it next loses its reader.
            // (One forgotten since is on `free`, and keeps the mark: it has
            // no key.)
            n += forget(self, f, s) as usize;
        }
        n
    }

    /// A family's column begins with its keys and values (`repr(C)`),
    /// whatever its task's type: `MemberCol<K, V>`.
    fn member_col<K, V>(&self, f: u32) -> *const MemberCol<K, V> { self.gr().fams[f as usize].ops as *const dyn Ops<M, B> as *const MemberCol<K, V> }

    /// Drops the member at slot `s` of family `f`, if nothing reads it.
    fn forget_slot<K: Ord + Clone, V>(&mut self, f: u32, s: u32) -> bool {
        // SAFETY: the family's (`member_col`), which owns it.
        let col = unsafe { &*self.member_col::<K, V>(f) };
        let g = self.g.get_mut();
        let fam = &mut g.fams[f as usize];
        // SAFETY: no rule runs (`&mut self`): nothing else holds the index.
        let index = unsafe { &mut *col.space.index.get() };
        // SAFETY: a slot has a key from when it is made on.
        let key = unsafe { &*col.space.keys.at(s) };
        // A slot forgotten already: its key is off the index, or another's.
        if fam.marks.get(DEAD, s) || index.get(key) != Some(s) { return false; }
        fam.marks.clear(FREED, s);
        if !Self::unread(fam, s) || g.reads.contains(&id(f, s)) || fam.proxy != NO_PROXY || fam.marks.get(COMPUTING, s) { return false; }
        let x = id(f, s);
        // First: a comparison may panic.
        index.remove(key);
        Self::cut(&mut g.fams, x);
        #[cfg(feature = "std")]
        g.tasks.forget(x, false);
        g.acts.undeclare(|y| y == x);
        #[cfg(feature = "diagnostics")]
        g.diagnostics.forget(x);
        let fam = &mut g.fams[f as usize];
        let (b, bit) = fam.marks.block(s);
        let present = b[PRESENT] & bit != 0;
        for p in b.iter_mut() { *p &= !bit; }
        b[FREED] |= bit;
        fam.vacate_slot(s);
        // SAFETY: a present slot held its value, unmarked now (its drop may
        // panic); its key stays in the slot (dropped when the slot is
        // reused or the family goes).
        if present { unsafe { (*col.vals.at(s)).assume_init_drop() } }
        true
    }

    /// The cell of `key` in `source`: a family's member (`None` until it has
    /// been read), or the entry of a collection, a map or a projection
    /// (`None` if it is not there). To ask about it what is asked of any
    /// cell: [`explain`](Self::explain), [`is_observed`](Self::is_observed),
    /// [`dependencies`](Self::dependencies), [`on_change`](Self::on_change).
    /// Computes nothing. Good until the member is forgotten or the entry
    /// removed: its place may go to another key then.
    ///
    /// ```
    /// craft_planes::root(|cx| {
    ///     let square = cx.family(|_, n: &u64| n * n);
    ///     let shown = cx.derive(move |cx| *cx.at(square, &3));
    ///     assert!(cx.cell_of(square, &3).is_none(), "not read yet");
    ///     assert_eq!(cx[shown], 9);
    ///     let three = cx.cell_of(square, &3).unwrap();
    ///     assert!(cx.is_observed(three));
    ///     assert!(cx.dependencies(shown).reads(three));
    /// });
    /// ```
    pub fn cell_of<S: ByKey<B>>(&self, source: S, key: &S::Key) -> Option<CellAt<B>> {
        let x = source.cell_in(self, key)?;
        Some(CellAt { id: x, stamp: self.stamp_at(x) })
    }
}

/// One key's cell in a family, a collection, a map or a projection
/// ([`Cx::cell_of`]).
pub struct CellAt<B: Brand = Dynamic> { id: Id, stamp: B::Stamp }

impl<B: Brand> Clone for CellAt<B> { fn clone(&self) -> Self { *self } }
impl<B: Brand> Copy for CellAt<B> {}

impl<B: Brand> Handle<B> for CellAt<B> {
    fn raw(self) -> u64 { self.id }
    fn __check_root(self, root: u64) { B::check(self.stamp, root) }
    fn __owner(self) -> Option<(u64, u32)> { B::generation(self.stamp).map(|n| (self.id, n)) }
}

#[cfg(feature = "diagnostics")]
impl<B: Brand> DiagnosticTarget<B> for CellAt<B> {
    fn diagnostic_id<M: Mode>(self, cx: &Cx<M, B>) -> u64 { cx.handle_id(self) }
}

/// What has a cell per key ([`Cx::cell_of`]): a [`Family`], a [`Keyed`], a
/// [`Projection`], a [`Map`] or a [`ProjectedMap`].
pub trait ByKey<B: Brand>: Copy {
    /// What its cells are told apart by.
    type Key;
    #[doc(hidden)]
    fn cell_in<M: Mode>(self, cx: &Cx<M, B>, key: &Self::Key) -> Option<u64>;
}

impl<B: Brand, H: Under<B>, K: Ord + Clone, V> ByKey<B> for Family<K, V, H> {
    type Key = K;
    fn cell_in<M: Mode>(self, cx: &Cx<M, B>, key: &K) -> Option<u64> {
        let f = fam_of(self.of(cx));
        // SAFETY: a live family's column; its index is not written meanwhile.
        let s = unsafe { &*(*cx.member_col::<K, V>(f)).space.index.get() }.get(key)?;
        (!cx.gr().fams[f as usize].marks.get(DEAD, s)).then(|| id(f, s))
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// Collection family `f`'s slot of `key`, if the entry is there.
    pub(crate) fn entry_slot<K: Ord + Clone>(&self, f: u32, key: &K) -> Option<u32> {
        let s = self.keyed_ref::<K, ()>(f).index.get(key)?;
        self.gr().fams[f as usize].marks.get(PRESENT, s).then_some(s)
    }
}

macro_rules! collections {
    ($($name:ident),*) => {$(
        impl<B: Brand, H: Under<B>, K: Ord + Clone, V> ByKey<B> for $name<K, V, H> {
            type Key = K;
            fn cell_in<M: Mode>(self, cx: &Cx<M, B>, key: &K) -> Option<u64> {
                let f = fam_of(self.of(cx));
                Some(id(f, cx.entry_slot(f, key)?))
            }
        }
    )*};
}
collections!(Keyed, Projection);

macro_rules! maps {
    ($($name:ident),*) => {$(
        impl<B: Brand, H: Under<B>, K: Ord + Clone, W> ByKey<B> for $name<K, W, H> {
            type Key = K;
            fn cell_in<M: Mode>(self, cx: &Cx<M, B>, key: &K) -> Option<u64> {
                let m = fam_of(self.of(cx));
                let s = cx.entry_slot(cx.map_src(m), key)?;
                ((s as usize) < cx.gr().fams[m as usize].readers.len()).then(|| id(m, s))
            }
        }
    )*};
}
maps!(Map, ProjectedMap);
