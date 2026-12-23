//! Models: a struct whose fields are cells of their own
//! (`#[derive(Model)]`). A rule reading one field does
//! not run for a change of another.
//!
//! A model is its value, an input (the whole: `cx[app]`), and a slot per
//! field in a family of its type's ("aspects": no values, a field's
//! readers and marks), in pre-order: a nested model's (`#[model]`) fields
//! follow its own slot. A read of a field records its slot; of the whole,
//! the input. A write marks what it covers: the field's slot and the slots
//! below it (a nested model's fields), the slots above it (the nested
//! models it is in: their readers read them whole), and the whole input.
//! So a field's change goes up a model, never sideways. Ordinary slots and
//! edges: nothing on the other paths.

use super::*;

/// No nested model above.
const NO_UP: u32 = u32::MAX;

/// A handle of the whole model (no slot of its own: the input).
const WHOLE_NODE: u32 = u32::MAX;

/// A struct with `#[derive(Model)]`: its fields' handles.
pub trait Model: Sized + 'static {
    /// Its slots: a field each, a nested model's own after its field.
    const NODES: u32;
    /// The handles, over model `R` (the root value's type).
    type Cells<R: 'static, B: Brand>: Copy;
    /// Its fields borrowed mutably at once ([`Cx::fields`]).
    type Mut<'a>;
    #[doc(hidden)]
    fn __cells<R: 'static, B: Brand>(whole: Field<R, Self, B>) -> Self::Cells<R, B>;
    #[doc(hidden)]
    fn __ups(parent: u32, next: &mut u32, ups: &mut Vec<u32>);
    #[cfg(feature = "diagnostics")]
    #[doc(hidden)]
    fn __names(names: &mut Vec<&'static str>) { names.resize(names.len() + Self::NODES as usize, "?"); }
    #[doc(hidden)]
    fn __split<'a>(whole: Lend<'a>) -> Self::Mut<'a>;
}

/// A model's handles: its whole.
pub trait ModelCells<B: Brand>: Copy {
    /// The type of the cell the model is in.
    type Root: 'static;
    /// The model.
    type Model: Model;
    #[doc(hidden)]
    fn __whole(self) -> Field<Self::Root, Self::Model, B>;
}

/// A field of model `R`'s value (or its whole, or a nested model's): read
/// and written alone (`cx[f]`, `cx[f] = v`, `cx.set(f, v)`).
pub struct Field<R, F, B: Brand = Dynamic> {
    /// The root value: an input of `R`.
    value: Id,
    /// The aspects family; this field's slot (`WHOLE_NODE`: the whole);
    /// the slots below it.
    af: u32,
    node: u32,
    first: u32,
    end: u32,
    /// Its place in the root value.
    offset: u32,
    stamp: B::Stamp,
    /// Invariant in its types (as a cell handle).
    _t: PhantomData<fn((R, F)) -> (R, F)>,
}

impl<'r, 's, 'p, R, F, A: crate::Around> Field<R, F, Fresh<'r, 's, 'p, A>> {
    /// This handle in a scope within its own (as [`Input::within`]).
    pub fn within<'t, 'q>(self) -> Field<R, F, Fresh<'r, 't, 'q, A>> where 's: 't { Field { value: self.value, af: self.af, node: self.node, first: self.first, end: self.end, offset: self.offset, stamp: (), _t: PhantomData } }
}
impl<R, F, B: Brand> Clone for Field<R, F, B> { fn clone(&self) -> Self { *self } }
impl<R, F, B: Brand> Copy for Field<R, F, B> {}
// A handle is an index: it may go to any thread.
unsafe impl<R, F, B: Brand> Send for Field<R, F, B> {}
unsafe impl<R, F, B: Brand> Sync for Field<R, F, B> {}

impl<R, F, B: Brand> Field<R, F, B> {
    /// A field of this (model) field: slot `node`, those below it
    /// `first..end`, at `offset` in this one.
    #[doc(hidden)]
    pub fn __child<G>(self, node: u32, first: u32, end: u32, offset: usize) -> Field<R, G, B> {
        Field { value: self.value, af: self.af, node, first, end, offset: self.offset + offset as u32, stamp: self.stamp, _t: PhantomData }
    }
    /// Whether two handles name the same field of the same value.
    pub fn raw_eq(self, o: Self) -> bool { (self.value, self.af, self.node) == (o.value, o.af, o.node) }
    /// Its first slot below (a model's first field).
    #[doc(hidden)]
    pub fn __first(self) -> u32 { self.first }
    fn of<M: Mode, C: Brand>(self, cx: &Cx<M, C>) -> Id where B: Under<C> {
        cx.check_at(<B as Under<C>>::restamp(self.stamp), self.value);
        self.value
    }
}

