//! Collections a cell writes (FAMILIES.md step D, outputs): `project`, a
//! rule editing a collection through a [`Draft`]; and a chain's `collect`
//! by key, kept entry by entry.
//!
//! A projection is two families made one after the other: its collection
//! (an ordinary collection's column, `f`) and its producer, the cell that
//! writes it (slot 0 of family `f + 1`). Its handle names the collection;
//! every read of it (a key, `iter`, `len`, a chain's sink) brings the
//! producer up to date first and reads it: a reader is checked through the
//! producer, then runs only if an entry it read changed (the producer
//! itself is never a change). A plain collection's reads know at compile
//! time that they have no producer (`Collection::PRODUCED`): nothing on
//! their paths.

use super::*;
use crate::chain::Same;

/// What a collection read takes: a collection's handle, or a
/// projection's.
pub trait Collection<B: Brand>: Copy {
    /// Its keys.
    type K;
    /// Its values.
    type V;
    /// A collection a cell writes: its reads bring that cell up to date
    /// first.
    const PRODUCED: bool;
    #[doc(hidden)]
    fn fam_in<M: Mode>(self, cx: &Cx<M, B>) -> u32;
}

impl<B: Brand, H: Under<B>, K, V> Collection<B> for Keyed<K, V, H> {
    type K = K;
    type V = V;
    const PRODUCED: bool = false;
    #[inline(always)]
    fn fam_in<M: Mode>(self, cx: &Cx<M, B>) -> u32 { fam_of(self.of(cx)) }
}

impl<B: Brand, H: Under<B>, K, V> Collection<B> for Projection<K, V, H> {
    type K = K;
    type V = V;
    const PRODUCED: bool = true;
    #[inline(always)]
    fn fam_in<M: Mode>(self, cx: &Cx<M, B>) -> u32 { fam_of(self.of(cx)) }
}

/// A projection's producer: the cell after its collection's family.
#[inline(always)]
pub(crate) fn producer(f: u32) -> Id { id(f + 1, 0) }

/// A projection: its collection, its producer the slot after.
impl<B: Brand, H: Under<B>, K, V> Depend<B> for Projection<K, V, H> {
    fn depend_in<M: Mode>(self, cx: &Cx<M, B>) {
        let f = fam_of(self.of(cx));
        cx.fetch(producer(f));
        cx.read_whole(f)
    }
}

impl<K, V, B: Brand> Projection<K, V, B> {
    /// Maintain a result over this projection, refreshing the producer
    /// before each evaluation. Use [`Cx::iter`] to read the current entries.
    pub fn incremental_iter<M: Mode>(self) -> Chain<K, V, Same, B, M> { Chain::over(Keyed { id: self.id, stamp: self.stamp, _t: PhantomData }, producer(fam_of(self.id))) }
}

/// The edits a projection's rule makes to its collection. A write of a
/// value equal to the one there changes nothing: a reader of a key runs
/// again only when that key's value changes.
pub struct Draft<'a, K, V, M: Mode = Local, B: Brand = Dynamic> { cx: &'a Cx<M, B>, f: u32, seen: Option<&'a UnsafeCell<Vec<(u32, u64, u64)>>>, _kv: PhantomData<fn((K, V)) -> (K, V)> }

