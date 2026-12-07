//! Binding families (craft_reactive's `bindings.rs`): many outputs of one
//! kind, each a compute and a target, delivered by one function. A host
//! binds an element property per binding: its compute boxed, its target
//! kept in the slot, its last value in the column; one `deliver` for the
//! family.
//!
//! A binding is an effect of its family's (its slot queued, run and
//! delivered by the flush's rounds) whose creation number sorts after every
//! effect's, and a round with effects pending leaves its bindings pending:
//! bindings deliver once, after the effects have settled (as
//! craft_reactive's projection phase), so an effect that ends a binding's
//! scope does so before the binding runs again, and no effect sees what
//! bindings deliver in its flush.

use super::*;

/// A binding's compute, boxed: the closures differ per binding.
type Compute<M, B, T> = Box<dyn Fn(&Cx<M, B>) -> T>;

/// A binding family's column: each slot's compute and target, its value;
/// the family's delivery and what runs around a compute.
struct BindCol<M: Mode, B: Brand, T, D> {
    fam: core::cell::Cell<u32>,
    deliver: fn(&mut Cx<M, B>, &mut D, &T),
    around: fn(&D, &mut dyn FnMut()),
    rules: Chunks<(Compute<M, B, T>, D)>,
    vals: Chunks<MaybeUninit<T>>,
}

impl<M: Mode, B: Brand, T: PartialEq, D> Ops<M, B> for BindCol<M, B, T, D> {
    fn vals(&self) -> *const () { &self.vals as *const _ as *const () }
    fn run(&self, cx: &Cx<M, B>, _: u32, at: (usize, usize), had: bool, _: bool) -> bool {
        // SAFETY: the slot was pushed (at `at`).
        let (compute, target) = unsafe { &*self.rules.at_in(at) };
        let mut out = None;
        (self.around)(target, &mut || out = Some(compute(cx)));
        let v = out.expect("`around` runs the compute");
        keep(unsafe { &mut *self.vals.at_in(at) }, v, had)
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
        for s in 0..self.vals.len.get() {
            if present.contains(s) { unsafe { (*self.vals.at(s)).assume_init_drop() } }
            if !dead.contains(s) { unsafe { core::ptr::drop_in_place(self.rules.at(s)) } }
        }
    }
    fn free(&self, s: u32, present: bool) {
        unsafe {
            if present { (*self.vals.at(s)).assume_init_drop() }
            core::ptr::drop_in_place(self.rules.at(s));
        }
    }
}

/// A binding family ([`Cx::bindings`]): `bind` a target and a compute.
pub struct Bindings<T, D, B: Brand = Dynamic> { fam: u32, stamp: B::Stamp, _t: PhantomData<fn((T, D)) -> (T, D)> }
impl<T, D, B: Brand> Clone for Bindings<T, D, B> { fn clone(&self) -> Self { *self } }
impl<T, D, B: Brand> Copy for Bindings<T, D, B> {}
impl<'r, 's, 'p, T, D> Bindings<T, D, Fresh<'r, 's, 'p>> {
    /// This family as one of a scope within its own (as [`Input::within`]):
    /// a family the root made, bound to from any scope.
    #[inline(always)]
    pub fn within<'t, 'q>(self) -> Bindings<T, D, Fresh<'r, 't, 'q>> where 's: 't { Bindings { fam: self.fam, stamp: (), _t: PhantomData } }
}

/// A binding: an effect of its family's (`unbind` it, or `cx.dispose`).
pub type Binding<B = Dynamic> = Effect<B>;


impl<M: Mode, B: Brand> Cx<M, B> {
    /// A family of bindings delivering `T` to targets `D` through
    /// `deliver(cx, target, value)`.
    pub fn bindings<T: PartialEq + Shares<M> + Outlives<B>, D: Holds<M> + Outlives<B>>(&mut self, deliver: fn(&mut Cx<M, B>, &mut D, &T)) -> Bindings<T, D, B> {
        self.bindings_around(deliver, |_, f| f())
    }