impl<R, F, B: Brand, C: Brand> Lives<C> for Field<R, F, B> where B: Under<C> {
    fn __place(self) -> (C::Stamp, u64) { (<B as Under<C>>::restamp(self.stamp), self.value) }
}

impl<R, F, B: Brand, C: Brand> Handle<C> for Field<R, F, B> where B: Under<C> {
    fn raw(self) -> u64 { if self.node == WHOLE_NODE { self.value } else { id(self.af, self.node) } }
    fn __check_root(self, root: u64) { C::check(<B as Under<C>>::restamp(self.stamp), root); }
    fn __owner(self) -> Option<(u64, u32)> { B::generation(self.stamp).map(|n| (self.value, n)) }
}

#[cfg(feature = "diagnostics")]
impl<R, F, B: Brand, C: Brand> DiagnosticTarget<C> for Field<R, F, B> where B: Under<C> {
    fn diagnostic_id<M: Mode>(self, cx: &Cx<M, C>) -> u64 {
        self.of(cx);
        <Self as Handle<C>>::raw(self)
    }
}

/// A model type's aspect slots: no values; each slot's nested model above;
/// blocks freed; collection entries' blocks (by collection and slot).
struct AspectCol { ups: UnsafeCell<Vec<u32>>, free: UnsafeCell<Vec<u32>>, entries: UnsafeCell<BTreeMap<(u32, u32), u32>>, hooks: UnsafeCell<BTreeMap<u32, u32>> }

/// A field of a writable cell (`fields` of a `Writable`): no aspect slots,
/// a write marks the cell.
const NO_AF: u32 = u32::MAX;
impl<M: Mode, B: Brand> Ops<M, B> for AspectCol {
    fn vals(&self) -> *const () { core::ptr::null() }
    /// A slot of an entry's model reads its hook: run, it reads it again
    /// (the entry's next write reaches it so) and passes the change on.
    fn run(&self, cx: &Cx<M, B>, _: u32, _: (usize, usize), _: bool, _: bool) -> bool {
        if let &[hook] = Cx::<M, B>::sources_of(cx.g(), cx.gr().running) {
            // Up to date too: one left dirty would not be raised again.
            cx.refresh(hook);
            cx.record(hook);
        }
        true
    }
}

/// A collection's hook for its entries' models: a map's place on its
/// `notify` list (slot `s` raised when entry `s` is written whole), read
/// by the slots of entry `s`'s model. Runs as a change.
/// It keeps where those slots are: the models' aspect family, and how many
/// each has.
struct HookCol { af: u32, nodes: u32 }
impl<M: Mode, B: Brand> Ops<M, B> for HookCol {
    fn vals(&self) -> *const () { core::ptr::null() }
    fn run(&self, _: &Cx<M, B>, _: u32, _: (usize, usize), _: bool, _: bool) -> bool { true }
}

/// The aspects of model type `T` (a type key).
struct Aspects<T>(PhantomData<T>);

impl<M: Mode, B: Brand> Cx<M, B> {
    /// A model: `value` as an input, each field a handle of its own
    /// (`#[derive(Model)]`).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn model<T: Model + Shares<M> + Outlives<B>>(&mut self, value: T) -> T::Cells<T, B> {
        let v = self.input_in(value);
        let n = T::NODES;
        let af = self.aspect_fam::<T>();
        let base = self.aspect_block::<T>(af);
        // Made in a scope: its slots go with it.
        if n > 0 {
            let end: Box<dyn FnOnce(&mut Self) + '_> = Box::new(move |cx: &mut Self| cx.end_model(af, base, n));
            // SAFETY: numbers only; only the bound changes.
            self.cleanup_in_scope(unsafe { core::mem::transmute::<Box<dyn FnOnce(&mut Self) + '_>, crate::scope::Cleanup<M, B>>(end) });
        }
        let whole = Field { value: v.id, af, node: WHOLE_NODE, first: base, end: base + n, offset: 0, stamp: self.stamp_at(v.id), _t: PhantomData };
        T::__cells(whole)
    }

    /// A block of `T::NODES` aspect slots in family `af` (one freed, or
    /// new), each slot's nested model above set.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    fn aspect_block<T: Model>(&self, af: u32) -> u32 {
        let n = T::NODES;
        let fam = &mut self.g().fams[af as usize];
        // SAFETY: the family's column is an `AspectCol` (its key is `T`'s).
        let col = unsafe { &*(fam.ops as *const dyn Ops<M, B> as *const AspectCol) };
        let (ups, free) = unsafe { (&mut *col.ups.get(), &mut *col.free.get()) };
        let base = match free.pop() {
            Some(b) => { for s in b..b + n { fam.marks.revive(s); } b }
            None => { let b = fam.readers.len() as u32; for _ in 0..n { fam.slot(); } ups.resize((b + n) as usize, NO_UP); b }
        };
        let mut rel = Vec::with_capacity(n as usize);
        T::__ups(NO_UP, &mut 0, &mut rel);
        for (i, &u) in rel.iter().enumerate() { ups[base as usize + i] = if u == NO_UP { NO_UP } else { base + u }; }
        #[cfg(feature = "diagnostics")]
        {
            let root = core::any::type_name::<T>().rsplit("::").next().unwrap();
            let mut names = Vec::with_capacity(n as usize);
            T::__names(&mut names);
            let diagnostics = &mut self.g().diagnostics;
            for (i, (&parent, name)) in rel.iter().zip(names).enumerate() {
                let prefix = if parent == NO_UP { root } else {
                    diagnostics.name(id(af, base + parent)).unwrap_or(root)
                };
                let path = alloc::format!("{prefix}.{name}");
                diagnostics.created(id(af, base + i as u32), Some(path));
            }
        }
        base
    }