impl<'a, K: Ord + Clone, V: PartialEq, M: Mode, B: Brand> Draft<'a, K, V, M, B> {
    /// Sets `key`'s value.
    pub fn insert(&mut self, key: K, v: V) { self.cx.out_write(self.f, &key, Some(v)); }
    /// Sets `key`'s value; whether that changed it (one lookup, where a
    /// [`get`](Self::get) to compare and an [`insert`](Self::insert) are two).
    pub fn set(&mut self, key: K, v: V) -> bool { self.cx.out_write_changed(self.f, &key, Some(v)).1 }
    /// Removes `key`'s entry.
    pub fn remove(&mut self, key: &K) { self.cx.out_write::<K, V>(self.f, key, None); }
    /// `key`'s value now (as this run left it).
    pub fn get(&self, key: &K) -> Option<&V> {
        let col = self.cx.keyed_ref::<K, V>(self.f);
        let s = col.index.get(key)?;
        self.cx.gr().fams[self.f as usize].marks.get(PRESENT, s).then(|| unsafe { col.vals[s as usize].assume_init_ref() })
    }
    /// The entries now, in the order their keys came.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.cx.entries(self.f).map(|(_, k, v)| (k, v))
    }
    /// Removes every entry.
    pub fn clear(&mut self) { self.reconcile(core::iter::empty()) }

    /// The keys of `source` changed since this rule's last run read them
    /// (a collection's change as a delta: a rule given it costs what
    /// changed). `None` on its first run, and after a run missed too many
    /// removals to list: read `source` whole then. A removed key is listed
    /// too. Tracks every change of `source`, as
    /// [`Cx::changed_since`]. A run that panics sees the same changes again.
    pub fn changed<C: Collection<B>>(&mut self, cx: &Cx<M, B>, source: C) -> Option<Vec<C::K>> where C::K: Ord + Clone {
        let seen = self.seen.expect("`changed` in a projection's rule");
        let f = source.fam_in(cx);
        // SAFETY: the rule's run owns its list.
        let list = unsafe { &mut *seen.get() };
        let i = match list.iter().position(|e| e.0 == f) { Some(i) => i, None => { list.push((f, 0, 0)); list.len() - 1 } };
        let (keys, now) = cx.changed_since(source, list[i].1);
        list[i].2 = now;
        keys
    }
    /// Makes the collection exactly `pairs`: each set (equal values left
    /// alone), every other key removed. The keys it had keep their places
    /// ([`Cx::iter`]'s order), whatever theirs in `pairs`; new ones come
    /// after them.
    pub fn reconcile(&mut self, pairs: impl IntoIterator<Item = (K, V)>) {
        let mut seen = Plane::default();
        for (k, v) in pairs { if let Some(s) = self.cx.out_write(self.f, &k, Some(v)) { seen.insert(s); } }
        self.cx.out_keep::<K, V>(self.f, &seen);
    }
}

/// `project`'s producer: the rule (gone when the projection is disposed:
/// it reads nothing then, its collection empty).
struct ProjectCol<F, A> { out: u32, rule: Option<F>, around: A, unit: Chunks<MaybeUninit<()>>, seen: UnsafeCell<Vec<(u32, u64, u64)>> }

impl<M: Mode, B: Brand, K: Ord + Clone, V: PartialEq, F: Fn(&Cx<M, B>, &mut Draft<'_, K, V, M, B>)> Ops<M, B> for (ProjectCol<F, B::Around>, PhantomData<fn() -> (K, V)>) {
    fn vals(&self) -> *const () { &self.0.unit as *const _ as *const () }
    fn run(&self, cx: &Cx<M, B>, _: u32, _: (usize, usize), _: bool, _: bool) -> bool {
        if let Some(rule) = &self.0.rule {
            // What a run that panicked saw is not seen: this one may not ask
            // for it.
            for e in unsafe { &mut *self.0.seen.get() }.iter_mut() { e.2 = e.1; }
            B::rule(&self.0.around, cx, || rule(cx, &mut Draft { cx, f: self.0.out, seen: Some(&self.0.seen), _kv: PhantomData }));
            // The run went through: what it saw is seen (a panic leaves it
            // to the next run).
            for e in unsafe { &mut *self.0.seen.get() }.iter_mut() { e.1 = e.2; }
        }
        // Never a change: its readers read the entries.
        false
    }
    fn clear(&mut self, _: &Plane, _: &Plane) { self.0.rule = None; }
}

/// `collect` by key: the chain's items, entry by entry (the noted
/// entries since it ran: those written, and those whose stages read a
/// cell that changed; all of them when such a cell is read by many).
/// `slots`: each source slot's output slot, as last found (checked by
/// key before use): a full run writes its entries without a lookup each.
struct CollectCol<K, V, S, A> { src: u32, from: Id, out: u32, stage: S, around: A, deltas: UnsafeCell<Vec<u32>>, noted: UnsafeCell<Plane>, slots: UnsafeCell<Vec<u32>>, reads: UnsafeCell<Reads>, pulling: core::cell::Cell<bool>, dead: bool, unit: Chunks<MaybeUninit<()>>, _kv: PhantomData<fn() -> (K, V)> }

