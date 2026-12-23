//! A binding family groups many outputs of one
//! kind, each a compute and a target, delivered by one function. A host
//! binds an element property per binding: its compute boxed, its target
//! kept in the slot, its last value in the column; one `deliver` for the
//! family.
//!
//! A binding is an effect of its family's (its slot queued, run and
//! delivered by the flush's rounds) whose creation number sorts after every
//! effect's, and a round with effects pending leaves its bindings pending:
//! bindings deliver once after effects settle. An effect that ends a
//! binding's scope does so before the binding runs again. No effect sees
//! what bindings deliver in its flush.

use super::*;

/// A binding's compute, boxed: the closures differ per binding.
type Compute<M, B, T> = Box<dyn Fn(&Cx<M, B>) -> T>;

/// A compute many bindings share, given each binding's target: one closure
/// for the members of a template's site (docs/history/FAMILIES_UI.md §4.1), each member
/// its key in the target.
type SharedFn<M, B, T, D> = Box<dyn Fn(&Cx<M, B>, &D) -> T>;

/// A binding's rule: its own compute, or one shared (by its index).
enum Rule<M: Mode, B: Brand, T> {
    Own(Compute<M, B, T>),
    Shared(u32),
}

/// A shared compute's uses past this mark: `unshare`d, it goes with its
/// last binding.
const UNSHARED: u32 = 1 << 31;

/// A compute bindings share, its uses, and its creation number: what tells
/// its handles from those of one in its place before.
type SharedPlace<M, B, T, D> = (SharedFn<M, B, T, D>, u32, u64);

/// A binding family's column: each slot's compute and target, its value;
/// the family's delivery and what runs around a compute; the computes its
/// bindings share.
struct BindCol<M: Mode, B: Brand, T, D> {
    fam: core::cell::Cell<u32>,
    deliver: fn(&Cx<M, B>, &mut D, &T),
    around: fn(&D, &mut dyn FnMut()),
    rules: Chunks<(Rule<M, B, T>, D)>,
    vals: Chunks<MaybeUninit<T>>,
    /// Shared computes by index (`None`: freed, reused by the next), and
    /// how many bindings use each (`UNSHARED` added once unshared).
    shared: core::cell::UnsafeCell<Vec<Option<SharedPlace<M, B, T, D>>>>,
}

impl<M: Mode, B: Brand, T: PartialEq, D> Ops<M, B> for BindCol<M, B, T, D> {
    #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
    fn reloadable(&self) -> bool { true }
    fn vals(&self) -> *const () { &self.vals as *const _ as *const () }
    /// Its targets' type: what its bindings are of.
    fn site(&self) -> &'static str { crate::site_name::<D>() }
    fn run(&self, cx: &Cx<M, B>, _: u32, at: (usize, usize), had: bool, _: bool) -> bool {
        // SAFETY: the slot was pushed (at `at`).
        let (rule, target) = unsafe { &*self.rules.at_in(at) };
        let mut out = None;
        match rule {
            Rule::Own(compute) => (self.around)(target, &mut || out = Some(compute(cx))),
            Rule::Shared(i) => {
                // SAFETY: the shared list changes only under `&mut Cx`
                // (`share`, `unshare`, a binding freed), never while a
                // binding runs.
                let shared = unsafe { &*self.shared.get() };
                let compute = &shared[*i as usize].as_ref().expect("a binding's shared compute lives while it does").0;
                (self.around)(target, &mut || out = Some(compute(cx, target)))
            }
        }
        let v = out.expect("`around` runs the compute");
        keep(cx, unsafe { &mut *self.vals.at_in(at) }, v, had)
    }
    fn apply(&self, cx: &mut Cx<M, B>, s: u32) {
        // Effects pending (an effect of this round wrote what they read):
        // bindings deliver once they have settled.
        if cx.effects_pending() { return cx.repend(id(self.fam.get(), s)); }
        // SAFETY: a delivered slot holds its value; only the flush applies.
        let (rule, v) = unsafe { (&mut *self.rules.at(s), (*self.vals.at(s)).assume_init_ref()) };
        (self.deliver)(cx, &mut rule.1, v);
    }
    fn release(&mut self, present: &Plane, dead: &Plane) {
        // No slots from now: a destructor that panics leaves the rest
        // undropped, none to drop again.
        let slots = self.vals.len.get();
        self.rules.empty();
        self.vals.empty();
        for s in 0..slots {
            if present.contains(s) { unsafe { (*self.vals.at(s)).assume_init_drop() } }
            if !dead.contains(s) { unsafe { core::ptr::drop_in_place(self.rules.at(s)) } }
        }
    }
    fn clear(&mut self, present: &Plane, dead: &Plane) {
        <Self as Ops<M, B>>::release(self, present, dead);
        self.shared.get_mut().clear();
    }
    fn free(&self, s: u32, present: bool) {
        unsafe {
            if present { (*self.vals.at(s)).assume_init_drop() }
            if let (Rule::Shared(i), _) = &*self.rules.at(s) { self.unuse(*i); }
            core::ptr::drop_in_place(self.rules.at(s));
        }
    }
}