    /// Model type `T`'s aspect family, made if need be (from a rule too: a
    /// family is pushed, no family's record is borrowed across a rule).
    fn aspect_fam<T: Model>(&self) -> u32 {
        let key = (Kind::Aspect as u8, type_key::<Aspects<T>>());
        if let Some(&f) = self.gr().by_type.get(&key) { return f; }
        #[cfg(feature = "std")]
        if self.gr().running == PAR { par::conflict() }
        let g = self.g();
        let mut fam = Fam::new(Kind::Aspect, erase(Box::new(AspectCol { ups: UnsafeCell::new(Vec::new()), free: UnsafeCell::new(Vec::new()), entries: UnsafeCell::new(BTreeMap::new()), hooks: UnsafeCell::new(BTreeMap::new()) })));
        // Its slots are reused by the block (`AspectCol::free`).
        fam.placed = true;
        g.fams.push(fam);
        let f = g.fams.len() as u32 - 1;
        g.by_type.insert(key, f);
        f
    }

    /// Entry `key` of collection `c`, whose values are a model, as that
    /// model's cells: `cx[note.title]` reads that note's title and tracks
    /// it alone; `cx[note.title] = ..` marks it alone (and the collection's
    /// iteration, sums and maps, as a write to the entry). Made once per
    /// entry (asked for again, a lookup), from a rule too. Reading it with
    /// the key absent panics, and so does asking for it of a collection
    /// whose scope has ended.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn cells_of<K: Ord + Clone, V: Model, H: Under<B>>(&self, c: Keyed<K, V, H>, key: &K) -> V::Cells<V, B> {
        let f = fam_of(c.of(self));
        // New cells of a collection that ended would never be freed. (A named
        // context's handles are not checked.)
        let of_the_living = |cx: &Self| if cx.gr().fams[f as usize].ended != Ended::No { disposed() };
        let s = match self.keyed_ref::<K, V>(f).index.get(key) {
            Some(s) => s,
            None => {
                #[cfg(feature = "std")]
                if self.gr().running == PAR { par::conflict() }
                of_the_living(self);
                self.keyed_slot::<K, V>(f, key.clone()).0
            }
        };
        let af = self.aspect_fam::<V>();
        let fam = &self.gr().fams[af as usize];
        // SAFETY: an `AspectCol`. Parallel readers only use the shared
        // lookup. Creating a block or claiming a slot needs the graph thread.
        let entries = unsafe { &*(*(fam.ops as *const dyn Ops<M, B> as *const AspectCol)).entries.get() };
        let base = match entries.get(&(f, s)) {
            Some(&b) => b,
            None => {
                #[cfg(feature = "std")]
                if self.gr().running == PAR { par::conflict() }
                of_the_living(self);
                // Its cells hold the slot while it has an entry, or a reader.
                let marks = &mut self.g().fams[f as usize].marks;
                marks.set(PINNED, s);
                let there = marks.get(PRESENT, s);
                marks.clear(GHOST, s);
                let b = self.aspect_block::<V>(af);
                // SAFETY: an `AspectCol`.
                let col = unsafe { &*(self.gr().fams[af as usize].ops as *const dyn Ops<M, B> as *const AspectCol) };
                unsafe { (*col.entries.get()).insert((f, s), b) };
                // The collection's writes to entry `s` reach its fields:
                // through the hook's slot `s`, which they read.
                let hf = self.entry_hook_fam(col, f, af, V::NODES);
                let hfam = &mut self.g().fams[hf as usize];
                while hfam.readers.len() <= s as usize { let n = hfam.slot(); let _ = n; }
                // Raised by writes before anything read it: fresh now, or
                // the entry's next write would not raise it.
                hfam.marks.clear(DIRTY, s);
                for a in b..b + V::NODES {
                    let g = self.g();
                    let start = g.reads.len();
                    g.reads.push(id(hf, s));
                    self.reconcile(id(af, a), start);
                }
                // No entry there: the slot is another key's to take, as one
                // a removed entry left (its cells are refused then).
                if !there { self.entry_gone(f, s); }
                b
            }
        };
        let whole = Field { value: id(f, s), af, node: WHOLE_NODE, first: base, end: base + V::NODES, offset: 0, stamp: self.stamp_at(id(f, s)), _t: PhantomData };
        V::__cells(whole)
    }

    /// `entry`'s fields as cells ([`cells_of`](Self::cells_of) with the
    /// entry's collection and key): a row gets its record's cells from the
    /// entry it was given.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn cells<K: Ord + Clone, V: Model, H: Under<B>>(&self, entry: &crate::Entry<K, V, H>) -> V::Cells<V, B> {
        self.cells_of(entry.collection(), entry.key())
    }

    /// Collection `f`'s hook for its entries' models (made if need be).
    fn entry_hook_fam(&self, col: &AspectCol, f: u32, af: u32, nodes: u32) -> u32 {
        // SAFETY: only the graph's thread touches the column.
        let hooks = unsafe { &mut *col.hooks.get() };
        if let Some(&hf) = hooks.get(&f) { return hf; }
        let hf = self.place_fam(Kind::Aspect, Box::new(HookCol { af, nodes }));
        hooks.insert(f, hf);
        self.g().fams[f as usize].notify.push(id(hf, WHOLE));
        self.fam_over(hf, &[f]);
        hf
    }

    /// Collection family `f` ends: its entries' models end, their blocks
    /// reused. Their hook's family, if they had one, to end with it.
    pub(crate) fn end_entries(&mut self, f: u32) -> Option<u32> {
        let g = self.g.get_mut();
        let hf = g.fams[f as usize].notify.iter().map(|&x| fam_of(x)).find(|&h| g.fams[h as usize].kind == Kind::Aspect)?;
        // SAFETY: a hook on a `notify` list has a `HookCol`, its `af` an
        // `AspectCol`.
        let &HookCol { af, nodes } = unsafe { &*(g.fams[hf as usize].ops as *const dyn Ops<M, B> as *const HookCol) };
        let bases: Vec<u32> = unsafe {
            let col = &*(g.fams[af as usize].ops as *const dyn Ops<M, B> as *const AspectCol);
            (*col.hooks.get()).remove(&f);
            let entries = &mut *col.entries.get();
            let slots: Vec<_> = entries.range((f, 0)..=(f, u32::MAX)).map(|(&at, _)| at).collect();
            slots.iter().filter_map(|at| entries.remove(at)).collect()
        };
        for base in bases { self.end_model(af, base, nodes); }
        Some(hf)
    }

    /// The model cells of entry `s` of collection `f` (made for it: the slot
    /// is `PINNED`): their aspect family, their first slot, how many.
    fn entry_block(&self, f: u32, s: u32) -> Option<(u32, u32, u32)> {
        let g = self.gr();
        let hf = g.fams[f as usize].notify.iter().map(|&x| fam_of(x)).find(|&h| g.fams[h as usize].kind == Kind::Aspect)?;
        // SAFETY: a hook on a `notify` list has a `HookCol`, its `af` an
        // `AspectCol`; only the graph's thread touches them.
        unsafe {
            let &HookCol { af, nodes } = &*(g.fams[hf as usize].ops as *const dyn Ops<M, B> as *const HookCol);
            let col = &*(g.fams[af as usize].ops as *const dyn Ops<M, B> as *const AspectCol);
            (*col.entries.get()).get(&(f, s)).map(|&base| (af, base, nodes))
        }
    }

    /// Whether a rule reads a model cell of the entry that was at slot `s`
    /// of collection `f`.
    pub(crate) fn entry_read(&self, f: u32, s: u32) -> bool {
        let Some((af, base, n)) = self.entry_block(f, s) else { return false };
        let g = self.gr();
        let fam = &g.fams[af as usize];
        (base..base + n).any(|a| !Self::unread(fam, a) || fam.marks.get(COMPUTING, a) || g.reads.contains(&id(af, a)))
    }

    /// The entry that was at slot `s` of collection `f` is gone, and nothing
    /// reads its model cells: they end (their block another model's), and
    /// their handles are refused. Whether the slot may be another key's.
    #[cold]
    pub(crate) fn end_entry(&self, f: u32, s: u32) -> bool {
        if let Some((af, base, n)) = self.entry_block(f, s) {
            for a in base..base + n {
                let g = self.g();
                #[cfg(feature = "diagnostics")]
                g.diagnostics.forget(id(af, a));
                Self::cut(&mut g.fams, id(af, a));
            }
            // SAFETY: an `AspectCol`.
            let col = unsafe { &*(self.gr().fams[af as usize].ops as *const dyn Ops<M, B> as *const AspectCol) };
            unsafe {
                (*col.entries.get()).remove(&(f, s));
                (*col.free.get()).push(base);
            }
        }
        let g = self.g();
        g.first = u64::MAX;
        let fam = &mut g.fams[f as usize];
        fam.marks.clear(PINNED, s);
        fam.next_generation(s)
    }

    /// A model's scope ended: its slots are cut and their block reused.
    fn end_model(&mut self, af: u32, base: u32, n: u32) {
        for s in base..base + n { self.retire_cell(id(af, s)); }
        let fam = &self.g.get_mut().fams[af as usize];
        // SAFETY: an `AspectCol`.
        let col = unsafe { &*(fam.ops as *const dyn Ops<M, B> as *const AspectCol) };
        unsafe { (*col.free.get()).push(base) };
    }

    /// Field `f` changed: what it covers is marked.
    fn mark_field(&self, value: Id, af: u32, node: u32, first: u32, end: u32) {
        let vf = fam_of(value);
        if self.gr().fams[vf as usize].kind == Kind::Keyed {
            // An entry: as a write to it (sums take its value before), its
            // other fields left alone (the hook passes).
            // A field of an entry that went with its collection: nothing.
            if slot_of(value) as usize >= self.gr().fams[vf as usize].readers.len() { return; }
            // SAFETY: the column lives with the graph.
            let old = unsafe { (*self.gr().fams[vf as usize].ops).entry(slot_of(value)) };
            // The hook is taken off the collection's list meanwhile.
            let hook = if af == NO_AF { None } else {
                // SAFETY: an `AspectCol`.
                let col = unsafe { &*(self.gr().fams[af as usize].ops as *const dyn Ops<M, B> as *const AspectCol) };
                unsafe { (*col.hooks.get()).get(&vf).copied() }
            };
            let notify = &mut self.g().fams[vf as usize].notify;
            let at = hook.and_then(|hf| notify.iter().position(|&x| x == id(hf, WHOLE)));
            let taken = at.map(|i| notify.swap_remove(i));
            self.note_whole(vf, slot_of(value), Some(old));
            if let Some(x) = taken { self.g().fams[vf as usize].notify.push(x); }
        }
        #[cfg(feature = "audit")]
        if af == NO_AF { self.g().fams[vf as usize].marks.set(WRITTEN, slot_of(value)); }
        self.changed(value);
        if af == NO_AF { return; }
        let fam = &self.gr().fams[af as usize];
        // SAFETY: an `AspectCol`.
        let ups = unsafe { &*(*(fam.ops as *const dyn Ops<M, B> as *const AspectCol)).ups.get() };
        if node != WHOLE_NODE {
            self.changed(id(af, node));
            let mut u = ups[node as usize];
            while u != NO_UP { self.changed(id(af, u)); u = ups[u as usize]; }
        }
        for s in first..end { self.changed(id(af, s)); }
    }

    /// Field `f`'s place.
    fn field_ptr<R, F, H: Under<B>>(&self, f: Field<R, F, H>) -> *mut F {
        let v = f.of(self);
        let fam = &self.gr().fams[fam_of(v) as usize];
        let root: *mut R = match fam.kind {
            // SAFETY: the root value is an input of `R`, slot `slot_of(v)`.
            // (The column is only looked at: rules on several threads may.)
            Kind::Input => unsafe { (&*self.input_vals::<R>(v)).as_ptr().add(slot_of(v) as usize).cast::<R>().cast_mut() },
            // A collection's entry (its key's type left out: the layout is
            // the same).
            Kind::Keyed => {
                if slot_of(v) as usize >= fam.readers.len() || !fam.marks.get(PRESENT, slot_of(v)) { panic!("an entry's model read with its key absent") }
                // SAFETY: present, so in place. (Not through a `&mut` to the
                // value: fields of it read before may still be borrowed.)
                self.keyed_ref::<(), R>(fam_of(v)).vals.at(slot_of(v)).cast::<R>()
            }
            // A writable cell's value (brought up to date by `fields`).
            _ => self.derived_value::<R>(v) as *const R as *mut R,
        };
        // SAFETY: the field's place within the root value.
        unsafe { (root as *mut u8).add(f.offset as usize) as *mut F }
    }

    /// A model's fields borrowed mutably at once, each marking what it
    /// covers when first written (destructure it: `let AppMut { mut title,
    /// count, .. } = cx.fields(app)`). Fields only read mark nothing.
    pub fn fields<C: Lendable<B>>(&mut self, cells: C) -> <C::Model as Model>::Mut<'_> {
        C::Model::__split(cells.__lend(self))
    }
}