/// Which entries' stages read which cells: `by_cell` (cell, source slot)
/// pairs, `by_slot` each slot's cells (to drop its pairs when it runs
/// again). Only stages that read cells fill them.
#[derive(Default)]
struct Reads { by_cell: alloc::collections::BTreeSet<(Id, u32)>, by_slot: Vec<Vec<Id>>, live: usize, new: alloc::collections::BTreeSet<Id>, scratch: Vec<Id> }

impl Reads {
    fn clear(&mut self) { self.by_cell.clear(); for v in &mut self.by_slot { v.clear(); } }
    /// Slot `s`'s stages read `cells` (those of its run before, dropped).
    fn set(&mut self, s: u32, cells: &[Id]) {
        if self.by_slot.len() <= s as usize { if cells.is_empty() { return; } self.by_slot.resize_with(s as usize + 1, Vec::new); }
        let mine = &mut self.by_slot[s as usize];
        for &c in mine.iter() { self.by_cell.remove(&(c, s)); }
        mine.clear();
        for &c in cells { if self.by_cell.insert((c, s)) { mine.push(c); } }
    }
}

impl<M: Mode, B: Brand, K: Ord + Clone, V, S: Stage<M, B, K, V>> Ops<M, B> for CollectCol<K, V, S, B::Around> where S::Out: Clone + PartialEq {
    fn vals(&self) -> *const () { &self.unit as *const _ as *const () }
    fn run(&self, cx: &Cx<M, B>, _: u32, _: (usize, usize), had: bool, full: bool) -> bool {
        if self.dead { return false; }
        // Over a projection: its producer first (its writes are noted here).
        if self.from != NONE { self.pulling.set(true); cx.fetch(self.from); self.pulling.set(false); }
        let col = cx.keyed_ref::<K, V>(self.src);
        let deltas = unsafe { &mut *self.deltas.get() };
        let noted = unsafe { &mut *self.noted.get() };
        let reads = unsafe { &mut *self.reads.get() };
        let old = cx.gr().reads.len();
        reads.new.clear();
        // Entry `s`'s stages, what they read kept as its.
        let apply = |s: u32, key: &K, v: &V, reads: &mut Reads| {
            let mut into = core::mem::take(&mut reads.scratch);
            let t = cx.reads_apart(old, &mut reads.new, &mut into, || B::rule(&self.around, cx, || self.stage.apply(cx, key, v, |t| t.clone()).ok()));
            reads.set(s, &into);
            reads.scratch = into;
            t
        };
        for &s in deltas.iter() { noted.remove(s); }
        if had && !full {
            // Those let in at once come as they came to the source.
            col.came.sort(deltas, |s| *s);
            for s in deltas.drain(..) {
                let key = &col.keys[s as usize];
                let now = if cx.g().fams[self.src as usize].marks.get(PRESENT, s) { apply(s, key, unsafe { col.vals[s as usize].assume_init_ref() }, reads) } else { reads.set(s, &[]); None };
                cx.out_write::<K, S::Out>(self.out, key, now);
            }
        } else {
            deltas.clear();
            reads.clear();
            let mut seen = Plane::default();
            let slots = unsafe { &mut *self.slots.get() };
            if slots.len() < col.vals.len() { slots.resize(col.vals.len(), u32::MAX); }
            reads.live = 0;
            for (s, key, v) in cx.entries::<K, V>(self.src) {
                reads.live += 1;
                if let Some(t) = apply(s, key, v, reads) {
                    let s = s as usize;
                    let o = {
                        let out = cx.keyed_col::<K, S::Out>(self.out);
                        let o = slots[s];
                        // (One without an entry goes by the index: its
                        // key may have another since.)
                        ((o as usize) < out.keys.len() && cx.gr().fams[self.out as usize].marks.get(PRESENT, o) && out.keys[o as usize] == *key).then_some(o)
                    };
                    let o = o.unwrap_or_else(|| { let o = cx.keyed_slot::<K, S::Out>(self.out, key.clone()).0; slots[s] = o; o });
                    cx.out_write_slot::<K, S::Out>(self.out, o, Some(t));
                    seen.insert(o);
                }
            }
            cx.out_keep::<K, S::Out>(self.out, &seen);
        }
        false
    }
    fn clear(&mut self, _: &Plane, _: &Plane) {
        self.dead = true;
        self.deltas.get_mut().clear();
        *self.noted.get_mut() = Plane::default();
        *self.reads.get_mut() = Reads::default();
    }
    fn note(&self, s: u32, _: Option<*const ()>) {
        if !unsafe { &mut *self.noted.get() }.insert(s) { return; }
        unsafe { (*self.deltas.get()).push(s) };
    }
    fn owes(&self, s: u32) -> bool { unsafe { &*self.noted.get() }.contains(s) }
    fn pulling(&self) -> bool { self.pulling.get() }
    fn cell_changed(&self, x: Id) -> bool {
        if self.dead { return false; }
        let reads = unsafe { &*self.reads.get() };
        // Read by a quarter of the entries or more (or by none of them: a
        // read outside the stages): everything again, slot by slot.
        let many = reads.live / 4;
        let readers = reads.by_cell.range((x, 0)..=(x, u32::MAX));
        if readers.clone().nth(many).is_some() || readers.clone().next().is_none() { return false; }
        for &(_, s) in readers { self.note(s, None); }
        true
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// A collection a rule writes, as in Solid's `createProjection`: `rule`
    /// edits it through a [`Draft`] (set keys, remove them, or `reconcile`
    /// to a whole new content). A reader of one key runs again only when
    /// that key's value changes. The rule runs when read after what it read
    /// changed; how much it does then is up to it. For a collection mapped
    /// or filtered entry by entry, `chain.collect` does only the changed
    /// entries.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn project<K: Ord + Clone + Shares<M> + Outlives<B>, V: PartialEq + Shares<M> + Outlives<B>, F: Fn(&Cx<M, B>, &mut Draft<'_, K, V, M, B>) + Holds<M> + Outlives<B>>(&mut self, rule: F) -> Projection<K, V, B> {
        self.project_in(Sorted::new(), rule)
    }

