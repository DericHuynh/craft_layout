//! Binding families (FAMILIES.md §3.7, step 1): many outputs of one kind,
//! each a compute and a target, delivered by one function.
//!
//! An effect per element property (a text, a style, a state bit) pays a
//! derived node, an output node, two rule parts, an output record, its
//! value twice and three allocations. A binding family keeps a slot per
//! binding instead: its compute (one box), its target (the element and
//! whatever its delivery needs), its last value. Each slot has a derived
//! node, for what its compute read, computed by the family's one entry
//! rule; a slot something it read changed is queued with the family (a
//! mapped entry, `MAPPED`), and the flush re-runs and delivers it in its
//! projection phase.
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

use crate::{cell, Aspects, Cx, Graph, Kind, Mark, Recompute, ALL, MAPPED};
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::{Cell, UnsafeCell};

/// A binding's compute, boxed: the closures differ per binding.
type Compute<'s, 'env, T> = Box<dyn Fn(&Cx<'s, 'env>) -> T + 's>;

/// A family of bindings delivering `T` to targets `D` through `deliver`.
/// Handed out as `&'s Bindings` ([`Cx::bindings`]).
pub struct Bindings<'s, 'env, T, D> {
    deliver: fn(&mut Cx<'s, 'env>, &mut D, &T),
    inner: UnsafeCell<Inner<'s, 'env, T, D>>,
    /// Its slot in `Graph::maps`: its queue of slots to re-run.
    owner: Cell<u32>,
}

struct Inner<'s, 'env, T, D> {
    slots: Vec<Slot<'s, 'env, T, D>>,
    free: Vec<u32>,
}

struct Slot<'s, 'env, T, D> {
    node: u32,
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

/// The entries' rule: one for every slot of a family, which finds its slot
/// in the running node's rule part. `repr(transparent)` over the family.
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
    /// Re-runs the binding computed by `node`, and delivers its value if it
    /// changed (or waited) and nothing it read is held.
    fn run_slot(&self, cx: &mut Cx<'s, 'env>, node: u32);
}

const HELD: u8 = crate::Hold::PENDING | crate::Hold::LOADING;

impl<'s, 'env> Cx<'s, 'env> {
    /// A new family of bindings, delivered by `deliver` with each changed
    /// binding's target and value. Lives as long as the root.
    pub fn bindings<T: PartialEq + 's, D: 's>(&mut self, deliver: fn(&mut Cx<'s, 'env>, &mut D, &T)) -> &'s Bindings<'s, 'env, T, D> {
        let family = self.alloc(Bindings { deliver, inner: UnsafeCell::new(Inner { slots: Vec::new(), free: Vec::new() }), owner: Cell::new(0) });
        // SAFETY: the allocation lives until the root ends.
        let family: &'s Bindings<'s, 'env, T, D> = unsafe { &*family };
        // The queue's driver: a node a queued slot raises, which nothing
        // reads (the flush takes the queue).
        let rule: *const (dyn Recompute<'s, 'env> + 's) = family;
        let driver = self.add_node(Kind::Derived(rule));
        family.owner.set(self.map_slot(driver));
        let flush: *const (dyn Flush<'s, 'env> + 's) = family;
        self.families.push(flush);
        family
    }

    /// Whether any binding family has slots queued.
    pub(crate) fn slots_queued(&mut self) -> bool {
        let graph = self.graph.get_mut();
        // SAFETY: a family lives as long as the root.
        self.families.iter().any(|&family| !graph.maps[unsafe { (*family).owner() } as usize].1.is_empty())
    }

    /// The projection: every family's queued slots re-run and, where their
    /// values changed and nothing they read is held, delivered. In any
    /// order (module docs); here family by family, each queue in turn.
    pub(crate) fn deliver_bindings(&mut self) {
        for index in 0..self.families.len() {
            let family = self.families[index];
            // SAFETY: a family lives as long as the root.
            let owner = unsafe { (*family).owner() };
            let queue = core::mem::take(&mut self.graph.get_mut().maps[owner as usize].1);
            for &node in &queue { unsafe { (*family).run_slot(self, node) }; }
            let mut queue = queue;
            queue.clear();
            let spare = &mut self.graph.get_mut().maps[owner as usize].1;
            if spare.is_empty() { *spare = queue; }
        }
    }
}

impl<'s, 'env, T: PartialEq + 's, D: 's> Bindings<'s, 'env, T, D> {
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
        let id = cx.add_node(Kind::Input);
        let first = cx.run_tracked(id, || compute(cx));
        let inner = self.inner();
        let slot = match inner.free.pop() {
            Some(slot) => slot,
            None => { inner.slots.push(Slot { node: 0, compute: None, target: None, value: None, pending: false }); inner.slots.len() as u32 - 1 }
        };
        inner.slots[slot as usize] = Slot { node: id, compute: Some(compute), target: Some(target), value: Some(first), pending: true };
        // `Entries` is `repr(transparent)` over the family.
        let entries: *const (dyn Recompute<'s, 'env> + 's) = self as *const Self as *const Entries<Self>;
        {
            let graph = cx.graph.get_mut();
            graph.set_kind(id, Kind::Derived(entries));
            let rule = graph.rule_of(id);
            graph.rules[rule as usize].owner = self.owner.get();
            graph.rules[rule as usize].slot = slot;
            graph.nodes[id as usize].bits |= MAPPED;
            // Its first value is delivered by the projection of the flush
            // that ends this transaction (a scope's build is one).
            graph.maps[self.owner.get() as usize].1.push(id);
        }
        cx.flush();
        Binding(slot)
    }