/// What [`Cx::fields`] lends: a model's cells, or a writable cell of a
/// model.
pub trait Lendable<B: Brand>: Copy {
    /// The model lent.
    type Model: Model;
    #[doc(hidden)]
    fn __lend<M: Mode>(self, cx: &mut Cx<M, B>) -> Lend<'_>;
}

/// A model's cells lent (the derive's `Lendable` impl).
#[doc(hidden)]
pub fn __lend_cells<M: Mode, B: Brand, H: Under<B>, R, T>(whole: Field<R, T, H>, cx: &mut Cx<M, B>) -> Lend<'_> {
    let p = cx.field_ptr(whole);
    Lend { at: p as *mut (), cx: cx as *const Cx<M, B> as *const (), mark: mark_erased::<M, B>, value: whole.value, af: whole.af, node: whole.node, first: whole.first, end: whole.end, _b: PhantomData }
}

impl<B: Brand, H: Under<B>, T: Model> Lendable<B> for Writable<T, H> {
    type Model = T;
    fn __lend<M: Mode>(self, cx: &mut Cx<M, B>) -> Lend<'_> {
        let x = self.of(cx);
        // Up to date first: a write holds over what changed before it.
        cx.choices_first();
        cx.outermost(|| cx.refresh(x));
        let p = cx.derived_place::<T>(x);
        Lend { at: p as *mut (), cx: cx as *const Cx<M, B> as *const (), mark: mark_erased::<M, B>, value: x, af: NO_AF, node: WHOLE_NODE, first: 0, end: 0, _b: PhantomData }
    }
}