impl<M: Mode, B: Brand, T, D> BindCol<M, B, T, D> {
    /// One binding less uses shared compute `i`; once unshared, it goes
    /// with its last.
    fn unuse(&self, i: u32) {
        // SAFETY: on the graph's thread, outside any run of this column.
        let shared = unsafe { &mut *self.shared.get() };
        if let Some((_, uses, _)) = &mut shared[i as usize] {
            *uses -= 1;
            if *uses == UNSHARED { shared[i as usize] = None; }
        }
    }
}

/// A binding family ([`Cx::bindings`]): `bind` a target and a compute.
pub struct Bindings<T, D, B: Brand = Dynamic> { fam: u32, stamp: B::Stamp, _t: PhantomData<fn((T, D)) -> (T, D)> }

/// A family a host can fence ([`Cx::fence`]): bindings and row sites.
pub trait Fenced<B: Brand> {
    #[doc(hidden)]
    fn fam<M: Mode>(&self, cx: &Cx<M, B>) -> u32;
}
impl<T, D, B: Brand> Fenced<B> for Bindings<T, D, B> { fn fam<M: Mode>(&self, cx: &Cx<M, B>) -> u32 { cx.check_at(self.stamp, id(self.fam, WHOLE)); self.fam } }
impl<T, D, B: Brand> Clone for Bindings<T, D, B> { fn clone(&self) -> Self { *self } }
impl<T, D, B: Brand> Copy for Bindings<T, D, B> {}
impl<'r, 's, 'p, T, D, A: crate::Around> Bindings<T, D, Fresh<'r, 's, 'p, A>> {
    /// This family as one of a scope within its own (as [`Input::within`]):
    /// a family the root made, bound to from any scope.
    #[inline(always)]
    pub fn within<'t, 'q>(self) -> Bindings<T, D, Fresh<'r, 't, 'q, A>> where 's: 't { Bindings { fam: self.fam, stamp: (), _t: PhantomData } }
}

/// A binding: an effect of its family's (`unbind` it, or `cx.dispose`).
pub type Binding<B = Dynamic> = Effect<B>;

/// A compute shared by bindings of one family ([`Cx::share`]): the rule of
/// a template's site, whose members differ only in their targets.
pub struct SharedCompute<T, D, B: Brand = Dynamic> { fam: u32, index: u32, made: u64, stamp: B::Stamp, _t: PhantomData<fn((T, D)) -> (T, D)> }
impl<T, D, B: Brand> Clone for SharedCompute<T, D, B> { fn clone(&self) -> Self { *self } }
impl<T, D, B: Brand> Copy for SharedCompute<T, D, B> {}
impl<'r, 's, 'p, T, D, A: crate::Around> SharedCompute<T, D, Fresh<'r, 's, 'p, A>> {
    /// This compute as one of a scope within its own.
    #[inline(always)]
    pub fn within<'t, 'q>(self) -> SharedCompute<T, D, Fresh<'r, 't, 'q, A>> where 's: 't { SharedCompute { fam: self.fam, index: self.index, made: self.made, stamp: (), _t: PhantomData } }
}


