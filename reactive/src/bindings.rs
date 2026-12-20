//! Binding families (FAMILIES.md §3.7, step 1): many outputs of one kind,
//! each a compute and a target, delivered by one function.
//!
//! An effect per element property (a text, a style, a state bit) pays a
//! derived node, an output node, two rule parts, an output record, its
//! value twice and three allocations. A binding family keeps a slot per
//! binding instead: its compute (one box), its target (the element and
//! whatever its delivery needs), its last value. A slot whose compute read
//! a cell has a slot reader for what it read (a rule part, no node:
//! `SLOT`); a slot something it read changed is queued with the family (a
//! bit in its `stale` plane), and the flush re-runs and delivers it in its
//! projection phase. A binding whose compute reads no cell has no reader.
//!
//! A flush has two phases (`Cx::flush`). First the effects run, in the
//! order they were made, until nothing more changes: they may end scopes,
//! write cells, start work, so they do not commute, and their order stands
//! for the dependencies between them the graph does not see. Then the
//! projection: each binding family delivers what changed. Bindings commute
//! (a binding sets one property of one target: two on distinct targets
//! give the same world in either order, the same one twice is once), so
//! they need no order, and since they come after the effects, a binding
//! whose owner ended it in the same flush never runs again.
//!
//! The law that makes this sound: nothing in the effects' phase reads what
//! bindings deliver. A rule that needs it (a caret placed on the laid-out
//! text) reads it as an input the world writes back after the projection,
//! in a later round, as layout bounds are (FAMILIES.md §3.7).
//!
//! What an effect does and a binding keeps:
//! - its first value is delivered in the transaction it was made in;
//! - later values at the end of a transaction in which its compute re-ran
//!   to a different value (an equal value delivers nothing);
//! - a compute that read something pending or loading delivers once all it
//!   read is final (a slot waits; the commit re-runs it, and its value,
//!   equal or not, is then delivered).
//!
//! What it does not: a delivery cannot register cleanups (`on_cleanup`).

use crate::{Aspects, Cx, Kind, Recompute, NO_NODE, SLOT};
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::{Cell, UnsafeCell};

/// A binding's compute, boxed: the closures differ per binding.
type Compute<'s, 'env, T> = Box<dyn Fn(&Cx<'s, 'env>) -> T + 's>;

/// A family of bindings delivering `T` to targets `D` through `deliver`.
/// Handed out as `&'s Bindings` ([`Cx::bindings`]).
pub struct Bindings<'s, 'env, T, D> {
    deliver: fn(&mut Cx<'s, 'env>, &mut D, &T),
    /// Runs a slot's compute (the closure it is handed) with its target at
    /// hand: what the computes of a family share runs here once, not in
    /// each compute (craft_ui enters the contexts a binding was built
    /// under, kept in its target).
    around: fn(&D, &mut dyn FnMut()),
    inner: UnsafeCell<Inner<'s, 'env, T, D>>,
    /// Its slot in `Graph::maps`: its queue of slots to re-run.
    owner: Cell<u32>,
}

struct Inner<'s, 'env, T, D> {
    slots: Vec<Slot<'s, 'env, T, D>>,
    free: Vec<u32>,
}

struct Slot<'s, 'env, T, D> {
    compute: Option<Compute<'s, 'env, T>>,
    /// Taken out while it is delivered to.
    target: Option<D>,
    value: Option<T>,
    /// Its value has not been delivered.
    pending: bool,
}

/// A binding, to end with [`Bindings::unbind`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Binding(u32);

impl Binding { pub(crate) fn slot(self) -> u32 { self.0 } }

/// The slots' rule, for the audit: one for every slot of a family, which
/// finds its slot in the reader's rule part. `repr(transparent)` over the
/// family.
#[repr(transparent)]
struct Entries<B>(B);

/// What a scope ends: a binding of some family.
pub(crate) trait Unbind<'s, 'env> {
    fn unbind_slot(&self, cx: &mut Cx<'s, 'env>, slot: u32);
}