/// Marks through a context of mode `M`, brand `B` (erased).
unsafe fn mark_erased<M: Mode, B: Brand>(cx: *const (), value: Id, af: u32, node: u32, first: u32, end: u32) {
    // SAFETY: `Cx::fields` made it from a live `&mut Cx<M, B>`.
    unsafe { (*(cx as *const Cx<M, B>)).mark_field(value, af, node, first, end) }
}

/// A lent field: its place, and what it marks when first written
/// ([`Cx::fields`]). A pointer, not a `&mut`: marking a field reads the
/// entry it is in (what a sum had of it), the others lent meanwhile.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct Lend<'a> { at: *mut (), cx: *const (), mark: unsafe fn(*const (), Id, u32, u32, u32, u32), value: Id, af: u32, node: u32, first: u32, end: u32, _b: PhantomData<&'a ()> }

impl<'a> Lend<'a> {
    /// The lend of this model's field at slot `node`, those below
    /// `first..end`, at `offset` in this one.
    #[doc(hidden)]
    pub fn __child(self, node: u32, first: u32, end: u32, offset: usize) -> Lend<'a> { Lend { at: self.at.wrapping_byte_add(offset), node, first, end, ..self } }
    #[doc(hidden)]
    pub fn __first(self) -> u32 { self.first }
}