    /// [`Self::project`], its keys numbered densely by `number` (as
    /// [`Cx::keyed_dense`]'s).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn project_dense<K: Ord + Clone + Shares<M> + Outlives<B>, V: PartialEq + Shares<M> + Outlives<B>, F: Fn(&Cx<M, B>, &mut Draft<'_, K, V, M, B>) + Holds<M> + Outlives<B>>(&mut self, number: fn(&K) -> u32, rule: F) -> Projection<K, V, B> {
        self.project_in(Sorted::dense(number), rule)
    }

    #[cfg_attr(feature = "diagnostics", track_caller)]
    fn project_in<K: Ord + Clone + Shares<M> + Outlives<B>, V: PartialEq + Shares<M> + Outlives<B>, F: Fn(&Cx<M, B>, &mut Draft<'_, K, V, M, B>) + Holds<M> + Outlives<B>>(&mut self, index: Sorted<K>, rule: F) -> Projection<K, V, B> {
        self.new_projection::<K, V, (ProjectCol<F, B::Around>, PhantomData<fn() -> (K, V)>)>(index, Kind::Project, |out| {
            let col = (ProjectCol { out, rule: Some(rule), around: B::Around::here(), unit: Chunks::new(), seen: UnsafeCell::new(Vec::new()) }, PhantomData::<fn() -> (K, V)>);
            col.0.unit.push(MaybeUninit::uninit());
            col
        })
    }

    /// A projection: its collection, a family of its own, and the family
    /// after it, its producer (slot 0, dirty), whose column `make` makes
    /// given the collection's. The two go to a pair's place, if one with a
    /// producer of the same type ended.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub(crate) fn new_projection<K: Ord + Clone, V, C: Ops<M, B>>(&mut self, index: Sorted<K>, kind: Kind, make: impl FnOnce(u32) -> C) -> Projection<K, V, B> {
        self.before_write();
        self.assert_building_live();
        let place = self.free_place(type_key::<C>());
        let o = place.unwrap_or(self.gr().fams.len() as u32);
        let mut out = Fam::new(Kind::Keyed, erase(Box::new(KeyedCol::<K, V>(UnsafeCell::new(KeyedData::new(index))))));
        out.produced = true;
        let mut made = Fam::new(kind, erase(Box::new(make(o))));
        made.produces = true;
        made.slot();
        made.marks.set(DIRTY, 0);
        if place.is_some() {
            self.replace_fam(o, out);
            self.replace_fam(o + 1, made);
        } else {
            let fams = &mut self.g.get_mut().fams;
            fams.push(out);
            fams.push(made);
        }
        #[cfg(feature = "diagnostics")]
        if matches!(kind, Kind::Sum | Kind::MapFold) { self.g.get_mut().diagnostics.created(id(o + 1, 0), None); }
        self.own_fam(o);
        self.own_fam(o + 1);
        Projection::at(id(o, WHOLE), self)
    }

    /// Writes `key`'s entry of output collection `f` to `v` (`None`:
    /// removed), if it differs; its slot (none for a key absent and left
    /// so).
    pub(crate) fn out_write<K: Ord + Clone, V: PartialEq>(&self, f: u32, key: &K, v: Option<V>) -> Option<u32> {
        self.out_write_changed(f, key, v).0
    }

    /// [`out_write`](Self::out_write), and whether it changed the entry.
    pub(crate) fn out_write_changed<K: Ord + Clone, V: PartialEq>(&self, f: u32, key: &K, v: Option<V>) -> (Option<u32>, bool) {
        let col = self.keyed_col::<K, V>(f);
        let s = match &v {
            Some(_) => self.keyed_slot::<K, V>(f, key.clone()).0,
            None => match col.index.get(key) { Some(s) => s, None => return (None, false) },
        };
        self.out_write_slot::<K, V>(f, s, v)
    }

    /// [`out_write_changed`](Self::out_write_changed) at `s`, the slot
    /// of the key written.
    pub(crate) fn out_write_slot<K: Ord + Clone, V: PartialEq>(&self, f: u32, s: u32, v: Option<V>) -> (Option<u32>, bool) {
        let col = self.keyed_col::<K, V>(f);
        let had = self.gr().fams[f as usize].marks.get(PRESENT, s);
        if !had && v.is_none() { return (Some(s), false); }
        if let (true, Some(v)) = (had, &v) { if unsafe { col.vals[s as usize].assume_init_ref() } == v { return (Some(s), false); } }
        let old = had.then(|| col.vals[s as usize].as_ptr() as *const ());
        self.note_whole(f, s, old);
        let held = had || (v.is_some() && self.unbury_entry(f, s));
        let arrives_or_goes = had != v.is_some();
        let old = match v {
            Some(v) => {
                let old = core::mem::replace(&mut col.vals[s as usize], MaybeUninit::new(v));
                let marks = &mut self.g().fams[f as usize].marks;
                if !had { col.arrives(s, marks); }
                marks.set(PRESENT, s);
                old
            }
            None => { self.entry_gone(f, s); core::mem::replace(&mut col.vals[s as usize], MaybeUninit::uninit()) }
        };
        self.changed(id(f, s));
        if arrives_or_goes { self.members_changed(f); }
        // SAFETY: the slot held a value when `held`. Dropped last: a drop may
        // panic, and the slot holds the new one (or none).
        if held { drop(unsafe { old.assume_init() }) }
        (Some(s), true)
    }

    /// Removes every entry of output collection `f` whose slot is not in
    /// `keep`.
    pub(crate) fn out_keep<K: Ord + Clone, V: PartialEq>(&self, f: u32, keep: &Plane) {
        let n = self.keyed_ref::<K, V>(f).keys.len() as u32;
        for s in 0..n {
            if keep.contains(s) || !self.gr().fams[f as usize].marks.get(PRESENT, s) { continue; }
            self.out_write_slot::<K, V>(f, s, None);
        }
    }
}