impl<M: Mode, B: Brand> Cx<M, B> {
    /// A family of bindings delivering `T` to targets `D` through
    /// `deliver(cx, target, value)`: `cx` to read alone, as the flush
    /// delivers from the root, not in the family's scope.
    #[doc(hidden)]
    pub fn bindings<T: PartialEq + Shares<M> + Outlives<B>, D: Holds<M> + Outlives<B>>(&mut self, deliver: fn(&Cx<M, B>, &mut D, &T)) -> Bindings<T, D, B> {
        self.bindings_around(deliver, |_, f| f())
    }

    /// The same, each compute run inside `around(target, compute)`: what
    /// the family's computes share runs there once (a host enters the
    /// contexts a binding was built under, kept in its target).
    #[doc(hidden)]
    pub fn bindings_around<T: PartialEq + Shares<M> + Outlives<B>, D: Holds<M> + Outlives<B>>(&mut self, deliver: fn(&Cx<M, B>, &mut D, &T), around: fn(&D, &mut dyn FnMut())) -> Bindings<T, D, B> {
        self.before_write();
        let col: Box<dyn Ops<M, B> + '_> = Box::new(BindCol::<M, B, T, D> { fam: core::cell::Cell::new(0), deliver, around, rules: Chunks::new(), vals: Chunks::new(), shared: core::cell::UnsafeCell::new(Vec::new()) });
        let fam = self.new_fam(Kind::Effect, col);
        // SAFETY: just made, a `BindCol<M, B, T, D>`.
        unsafe { (*(self.g.get_mut().fams[fam as usize].ops as *const BindCol<M, B, T, D>)).fam.set(fam) };
        Bindings { fam, stamp: self.stamp_at(id(fam, WHOLE)), _t: PhantomData }
    }

    /// Fences `family`: the first values its new members deliver change
    /// what the host reads in its round hook (a UI's styles and words of
    /// elements just made, which its layout reads).
    /// [`fresh_fenced`](Self::fresh_fenced) says whether any wait.
    #[doc(hidden)]
    pub fn fence(&mut self, family: impl Fenced<B>) {
        let fam = family.fam(self);
        self.g.get_mut().fams[fam as usize].fenced = true;
    }

    /// Whether a fenced family ([`fence`](Self::fence)) has members made
    /// since it last delivered, their first values still to come: a
    /// host's round hook holds what would read what they write, such as a
    /// layout before the styles of elements just made. Changes to members
    /// that have delivered do not hold it. O(families pending).
    #[doc(hidden)]
    pub fn fresh_fenced(&self) -> bool {
        let g = self.gr();
        g.pending.iter().any(|&f| g.fams[f as usize].fresh)
    }

    /// Whether any member waits to deliver in the round about to run: a
    /// host's round hook that would rather do its work once, when the
    /// flush has nothing else left, holds it while this says so.
    #[doc(hidden)]
    pub fn round_pending(&self) -> bool { !self.gr().pending.is_empty() }

    /// The round of the flush running, from 0 (0 outside one): a host's
    /// round hook can tell a flush that keeps going (feedback) from one
    /// settling.
    #[doc(hidden)]
    pub fn round_number(&self) -> u32 { self.gr().round_now }