/// A field lent by [`Cx::fields`]: reads freely; the first write marks it.
pub struct Mut<'a, T> { lend: Lend<'a>, marked: bool, _t: PhantomData<&'a mut T> }

impl<'a, T> Mut<'a, T> {
    /// The field at `lend`, a `T` no other `Mut` covers.
    #[doc(hidden)]
    pub fn __new(lend: Lend<'a>) -> Self { Mut { lend, marked: false, _t: PhantomData } }
}

impl<T> core::ops::Deref for Mut<'_, T> {
    type Target = T;
    // SAFETY: a `T` in place, lent to this field alone for `'a`.
    fn deref(&self) -> &T { unsafe { &*(self.lend.at as *const T) } }
}

impl<T> core::ops::DerefMut for Mut<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        if !self.marked {
            self.marked = true;
            let l = self.lend;
            // SAFETY: the context is borrowed by `fields` for `'a`; marking
            // touches the graph, nothing a field covers.
            unsafe { (l.mark)(l.cx, l.value, l.af, l.node, l.first, l.end) }
        }
        // SAFETY: as `deref`.
        unsafe { &mut *(self.lend.at as *mut T) }
    }
}

impl<M: Mode, B: Brand, H: Under<B>, R, F> Index<Field<R, F, H>> for Cx<M, B> {
    type Output = F;
    #[inline]
    fn index(&self, f: Field<R, F, H>) -> &F {
        let p = self.field_ptr(f);
        // A field's slot may be raised by its entry's hook: up to date.
        if f.node == WHOLE_NODE { self.record(f.value) } else { self.fetch(id(f.af, f.node)) }
        // SAFETY: the field's place in a live input.
        unsafe { &*p }
    }
}