impl<K: Ord + Clone, V, S, B: Brand, M: Mode> Chain<K, V, S, B, M> where S: Stage<M, B, K, V> {
    /// The items as a collection, by key (each entry's item; an entry the
    /// stages leave out, absent), kept entry by entry: a write to an entry
    /// runs its stages alone, and a reader of a key runs again only when
    /// that key's item changes. [`Cx::iter`] goes over them in the order they
    /// came here, those of one run as they came to the source: an entry the
    /// stages let in later comes last.
    /// Composes: a projection's own chains.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn collect(mut self, cx: &mut Cx<M, B>) -> Projection<K, S::Out, B> where S::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> {
        self.make(cx);
        cx.check_at(self.c.stamp, self.c.id);
        let src = fam_of(self.c.id);
        // A sink of its source: noted on its writes; a sum for the marks
        // (a cell its stages read folds everything again).
        let p = cx.new_projection::<K, S::Out, CollectCol<K, V, S, B::Around>>(Sorted::new(), Kind::Sum, |out| {
            let col = CollectCol { src, from: self.from, out, stage: self.s, around: B::Around::here(), deltas: UnsafeCell::new(Vec::new()), noted: UnsafeCell::new(Plane::default()), slots: UnsafeCell::new(Vec::new()), reads: UnsafeCell::new(Reads::default()), pulling: Default::default(), dead: false, unit: Chunks::new(), _kv: PhantomData };
            col.unit.push(MaybeUninit::uninit());
            col
        });
        let made = producer(fam_of(p.id));
        cx.g.get_mut().fams[src as usize].notify.push(made);
        cx.fam_over(fam_of(made), &[src]);
        p
    }
}