    /// Binds `target` to `compute` in family `family`: its first value is
    /// delivered when this transaction ends (now, outside one), later ones
    /// when they change. It goes with the scope being built.
    #[doc(hidden)]
    pub fn bind<T: PartialEq + 'static, D: 'static>(&mut self, family: Bindings<T, D, B>, target: D, compute: impl Fn(&Cx<M, B>) -> T + Holds<M> + Outlives<B>) -> Binding<B> {
        let compute: Box<dyn Fn(&Cx<M, B>) -> T + '_> = { let around = B::Around::here(); Box::new(move |cx| B::rule(&around, cx, || hot::call(|| compute(cx)))) };
        // SAFETY: it outlives the brand (`Outlives<B>`); only the bound
        // changes.
        let compute: Compute<M, B, T> = unsafe { core::mem::transmute::<Box<dyn Fn(&Cx<M, B>) -> T + '_>, Compute<M, B, T>>(compute) };
        self.bind_compute(family, target, Rule::Own(compute), true)
    }

    /// A compute bindings of `family` share, given each binding's target
    /// (`bind_shared`): one closure for many members. It lives until
    /// `unshare` and its last binding are both gone.
    #[doc(hidden)]
    pub fn share<T: PartialEq + 'static, D: 'static>(&mut self, family: Bindings<T, D, B>, compute: impl Fn(&Cx<M, B>, &D) -> T + Holds<M> + Outlives<B>) -> SharedCompute<T, D, B> {
        self.check_at(family.stamp, id(family.fam, WHOLE));
        let compute: Box<dyn Fn(&Cx<M, B>, &D) -> T + '_> = { let around = B::Around::here(); Box::new(move |cx, target| B::rule(&around, cx, || hot::call(|| compute(cx, target)))) };
        // SAFETY: it outlives the brand (`Outlives<B>`); only the bound
        // changes.
        let compute: SharedFn<M, B, T, D> = unsafe { core::mem::transmute::<Box<dyn Fn(&Cx<M, B>, &D) -> T + '_>, SharedFn<M, B, T, D>>(compute) };
        let made = self.g.get_mut().made;
        self.g.get_mut().made += 1;
        let col = self.bind_col::<T, D>(family.fam);
        // SAFETY: under `&mut Cx`: no binding runs.
        let shared = unsafe { &mut *col.shared.get() };
        let index = match shared.iter().position(Option::is_none) {
            Some(i) => { shared[i] = Some((compute, 0, made)); i }
            None => { shared.push(Some((compute, 0, made))); shared.len() - 1 }
        } as u32;
        SharedCompute { fam: family.fam, index, made, stamp: family.stamp, _t: PhantomData }
    }

    /// A binding of `target` to shared compute `shared` (as `bind`), not
    /// owned by the scope being built: its owner ends it (`cx.dispose`),
    /// as a region does a row's. A compute that went is refused (a panic),
    /// though its place is another's.
    #[doc(hidden)]
    pub fn bind_shared<T: PartialEq + 'static, D: 'static>(&mut self, shared: SharedCompute<T, D, B>, target: D) -> Binding<B> {
        self.check_at(shared.stamp, id(shared.fam, WHOLE));
        let col = self.bind_col::<T, D>(shared.fam);
        // SAFETY: under `&mut Cx`: no binding runs.
        let list = unsafe { &mut *col.shared.get() };
        let Some((_, uses, _)) = list.get_mut(shared.index as usize).and_then(Option::as_mut).filter(|s| s.2 == shared.made) else { panic!("a shared compute bound after it went") };
        assert!(*uses < UNSHARED, "a shared compute bound after `unshare`");
        *uses += 1;
        self.bind_compute(Bindings::<T, D, B> { fam: shared.fam, stamp: shared.stamp, _t: PhantomData }, target, Rule::Shared(shared.index), false)
    }

    /// Ends shared compute `shared`: no binding may be made of it again,
    /// and it goes with its last binding (now, if it has none). One that
    /// went already is let be.
    #[doc(hidden)]
    pub fn unshare<T: PartialEq + 'static, D: 'static>(&mut self, shared: SharedCompute<T, D, B>) {
        // Its family ended already, and took it.
        if !self.alive_at(shared.stamp, id(shared.fam, WHOLE)) { return; }
        let col = self.bind_col::<T, D>(shared.fam);
        // SAFETY: under `&mut Cx`: no binding runs.
        let list = unsafe { &mut *col.shared.get() };
        if let Some(Some((_, uses, made))) = list.get_mut(shared.index as usize) && *made == shared.made && *uses < UNSHARED {
            if *uses == 0 { list[shared.index as usize] = None; } else { *uses += UNSHARED; }
        }
    }

    /// Family `f`'s column, a `BindCol<M, B, T, D>`.
    fn bind_col<T, D>(&self, f: u32) -> &BindCol<M, B, T, D> {
        // SAFETY: a binding family's column is a `BindCol<M, B, T, D>`
        // (its handle's types).
        unsafe { &*(self.gr().fams[f as usize].ops as *const dyn Ops<M, B> as *const BindCol<M, B, T, D>) }
    }

    /// [`bind`](Self::bind) with a compute already boxed (a builder's):
    /// kept as it is, not boxed again.
    #[doc(hidden)]
    pub fn bind_boxed<'a, T: PartialEq + 'static, D: 'static>(&mut self, family: Bindings<T, D, B>, target: D, compute: Box<dyn Fn(&Cx<M, B>) -> T + 'a>) -> Binding<B> where Box<dyn Fn(&Cx<M, B>) -> T + 'a>: Outlives<B> {
        // SAFETY: it outlives the brand (`Outlives<B>`), and the binding
        // ends with the scope being built; only the bound changes.
        let compute: Compute<M, B, T> = unsafe { core::mem::transmute::<Box<dyn Fn(&Cx<M, B>) -> T + 'a>, Compute<M, B, T>>(compute) };
        self.bind_compute(family, target, Rule::Own(compute), true)
    }

    fn bind_compute<T: PartialEq + 'static, D: 'static>(&mut self, family: Bindings<T, D, B>, target: D, compute: Rule<M, B, T>, owned: bool) -> Binding<B> {
        self.check_at(family.stamp, id(family.fam, WHOLE));
        self.transaction(|cx| {
            let f = family.fam;
            let g = cx.g.get_mut();
            let made = LATE | g.made;
            g.made += 1;
            let fam = &mut g.fams[f as usize];
            // SAFETY: the family's column is a `BindCol<M, B, T, D>`.
            let col = unsafe { &*(fam.ops as *const dyn Ops<M, B> as *const BindCol<M, B, T, D>) };
            let s = match fam.free.pop() {
                Some(s) => { col.rules.put(s, (compute, target)); fam.marks.revive(s); fam.made[s as usize] = made; fam.reused = true; s }
                None => { let s = col.rules.push((compute, target)); col.vals.push(MaybeUninit::uninit()); fam.slot(); fam.made.push(made); s }
            };
            fam.marks.set(DIRTY, s);
            fam.marks.pend(s);
            effect_bits::enqueue_family(&mut fam.queued, &mut g.pending, f);
            fam.fresh |= fam.fenced;
            if owned { cx.own(id(f, s)); }
            let (scope, generation) = if owned { cx.building() } else { (scope::ROOT, 0) };
            Effect { id: id(f, s), made, scope, generation, stamp: B::stamp(cx.root_id(), 0) }
        })
    }
}

impl<T: PartialEq + 'static, D: 'static, B: Brand> Bindings<T, D, B> {
    /// [`Cx::bind`].
    pub fn bind<M: Mode>(self, cx: &mut Cx<M, B>, target: D, compute: impl Fn(&Cx<M, B>) -> T + Holds<M> + Outlives<B>) -> Binding<B> { cx.bind(self, target, compute) }
    /// Ends binding `b`: it delivers nothing more, its slot is reused.
    pub fn unbind<M: Mode>(self, cx: &mut Cx<M, B>, b: Binding<B>) { cx.dispose(b) }
}