impl<M: Mode, B: Brand, H: Under<B>, R, F> IndexMut<Field<R, F, H>> for Cx<M, B> {
    fn index_mut(&mut self, f: Field<R, F, H>) -> &mut F {
        let p = self.field_ptr(f);
        self.before_write();
        self.mark_field(f.value, f.af, f.node, f.first, f.end);
        self.after_write();
        // SAFETY: as `index`, through `&mut self`.
        unsafe { &mut *p }
    }
}

impl<B: Brand, H: Under<B>, R, F: PartialEq> Settable<B> for Field<R, F, H> {
    type Value = F;
    fn set_in<M: Mode>(self, cx: &mut Cx<M, B>, v: F) {
        let p = cx.field_ptr(self);
        // SAFETY: the field's place.
        if unsafe { &*p } == &v { return; }
        cx[self] = v;
    }
}

impl<B: Brand, H: Under<B>, R, F> Depend<B> for Field<R, F, H> {
    fn depend_in<M: Mode>(self, cx: &Cx<M, B>) {
        // This context's, and there still: its slots go unchecked.
        self.of(cx);
        if self.node == WHOLE_NODE { cx.record(self.value) } else { cx.fetch(id(self.af, self.node)) }
    }
}

/// The expansion of `#[derive(Model)]` (craft_macros) for craft_planes.
#[doc(hidden)]
#[macro_export]
macro_rules! __model_impl {
    ($vis:vis $name:ident : $cells:ident, $muts:ident { $($(#[$kind:ident])? $fvis:vis $field:ident : $ty:ty),* $(,)? }) => {
        /// The model's fields' handles (`cx.model(value)`): each reads and
        /// writes its field alone; `cx[cells]` the whole.
        $vis struct $cells<R: 'static, B: $crate::Brand = $crate::Dynamic> {
            $(
                /// This field's handle.
                $fvis $field: $crate::__model_cell_ty!([$($kind)?] R, B, $ty),
            )*
            #[doc(hidden)]
            pub __whole: $crate::Field<R, $name, B>,
        }
        impl<R: 'static, B: $crate::Brand> ::core::clone::Clone for $cells<R, B> { fn clone(&self) -> Self { *self } }
        impl<R: 'static, B: $crate::Brand> ::core::marker::Copy for $cells<R, B> {}

        impl<'r, 's, 'p, R: 'static, A: $crate::Around> $cells<R, $crate::Fresh<'r, 's, 'p, A>> {
            /// The same model's handles narrowed into a shorter scope.
            /// This rebuilds the field handles, not the model or its cells.
            pub fn within<'t, 'q>(self) -> $cells<R, $crate::Fresh<'r, 't, 'q, A>> where 's: 't {
                <$name as $crate::Model>::__cells(self.__whole.within())
            }
        }

        /// The model's fields borrowed mutably at once ([`Cx::fields`]).
        $vis struct $muts<'a> {
            $(
                /// This field, lent.
                $fvis $field: $crate::__model_mut_ty!([$($kind)?] 'a, $ty),
            )*
        }

        impl $crate::Model for $name {
            const NODES: u32 = 0 $(+ $crate::__model_nodes!([$($kind)?] $ty))*;
            type Cells<R: 'static, B: $crate::Brand> = $cells<R, B>;
            type Mut<'a> = $muts<'a>;
            fn __cells<R: 'static, B: $crate::Brand>(whole: $crate::Field<R, $name, B>) -> $cells<R, B> {
                let mut next = whole.__first();
                let _ = &mut next;
                $cells { $($field: $crate::__model_cell!([$($kind)?] whole, next, $name, $ty, $field),)* __whole: whole }
            }
            $crate::__model_diagnostic_names!($([$($kind)?] $ty, $field;)*);
            fn __ups(parent: u32, next: &mut u32, ups: &mut $crate::__Vec<u32>) {
                let _ = (&parent, &next, &ups);
                $({
                    let me = *next;
                    ups.push(parent);
                    *next += 1;
                    $crate::__model_ups!([$($kind)?] $ty, me, next, ups);
                })*
            }
            fn __split<'a>(whole: $crate::Lend<'a>) -> $muts<'a> {
                let mut next = whole.__first();
                let _ = &mut next;
                $muts { $($field: $crate::__model_mut!([$($kind)?] $field, whole, next, $name, $ty),)* }
            }
        }

        impl<R: 'static, B: $crate::Brand> $crate::Lendable<B> for $cells<R, B> where B: $crate::Under<B> {
            type Model = $name;
            fn __lend<M: $crate::Mode>(self, cx: &mut $crate::Cx<M, B>) -> $crate::Lend<'_> { $crate::__lend_cells(self.__whole, cx) }
        }

        impl<R: 'static, B: $crate::Brand> $crate::ModelCells<B> for $cells<R, B> {
            type Root = R;
            type Model = $name;
            fn __whole(self) -> $crate::Field<R, $name, B> { self.__whole }
        }

        $crate::__lens_place!(write [R, H: $crate::Brand] $cells<R, H>);
        impl<M: $crate::Mode, B: $crate::Brand, R: 'static, H: $crate::Under<B>> ::core::ops::Index<$cells<R, H>> for $crate::Cx<M, B> {
            type Output = $name;
            fn index(&self, c: $cells<R, H>) -> &$name { &self[c.__whole] }
        }
        impl<M: $crate::Mode, B: $crate::Brand, R: 'static, H: $crate::Under<B>> ::core::ops::IndexMut<$cells<R, H>> for $crate::Cx<M, B> {
            fn index_mut(&mut self, c: $cells<R, H>) -> &mut $name { &mut self[c.__whole] }
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __model_cell_ty {
    ([] $r:ident, $b:ident, $ty:ty) => { $crate::Field<$r, $ty, $b> };
    ([model] $r:ident, $b:ident, $ty:ty) => { <$ty as $crate::Model>::Cells<$r, $b> };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __model_mut_ty {
    ([] $a:lifetime, $ty:ty) => { $crate::Mut<$a, $ty> };
    ([model] $a:lifetime, $ty:ty) => { <$ty as $crate::Model>::Mut<$a> };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __model_nodes {
    ([] $ty:ty) => { 1 };
    ([model] $ty:ty) => { 1 + <$ty as $crate::Model>::NODES };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __model_cell {
    ([] $whole:ident, $next:ident, $name:ident, $ty:ty, $field:ident) => {{
        let n = $next;
        $next += 1;
        $whole.__child::<$ty>(n, n + 1, n + 1, ::core::mem::offset_of!($name, $field))
    }};
    ([model] $whole:ident, $next:ident, $name:ident, $ty:ty, $field:ident) => {{
        let n = $next;
        $next += 1 + <$ty as $crate::Model>::NODES;
        <$ty as $crate::Model>::__cells($whole.__child::<$ty>(n, n + 1, n + 1 + <$ty as $crate::Model>::NODES, ::core::mem::offset_of!($name, $field)))
    }};
}

// Select in this crate: a downstream Model's crate need not have a
// diagnostics feature of its own.
#[doc(hidden)]
#[cfg(not(feature = "diagnostics"))]
#[macro_export]
macro_rules! __model_diagnostic_names {
    ($($tokens:tt)*) => {};
}

#[doc(hidden)]
#[cfg(feature = "diagnostics")]
#[macro_export]
macro_rules! __model_diagnostic_names {
    (@child [] $ty:ty, $names:ident) => {};
    (@child [model] $ty:ty, $names:ident) => { <$ty as $crate::Model>::__names($names); };
    ($($kind:tt $ty:ty, $field:ident;)*) => {
        fn __names(names: &mut $crate::__Vec<&'static str>) {
            $(
                names.push(::core::stringify!($field));
                $crate::__model_diagnostic_names!(@child $kind $ty, names);
            )*
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __model_ups {
    ([] $ty:ty, $me:ident, $next:ident, $ups:ident) => {};
    ([model] $ty:ty, $me:ident, $next:ident, $ups:ident) => { <$ty as $crate::Model>::__ups($me, $next, $ups) };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __model_mut {
    ([] $field:ident, $whole:ident, $next:ident, $name:ident, $ty:ty) => {{
        let n = $next;
        $next += 1;
        $crate::Mut::__new($whole.__child(n, n + 1, n + 1, ::core::mem::offset_of!($name, $field)))
    }};
    ([model] $field:ident, $whole:ident, $next:ident, $name:ident, $ty:ty) => {{
        let n = $next;
        $next += 1 + <$ty as $crate::Model>::NODES;
        <$ty as $crate::Model>::__split($whole.__child(n, n + 1, n + 1 + <$ty as $crate::Model>::NODES, ::core::mem::offset_of!($name, $field)))
    }};
}