/// One entry of a collection, as a place (a list row's): `get` reads it
/// (tracking that key alone, as [`Cx::get`]), `get_mut` writes it (as
/// [`Cx::get_mut`]); `None` while the key is absent.
pub struct Entry<K, V, B: Brand = Dynamic, Stamp = <B as Brand>::Stamp> { c: Keyed<K, V, B, Stamp>, key: K }

impl<K: Clone, V, B: Brand> Clone for Entry<K, V, B> { fn clone(&self) -> Self { Entry { c: self.c, key: self.key.clone() } } }

impl<K, V, B: Brand> Entry<K, V, B> {
    /// The entry `key` of `c`.
    pub fn new(c: Keyed<K, V, B>, key: K) -> Self { Entry { c, key } }
    /// Its key.
    pub fn key(&self) -> &K { &self.key }
}

impl<K: Ord + Clone, V, B: Brand> Entry<K, V, B> {
    /// Its value, if the key is there.
    pub fn get<'a, M: Mode, C: Brand>(&self, cx: &'a Cx<M, C>) -> Option<&'a V> where B: Under<C>, K: 'a, V: 'a { cx.get(self.c, &self.key) }
    /// Its value to write (marking that key alone), if the key is there.
    pub fn get_mut<'a, M: Mode, C: Brand>(&self, cx: &'a mut Cx<M, C>) -> Option<&'a mut V> where B: Under<C>, K: 'a, V: 'a { cx.get_mut(self.c, &self.key) }
}

impl<K, V, B: Brand> Keyed<K, V, B> {
    /// Entry `key`, as a place.
    pub fn entry(self, key: K) -> Entry<K, V, B> { Entry::new(self, key) }
}

/// `cx[&entry]`: the entry's value (tracking that key alone). Panics if
/// the key is absent: a row reads its own entry, which is there while the
/// row is.
impl<'e, M: Mode, B: Brand, H: Under<B>, K: Ord + Clone + 'static, V: 'static> Index<&'e Entry<K, V, H>> for Cx<M, B> {
    type Output = V;
    #[track_caller]
    fn index(&self, e: &'e Entry<K, V, H>) -> &V { self.get(e.c, &e.key).expect("an entry read while its key is absent") }
}

/// `cx[&entry] = v`: writes the entry (marking that key alone).
impl<'e, M: Mode, B: Brand, H: Under<B>, K: Ord + Clone + 'static, V: 'static> IndexMut<&'e Entry<K, V, H>> for Cx<M, B> {
    #[track_caller]
    fn index_mut(&mut self, e: &'e Entry<K, V, H>) -> &mut V { self.get_mut(e.c, &e.key).expect("an entry written while its key is absent") }
}

impl<K, V, B: Brand> Entry<K, V, B> {
    /// Its collection.
    pub fn collection(&self) -> Keyed<K, V, B> { self.c }
    /// The same entry, as a handle of a scope within its collection's
    /// (`within`, for fresh brands).
    pub fn restamped<C: Brand<Stamp = B::Stamp>>(self) -> Entry<K, V, C> { Entry { c: Keyed { id: self.c.id, stamp: self.c.stamp, _t: PhantomData }, key: self.key } }
}