    /// The same, each compute run inside `around(target, compute)`: what
    /// the family's computes share runs there once (a host enters the
    /// contexts a binding was built under, kept in its target).
    pub fn bindings_around<T: PartialEq + Shares<M> + Outlives<B>, D: Holds<M> + Outlives<B>>(&mut self, deliver: fn(&mut Cx<M, B>, &mut D, &T), around: fn(&D, &mut dyn FnMut())) -> Bindings<T, D, B> {
        self.before_write();
        let col: Box<dyn Ops<M, B> + '_> = Box::new(BindCol::<M, B, T, D> { fam: core::cell::Cell::new(0), deliver, around, rules: Chunks::new(), vals: Chunks::new() });
        let fam = self.new_fam(Kind::Effect, col);
        // SAFETY: just made, a `BindCol<M, B, T, D>`.
        unsafe { (*(self.g.get_mut().fams[fam as usize].ops as *const BindCol<M, B, T, D>)).fam.set(fam) };
        Bindings { fam, stamp: B::stamp(self.root_id()), _t: PhantomData }
    }

    /// Binds `target` to `compute` in family `family`: its first value is
    /// delivered when this transaction ends (now, outside one), later ones
    /// when they change. It goes with the scope being built.
    pub fn bind<T: PartialEq + 'static, D: 'static>(&mut self, family: Bindings<T, D, B>, target: D, compute: impl Fn(&Cx<M, B>) -> T + Holds<M> + Outlives<B>) -> Binding<B> {
        let compute: Box<dyn Fn(&Cx<M, B>) -> T + '_> = Box::new(compute);
        // SAFETY: it outlives the brand (`Outlives<B>`); only the bound
        // changes.
        let compute: Compute<M, B, T> = unsafe { core::mem::transmute::<Box<dyn Fn(&Cx<M, B>) -> T + '_>, Compute<M, B, T>>(compute) };
        self.bind_compute(family, target, compute)
    }

    /// [`bind`](Self::bind) with a compute already boxed (a builder's):
    /// kept as it is, not boxed again.
    pub fn bind_boxed<'a, T: PartialEq + 'static, D: 'static>(&mut self, family: Bindings<T, D, B>, target: D, compute: Box<dyn Fn(&Cx<M, B>) -> T + 'a>) -> Binding<B> where Box<dyn Fn(&Cx<M, B>) -> T + 'a>: Outlives<B> {
        // SAFETY: it outlives the brand (`Outlives<B>`), and the binding
        // ends with the scope being built; only the bound changes.
        let compute: Compute<M, B, T> = unsafe { core::mem::transmute::<Box<dyn Fn(&Cx<M, B>) -> T + 'a>, Compute<M, B, T>>(compute) };
        self.bind_compute(family, target, compute)
    }

    fn bind_compute<T: PartialEq + 'static, D: 'static>(&mut self, family: Bindings<T, D, B>, target: D, compute: Compute<M, B, T>) -> Binding<B> {
        B::check(family.stamp, self.root_id());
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
            fam.marks.set(PENDING, s);
            if !fam.queued { fam.queued = true; g.pending.push(f); }
            cx.own(id(f, s));
            let (scope, generation) = cx.building();
            Effect { id: id(f, s), made, scope, generation, stamp: B::stamp(cx.root_id()) }
        })
    }
}

impl<T: PartialEq + 'static, D: 'static, B: Brand> Bindings<T, D, B> {
    /// [`Cx::bind`].
    pub fn bind<M: Mode>(self, cx: &mut Cx<M, B>, target: D, compute: impl Fn(&Cx<M, B>) -> T + Holds<M> + Outlives<B>) -> Binding<B> { cx.bind(self, target, compute) }
    /// Ends binding `b`: it delivers nothing more, its slot is reused.
    pub fn unbind<M: Mode>(self, cx: &mut Cx<M, B>, b: Binding<B>) { cx.dispose(b) }
}