/// A family as the flush sees it.
pub(crate) trait Flush<'s, 'env> {
    /// Its queue in `Graph::maps`.
    fn owner(&self) -> u32;
    /// Re-runs binding `slot` if what it read changed, and delivers its
    /// value if it changed (or waited) and nothing it read is held.
    /// `dirty`: a source of it changed (else it is checked first).
    fn run_slot(&self, cx: &mut Cx<'s, 'env>, slot: u32, dirty: bool);
}

const HELD: u8 = crate::Hold::PENDING | crate::Hold::LOADING;

impl<'s, 'env> Cx<'s, 'env> {
    /// A new family of bindings, delivered by `deliver` with each changed
    /// binding's target and value. Lives as long as the root.
    pub fn bindings<T: PartialEq + 's, D: 's>(&mut self, deliver: fn(&mut Cx<'s, 'env>, &mut D, &T)) -> &'s Bindings<'s, 'env, T, D> {
        self.bindings_around(deliver, |_, compute| compute())
    }

    /// [`bindings`](Self::bindings) whose computes run inside `around`,
    /// handed each one's target: state the computes need, shared by many
    /// bindings (a context they were built under), kept once in the target
    /// rather than captured by every compute.
    pub fn bindings_around<T: PartialEq + 's, D: 's>(&mut self, deliver: fn(&mut Cx<'s, 'env>, &mut D, &T), around: fn(&D, &mut dyn FnMut())) -> &'s Bindings<'s, 'env, T, D> {
        let family = self.alloc(Bindings { deliver, around, inner: UnsafeCell::new(Inner { slots: Vec::new(), free: Vec::new() }), owner: Cell::new(0) });
        // SAFETY: the allocation lives until the root ends.
        let family: &'s Bindings<'s, 'env, T, D> = unsafe { &*family };
        // The queue's driver: a node a queued slot raises, which nothing
        // reads (the flush takes the queue).
        let rule: *const (dyn Recompute<'s, 'env> + 's) = family;
        let driver = self.add_node(Kind::Derived(rule));
        // `Entries` is `repr(transparent)` over the family.
        let entries: *const (dyn Recompute<'s, 'env> + 's) = family as *const Bindings<'s, 'env, T, D> as *const Entries<Bindings<'s, 'env, T, D>>;
        family.owner.set(self.map_slot(driver, entries));
        let flush: *const (dyn Flush<'s, 'env> + 's) = family;
        self.families.push(flush);
        family
    }

    /// Whether any binding family has slots queued.
    pub(crate) fn slots_queued(&mut self) -> bool {
        let graph = self.graph.get_mut();
        // SAFETY: a family lives as long as the root.
        self.families.iter().any(|&family| !graph.maps[unsafe { (*family).owner() } as usize].stale.is_empty())
    }

    /// The projection: every family's queued slots re-run and, where their
    /// values changed and nothing they read is held, delivered. In any
    /// order (module docs); here family by family, a word of slots at a
    /// time.
    pub(crate) fn deliver_bindings(&mut self) {
        // If a compute panics, the slots of its word not yet run (and its
        // own) go back on the queue: a slot is queued only when it leaves
        // the clean state, so one left unqueued would never run again.
        struct Back<'s, 'env> { cx: *mut Cx<'s, 'env>, owner: u32, base: u32, bits: u64, dirty: u64 }
        impl Drop for Back<'_, '_> {
            fn drop(&mut self) {
                // SAFETY: the context outlives the delivery, which is
                // unwinding: no other reference to it is in use.
                if self.bits != 0 && let Ok(mut graph) = unsafe { &*self.cx }.graph.try_borrow_mut() {
                    let family = &mut graph.maps[self.owner as usize];
                    family.stale.put_back(self.base, self.bits);
                    family.dirty.put_back(self.base, self.dirty & self.bits);
                }
            }
        }
        for index in 0..self.families.len() {
            let family = self.families[index];
            // SAFETY: a family lives as long as the root.
            let owner = unsafe { (*family).owner() };
            self.refresh_subsets(owner);
            loop {
                let family_queue = &mut self.graph.get_mut().maps[owner as usize];
                let Some((base, bits)) = family_queue.stale.take_word() else { break };
                let dirty = family_queue.dirty.take_bits(base);
                let mut back = Back { cx: self, owner, base, bits, dirty };
                while back.bits != 0 {
                    let bit = back.bits & back.bits.wrapping_neg();
                    let slot = base + back.bits.trailing_zeros();
                    // SAFETY: as above; `back` holds the context only to
                    // put bits back while unwinding.
                    unsafe { (*family).run_slot(&mut *back.cx, slot, dirty & bit != 0) };
                    back.bits &= !bit;
                }
            }
        }
    }
}

impl<'s, 'env, T: PartialEq + 's, D: 's> Bindings<'s, 'env, T, D> {
    /// `compute`'s value, run inside the family's `around` with `target`.
    fn call(&self, target: &D, compute: impl FnOnce() -> T) -> T {
        let (mut compute, mut value) = (Some(compute), None);
        (self.around)(target, &mut || if let Some(compute) = compute.take() { value = Some(compute()) });
        value.expect("`around` runs the compute")
    }

    #[allow(clippy::mut_from_ref)]
    fn inner(&self) -> &mut Inner<'s, 'env, T, D> {
        // SAFETY: the family's storage is touched by `bind`, `unbind` and
        // the delivery (under `&mut Cx`), and by the driver and its entries'
        // runs (under `&Cx`, one at a time: the driver runs its entries in
        // turn, and no entry's compute can reach the family). No reference
        // into it is held across a call that may reach it again.
        unsafe { &mut *self.inner.get() }
    }

    /// Binds `compute` to `target`: its value is delivered now, and again
    /// whenever it changes.
    pub fn bind(&'s self, cx: &mut Cx<'s, 'env>, target: D, compute: impl Fn(&Cx<'s, 'env>) -> T + 's) -> Binding {
        self.bind_boxed(cx, target, Box::new(compute))
    }

    pub(crate) fn bind_boxed(&'s self, cx: &mut Cx<'s, 'env>, target: D, compute: Compute<'s, 'env, T>) -> Binding {
        // The slot it takes: its compute cannot bind (it has `&Cx`), so it
        // is still free once the compute has run.
        let slot = { let inner = self.inner(); inner.free.last().copied().unwrap_or(inner.slots.len() as u32) };
        let owner = self.owner.get();
        let (first, _) = cx.run_slot(owner, slot, || self.call(&target, || compute(cx)));
        let inner = self.inner();
        let entry = Slot { compute: Some(compute), target: Some(target), value: Some(first), pending: true };
        if inner.free.last() == Some(&slot) { inner.free.pop(); inner.slots[slot as usize] = entry; } else { inner.slots.push(entry); }
        // Its first value is delivered by the projection of the flush that
        // ends this transaction (a scope's build is one).
        cx.graph.get_mut().maps[owner as usize].stale.insert(slot);
        cx.flush();
        Binding(slot)
    }

    /// Ends a binding: nothing more is delivered to its target, and its
    /// reader, compute and target go.
    pub fn unbind(&self, cx: &mut Cx<'s, 'env>, binding: Binding) { self.unbind_slot_now(cx, binding.0) }

    fn unbind_slot_now(&self, cx: &mut Cx<'s, 'env>, slot: u32) {
        let inner = self.inner();
        let Some(entry) = inner.slots.get_mut(slot as usize) else { return };
        if entry.compute.is_none() { return; }
        let (compute, target, value) = (entry.compute.take(), entry.target.take(), entry.value.take());
        entry.pending = false;
        inner.free.push(slot);
        {
            let graph = cx.graph.get_mut();
            // A queued slot would run after it is gone.
            let reader = graph.reader_of(self.owner.get(), slot);
            if reader != NO_NODE { graph.free_slot_reader(reader); }
            let family = &mut graph.maps[self.owner.get() as usize];
            family.stale.remove(slot);
            family.dirty.remove(slot);
        }
        // Dropped last, outside the graph's borrow: their drops may not
        // reach the graph, but need not be careful about it.
        drop((compute, target, value));
    }

    /// Delivers slot `slot`'s value if it waits and is not held.
    fn deliver_slot(&self, cx: &mut Cx<'s, 'env>, slot: u32) {
        let inner = self.inner();
        let Some(entry) = inner.slots.get_mut(slot as usize) else { return };
        if !entry.pending || entry.compute.is_none() { return; }
        let graph = cx.graph.get_mut();
        if graph.hold_of(graph.reader_of(self.owner.get(), slot)) & HELD != 0 { return; }
        entry.pending = false;
        // Out of the slot while delivered: the delivery may bind (and so
        // move the slots).
        let (Some(mut target), Some(value)) = (entry.target.take(), entry.value.take()) else { return };
        (self.deliver)(cx, &mut target, &value);
        let entry = &mut self.inner().slots[slot as usize];
        // Unbound during its own delivery: the target and value go.
        if entry.compute.is_some() { entry.target = Some(target); entry.value = Some(value); }
    }
}

/// The queue's driver: raised when a slot is queued, never read (the
/// flush takes the queue), so never run.
impl<'s, 'env, T: PartialEq + 's, D: 's> Recompute<'s, 'env> for Bindings<'s, 'env, T, D> {
    fn recompute(&self, _: &Cx<'s, 'env>) -> Aspects { Aspects::NONE }
}

/// The slots' rule as the audit sees it: a slot runs through its family
/// (`Flush::run_slot`), not this.
impl<'s, 'env, T: PartialEq + 's, D: 's> Recompute<'s, 'env> for Entries<Bindings<'s, 'env, T, D>> {
    fn recompute(&self, _: &Cx<'s, 'env>) -> Aspects { unreachable!("a binding runs through its family") }
    fn audit(&self, cx: &Cx<'s, 'env>, reader: u32) -> Option<bool> {
        debug_assert!(reader & SLOT != 0);
        let slot = cx.graph.borrow().rules[(reader & !SLOT) as usize].slot;
        let entry = self.0.inner().slots.get(slot as usize)?;
        let compute: *const (dyn Fn(&Cx<'s, 'env>) -> T + 's) = &**entry.compute.as_ref()?;
        let target: *const D = entry.target.as_ref()?;
        // SAFETY: the box and target are not dropped while it runs:
        // unbinding needs `&mut Cx`.
        let value = self.0.call(unsafe { &*target }, || unsafe { (*compute)(cx) });
        Some(self.0.inner().slots[slot as usize].value.as_ref() == Some(&value))
    }
}

impl<'s, 'env, T: PartialEq + 's, D: 's> Flush<'s, 'env> for Bindings<'s, 'env, T, D> {
    fn owner(&self) -> u32 { self.owner.get() }

    fn run_slot(&self, cx: &mut Cx<'s, 'env>, slot: u32, dirty: bool) {
        // Unbound since it was queued (by an effect earlier in the round):
        // nothing to run.
        let Some(entry) = self.inner().slots.get(slot as usize) else { return };
        let Some(compute) = entry.compute.as_ref() else { return };
        let reader = cx.slot_reader(self.owner.get(), slot);
        let compute: *const (dyn Fn(&Cx<'s, 'env>) -> T + 's) = &**compute;
        let target: *const D = entry.target.as_ref().expect("a slot not being delivered to");
        if reader != NO_NODE && (dirty || cx.slot_stale(self.owner.get(), slot)) {
            // SAFETY: the box and the target are not dropped or moved while
            // it runs: unbinding and binding need `&mut Cx`, and the
            // compute has `&Cx`.
            let (value, _) = cx.run_slot(self.owner.get(), slot, || self.call(unsafe { &*target }, || unsafe { (*compute)(cx) }));
            let entry = &mut self.inner().slots[slot as usize];
            if entry.value.as_ref() != Some(&value) { entry.value = Some(value); entry.pending = true; }
        }
        self.deliver_slot(cx, slot);
    }
}

impl<'s, 'env, T: PartialEq + 's, D: 's> Unbind<'s, 'env> for Bindings<'s, 'env, T, D> {
    fn unbind_slot(&self, cx: &mut Cx<'s, 'env>, slot: u32) { self.unbind_slot_now(cx, slot) }
}