    /// Ends a binding: nothing more is delivered to its target, and its
    /// node, compute and target go.
    pub fn unbind(&self, cx: &mut Cx<'s, 'env>, binding: Binding) { self.unbind_slot_now(cx, binding.0) }

    fn unbind_slot_now(&self, cx: &mut Cx<'s, 'env>, slot: u32) {
        let inner = self.inner();
        let Some(entry) = inner.slots.get_mut(slot as usize) else { return };
        if entry.compute.is_none() { return; }
        let id = entry.node;
        let (compute, target, value) = (entry.compute.take(), entry.target.take(), entry.value.take());
        entry.pending = false;
        inner.free.push(slot);
        let owner = self.owner.get();
        {
            let graph = cx.graph.get_mut();
            // A queued node would be refreshed after it is gone.
            graph.maps[owner as usize].1.retain(|&n| n != id);
            free_node(graph, id);
        }
        cx.release(id);
        // Dropped last, outside the graph's borrow: their drops may not
        // reach the graph, but need not be careful about it.
        drop((compute, target, value));
    }

    /// Delivers slot `slot`'s value if it waits and is not held.
    fn deliver_slot(&self, cx: &mut Cx<'s, 'env>, slot: u32) {
        let inner = self.inner();
        let Some(entry) = inner.slots.get_mut(slot as usize) else { return };
        if !entry.pending || entry.compute.is_none() { return; }
        if cx.graph.get_mut().nodes[entry.node as usize].hold & HELD != 0 { return; }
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

/// Unlinks and frees a node nothing reads: a binding's.
fn free_node<'s, 'env>(graph: &mut Graph<'s, 'env>, id: u32) {
    for (source, _) in graph.take_sources(id).iter().copied() {
        let subs = &mut graph.nodes[source as usize].subscribers;
        subs.retain(|&s| s != id);
        if subs.is_empty() { graph.orphans.push(source); }
    }
    graph.set_kind(id, Kind::Free);
    let node = &mut graph.nodes[id as usize];
    node.mark = Mark::Clean;
    node.hold = 0;
    node.bits = 0;
    graph.node_group.remove(&id);
    graph.free.push(id);
}

/// The queue's driver: raised when a slot is queued, never read (the
/// flush takes the queue), so never run.
impl<'s, 'env, T: PartialEq + 's, D: 's> Recompute<'s, 'env> for Bindings<'s, 'env, T, D> {
    fn recompute(&self, _: &Cx<'s, 'env>) -> Aspects { Aspects::NONE }
}

/// A slot's run: its compute, its value kept if it changed.
impl<'s, 'env, T: PartialEq + 's, D: 's> Recompute<'s, 'env> for Entries<Bindings<'s, 'env, T, D>> {
    fn recompute(&self, cx: &Cx<'s, 'env>) -> Aspects {
        let slot = { let graph = cx.graph.borrow(); graph.rules[graph.runs.last().expect("a binding is running").rule as usize].slot };
        let compute: *const (dyn Fn(&Cx<'s, 'env>) -> T + 's) = &**self.0.inner().slots[slot as usize].compute.as_ref().expect("a live binding runs");
        // SAFETY: the box is not dropped while it runs: unbinding needs
        // `&mut Cx`.
        let value = unsafe { (*compute)(cx) };
        let entry = &mut self.0.inner().slots[slot as usize];
        if entry.value.as_ref() == Some(&value) { return Aspects::NONE; }
        entry.value = Some(value);
        entry.pending = true;
        ALL
    }
    fn audit(&self, cx: &Cx<'s, 'env>, node: u32) -> Option<bool> {
        let slot = { let graph = cx.graph.borrow(); graph.rules[graph.nodes[node as usize].rule as usize].slot };
        let compute: *const (dyn Fn(&Cx<'s, 'env>) -> T + 's) = &**self.0.inner().slots.get(slot as usize)?.compute.as_ref()?;
        // SAFETY: as in `recompute`.
        let value = unsafe { (*compute)(cx) };
        Some(self.0.inner().slots[slot as usize].value.as_ref() == Some(&value))
    }
}

impl<'s, 'env, T: PartialEq + 's, D: 's> Flush<'s, 'env> for Bindings<'s, 'env, T, D> {
    fn owner(&self) -> u32 { self.owner.get() }

    fn run_slot(&self, cx: &mut Cx<'s, 'env>, node: u32) {
        // Unbound since it was queued (by an effect earlier in the round),
        // or its node is another's now: nothing to run.
        let slot = {
            let graph = cx.graph.get_mut();
            if !matches!(graph.kind(node), Kind::Derived(_)) || graph.nodes[node as usize].bits & MAPPED == 0 { return; }
            let rule = &graph.rules[graph.nodes[node as usize].rule as usize];
            if rule.owner != self.owner.get() { return; }
            rule.slot
        };
        match self.inner().slots.get(slot as usize) { Some(entry) if entry.node == node && entry.compute.is_some() => {} _ => return }
        // If its compute panics, it is queued again: a slot is queued only
        // when it leaves the clean state, so one left dirty and unqueued
        // would never run again.
        struct Requeue<'a, 's, 'env> { graph: &'a cell::GraphCell<Graph<'s, 'env>>, owner: u32, node: u32, done: bool }
        impl Drop for Requeue<'_, '_, '_> {
            fn drop(&mut self) {
                if self.done { return; }
                if let Ok(mut graph) = self.graph.try_borrow_mut() { graph.maps[self.owner as usize].1.push(self.node); }
            }
        }
        {
            let mut guard = Requeue { graph: &cx.graph, owner: self.owner.get(), node, done: false };
            cx.refresh(node);
            guard.done = true;
        }
        self.deliver_slot(cx, slot);
    }
}

impl<'s, 'env, T: PartialEq + 's, D: 's> Unbind<'s, 'env> for Bindings<'s, 'env, T, D> {
    fn unbind_slot(&self, cx: &mut Cx<'s, 'env>, slot: u32) { self.unbind_slot_now(cx, slot) }
}
