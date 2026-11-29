//! The reactive scheduler, type-free: nodes as ids with their kind, their
//! state (clean, to check, dirty), their subscription edges, their owner
//! and what they own, and the queues of writes, bindings and effects. No
//! values, closures or user code live here; the runtime (`super::Runtime`)
//! keeps them beside it, keyed by the same ids, and runs a computation only
//! when the core hands it out, never while the core is borrowed.
//!
//! Every walk is an explicit worklist, so a deep graph costs heap, not
//! native stack: marking (`mark_all`), the pull that brings a node up to
//! date (`step`), and the post-order of a disposal (`owned_post_order`).
//!
//! Verified with Verus (`ui/proofs/repaint.rs`), over the node records the
//! `Store` contract describes (`SlotStore`, a `SlotMap`, implements it):
//!
//! * The graph stays `well_formed`: subscription edges join live nodes and
//!   are recorded on both ends once, and ownership is a forest (an owned
//!   node is younger than its owner). `create`, `track`, `unlink_sources`
//!   and `remove` keep it, so a removed node leaves no edge behind.
//! * `mark_all` ends, never lowers a state, raises each given node to the
//!   given state, raises every observer of a node it raised from clean to at
//!   least "check", and queues every computation it raises.
//! * `step` ends, hands out a computation only when its frame finds it
//!   dirty, and cleans each node it pops. A node to check is popped only
//!   after its frame has looked at every source, so a node that only checks
//!   is never recomputed. A source already on the pull's stack is not
//!   pulled again, so a cycle of memos cannot pull forever.
//! * `owned_post_order` lists each node `id` owns, transitively, exactly
//!   once, each after every node it owns.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

use crate::memory::VecMemory;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum State {
    Clean,
    Check,
    Dirty,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Signal,
    Memo,
    Effect,
    Render,
    Owner,
    Async,
}

/// How far a state is from clean.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns level(state), no_unwind))]
pub(crate) fn level(state: State) -> u8 {
    match state {
        State::Clean => 0,
        State::Check => 1,
        State::Dirty => 2,
    }
}

/// Which queue a computation waits in.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Queue {
    Render,
    Effect,
}

/// A node's scheduling record.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct Meta<I> {
    pub kind: Kind,
    pub state: State,
    pub sources: Vec<I>,
    pub observers: Vec<I>,
    pub parent: Option<I>,
    pub owned: Vec<I>,
    pub queued: bool,
    /// A node disposed with this one (an async value's pending flag).
    pub aux: Option<I>,
}

#[cfg(verus_keep_ghost)]
verus! {
/// A node's record as the proofs see it.
pub(crate) struct Record<I> {
    pub kind: Kind,
    pub state: State,
    pub sources: Seq<I>,
    pub observers: Seq<I>,
    pub parent: Option<I>,
    pub owned: Seq<I>,
    pub queued: bool,
    pub aux: Option<I>,
}

impl<I> Meta<I> {
    pub(crate) open spec fn record(&self) -> Record<I> {
        Record {
            kind: self.kind, state: self.state, sources: self.sources@, observers: self.observers@,
            parent: self.parent, owned: self.owned@, queued: self.queued, aux: self.aux,
        }
    }
}

/// The scheduler's node records: a map from live ids to records, and the
/// birth of every id it has handed out.
pub(crate) trait Store {
    type Id: Copy;

    spec fn nodes(&self) -> Map<Self::Id, Record<Self::Id>>;
    spec fn born(&self) -> Map<Self::Id, nat>;
    spec fn next_birth(&self) -> nat;

    fn same(&self, a: Self::Id, b: Self::Id) -> (same: bool)
        ensures same == (a == b),
        no_unwind;

    fn contains(&self, id: Self::Id) -> (found: bool)
        ensures found == self.nodes().contains_key(id),
        no_unwind;

    fn meta(&self, id: Self::Id) -> (meta: Option<&Meta<Self::Id>>)
        ensures
            meta is Some == self.nodes().contains_key(id),
            meta is Some ==> meta.unwrap().record() == self.nodes()[id],
        no_unwind;

    /// Add a node with a fresh id.
    fn insert(&mut self, meta: Meta<Self::Id>) -> (id: Self::Id)
        ensures
            !old(self).born().contains_key(id),
            final(self).nodes() == old(self).nodes().insert(id, meta.record()),
            final(self).born() == old(self).born().insert(id, old(self).next_birth()),
            final(self).next_birth() == old(self).next_birth() + 1,
        no_unwind;

    fn set_record(&mut self, id: Self::Id, state: State, queued: bool)
        requires old(self).nodes().contains_key(id),
        ensures
            final(self).nodes() == old(self).nodes().insert(id,
                Record { state, queued, ..old(self).nodes()[id] }),
            final(self).born() == old(self).born(), final(self).next_birth() == old(self).next_birth(),
        no_unwind;

    fn push_source(&mut self, id: Self::Id, source: Self::Id)
        requires old(self).nodes().contains_key(id),
        ensures
            final(self).nodes() == old(self).nodes().insert(id,
                Record { sources: old(self).nodes()[id].sources.push(source), ..old(self).nodes()[id] }),
            final(self).born() == old(self).born(), final(self).next_birth() == old(self).next_birth(),
        no_unwind;

    fn push_observer(&mut self, id: Self::Id, observer: Self::Id)
        requires old(self).nodes().contains_key(id),
        ensures
            final(self).nodes() == old(self).nodes().insert(id,
                Record { observers: old(self).nodes()[id].observers.push(observer), ..old(self).nodes()[id] }),
            final(self).born() == old(self).born(), final(self).next_birth() == old(self).next_birth(),
        no_unwind;

    fn push_owned(&mut self, id: Self::Id, child: Self::Id)
        requires old(self).nodes().contains_key(id),
        ensures
            final(self).nodes() == old(self).nodes().insert(id,
                Record { owned: old(self).nodes()[id].owned.push(child), ..old(self).nodes()[id] }),
            final(self).born() == old(self).born(), final(self).next_birth() == old(self).next_birth(),
        no_unwind;

    /// Drop every occurrence of `observer` from `id`'s observers.
    fn drop_observer(&mut self, id: Self::Id, observer: Self::Id)
        requires old(self).nodes().contains_key(id),
        ensures
            final(self).nodes() == old(self).nodes().insert(id,
                Record { observers: without(old(self).nodes()[id].observers, observer), ..old(self).nodes()[id] }),
            final(self).born() == old(self).born(), final(self).next_birth() == old(self).next_birth(),
        no_unwind;

    fn drop_source(&mut self, id: Self::Id, source: Self::Id)
        requires old(self).nodes().contains_key(id),
        ensures
            final(self).nodes() == old(self).nodes().insert(id,
                Record { sources: without(old(self).nodes()[id].sources, source), ..old(self).nodes()[id] }),
            final(self).born() == old(self).born(), final(self).next_birth() == old(self).next_birth(),
        no_unwind;

    fn drop_owned(&mut self, id: Self::Id, child: Self::Id)
        requires old(self).nodes().contains_key(id),
        ensures
            final(self).nodes() == old(self).nodes().insert(id,
                Record { owned: without(old(self).nodes()[id].owned, child), ..old(self).nodes()[id] }),
            final(self).born() == old(self).born(), final(self).next_birth() == old(self).next_birth(),
        no_unwind;

    /// Take `id`'s sources, leaving none.
    fn take_sources(&mut self, id: Self::Id) -> (sources: Vec<Self::Id>)
        requires old(self).nodes().contains_key(id),
        ensures
            sources@ == old(self).nodes()[id].sources,
            final(self).nodes() == old(self).nodes().insert(id,
                Record { sources: Seq::empty(), ..old(self).nodes()[id] }),
            final(self).born() == old(self).born(), final(self).next_birth() == old(self).next_birth(),
        no_unwind;

    fn remove(&mut self, id: Self::Id) -> (meta: Option<Meta<Self::Id>>)
        ensures
            meta is Some == old(self).nodes().contains_key(id),
            meta is Some ==> meta.unwrap().record() == old(self).nodes()[id],
            final(self).nodes() == old(self).nodes().remove(id),
            final(self).born() == old(self).born(), final(self).next_birth() == old(self).next_birth(),
        no_unwind;
}

/// Subscription edges join live nodes and are recorded on both ends, once;
/// ownership is recorded on both ends while the owner lives, and an owned
/// node is younger than its owner.
pub(crate) open spec fn well_formed<I>(v: Map<I, Record<I>>, born: Map<I, nat>, next: nat) -> bool {
    &&& v.dom().finite()
    &&& forall|id: I| #[trigger] v.contains_key(id) ==> born.contains_key(id) && born[id] < next
        && v[id].sources.no_duplicates() && v[id].observers.no_duplicates() && v[id].owned.no_duplicates()
        && (v[id].parent is Some ==> born.contains_key(v[id].parent.unwrap()))
    &&& forall|id: I, s: I| v.contains_key(id) && #[trigger] v[id].sources.contains(s)
        ==> s != id && v.contains_key(s) && v[s].observers.contains(id)
    &&& forall|id: I, o: I| v.contains_key(id) && #[trigger] v[id].observers.contains(o)
        ==> v.contains_key(o) && v[o].sources.contains(id)
    &&& forall|id: I, c: I| v.contains_key(id) && #[trigger] v[id].owned.contains(c)
        ==> v.contains_key(c) && v[c].parent == Some(id) && born[c] > born[id]
    &&& forall|c: I, p: I| #![trigger v[c].parent, v[p].owned] v.contains_key(c) && v[c].parent == Some(p) && v.contains_key(p)
        ==> v[p].owned.contains(c)
}
}

/// Which `Store` the runtime uses: the records in a `SlotMap`.
#[cfg(not(verus_keep_ghost))]
pub(crate) trait Store {
    type Id: Copy;
    fn same(&self, a: Self::Id, b: Self::Id) -> bool;
    fn contains(&self, id: Self::Id) -> bool;
    fn meta(&self, id: Self::Id) -> Option<&Meta<Self::Id>>;
    fn insert(&mut self, meta: Meta<Self::Id>) -> Self::Id;
    fn set_record(&mut self, id: Self::Id, state: State, queued: bool);
    fn push_source(&mut self, id: Self::Id, source: Self::Id);
    fn push_observer(&mut self, id: Self::Id, observer: Self::Id);
    fn push_owned(&mut self, id: Self::Id, child: Self::Id);
    fn drop_observer(&mut self, id: Self::Id, observer: Self::Id);
    fn drop_source(&mut self, id: Self::Id, source: Self::Id);
    fn drop_owned(&mut self, id: Self::Id, child: Self::Id);
    fn take_sources(&mut self, id: Self::Id) -> Vec<Self::Id>;
    fn remove(&mut self, id: Self::Id) -> Option<Meta<Self::Id>>;
}

/// The runtime's `Store`: records in a `SlotMap`, whose generational keys
/// are never handed out twice (the births of the contract).
#[cfg(not(verus_keep_ghost))]
pub(crate) struct SlotStore(slotmap::SlotMap<super::NodeId, Meta<super::NodeId>>);

#[cfg(not(verus_keep_ghost))]
impl Store for SlotStore {
    type Id = super::NodeId;
    #[inline]
    fn same(&self, a: Self::Id, b: Self::Id) -> bool {
        a == b
    }
    #[inline]
    fn contains(&self, id: Self::Id) -> bool {
        self.0.contains_key(id)
    }
    #[inline]
    fn meta(&self, id: Self::Id) -> Option<&Meta<Self::Id>> {
        self.0.get(id)
    }
    #[inline]
    fn insert(&mut self, meta: Meta<Self::Id>) -> Self::Id {
        self.0.insert(meta)
    }
    #[inline]
    fn set_record(&mut self, id: Self::Id, state: State, queued: bool) {
        if let Some(meta) = self.0.get_mut(id) {
            meta.state = state;
            meta.queued = queued;
        }
    }
    #[inline]
    fn push_source(&mut self, id: Self::Id, source: Self::Id) {
        if let Some(meta) = self.0.get_mut(id) {
            meta.sources.push(source);
        }
    }
    #[inline]
    fn push_observer(&mut self, id: Self::Id, observer: Self::Id) {
        if let Some(meta) = self.0.get_mut(id) {
            meta.observers.push(observer);
        }
    }
    #[inline]
    fn push_owned(&mut self, id: Self::Id, child: Self::Id) {
        if let Some(meta) = self.0.get_mut(id) {
            meta.owned.push(child);
        }
    }
    #[inline]
    fn drop_observer(&mut self, id: Self::Id, observer: Self::Id) {
        if let Some(meta) = self.0.get_mut(id) {
            meta.observers.retain(|&x| x != observer);
        }
    }
    #[inline]
    fn drop_source(&mut self, id: Self::Id, source: Self::Id) {
        if let Some(meta) = self.0.get_mut(id) {
            meta.sources.retain(|&x| x != source);
        }
    }
    #[inline]
    fn drop_owned(&mut self, id: Self::Id, child: Self::Id) {
        if let Some(meta) = self.0.get_mut(id) {
            meta.owned.retain(|&x| x != child);
        }
    }
    #[inline]
    fn take_sources(&mut self, id: Self::Id) -> Vec<Self::Id> {
        self.0.get_mut(id).map(|meta| core::mem::take(&mut meta.sources)).unwrap_or_default()
    }
    #[inline]
    fn remove(&mut self, id: Self::Id) -> Option<Meta<Self::Id>> {
        self.0.remove(id)
    }
}

/// The runtime's scheduler.
#[cfg(not(verus_keep_ghost))]
pub(crate) type RuntimeCore = Core<SlotStore, crate::memory::RustVec>;

#[cfg(not(verus_keep_ghost))]
impl Default for RuntimeCore {
    fn default() -> Self {
        Core {
            nodes: SlotStore(slotmap::SlotMap::with_key()),
            writes: Vec::new(),
            render: Vec::new(),
            effects: Vec::new(),
            memory: core::marker::PhantomData,
        }
    }
}

#[cfg(not(verus_keep_ghost))]
impl RuntimeCore {
    /// The async values `start` reaches through sources, itself included.
    /// A read-only walk over the same records; outside the proofs.
    pub(crate) fn async_sources(&self, start: Vec<super::NodeId>) -> Vec<super::NodeId> {
        let mut found = Vec::new();
        let mut stack = start;
        let mut seen = alloc::collections::BTreeSet::new();
        while let Some(id) = stack.pop() {
            if !seen.insert(id) {
                continue;
            }
            let Some(node) = self.nodes.meta(id) else { continue };
            if node.kind == Kind::Async {
                found.push(id);
            }
            stack.extend(node.sources.iter().copied());
        }
        found
    }
}

/// The scheduler.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct Core<S: Store, M> {
    pub(crate) nodes: S,
    /// Signals with a queued write, in write order.
    pub writes: Vec<S::Id>,
    /// Bindings (and async values) to bring up to date, in mark order.
    pub render: Vec<S::Id>,
    /// User effects to bring up to date, in mark order.
    pub effects: Vec<S::Id>,
    pub(crate) memory: core::marker::PhantomData<M>,
}

/// A pull in progress: a stack of frames, each `(node, start, next, end)`
/// over the sources it copied into `pool[start..end]`, `next` the first it
/// has not looked at. The frames' ranges tile the pool in stack order.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct Pull<I> {
    pub(crate) frames: Vec<(I, usize, usize, usize)>,
    pub(crate) pool: Vec<I>,
}

#[cfg(verus_keep_ghost)]
verus! {
impl<S: Store, M> Core<S, M> {
    pub(crate) open spec fn view(&self) -> Map<S::Id, Record<S::Id>> { self.nodes.nodes() }

    pub(crate) open spec fn wf(&self) -> bool {
        well_formed(self.nodes.nodes(), self.nodes.born(), self.nodes.next_birth())
    }
}

/// A record with no edges.
pub(crate) open spec fn bare<I>(kind: Kind, state: State, parent: Option<I>, aux: Option<I>) -> Record<I> {
    Record { kind, state, sources: Seq::empty(), observers: Seq::empty(), parent, owned: Seq::empty(), queued: false, aux }
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<S: Store, M: VecMemory> Core<S, M> {
    /// A node with no edges, owned by `parent` if it lives.
    #[cfg_attr(verus_keep_ghost, verus_spec(id =>
        requires old(self).wf(), parent is Some ==> old(self).nodes.born().contains_key(parent.unwrap()),
        ensures
            final(self).wf(),
            !old(self).view().contains_key(id),
            final(self).view().contains_key(id),
            final(self).view()[id].kind == kind && final(self).view()[id].state == state,
            final(self).view()[id].parent == parent,
            forall|n: S::Id| n != id && #[trigger] old(self).view().contains_key(n)
                ==> final(self).view().contains_key(n) && final(self).view()[n].state == old(self).view()[n].state,
        no_unwind
    ))]
    #[cfg_attr(not(verus_keep_ghost), allow(unused_variables, unused_assignments))]
    pub(crate) fn create(&mut self, kind: Kind, state: State, parent: Option<S::Id>, aux: Option<S::Id>) -> S::Id {
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost v0 = self.nodes.nodes();
            let ghost b0 = self.nodes.born();
            let ghost n0 = self.nodes.next_birth();
        }
        let meta = Meta { kind, state, sources: M::empty(), observers: M::empty(), parent, owned: M::empty(), queued: false, aux };
        let id = self.nodes.insert(meta);
        #[cfg(verus_keep_ghost)]
        proof! { assert(self.nodes.nodes()[id] =~= bare(kind, state, parent, aux)); }
        let mut adopted = false;
        if let Some(owner) = parent {
            if self.nodes.contains(owner) {
                self.nodes.push_owned(owner, id);
                adopted = true;
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            let r = bare(kind, state, parent, aux);
            assert(adopted == (parent is Some && v0.contains_key(parent.unwrap()))) by {
                if parent is Some { assert(parent.unwrap() != id); }
            }
            create_wf(v0, b0, n0, id, r, self.nodes.nodes());
        }
        id
    }

    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(found => ensures found == self.view().contains_key(id), no_unwind))]
    pub(crate) fn contains(&self, id: S::Id) -> bool {
        self.nodes.contains(id)
    }

    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(kind =>
        ensures kind == (if self.view().contains_key(id) { Some(self.view()[id].kind) } else { None }),
        no_unwind
    ))]
    pub(crate) fn kind(&self, id: S::Id) -> Option<Kind> {
        match self.nodes.meta(id) {
            Some(meta) => Some(meta.kind),
            None => None,
        }
    }

    /// A missing node reads as clean: nothing to do for it.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(state =>
        ensures state == state_of(self.view(), id),
        no_unwind
    ))]
    pub(crate) fn state(&self, id: S::Id) -> State {
        match self.nodes.meta(id) {
            Some(meta) => meta.state,
            None => State::Clean,
        }
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires old(self).wf(),
        ensures
            final(self).wf(),
            final(self).view().dom() == old(self).view().dom(),
            same_edges(old(self).view(), final(self).view()),
            old(self).view().contains_key(id) ==> final(self).view()[id].state == state,
            forall|n: S::Id| n != id && #[trigger] old(self).view().contains_key(n)
                ==> final(self).view()[n] == old(self).view()[n],
        no_unwind
    ))]
    pub(crate) fn set_state(&mut self, id: S::Id, state: State) {
        if let Some(meta) = self.nodes.meta(id) {
            let queued = meta.queued;
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost v0 = self.nodes.nodes(); }
            self.nodes.set_record(id, state, queued);
            #[cfg(verus_keep_ghost)]
            proof! { record_wf(v0, self.nodes.born(), self.nodes.next_birth(), id, Record { state, queued, ..v0[id] }); }
        }
    }

    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(parent =>
        ensures parent == (if self.view().contains_key(id) { self.view()[id].parent } else { None }),
        no_unwind
    ))]
    pub(crate) fn parent(&self, id: S::Id) -> Option<S::Id> {
        match self.nodes.meta(id) {
            Some(meta) => meta.parent,
            None => None,
        }
    }

    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(aux =>
        ensures aux == (if self.view().contains_key(id) { self.view()[id].aux } else { None }),
        no_unwind
    ))]
    pub(crate) fn aux(&self, id: S::Id) -> Option<S::Id> {
        match self.nodes.meta(id) {
            Some(meta) => meta.aux,
            None => None,
        }
    }

    /// Whether `source` is among `id`'s sources.
    #[cfg_attr(verus_keep_ghost, verus_spec(found =>
        requires self.view().contains_key(id),
        ensures found == self.view()[id].sources.contains(source),
        no_unwind
    ))]
    fn has_source(&self, id: S::Id, source: S::Id) -> bool {
        let Some(meta) = self.nodes.meta(id) else { return false };
        let mut k = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                k <= meta.sources@.len(), meta.sources@ == self.view()[id].sources,
                forall|j: int| 0 <= j < k ==> meta.sources@[j] != source,
            decreases meta.sources@.len() - k,
        ))]
        while k < meta.sources.len() {
            if self.nodes.same(meta.sources[k], source) {
                return true;
            }
            k += 1;
        }
        false
    }

    /// Subscribe `observer` to `source`.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires old(self).wf(),
        ensures
            final(self).wf(),
            final(self).view().dom() == old(self).view().dom(),
            forall|n: S::Id| #[trigger] old(self).view().contains_key(n)
                ==> final(self).view()[n].state == old(self).view()[n].state
                    && final(self).view()[n].kind == old(self).view()[n].kind,
            observer != source && old(self).view().contains_key(observer) && old(self).view().contains_key(source)
                ==> final(self).view()[observer].sources.contains(source),
        no_unwind
    ))]
    pub(crate) fn track(&mut self, observer: S::Id, source: S::Id) {
        if self.nodes.same(observer, source) || !self.nodes.contains(source) || !self.nodes.contains(observer) {
            return;
        }
        if self.has_source(observer, source) {
            return;
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost v0 = self.nodes.nodes(); }
        self.nodes.push_source(observer, source);
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost v1 = self.nodes.nodes(); }
        self.nodes.push_observer(source, observer);
        #[cfg(verus_keep_ghost)]
        proof! { link_wf(v0, v1, self.nodes.nodes(), self.nodes.born(), self.nodes.next_birth(), observer, source); }
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<S: Store, M: VecMemory> Core<S, M> {
    /// Queue `id` unless it waits already. Returns whether it was queued.
    #[cfg_attr(verus_keep_ghost, verus_spec(queued =>
        requires old(self).wf(),
        ensures
            final(self).wf(),
            final(self).view().dom() == old(self).view().dom(),
            queued == (old(self).view().contains_key(id) && !old(self).view()[id].queued),
            old(self).view().contains_key(id) ==> final(self).view()[id].queued,
            same_edges(old(self).view(), final(self).view()),
            forall|n: S::Id| #[trigger] old(self).view().contains_key(n)
                ==> final(self).view()[n].state == old(self).view()[n].state && final(self).view()[n].kind == old(self).view()[n].kind,
            forall|n: S::Id| n != id && #[trigger] old(self).view().contains_key(n) ==> final(self).view()[n] == old(self).view()[n],
        no_unwind
    ))]
    pub(crate) fn enqueue(&mut self, id: S::Id, queue: Queue) -> bool {
        let Some(meta) = self.nodes.meta(id) else { return false };
        if meta.queued {
            return false;
        }
        let state = meta.state;
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost v0 = self.nodes.nodes(); }
        self.nodes.set_record(id, state, true);
        #[cfg(verus_keep_ghost)]
        proof! { record_wf(v0, self.nodes.born(), self.nodes.next_birth(), id, Record { state, queued: true, ..v0[id] }); }
        match queue {
            Queue::Render => M::append(&mut self.render, id),
            Queue::Effect => M::append(&mut self.effects, id),
        }
        true
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires old(self).wf(),
        ensures
            final(self).wf(),
            final(self).view().dom() == old(self).view().dom(),
            forall|n: S::Id| #[trigger] old(self).view().contains_key(n)
                ==> final(self).view()[n].state == old(self).view()[n].state && final(self).view()[n].kind == old(self).view()[n].kind,
        no_unwind
    ))]
    pub(crate) fn dequeue(&mut self, id: S::Id) {
        if let Some(meta) = self.nodes.meta(id) {
            let state = meta.state;
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost v0 = self.nodes.nodes(); }
            self.nodes.set_record(id, state, false);
            #[cfg(verus_keep_ghost)]
            proof! { record_wf(v0, self.nodes.born(), self.nodes.next_birth(), id, Record { state, queued: false, ..v0[id] }); }
        }
    }

    /// Forget what `id` read: it re-subscribes as it runs again.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires old(self).wf(),
        ensures
            final(self).wf(),
            final(self).view().dom() == old(self).view().dom(),
            final(self).view().contains_key(id) ==> final(self).view()[id].sources.len() == 0,
            forall|n: S::Id| #[trigger] old(self).view().contains_key(n)
                ==> final(self).view()[n].state == old(self).view()[n].state && final(self).view()[n].kind == old(self).view()[n].kind
                    && final(self).view()[n].owned == old(self).view()[n].owned && final(self).view()[n].parent == old(self).view()[n].parent
                    && final(self).view()[n].aux == old(self).view()[n].aux,
        no_unwind
    ))]
    pub(crate) fn unlink_sources(&mut self, id: S::Id) {
        if !self.nodes.contains(id) {
            return;
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost v0 = self.nodes.nodes(); }
        let sources = self.nodes.take_sources(id);
        #[cfg(verus_keep_ghost)]
        proof! {
            take_wf(v0, self.nodes.nodes(), self.nodes.born(), self.nodes.next_birth(), id);
            assert(sources@.skip(0) =~= sources@);
        }
        let mut k = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                k <= sources@.len(), sources@ == v0[id].sources, v0.contains_key(id),
                self.view().dom() == v0.dom(), self.view().contains_key(id), self.view()[id].sources.len() == 0,
                unlinking(self.nodes.nodes(), self.nodes.born(), self.nodes.next_birth(), id, sources@.skip(k as int)),
                forall|n: S::Id| #[trigger] v0.contains_key(n)
                    ==> self.view()[n].state == v0[n].state && self.view()[n].kind == v0[n].kind
                        && self.view()[n].owned == v0[n].owned && self.view()[n].parent == v0[n].parent
                        && self.view()[n].aux == v0[n].aux,
            decreases sources@.len() - k,
        ))]
        while k < sources.len() {
            let source = sources[k];
            if self.nodes.contains(source) {
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost v1 = self.nodes.nodes(); }
                self.nodes.drop_observer(source, id);
                #[cfg(verus_keep_ghost)]
                proof! { unlink_step(v1, self.nodes.nodes(), self.nodes.born(), self.nodes.next_birth(), id, sources@.skip(k as int)); }
            } else {
                #[cfg(verus_keep_ghost)]
                proof! { unlink_skip(self.nodes.nodes(), self.nodes.born(), self.nodes.next_birth(), id, sources@.skip(k as int)); }
            }
            #[cfg(verus_keep_ghost)]
            proof! { assert(sources@.skip(k as int).drop_first() =~= sources@.skip(k + 1)); }
            k += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(sources@.skip(k as int) =~= Seq::<S::Id>::empty());
            unlinked_wf(self.nodes.nodes(), self.nodes.born(), self.nodes.next_birth(), id);
        }
    }

    /// Remove `id`: unsubscribe what observes it and leave its owner.
    /// Returns its aux node, for disposal.
    #[cfg_attr(verus_keep_ghost, verus_spec(aux =>
        requires old(self).wf(),
        ensures
            final(self).wf(),
            final(self).view() .dom() == old(self).view().dom().remove(id),
            forall|n: S::Id| n != id && #[trigger] old(self).view().contains_key(n)
                ==> final(self).view()[n].state == old(self).view()[n].state && final(self).view()[n].kind == old(self).view()[n].kind,
            // No live node keeps an edge to it.
            forall|n: S::Id| #[trigger] final(self).view().contains_key(n)
                ==> !final(self).view()[n].sources.contains(id) && !final(self).view()[n].observers.contains(id)
                    && !final(self).view()[n].owned.contains(id),
        no_unwind
    ))]
    #[cfg_attr(not(verus_keep_ghost), allow(unused_variables, unused_assignments))]
    pub(crate) fn remove(&mut self, id: S::Id) -> Option<S::Id> {
        self.unlink_sources(id);
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost v0 = self.nodes.nodes(); }
        let Some(meta) = self.nodes.remove(id) else {
            #[cfg(verus_keep_ghost)]
            proof! { assert(self.nodes.nodes() =~= v0); edges_live(v0, self.nodes.born(), self.nodes.next_birth(), id); }
            return None;
        };
        #[cfg(verus_keep_ghost)]
        proof! {
            removed_wf(v0, self.nodes.nodes(), self.nodes.born(), self.nodes.next_birth(), id);
            assert(meta.observers@.skip(0) =~= meta.observers@);
        }
        let mut k = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                k <= meta.observers@.len(), meta.record() == v0[id], v0.contains_key(id),
                self.view().dom() == v0.dom().remove(id),
                removing(self.nodes.nodes(), self.nodes.born(), self.nodes.next_birth(), id,
                    meta.observers@.skip(k as int), meta.parent),
                forall|n: S::Id| n != id && #[trigger] v0.contains_key(n)
                    ==> self.view()[n].state == v0[n].state && self.view()[n].kind == v0[n].kind,
            decreases meta.observers@.len() - k,
        ))]
        while k < meta.observers.len() {
            let observer = meta.observers[k];
            if self.nodes.contains(observer) {
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost v1 = self.nodes.nodes(); }
                self.nodes.drop_source(observer, id);
                #[cfg(verus_keep_ghost)]
                proof! { drop_source_step(v1, self.nodes.nodes(), self.nodes.born(), self.nodes.next_birth(), id,
                    meta.observers@.skip(k as int), meta.parent); }
            } else {
                #[cfg(verus_keep_ghost)]
                proof! { drop_source_skip(self.nodes.nodes(), self.nodes.born(), self.nodes.next_birth(), id,
                    meta.observers@.skip(k as int), meta.parent); }
            }
            #[cfg(verus_keep_ghost)]
            proof! { assert(meta.observers@.skip(k as int).drop_first() =~= meta.observers@.skip(k + 1)); }
            k += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! { assert(meta.observers@.skip(k as int) =~= Seq::<S::Id>::empty()); }
        let mut owner_left = meta.parent;
        if let Some(parent) = meta.parent {
            if self.nodes.contains(parent) {
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost v1 = self.nodes.nodes(); }
                self.nodes.drop_owned(parent, id);
                #[cfg(verus_keep_ghost)]
                proof! { drop_owned_step(v1, self.nodes.nodes(), self.nodes.born(), self.nodes.next_birth(), id, parent); }
                owner_left = None;
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            removed_done(self.nodes.nodes(), self.nodes.born(), self.nodes.next_birth(), id, owner_left);
            edges_live(self.nodes.nodes(), self.nodes.born(), self.nodes.next_birth(), id);
        }
        meta.aux
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<S: Store, M: VecMemory> Core<S, M> {
    /// Raise each of `ids` to `state`, and their observers (transitively)
    /// to "check", queueing every computation raised. Returns whether a
    /// queue grew. The order is the recursive marking's preorder: a node,
    /// then each observer's marking in turn.
    #[cfg_attr(verus_keep_ghost, verus_spec(grew =>
        requires old(self).wf(),
        ensures
            final(self).wf(),
            final(self).view().dom() == old(self).view().dom(),
            same_edges(old(self).view(), final(self).view()),
            // States only rise; each given node reaches `state`.
            forall|n: S::Id| #[trigger] old(self).view().contains_key(n)
                ==> level(final(self).view()[n].state) >= level(old(self).view()[n].state),
            forall|k: int| 0 <= k < ids@.len() && #[trigger] old(self).view().contains_key(ids@[k])
                ==> level(final(self).view()[ids@[k]].state) >= level(state),
            // A node raised from clean has every observer at least to check.
            forall|n: S::Id, o: S::Id| old(self).view().contains_key(n) && old(self).view()[n].state == State::Clean
                && final(self).view()[n].state != State::Clean && #[trigger] final(self).view()[n].observers.contains(o)
                ==> level(final(self).view()[o].state) >= 1,
            // Every computation raised is queued.
            forall|n: S::Id| #[trigger] old(self).view().contains_key(n) && computes(old(self).view()[n].kind)
                && level(final(self).view()[n].state) > level(old(self).view()[n].state)
                ==> final(self).view()[n].queued,
        no_unwind
    ))]
    pub(crate) fn mark_all(&mut self, ids: &Vec<S::Id>, state: State) -> bool {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost v0 = self.nodes.nodes(); }
        let mut work: Vec<(S::Id, State)> = M::empty();
        let mut k = ids.len();
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                k <= ids@.len(),
                forall|j: int| k <= j < ids@.len() ==> #[trigger] work@.contains((ids@[j], state)),
            decreases k,
        ))]
        while k > 0 {
            k -= 1;
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = work@; }
            M::append(&mut work, (ids[k], state));
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(work@[before.len() as int] == (ids@[k as int], state));
                assert forall|j: int| k <= j < ids@.len() implies #[trigger] work@.contains((ids@[j], state)) by {
                    if j > k as int {
                        assert(before.contains((ids@[j], state)));
                        let m = choose|m: int| 0 <= m < before.len() && before[m] == (ids@[j], state);
                        assert(work@[m] == before[m]);
                    }
                }
            }
        }
        let mut grew = false;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|x: (S::Id, State)| #[trigger] work@.contains(x) implies true by {}
            assert(marking(v0, self.view(), ids@, state, work@)) by {
                assert(same_edges(v0, self.view()));
                assert forall|j: int| 0 <= j < ids@.len() && #[trigger] v0.contains_key(ids@[j])
                    implies level(self.view()[ids@[j]].state) >= level(state) || work@.contains((ids@[j], state)) by {}
            }
        }
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                self.wf(), well_formed(v0, self.nodes.born(), self.nodes.next_birth()),
                marking(v0, self.view(), ids@, state, work@),
            ensures
                self.wf(), marking(v0, self.view(), ids@, state, work@),
                forall|j: int| 0 <= j < ids@.len() && #[trigger] v0.contains_key(ids@[j]) ==> level(self.view()[ids@[j]].state) >= level(state),
                forall|n: S::Id, o: S::Id| v0.contains_key(n) && v0[n].state == State::Clean
                    && self.view()[n].state != State::Clean && #[trigger] self.view()[n].observers.contains(o)
                    ==> level(self.view()[o].state) >= 1,
            decreases potential(self.view()), work@.len(),
        ))]
        loop {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost w0 = work@; let ghost c0 = self.view(); }
            let Some((id, raise)) = M::take_last(&mut work) else {
                #[cfg(verus_keep_ghost)]
                proof! { mark_done(v0, self.view(), ids@, state, work@); }
                break
            };
            let Some(meta) = self.nodes.meta(id) else {
                #[cfg(verus_keep_ghost)]
                proof! { mark_skip(v0, c0, ids@, state, w0); }
                continue;
            };
            let previous = meta.state;
            if level(previous) >= level(raise) {
                #[cfg(verus_keep_ghost)]
                proof! { mark_skip(v0, c0, ids@, state, w0); }
                continue;
            }
            let kind = meta.kind;
            let queued = meta.queued;
            if level(previous) == 0 {
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost w1 = work@; }
                let mut j = meta.observers.len();
                #[cfg_attr(verus_keep_ghost, verus_spec(
                    invariant
                        j <= meta.observers@.len(), meta.observers@ == c0[id].observers,
                        work@.len() >= w1.len(), work@.subrange(0, w1.len() as int) == w1,
                        forall|m: int| j <= m < meta.observers@.len() ==> #[trigger] work@.contains((meta.observers@[m], State::Check)),
                    decreases j,
                ))]
                while j > 0 {
                    j -= 1;
                    #[cfg(verus_keep_ghost)]
                    proof_decl! { let ghost before = work@; }
                    M::append(&mut work, (meta.observers[j], State::Check));
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        assert(work@[before.len() as int] == (meta.observers@[j as int], State::Check));
                        assert(work@.subrange(0, w1.len() as int) =~= w1) by {
                            assert forall|m: int| 0 <= m < w1.len() implies work@[m] == w1[m] by {
                                assert(before.subrange(0, w1.len() as int)[m] == w1[m]);
                            }
                        }
                        assert forall|m: int| j <= m < meta.observers@.len() implies #[trigger] work@.contains((meta.observers@[m], State::Check)) by {
                            if m > j as int {
                                assert(before.contains((meta.observers@[m], State::Check)));
                                let q = choose|q: int| 0 <= q < before.len() && before[q] == (meta.observers@[m], State::Check);
                                assert(work@[q] == before[q]);
                            }
                        }
                    }
                }
            }
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost w2 = work@; let ghost c1 = self.view(); }
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(w2.subrange(0, w0.len() - 1) =~= w0.drop_last());
                if c0[id].state == State::Clean {
                    assert forall|o: S::Id| #[trigger] c0[id].observers.contains(o) implies w2.contains((o, State::Check)) by {
                        let m = choose|m: int| 0 <= m < c0[id].observers.len() && c0[id].observers[m] == o;
                        assert(w2.contains((meta.observers@[m], State::Check)));
                    }
                }
            }
            self.nodes.set_record(id, raise, queued);
            #[cfg(verus_keep_ghost)]
            proof! {
                record_wf(c1, self.nodes.born(), self.nodes.next_birth(), id, Record { state: raise, queued, ..c1[id] });
                raise_potential(c1, id, Record { state: raise, queued, ..c1[id] });
            }
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost c2 = self.view(); }
            match kind {
                Kind::Effect => grew |= self.enqueue(id, Queue::Effect),
                Kind::Render | Kind::Async => grew |= self.enqueue(id, Queue::Render),
                _ => {}
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                same_states_potential(c2, self.view());
                mark_raise(v0, c0, c2, self.view(), ids@, state, w0, w2, id, raise);
            }
        }
        grew
    }

    /// `id`'s value changed: its observers are dirty.
    #[cfg_attr(verus_keep_ghost, verus_spec(grew =>
        requires old(self).wf(),
        ensures
            final(self).wf(),
            final(self).view().dom() == old(self).view().dom(),
            same_edges(old(self).view(), final(self).view()),
            forall|n: S::Id| #[trigger] old(self).view().contains_key(n)
                ==> level(final(self).view()[n].state) >= level(old(self).view()[n].state),
            old(self).view().contains_key(id) ==> forall|o: S::Id| #[trigger] old(self).view()[id].observers.contains(o)
                ==> final(self).view()[o].state == State::Dirty,
            forall|n: S::Id, o: S::Id| old(self).view().contains_key(n) && old(self).view()[n].state == State::Clean
                && final(self).view()[n].state != State::Clean && #[trigger] final(self).view()[n].observers.contains(o)
                ==> level(final(self).view()[o].state) >= 1,
            forall|n: S::Id| #[trigger] old(self).view().contains_key(n) && computes(old(self).view()[n].kind)
                && level(final(self).view()[n].state) > level(old(self).view()[n].state)
                ==> final(self).view()[n].queued,
        no_unwind
    ))]
    pub(crate) fn changed(&mut self, id: S::Id) -> bool {
        let mut observers: Vec<S::Id> = M::empty();
        if let Some(meta) = self.nodes.meta(id) {
            let mut k = 0;
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant k <= meta.observers@.len(), observers@ == meta.observers@.take(k as int),
                decreases meta.observers@.len() - k,
            ))]
            while k < meta.observers.len() {
                M::append(&mut observers, meta.observers[k]);
                #[cfg(verus_keep_ghost)]
                proof! { assert(meta.observers@.take(k + 1) =~= meta.observers@.take(k as int).push(meta.observers@[k as int])); }
                k += 1;
            }
            #[cfg(verus_keep_ghost)]
            proof! { assert(meta.observers@.take(k as int) =~= meta.observers@); }
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost v0 = self.view(); }
        let grew = self.mark_all(&observers, State::Dirty);
        #[cfg(verus_keep_ghost)]
        proof! {
            if v0.contains_key(id) {
                assert forall|o: S::Id| #[trigger] v0[id].observers.contains(o) implies self.view()[o].state == State::Dirty by {
                    let k = choose|k: int| 0 <= k < observers@.len() && observers@[k] == o;
                    assert(v0.contains_key(o));
                    assert(level(self.view()[observers@[k]].state) >= 2);
                }
            }
        }
        grew
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<S: Store, M: VecMemory> Core<S, M> {
    /// A pull that brings `id` up to date.
    #[cfg_attr(verus_keep_ghost, verus_spec(pull =>
        ensures pull.wf(), pull.frames@.len() == 1, pull.frames@[0].0 == id,
        no_unwind
    ))]
    pub(crate) fn begin(&self, id: S::Id) -> Pull<S::Id> {
        let mut pull = Pull { frames: M::empty(), pool: M::empty() };
        #[cfg(verus_keep_ghost)]
        proof! { assert(pull.wf()) by { assert(ids(pull.frames@) =~= Seq::<S::Id>::empty()); } }
        self.push_frame(&mut pull, id);
        pull
    }

    /// Push a frame for `id` with a copy of its sources.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires old(pull).wf(), !ids(old(pull).frames@).contains(id),
        ensures final(pull).wf(), final(pull).frames@ == old(pull).frames@.push(final(pull).frames@.last()),
            final(pull).frames@.last().0 == id,
        no_unwind
    ))]
    fn push_frame(&self, pull: &mut Pull<S::Id>, id: S::Id) {
        let start = pull.pool.len();
        if let Some(meta) = self.nodes.meta(id) {
            let mut k = 0;
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant k <= meta.sources@.len(), pull.pool@.len() == start + k, pull.frames@ == old(pull).frames@,
                    start == old(pull).pool@.len(), pull.pool@.subrange(0, start as int) == old(pull).pool@,
                decreases meta.sources@.len() - k,
            ))]
            while k < meta.sources.len() {
                if pull.pool.len() == usize::MAX {
                    break;
                }
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost before = pull.pool@; }
                M::append(&mut pull.pool, meta.sources[k]);
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(pull.pool@.subrange(0, start as int) =~= old(pull).pool@) by {
                        assert forall|m: int| 0 <= m < start implies pull.pool@[m] == old(pull).pool@[m] by {
                            assert(before.subrange(0, start as int)[m] == old(pull).pool@[m]);
                        }
                    }
                }
                k += 1;
            }
        }
        let end = pull.pool.len();
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost f0 = pull.frames@; }
        M::append(&mut pull.frames, (id, start, start, end));
        #[cfg(verus_keep_ghost)]
        proof! { pushed_wf(f0, pull.frames@, old(pull).pool@.len(), pull.pool@.len(), (id, start, start, end)); }
    }

    /// Whether `id` has a frame on the pull's stack.
    #[cfg_attr(verus_keep_ghost, verus_spec(found =>
        ensures found == ids(pull.frames@).contains(id),
        no_unwind
    ))]
    fn on_stack(&self, pull: &Pull<S::Id>, id: S::Id) -> bool {
        let mut k = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant k <= pull.frames@.len(), forall|m: int| 0 <= m < k ==> pull.frames@[m].0 != id,
            decreases pull.frames@.len() - k,
        ))]
        while k < pull.frames.len() {
            if self.nodes.same(pull.frames[k].0, id) {
                #[cfg(verus_keep_ghost)]
                proof! { assert(ids(pull.frames@)[k as int] == id); }
                return true;
            }
            k += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(!ids(pull.frames@).contains(id)) by {
                if ids(pull.frames@).contains(id) { let m = choose|m: int| 0 <= m < ids(pull.frames@).len() && ids(pull.frames@)[m] == id; }
            }
        }
        false
    }

    /// Advance the pull to the next computation to run: pop each frame
    /// whose node is clean, or only to check and done looking at its
    /// sources (it ends clean), push a frame for each memo or async source
    /// not clean and not on the stack yet, and hand out the first node a
    /// frame pops dirty, cleaned so a write it makes to its own inputs
    /// marks it again. `None` when the stack is empty.
    #[cfg_attr(verus_keep_ghost, verus_spec(next =>
        requires old(self).wf(), old(pull).wf(),
        ensures
            final(self).wf(), final(pull).wf(),
            same_edges(old(self).view(), final(self).view()),
            // States only fall to clean.
            forall|n: S::Id| #[trigger] old(self).view().contains_key(n)
                ==> final(self).view()[n].state == old(self).view()[n].state || final(self).view()[n].state == State::Clean,
            // What it hands out was dirty, and is clean now.
            next is Some ==> old(self).view().contains_key(next.unwrap())
                && old(self).view()[next.unwrap()].state == State::Dirty
                && final(self).view()[next.unwrap()].state == State::Clean,
            next is None ==> final(pull).frames@.len() == 0,
        no_unwind
    ))]
    pub(crate) fn step(&mut self, pull: &mut Pull<S::Id>) -> Option<S::Id> {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost v0 = self.view(); }
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                v0 == old(self).view(), self.wf(), pull.wf(), same_edges(v0, self.view()),
                forall|n: S::Id| #[trigger] v0.contains_key(n)
                    ==> self.view()[n].state == v0[n].state || self.view()[n].state == State::Clean,
            decreases pending(self.view(), pull.frames@).len(), work_left(pull.frames@),
        ))]
        loop {
            let depth = pull.frames.len();
            if depth == 0 {
                return None;
            }
            let (id, start, next, end) = pull.frames[depth - 1];
            let state = self.state(id);
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost f0 = pull.frames@; let ghost c0 = self.view(); }
            #[cfg(verus_keep_ghost)]
            proof! { frame_bounds(f0, pull.pool@.len()); }
            if level(state) == 1 && next < end {
                let source = pull.pool[next];
                M::replace(&mut pull.frames, depth - 1, (id, start, next + 1, end));
                #[cfg(verus_keep_ghost)]
                proof! { advanced(f0, pull.frames@, pull.pool@.len()); }
                let pulls = match self.kind(source) {
                    Some(Kind::Memo) | Some(Kind::Async) => level(self.state(source)) != 0,
                    _ => false,
                };
                if pulls && !self.on_stack(pull, source) {
                    #[cfg(verus_keep_ghost)]
                    proof_decl! { let ghost f1 = pull.frames@; }
                    self.push_frame(pull, source);
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        assert(pull.frames@.subrange(0, f1.len() as int) =~= f1);
                        pushed_pending(c0, f1, pull.frames@, source);
                    }
                }
                continue;
            }
            M::take_last(&mut pull.frames);
            M::cut(&mut pull.pool, start);
            #[cfg(verus_keep_ghost)]
            proof! { popped_wf(f0, pull.frames@, pull.pool@.len()); }
            self.set_state(id, State::Clean);
            #[cfg(verus_keep_ghost)]
            proof! { popped_pending(c0, self.view(), f0, pull.frames@, id); }
            if level(state) == 2 {
                #[cfg(verus_keep_ghost)]
                proof! { assert(same_edges(v0, self.view())) by { assert(same_edges(c0, self.view())); } }
                return Some(id);
            }
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<S: Store, M: VecMemory> Core<S, M> {
    /// Push `(child, false)` for each node `id` owns, last first, so the
    /// first pops first.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires self.view().contains_key(id),
        ensures final(work)@ == old(work)@ + kids(self.view()[id].owned),
        no_unwind
    ))]
    fn push_owned(&self, work: &mut Vec<(S::Id, bool)>, id: S::Id) {
        let Some(meta) = self.nodes.meta(id) else { return };
        let mut j = meta.owned.len();
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant j <= meta.owned@.len(), meta.owned@ == self.view()[id].owned,
                work@ == old(work)@ + kids_from(meta.owned@, j as int),
            decreases j,
        ))]
        while j > 0 {
            j -= 1;
            M::append(work, (meta.owned[j], false));
            #[cfg(verus_keep_ghost)]
            proof! { assert(old(work)@ + kids_from(meta.owned@, j as int) =~= (old(work)@ + kids_from(meta.owned@, j + 1)).push((meta.owned@[j as int], false))); }
        }
        #[cfg(verus_keep_ghost)]
        proof! { assert(kids_from(meta.owned@, 0) =~= kids(meta.owned@)); }
    }

    /// Every node `id` owns, transitively, each after the nodes it owns.
    #[cfg_attr(verus_keep_ghost, verus_spec(order =>
        requires self.wf(),
        ensures
            order@.no_duplicates(), !order@.contains(id),
            // What it lists is owned by `id` or by a node it lists ...
            forall|x: S::Id| #[trigger] order@.contains(x) ==> self.view().contains_key(x)
                && (self.view()[x].parent == Some(id) || (self.view()[x].parent is Some && order@.contains(self.view()[x].parent.unwrap()))),
            // ... and it lists all `id` owns, and all a listed node owns, before it.
            self.view().contains_key(id) ==> forall|c: S::Id| #[trigger] self.view()[id].owned.contains(c) ==> order@.contains(c),
            forall|b: int, c: S::Id| 0 <= b < order@.len() && #[trigger] self.view()[order@[b]].owned.contains(c)
                ==> exists|a: int| 0 <= a < b && order@[a] == c,
        no_unwind
    ))]
    pub(crate) fn owned_post_order(&self, id: S::Id) -> Vec<S::Id> {
        let mut order: Vec<S::Id> = M::empty();
        let mut work: Vec<(S::Id, bool)> = M::empty();
        if !self.nodes.contains(id) {
            return order;
        }
        self.push_owned(&mut work, id);
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost v = self.view();
            let ghost born = self.nodes.born();
            let ghost mut placed: Set<S::Id> = v[id].owned.to_set();
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(work@ =~= kids(v[id].owned));
            post_start(v, born, self.nodes.next_birth(), id);
        }
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                v == self.view(), born == self.nodes.born(), well_formed(v, born, self.nodes.next_birth()), v.contains_key(id),
                posting(v, born, id, placed, work@, order@),
            ensures posting(v, born, id, placed, work@, order@), work@.len() == 0,
            decreases 3 * (v.dom().len() - placed.len()) + work@.len() + unexpanded(work@).len(),
        ))]
        loop {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost w0 = work@; let ghost o0 = order@; }
            let Some((node, expanded)) = M::take_last(&mut work) else { break };
            #[cfg(verus_keep_ghost)]
            proof! { measure_facts(v, born, id, placed, w0, o0); }
            if expanded {
                M::append(&mut order, node);
                #[cfg(verus_keep_ghost)]
                proof! { post_emit(v, born, id, placed, w0, o0); }
                continue;
            }
            if !self.nodes.contains(node) {
                #[cfg(verus_keep_ghost)]
                proof! { assert(placed.contains(node)) by { assert(wnodes(w0)[w0.len() - 1] == node); } }
                continue;
            }
            M::append(&mut work, (node, true));
            self.push_owned(&mut work, node);
            #[cfg(verus_keep_ghost)]
            proof! {
                post_expand(v, born, self.nodes.next_birth(), id, placed, w0, o0, work@);
                placed = placed.union(v[node].owned.to_set());
                vstd::set_lib::lemma_len_subset(placed, v.dom());
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! { post_done(v, born, id, placed, work@, order@); }
        order
    }
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) open spec fn state_of<I>(v: Map<I, Record<I>>, id: I) -> State {
    if v.contains_key(id) { v[id].state } else { State::Clean }
}

/// `create` keeps the graph well formed: a fresh node with no edges, linked
/// into its owner's list when the owner lives.
proof fn create_wf<I>(v: Map<I, Record<I>>, born: Map<I, nat>, next: nat, id: I, r: Record<I>, w: Map<I, Record<I>>)
    requires
        well_formed(v, born, next), !born.contains_key(id),
        r.sources.len() == 0, r.observers.len() == 0, r.owned.len() == 0,
        r.parent is Some ==> born.contains_key(r.parent.unwrap()),
        w == (if r.parent is Some && v.contains_key(r.parent.unwrap()) {
            v.insert(id, r).insert(r.parent.unwrap(),
                Record { owned: v[r.parent.unwrap()].owned.push(id), ..v[r.parent.unwrap()] })
        } else { v.insert(id, r) }),
    ensures well_formed(w, born.insert(id, next), next + 1),
{
    let b = born.insert(id, next);
    assert(!v.contains_key(id));
    let adopted = r.parent is Some && v.contains_key(r.parent.unwrap());
    let p0 = r.parent.unwrap();
    assert(w.dom().finite()) by {
        if adopted { assert(w.dom() =~= v.dom().insert(id)); } else { assert(w.dom() =~= v.dom().insert(id)); }
    }
    // Every old node keeps its record except the owner, which gains `id`.
    assert forall|n: I| #[trigger] w.contains_key(n) implies b.contains_key(n) && b[n] < next + 1
        && w[n].sources.no_duplicates() && w[n].observers.no_duplicates() && w[n].owned.no_duplicates() by {
        if adopted && n == p0 {
            assert(!v[p0].owned.contains(id)) by {
                if v[p0].owned.contains(id) { assert(v.contains_key(id)); }
            }
            assert forall|a: int, c: int| 0 <= a < c < w[n].owned.len() implies w[n].owned[a] != w[n].owned[c] by {
                if c == w[n].owned.len() - 1 { assert(v[p0].owned.contains(w[n].owned[a])); }
            }
        } else if n != id { assert(w[n] == v[n]); }
    }
    assert forall|n: I, s: I| w.contains_key(n) && #[trigger] w[n].sources.contains(s)
        implies s != n && w.contains_key(s) && w[s].observers.contains(n) by {
        if n == id { assert(!r.sources.contains(s)); } else {
            assert(w[n].sources == v[n].sources);
            assert(v[n].sources.contains(s));
            assert(s != id);
            assert(w[s].observers == v[s].observers);
        }
    }
    assert forall|n: I, o: I| w.contains_key(n) && #[trigger] w[n].observers.contains(o)
        implies w.contains_key(o) && w[o].sources.contains(n) by {
        if n == id { assert(!r.observers.contains(o)); } else {
            assert(w[n].observers == v[n].observers);
            assert(v[n].observers.contains(o));
            assert(o != id);
            assert(w[o].sources == v[o].sources);
        }
    }
    assert forall|n: I, c: I| w.contains_key(n) && #[trigger] w[n].owned.contains(c)
        implies w.contains_key(c) && w[c].parent == Some(n) && b[c] > b[n] by {
        if n == id { assert(!r.owned.contains(c)); }
        else if adopted && n == p0 && c == id {
        } else {
            if adopted && n == p0 {
                assert(v[p0].owned.contains(c)) by {
                    let k = choose|k: int| 0 <= k < w[n].owned.len() && w[n].owned[k] == c;
                    assert(k < v[p0].owned.len());
                    assert(v[p0].owned[k] == c);
                }
            } else { assert(v[n].owned.contains(c)); }
            assert(c != id);
            assert(w[c].parent == v[c].parent);
        }
    }
    assert forall|c: I, p: I| #![trigger w[c].parent, w[p].owned] w.contains_key(c) && w[c].parent == Some(p) && w.contains_key(p)
        implies w[p].owned.contains(c) by {
        if c == id {
            assert(adopted);
            assert(w[p].owned[w[p].owned.len() - 1] == id);
        } else {
            assert(w[c].parent == v[c].parent);
            assert(p != id) by { if p == id { assert(v[c].parent == Some(id)); } }
            assert(v[p].owned.contains(c));
            if adopted && p == p0 {
                let k = choose|k: int| 0 <= k < v[p].owned.len() && v[p].owned[k] == c;
                assert(w[p].owned[k] == c);
            }
        }
    }
}

/// Changing a node's state or queued flag keeps the graph well formed.
proof fn record_wf<I>(v: Map<I, Record<I>>, born: Map<I, nat>, next: nat, id: I, r: Record<I>)
    requires
        well_formed(v, born, next), v.contains_key(id),
        r.sources == v[id].sources, r.observers == v[id].observers, r.owned == v[id].owned, r.parent == v[id].parent,
        r.kind == v[id].kind, r.aux == v[id].aux,
    ensures well_formed(v.insert(id, r), born, next), same_edges(v, v.insert(id, r)),
{
    let w = v.insert(id, r);
    assert(w.dom() =~= v.dom());
    assert forall|n: I| #[trigger] v.contains_key(n) implies w[n].sources == v[n].sources && w[n].observers == v[n].observers
        && w[n].owned == v[n].owned && w[n].parent == v[n].parent && w[n].kind == v[n].kind && w[n].aux == v[n].aux by {}
    assert forall|n: I| #[trigger] w.contains_key(n) implies born.contains_key(n) && born[n] < next
        && w[n].sources.no_duplicates() && w[n].observers.no_duplicates() && w[n].owned.no_duplicates() by {
        assert(v.contains_key(n));
    }
    assert forall|n: I, s: I| w.contains_key(n) && #[trigger] w[n].sources.contains(s)
        implies s != n && w.contains_key(s) && w[s].observers.contains(n) by {
        assert(w[n].sources == v[n].sources);
        assert(v[n].sources.contains(s));
        assert(w[s].observers == v[s].observers);
    }
    assert forall|n: I, o: I| w.contains_key(n) && #[trigger] w[n].observers.contains(o)
        implies w.contains_key(o) && w[o].sources.contains(n) by {
        assert(w[n].observers == v[n].observers);
        assert(v[n].observers.contains(o));
        assert(w[o].sources == v[o].sources);
    }
    assert forall|n: I, c: I| w.contains_key(n) && #[trigger] w[n].owned.contains(c)
        implies w.contains_key(c) && w[c].parent == Some(n) && born[c] > born[n] by {
        assert(w[n].owned == v[n].owned);
        assert(v[n].owned.contains(c));
        assert(w[c].parent == v[c].parent);
    }
    assert forall|c: I, p: I| #![trigger w[c].parent, w[p].owned] w.contains_key(c) && w[c].parent == Some(p) && w.contains_key(p)
        implies w[p].owned.contains(c) by {
        assert(w[c].parent == v[c].parent);
        assert(v[p].owned.contains(c));
        assert(w[p].owned == v[p].owned);
    }
}

/// Recording a new edge on both ends keeps the graph well formed.
proof fn link_wf<I>(v0: Map<I, Record<I>>, v1: Map<I, Record<I>>, v2: Map<I, Record<I>>, born: Map<I, nat>, next: nat,
    observer: I, source: I)
    requires
        well_formed(v0, born, next), observer != source,
        v0.contains_key(observer), v0.contains_key(source), !v0[observer].sources.contains(source),
        v1 == v0.insert(observer, Record { sources: v0[observer].sources.push(source), ..v0[observer] }),
        v2 == v1.insert(source, Record { observers: v1[source].observers.push(observer), ..v1[source] }),
    ensures well_formed(v2, born, next), v2[observer].sources.contains(source),
        v2.dom() == v0.dom(),
        forall|n: I| #[trigger] v0.contains_key(n) ==> v2[n].state == v0[n].state && v2[n].kind == v0[n].kind,
{
    assert(v2.dom() =~= v0.dom());
    assert(!v0[source].observers.contains(observer)) by {
        if v0[source].observers.contains(observer) { assert(v0[observer].sources.contains(source)); }
    }
    let src = v2[observer].sources;
    let obs = v2[source].observers;
    assert(src == v0[observer].sources.push(source));
    assert(obs == v0[source].observers.push(observer));
    assert(src[src.len() - 1] == source);
    assert(obs[obs.len() - 1] == observer);
    // Membership in the grown lists.
    assert forall|x: I| #[trigger] src.contains(x) == (v0[observer].sources.contains(x) || x == source) by {
        if src.contains(x) {
            let k = choose|k: int| 0 <= k < src.len() && src[k] == x;
            if k < src.len() - 1 { assert(v0[observer].sources[k] == x); }
        }
        if v0[observer].sources.contains(x) {
            let k = choose|k: int| 0 <= k < v0[observer].sources.len() && v0[observer].sources[k] == x;
            assert(src[k] == x);
        }
    }
    assert forall|x: I| #[trigger] obs.contains(x) == (v0[source].observers.contains(x) || x == observer) by {
        if obs.contains(x) {
            let k = choose|k: int| 0 <= k < obs.len() && obs[k] == x;
            if k < obs.len() - 1 { assert(v0[source].observers[k] == x); }
        }
        if v0[source].observers.contains(x) {
            let k = choose|k: int| 0 <= k < v0[source].observers.len() && v0[source].observers[k] == x;
            assert(obs[k] == x);
        }
    }
    assert forall|n: I| #[trigger] v2.contains_key(n) implies born.contains_key(n) && born[n] < next
        && v2[n].sources.no_duplicates() && v2[n].observers.no_duplicates() && v2[n].owned.no_duplicates() by {
        if n == observer {
            assert forall|a: int, c: int| 0 <= a < c < src.len() implies src[a] != src[c] by {
                if c == src.len() - 1 { assert(v0[observer].sources.contains(src[a])); }
            }
        }
        if n == source {
            assert forall|a: int, c: int| 0 <= a < c < obs.len() implies obs[a] != obs[c] by {
                if c == obs.len() - 1 { assert(v0[source].observers.contains(obs[a])); }
            }
        }
    }
    assert forall|n: I, s: I| v2.contains_key(n) && #[trigger] v2[n].sources.contains(s)
        implies s != n && v2.contains_key(s) && v2[s].observers.contains(n) by {
        if n == observer {
            if s != source { assert(v0[n].sources.contains(s)); }
        } else {
            assert(v2[n].sources == v0[n].sources);
            assert(v0[s].observers.contains(n));
            if s == source { assert(obs.contains(n)); }
            else { assert(v2[s].observers == v0[s].observers); }
        }
    }
    assert forall|n: I, o: I| v2.contains_key(n) && #[trigger] v2[n].observers.contains(o)
        implies v2.contains_key(o) && v2[o].sources.contains(n) by {
        if n == source {
            if o != observer { assert(v0[n].observers.contains(o)); assert(v0[o].sources.contains(n)); if o == observer {} }
            if o == observer { assert(src.contains(n)); }
            else if o == observer {} else {
                assert(v2[o].sources == v0[o].sources || o == observer);
            }
        } else {
            assert(v2[n].observers == v0[n].observers);
            assert(v0[o].sources.contains(n));
            if o == observer { assert(src.contains(n)); } else { assert(v2[o].sources == v0[o].sources); }
        }
    }
    assert forall|n: I, c: I| v2.contains_key(n) && #[trigger] v2[n].owned.contains(c)
        implies v2.contains_key(c) && v2[c].parent == Some(n) && born[c] > born[n] by {
        assert(v2[n].owned == v0[n].owned);
        assert(v2[c].parent == v0[c].parent || !v0.contains_key(c));
    }
    assert forall|c: I, p: I| #![trigger v2[c].parent, v2[p].owned] v2.contains_key(c) && v2[c].parent == Some(p) && v2.contains_key(p)
        implies v2[p].owned.contains(c) by {
        assert(v2[c].parent == v0[c].parent);
        assert(v2[p].owned == v0[p].owned);
    }
}

/// `s` without `x`.
pub(crate) open spec fn without<I>(s: Seq<I>, x: I) -> Seq<I> {
    s.filter(|z: I| z != x)
}

/// Dropping `x` from a sequence keeps exactly the other elements, once each.
pub(crate) proof fn drop_facts<I>(s: Seq<I>, x: I)
    ensures
        forall|y: I| #[trigger] without(s, x).contains(y) == (s.contains(y) && y != x),
        s.no_duplicates() ==> without(s, x).no_duplicates(),
    decreases s.len(),
{
    let f = without(s, x);
    if s.len() == 0 {
        reveal_with_fuel(Seq::filter, 1);
        assert(f =~= Seq::<I>::empty());
    } else {
        let init = s.drop_last();
        let g = without(init, x);
        drop_facts(init, x);
        let last = s.last();
        assert(f == if last != x { g.push(last) } else { g }) by { reveal_with_fuel(Seq::filter, 1); }
        assert forall|y: I| #[trigger] f.contains(y) == (s.contains(y) && y != x) by {
            if f.contains(y) {
                let k = choose|k: int| 0 <= k < f.len() && f[k] == y;
                if last != x && k == f.len() - 1 { assert(s[s.len() - 1] == y); }
                else {
                    assert(g[k] == y);
                    assert(g.contains(y));
                    let m = choose|m: int| 0 <= m < init.len() && init[m] == y;
                    assert(s[m] == y);
                }
            }
            if s.contains(y) && y != x {
                let m = choose|m: int| 0 <= m < s.len() && s[m] == y;
                if m == s.len() - 1 { assert(f[f.len() - 1] == y); }
                else {
                    assert(init[m] == y);
                    assert(g.contains(y));
                    let k = choose|k: int| 0 <= k < g.len() && g[k] == y;
                    assert(f[k] == y);
                }
            }
        }
        if s.no_duplicates() {
            assert(init.no_duplicates()) by {
                assert forall|a: int, b: int| 0 <= a < b < init.len() implies init[a] != init[b] by { assert(s[a] == init[a] && s[b] == init[b]); }
            }
            if last != x {
                assert(!init.contains(last)) by {
                    if init.contains(last) { let m = choose|m: int| 0 <= m < init.len() && init[m] == last; assert(s[m] == s[s.len() - 1]); }
                }
                assert(!g.contains(last));
                assert forall|a: int, b: int| 0 <= a < b < f.len() implies f[a] != f[b] by {
                    if b == f.len() - 1 { assert(g[a] == f[a]); assert(g.contains(f[a])); }
                    else { assert(g[a] == f[a] && g[b] == f[b]); }
                }
            }
        }
    }
}

/// While `id` is being unlinked: its sources are gone, and each node in
/// `pending` may still list it as an observer.
pub(crate) open spec fn unlinking<I>(v: Map<I, Record<I>>, born: Map<I, nat>, next: nat, id: I, pending: Seq<I>) -> bool {
    &&& v.dom().finite()
    &&& forall|n: I| #[trigger] v.contains_key(n) ==> born.contains_key(n) && born[n] < next
        && v[n].sources.no_duplicates() && v[n].observers.no_duplicates() && v[n].owned.no_duplicates()
        && (v[n].parent is Some ==> born.contains_key(v[n].parent.unwrap()))
    &&& forall|n: I, s: I| v.contains_key(n) && #[trigger] v[n].sources.contains(s)
        ==> s != n && v.contains_key(s) && v[s].observers.contains(n)
    &&& forall|n: I, o: I| v.contains_key(n) && #[trigger] v[n].observers.contains(o)
        ==> v.contains_key(o) && (v[o].sources.contains(n) || (o == id && pending.contains(n)))
    &&& forall|n: I, c: I| v.contains_key(n) && #[trigger] v[n].owned.contains(c)
        ==> v.contains_key(c) && v[c].parent == Some(n) && born[c] > born[n]
    &&& forall|c: I, p: I| #![trigger v[c].parent, v[p].owned] v.contains_key(c) && v[c].parent == Some(p) && v.contains_key(p)
        ==> v[p].owned.contains(c)
}

proof fn take_wf<I>(v0: Map<I, Record<I>>, v1: Map<I, Record<I>>, born: Map<I, nat>, next: nat, id: I)
    requires well_formed(v0, born, next), v0.contains_key(id),
        v1 == v0.insert(id, Record { sources: Seq::empty(), ..v0[id] }),
    ensures unlinking(v1, born, next, id, v0[id].sources),
{
    assert(v1.dom() =~= v0.dom());
    assert forall|n: I| #[trigger] v1.contains_key(n) implies born.contains_key(n) && born[n] < next
        && v1[n].sources.no_duplicates() && v1[n].observers.no_duplicates() && v1[n].owned.no_duplicates()
        && (v1[n].parent is Some ==> born.contains_key(v1[n].parent.unwrap())) by {
        assert(v0.contains_key(n));
        if n == id { assert(v1[n].sources =~= Seq::<I>::empty()); }
    }
    assert forall|n: I, s: I| v1.contains_key(n) && #[trigger] v1[n].sources.contains(s)
        implies s != n && v1.contains_key(s) && v1[s].observers.contains(n) by {
        if n == id { assert(!Seq::<I>::empty().contains(s)); } else { assert(v0[n].sources.contains(s)); }
    }
    assert forall|n: I, o: I| v1.contains_key(n) && #[trigger] v1[n].observers.contains(o)
        implies v1.contains_key(o) && (v1[o].sources.contains(n) || (o == id && v0[id].sources.contains(n))) by {
        assert(v0[n].observers.contains(o));
    }
    assert forall|n: I, c: I| v1.contains_key(n) && #[trigger] v1[n].owned.contains(c)
        implies v1.contains_key(c) && v1[c].parent == Some(n) && born[c] > born[n] by { assert(v0[n].owned.contains(c)); }
    assert forall|c: I, p: I| #![trigger v1[c].parent, v1[p].owned] v1.contains_key(c) && v1[c].parent == Some(p) && v1.contains_key(p)
        implies v1[p].owned.contains(c) by { assert(v0[c].parent == Some(p)); }
}

proof fn unlink_step<I>(v1: Map<I, Record<I>>, v2: Map<I, Record<I>>, born: Map<I, nat>, next: nat, id: I, pending: Seq<I>)
    requires
        unlinking(v1, born, next, id, pending), pending.len() > 0, v1.contains_key(pending[0]),
        v1.contains_key(id), v1[id].sources.len() == 0,
        v2 == v1.insert(pending[0], Record { observers: without(v1[pending[0]].observers, id), ..v1[pending[0]] }),
    ensures unlinking(v2, born, next, id, pending.drop_first()),
        v2.dom() == v1.dom(),
        forall|n: I| #[trigger] v1.contains_key(n) ==> v2[n].state == v1[n].state && v2[n].kind == v1[n].kind
            && v2[n].owned == v1[n].owned && v2[n].parent == v1[n].parent && v2[n].aux == v1[n].aux && v2[n].sources == v1[n].sources,
{
    let s0 = pending[0];
    drop_facts(v1[s0].observers, id);
    assert(v2.dom() =~= v1.dom());
    let rest = pending.drop_first();
    assert forall|x: I| #[trigger] pending.contains(x) == (x == s0 || rest.contains(x)) by {
        if pending.contains(x) { let k = choose|k: int| 0 <= k < pending.len() && pending[k] == x; if k > 0 { assert(rest[k - 1] == x); } }
        if rest.contains(x) { let k = choose|k: int| 0 <= k < rest.len() && rest[k] == x; assert(pending[k + 1] == x); }
        if x == s0 { assert(pending[0] == x); }
    }
    assert forall|n: I| #[trigger] v2.contains_key(n) implies born.contains_key(n) && born[n] < next
        && v2[n].sources.no_duplicates() && v2[n].observers.no_duplicates() && v2[n].owned.no_duplicates()
        && (v2[n].parent is Some ==> born.contains_key(v2[n].parent.unwrap())) by { assert(v1.contains_key(n)); }
    assert forall|n: I, s: I| v2.contains_key(n) && #[trigger] v2[n].sources.contains(s)
        implies s != n && v2.contains_key(s) && v2[s].observers.contains(n) by {
        assert(v1[n].sources.contains(s));
        assert(n != id) by { if n == id { assert(!v1[id].sources.contains(s)); } }
    }
    assert forall|n: I, o: I| v2.contains_key(n) && #[trigger] v2[n].observers.contains(o)
        implies v2.contains_key(o) && (v2[o].sources.contains(n) || (o == id && rest.contains(n))) by {
        assert(v1[n].observers.contains(o));
        if n == s0 { assert(o != id); }
    }
    assert forall|n: I, c: I| v2.contains_key(n) && #[trigger] v2[n].owned.contains(c)
        implies v2.contains_key(c) && v2[c].parent == Some(n) && born[c] > born[n] by { assert(v1[n].owned.contains(c)); }
    assert forall|c: I, p: I| #![trigger v2[c].parent, v2[p].owned] v2.contains_key(c) && v2[c].parent == Some(p) && v2.contains_key(p)
        implies v2[p].owned.contains(c) by { assert(v1[c].parent == Some(p)); assert(v1[p].owned.contains(c)); }
}

proof fn unlink_skip<I>(v: Map<I, Record<I>>, born: Map<I, nat>, next: nat, id: I, pending: Seq<I>)
    requires unlinking(v, born, next, id, pending), pending.len() > 0, !v.contains_key(pending[0]),
    ensures unlinking(v, born, next, id, pending.drop_first()),
{
    let rest = pending.drop_first();
    assert forall|n: I, o: I| v.contains_key(n) && #[trigger] v[n].observers.contains(o)
        implies v.contains_key(o) && (v[o].sources.contains(n) || (o == id && rest.contains(n))) by {
        if o == id && pending.contains(n) && !v[o].sources.contains(n) {
            let k = choose|k: int| 0 <= k < pending.len() && pending[k] == n;
            assert(k != 0);
            assert(rest[k - 1] == n);
        }
    }
}

proof fn unlinked_wf<I>(v: Map<I, Record<I>>, born: Map<I, nat>, next: nat, id: I)
    requires unlinking(v, born, next, id, Seq::empty()),
    ensures well_formed(v, born, next),
{
}

/// While `id` is being removed: it is gone, each node in `pending` may still
/// list it as a source, and `owner` may still list it as owned.
pub(crate) open spec fn removing<I>(v: Map<I, Record<I>>, born: Map<I, nat>, next: nat, id: I, pending: Seq<I>, owner: Option<I>) -> bool {
    &&& v.dom().finite() && !v.contains_key(id) && born.contains_key(id)
    &&& forall|n: I| #[trigger] v.contains_key(n) ==> born.contains_key(n) && born[n] < next
        && v[n].sources.no_duplicates() && v[n].observers.no_duplicates() && v[n].owned.no_duplicates()
        && (v[n].parent is Some ==> born.contains_key(v[n].parent.unwrap()))
    &&& forall|n: I, s: I| v.contains_key(n) && #[trigger] v[n].sources.contains(s)
        ==> (s == id && pending.contains(n)) || (s != n && v.contains_key(s) && v[s].observers.contains(n))
    &&& forall|n: I, o: I| v.contains_key(n) && #[trigger] v[n].observers.contains(o)
        ==> v.contains_key(o) && v[o].sources.contains(n)
    &&& forall|n: I, c: I| v.contains_key(n) && #[trigger] v[n].owned.contains(c)
        ==> (c == id && owner == Some(n)) || (v.contains_key(c) && v[c].parent == Some(n) && born[c] > born[n])
    &&& forall|c: I, p: I| #![trigger v[c].parent, v[p].owned] v.contains_key(c) && v[c].parent == Some(p) && v.contains_key(p)
        ==> v[p].owned.contains(c)
}

proof fn removed_wf<I>(v0: Map<I, Record<I>>, v1: Map<I, Record<I>>, born: Map<I, nat>, next: nat, id: I)
    requires well_formed(v0, born, next), v0.contains_key(id), v0[id].sources.len() == 0, v1 == v0.remove(id),
    ensures removing(v1, born, next, id, v0[id].observers, v0[id].parent),
{
    assert(v1.dom() =~= v0.dom().remove(id));
    assert forall|n: I, s: I| v1.contains_key(n) && #[trigger] v1[n].sources.contains(s)
        implies (s == id && v0[id].observers.contains(n)) || (s != n && v1.contains_key(s) && v1[s].observers.contains(n)) by {
        assert(v0[n].sources.contains(s));
    }
    assert forall|n: I, o: I| v1.contains_key(n) && #[trigger] v1[n].observers.contains(o)
        implies v1.contains_key(o) && v1[o].sources.contains(n) by {
        assert(v0[n].observers.contains(o));
        assert(o != id) by { if o == id { assert(v0[id].sources.contains(n)); } }
    }
    assert forall|n: I, c: I| v1.contains_key(n) && #[trigger] v1[n].owned.contains(c)
        implies (c == id && v0[id].parent == Some(n)) || (v1.contains_key(c) && v1[c].parent == Some(n) && born[c] > born[n]) by {
        assert(v0[n].owned.contains(c));
    }
    assert forall|c: I, p: I| #![trigger v1[c].parent, v1[p].owned] v1.contains_key(c) && v1[c].parent == Some(p) && v1.contains_key(p)
        implies v1[p].owned.contains(c) by { assert(v0[c].parent == Some(p)); }
}

proof fn drop_source_step<I>(v1: Map<I, Record<I>>, v2: Map<I, Record<I>>, born: Map<I, nat>, next: nat, id: I,
    pending: Seq<I>, owner: Option<I>)
    requires
        removing(v1, born, next, id, pending, owner), pending.len() > 0, v1.contains_key(pending[0]),
        v2 == v1.insert(pending[0], Record { sources: without(v1[pending[0]].sources, id), ..v1[pending[0]] }),
    ensures removing(v2, born, next, id, pending.drop_first(), owner), v2.dom() == v1.dom(),
        forall|n: I| #[trigger] v1.contains_key(n) ==> v2[n].state == v1[n].state && v2[n].kind == v1[n].kind,
{
    let o0 = pending[0];
    drop_facts(v1[o0].sources, id);
    assert(v2.dom() =~= v1.dom());
    let rest = pending.drop_first();
    assert forall|x: I| #[trigger] pending.contains(x) == (x == o0 || rest.contains(x)) by {
        if pending.contains(x) { let k = choose|k: int| 0 <= k < pending.len() && pending[k] == x; if k > 0 { assert(rest[k - 1] == x); } }
        if rest.contains(x) { let k = choose|k: int| 0 <= k < rest.len() && rest[k] == x; assert(pending[k + 1] == x); }
        if x == o0 { assert(pending[0] == x); }
    }
    assert forall|n: I| #[trigger] v2.contains_key(n) implies born.contains_key(n) && born[n] < next
        && v2[n].sources.no_duplicates() && v2[n].observers.no_duplicates() && v2[n].owned.no_duplicates()
        && (v2[n].parent is Some ==> born.contains_key(v2[n].parent.unwrap())) by { assert(v1.contains_key(n)); }
    assert forall|n: I, s: I| v2.contains_key(n) && #[trigger] v2[n].sources.contains(s)
        implies (s == id && rest.contains(n)) || (s != n && v2.contains_key(s) && v2[s].observers.contains(n)) by {
        assert(v1[n].sources.contains(s));
        if n == o0 { assert(s != id); }
    }
    assert forall|n: I, o: I| v2.contains_key(n) && #[trigger] v2[n].observers.contains(o)
        implies v2.contains_key(o) && v2[o].sources.contains(n) by {
        assert(v1[n].observers.contains(o));
        assert(v1[o].sources.contains(n));
        if o == o0 { assert(n != id); }
    }
    assert forall|n: I, c: I| v2.contains_key(n) && #[trigger] v2[n].owned.contains(c)
        implies (c == id && owner == Some(n)) || (v2.contains_key(c) && v2[c].parent == Some(n) && born[c] > born[n]) by {
        assert(v1[n].owned.contains(c));
    }
    assert forall|c: I, p: I| #![trigger v2[c].parent, v2[p].owned] v2.contains_key(c) && v2[c].parent == Some(p) && v2.contains_key(p)
        implies v2[p].owned.contains(c) by { assert(v1[c].parent == Some(p)); assert(v1[p].owned.contains(c)); }
}

proof fn drop_source_skip<I>(v: Map<I, Record<I>>, born: Map<I, nat>, next: nat, id: I, pending: Seq<I>, owner: Option<I>)
    requires removing(v, born, next, id, pending, owner), pending.len() > 0, !v.contains_key(pending[0]),
    ensures removing(v, born, next, id, pending.drop_first(), owner),
{
    let rest = pending.drop_first();
    assert forall|n: I, s: I| v.contains_key(n) && #[trigger] v[n].sources.contains(s)
        implies (s == id && rest.contains(n)) || (s != n && v.contains_key(s) && v[s].observers.contains(n)) by {
        if s == id && pending.contains(n) {
            let k = choose|k: int| 0 <= k < pending.len() && pending[k] == n;
            assert(k != 0);
            assert(rest[k - 1] == n);
        }
    }
}

proof fn drop_owned_step<I>(v1: Map<I, Record<I>>, v2: Map<I, Record<I>>, born: Map<I, nat>, next: nat, id: I, owner: I)
    requires
        removing(v1, born, next, id, Seq::empty(), Some(owner)), v1.contains_key(owner),
        v2 == v1.insert(owner, Record { owned: without(v1[owner].owned, id), ..v1[owner] }),
    ensures removing(v2, born, next, id, Seq::empty(), None), v2.dom() == v1.dom(),
        forall|n: I| #[trigger] v1.contains_key(n) ==> v2[n].state == v1[n].state && v2[n].kind == v1[n].kind,
{
    drop_facts(v1[owner].owned, id);
    assert(v2.dom() =~= v1.dom());
    assert forall|n: I| #[trigger] v2.contains_key(n) implies born.contains_key(n) && born[n] < next
        && v2[n].sources.no_duplicates() && v2[n].observers.no_duplicates() && v2[n].owned.no_duplicates()
        && (v2[n].parent is Some ==> born.contains_key(v2[n].parent.unwrap())) by { assert(v1.contains_key(n)); }
    assert forall|n: I, s: I| v2.contains_key(n) && #[trigger] v2[n].sources.contains(s)
        implies (s == id && Seq::<I>::empty().contains(n)) || (s != n && v2.contains_key(s) && v2[s].observers.contains(n)) by {
        assert(v1[n].sources.contains(s));
    }
    assert forall|n: I, o: I| v2.contains_key(n) && #[trigger] v2[n].observers.contains(o)
        implies v2.contains_key(o) && v2[o].sources.contains(n) by { assert(v1[n].observers.contains(o)); }
    assert forall|n: I, c: I| v2.contains_key(n) && #[trigger] v2[n].owned.contains(c)
        implies (c == id && None::<I> == Some(n)) || (v2.contains_key(c) && v2[c].parent == Some(n) && born[c] > born[n]) by {
        assert(v1[n].owned.contains(c));
        if n == owner { assert(c != id); }
    }
    assert forall|c: I, p: I| #![trigger v2[c].parent, v2[p].owned] v2.contains_key(c) && v2[c].parent == Some(p) && v2.contains_key(p)
        implies v2[p].owned.contains(c) by {
        assert(v1[c].parent == Some(p)); assert(v1[p].owned.contains(c));
        if p == owner { assert(c != id); }
    }
}

proof fn removed_done<I>(v: Map<I, Record<I>>, born: Map<I, nat>, next: nat, id: I, owner: Option<I>)
    requires removing(v, born, next, id, Seq::empty(), owner), owner is Some ==> !v.contains_key(owner.unwrap()),
    ensures well_formed(v, born, next),
{
    assert forall|n: I, s: I| v.contains_key(n) && #[trigger] v[n].sources.contains(s)
        implies s != n && v.contains_key(s) && v[s].observers.contains(n) by {}
    assert forall|n: I, c: I| v.contains_key(n) && #[trigger] v[n].owned.contains(c)
        implies v.contains_key(c) && v[c].parent == Some(n) && born[c] > born[n] by {}
}

/// In a well-formed graph no live node has an edge to a node that is gone.
proof fn edges_live<I>(v: Map<I, Record<I>>, born: Map<I, nat>, next: nat, id: I)
    requires well_formed(v, born, next), !v.contains_key(id),
    ensures forall|n: I| #[trigger] v.contains_key(n)
        ==> !v[n].sources.contains(id) && !v[n].observers.contains(id) && !v[n].owned.contains(id),
{
}

/// Kinds the scheduler runs: they wait in a queue when raised.
pub(crate) open spec fn computes(kind: Kind) -> bool {
    kind is Effect || kind is Render || kind is Async
}

/// Two graphs with the same nodes and edges (states and queued flags may differ).
pub(crate) open spec fn same_edges<I>(v: Map<I, Record<I>>, w: Map<I, Record<I>>) -> bool {
    &&& w.dom() == v.dom()
    &&& forall|n: I| #[trigger] v.contains_key(n) ==> w[n].sources == v[n].sources && w[n].observers == v[n].observers
        && w[n].owned == v[n].owned && w[n].parent == v[n].parent && w[n].kind == v[n].kind && w[n].aux == v[n].aux
}

pub(crate) open spec fn clean_set<I>(v: Map<I, Record<I>>) -> Set<I> { v.dom().filter(|n: I| v[n].state == State::Clean) }
pub(crate) open spec fn check_set<I>(v: Map<I, Record<I>>) -> Set<I> { v.dom().filter(|n: I| v[n].state == State::Check) }

/// What marking can still raise: two steps for each clean node, one for each
/// node to check.
pub(crate) open spec fn potential<I>(v: Map<I, Record<I>>) -> nat {
    2 * clean_set(v).len() + check_set(v).len()
}

/// Raising one node's state lowers the potential.
proof fn raise_potential<I>(v: Map<I, Record<I>>, n: I, r: Record<I>)
    requires v.dom().finite(), v.contains_key(n), level(r.state) > level(v[n].state),
    ensures potential(v.insert(n, r)) < potential(v),
{
    let w = v.insert(n, r);
    assert(w.dom() =~= v.dom());
    let (c, k) = (clean_set(v), check_set(v));
    let (c2, k2) = (clean_set(w), check_set(w));
    broadcast use vstd::set::group_set_lemmas, vstd::set_lib::group_set_properties;
    assert(c.subset_of(v.dom()) && k.subset_of(v.dom()));
    vstd::set_lib::lemma_len_subset(c, v.dom());
    vstd::set_lib::lemma_len_subset(k, v.dom());
    if v[n].state == State::Clean {
        assert(c2 =~= c.remove(n));
        assert(c.contains(n));
        if r.state == State::Check { assert(k2 =~= k.insert(n)); assert(!k.contains(n)); }
        else { assert(k2 =~= k); }
    } else {
        assert(v[n].state == State::Check && r.state == State::Dirty);
        assert(c2 =~= c);
        assert(k2 =~= k.remove(n));
        assert(k.contains(n));
    }
}

/// The potential depends only on the states.
proof fn same_states_potential<I>(v: Map<I, Record<I>>, w: Map<I, Record<I>>)
    requires w.dom() == v.dom(), forall|n: I| #[trigger] v.contains_key(n) ==> w[n].state == v[n].state,
    ensures potential(w) == potential(v),
{
    assert(clean_set(w) =~= clean_set(v));
    assert(check_set(w) =~= check_set(v));
}

/// Popping the last item leaves the others.
proof fn popped<T>(before: Seq<T>, after: Seq<T>, item: T)
    requires before.len() > 0, item == before.last(), after == before.drop_last(),
    ensures forall|x: T| #[trigger] before.contains(x) ==> x == item || after.contains(x),
{
    assert forall|x: T| #[trigger] before.contains(x) implies x == item || after.contains(x) by {
        let k = choose|k: int| 0 <= k < before.len() && before[k] == x;
        if k < before.len() - 1 { assert(after[k] == x); }
    }
}

/// Appending keeps every item.
proof fn kept_items<T>(before: Seq<T>, after: Seq<T>)
    requires after.len() >= before.len(), after.subrange(0, before.len() as int) == before,
    ensures forall|x: T| #[trigger] before.contains(x) ==> after.contains(x),
{
    assert forall|x: T| #[trigger] before.contains(x) implies after.contains(x) by {
        let k = choose|k: int| 0 <= k < before.len() && before[k] == x;
        assert(after.subrange(0, before.len() as int)[k] == before[k]);
    }
}

/// Marking's facts: what it has raised so far, and what it still owes, held
/// by pending items.
pub(crate) open spec fn marking<I>(v0: Map<I, Record<I>>, cur: Map<I, Record<I>>, ids: Seq<I>, state: State,
    work: Seq<(I, State)>) -> bool
{
    &&& same_edges(v0, cur)
    &&& forall|n: I, o: I| v0.contains_key(n) && #[trigger] v0[n].observers.contains(o) ==> v0.contains_key(o)
    &&& forall|n: I| #[trigger] v0.contains_key(n) ==> level(cur[n].state) >= level(v0[n].state)
    &&& forall|j: int| 0 <= j < ids.len() && #[trigger] v0.contains_key(ids[j])
        ==> level(cur[ids[j]].state) >= level(state) || work.contains((ids[j], state))
    &&& forall|n: I, o: I| v0.contains_key(n) && v0[n].state == State::Clean
        && cur[n].state != State::Clean && #[trigger] cur[n].observers.contains(o)
        ==> level(cur[o].state) >= 1 || work.contains((o, State::Check))
    &&& forall|n: I| #[trigger] v0.contains_key(n) && computes(v0[n].kind)
        && level(cur[n].state) > level(v0[n].state) ==> cur[n].queued
}

/// An item that needs nothing leaves the work.
proof fn mark_skip<I>(v0: Map<I, Record<I>>, cur: Map<I, Record<I>>, ids: Seq<I>, state: State, w0: Seq<(I, State)>)
    requires
        marking(v0, cur, ids, state, w0), w0.len() > 0,
        !cur.contains_key(w0.last().0) || level(cur[w0.last().0].state) >= level(w0.last().1),
    ensures marking(v0, cur, ids, state, w0.drop_last()),
{
    let w = w0.drop_last();
    popped(w0, w, w0.last());
    let (id, raise) = w0.last();
    assert forall|j: int| 0 <= j < ids.len() && #[trigger] v0.contains_key(ids[j])
        implies level(cur[ids[j]].state) >= level(state) || w.contains((ids[j], state)) by {
        if !(level(cur[ids[j]].state) >= level(state)) && w0.contains((ids[j], state)) && (ids[j], state) == (id, raise) {
            assert(cur.contains_key(id));
        }
    }
    assert forall|n: I, o: I| v0.contains_key(n) && v0[n].state == State::Clean
        && cur[n].state != State::Clean && #[trigger] cur[n].observers.contains(o)
        implies level(cur[o].state) >= 1 || w.contains((o, State::Check)) by {
        if !(level(cur[o].state) >= 1) && (o, State::Check) == (id, raise) {
            assert(v0[n].observers.contains(o));
            assert(v0.contains_key(o));
            assert(cur.contains_key(o));
        }
    }
}

/// Raising the popped node, with its observers pushed when it was clean,
/// keeps marking's facts.
proof fn mark_raise<I>(v0: Map<I, Record<I>>, c0: Map<I, Record<I>>, c2: Map<I, Record<I>>, c3: Map<I, Record<I>>,
    ids: Seq<I>, state: State, w0: Seq<(I, State)>, w2: Seq<(I, State)>, id: I, raise: State)
    requires
        marking(v0, c0, ids, state, w0), w0.len() > 0, w0.last() == (id, raise),
        c0.contains_key(id), level(c0[id].state) < level(raise),
        c2 == c0.insert(id, Record { state: raise, queued: c0[id].queued, ..c0[id] }),
        // The enqueue: same edges and states, and the popped node queued if it computes.
        same_edges(c2, c3),
        forall|n: I| #[trigger] c2.contains_key(n) ==> c3[n].state == c2[n].state,
        forall|n: I| n != id && #[trigger] c2.contains_key(n) ==> c3[n].queued == c2[n].queued,
        computes(c0[id].kind) ==> c3[id].queued,
        !computes(c0[id].kind) ==> c3[id].queued == c2[id].queued,
        // The work: the rest of `w0`, then the observers if the node was clean.
        w2.len() >= w0.len() - 1, w2.subrange(0, w0.len() - 1) == w0.drop_last(),
        c0[id].state == State::Clean ==> forall|o: I| #[trigger] c0[id].observers.contains(o) ==> w2.contains((o, State::Check)),
    ensures marking(v0, c3, ids, state, w2),
{
    let w = w0.drop_last();
    popped(w0, w, (id, raise));
    kept_items(w, w2);
    assert(same_edges(v0, c3)) by {
        assert(c3.dom() == v0.dom());
        assert forall|n: I| #[trigger] v0.contains_key(n) implies c3[n].sources == v0[n].sources && c3[n].observers == v0[n].observers
            && c3[n].owned == v0[n].owned && c3[n].parent == v0[n].parent && c3[n].kind == v0[n].kind && c3[n].aux == v0[n].aux by {
            assert(c2.contains_key(n));
        }
    }
    assert forall|n: I| #[trigger] v0.contains_key(n) implies level(c3[n].state) >= level(v0[n].state) by {
        assert(c2.contains_key(n));
    }
    assert forall|j: int| 0 <= j < ids.len() && #[trigger] v0.contains_key(ids[j])
        implies level(c3[ids[j]].state) >= level(state) || w2.contains((ids[j], state)) by {
        assert(c2.contains_key(ids[j]));
        if ids[j] == id {
            if !(level(c3[id].state) >= level(state)) && w0.contains((ids[j], state)) && !w.contains((ids[j], state)) {
                assert((ids[j], state) == (id, raise));
            }
        } else if w0.contains((ids[j], state)) && !(level(c0[ids[j]].state) >= level(state)) {
            assert((ids[j], state) != (id, raise));
        }
    }
    assert forall|n: I, o: I| v0.contains_key(n) && v0[n].state == State::Clean
        && c3[n].state != State::Clean && #[trigger] c3[n].observers.contains(o)
        implies level(c3[o].state) >= 1 || w2.contains((o, State::Check)) by {
        assert(c2.contains_key(n));
        assert(c0[n].observers.contains(o));
        assert(v0[n].observers.contains(o));
        assert(v0.contains_key(o));
        assert(c0.contains_key(o));
        assert(c2.contains_key(o));
        if n == id && c0[id].state == State::Clean {
            assert(w2.contains((o, State::Check)));
        } else if o == id {
            assert(level(c3[o].state) >= 1);
        } else {
            assert(c0[n].state != State::Clean);
            if !(level(c0[o].state) >= 1) {
                assert(w0.contains((o, State::Check)));
                assert((o, State::Check) != (id, raise));
            }
        }
    }
    assert forall|n: I| #[trigger] v0.contains_key(n) && computes(v0[n].kind)
        && level(c3[n].state) > level(v0[n].state) implies c3[n].queued by {
        assert(c2.contains_key(n));
        if n != id { assert(c0[n].queued == c3[n].queued); }
    }
}

/// With no work left, marking has done all it owes.
proof fn mark_done<I>(v0: Map<I, Record<I>>, cur: Map<I, Record<I>>, ids: Seq<I>, state: State, work: Seq<(I, State)>)
    requires marking(v0, cur, ids, state, work), work.len() == 0,
    ensures
        forall|j: int| 0 <= j < ids.len() && #[trigger] v0.contains_key(ids[j]) ==> level(cur[ids[j]].state) >= level(state),
        forall|n: I, o: I| v0.contains_key(n) && v0[n].state == State::Clean
            && cur[n].state != State::Clean && #[trigger] cur[n].observers.contains(o)
            ==> level(cur[o].state) >= 1,
{
}

pub(crate) open spec fn ids<I>(frames: Seq<(I, usize, usize, usize)>) -> Seq<I> {
    frames.map_values(|f: (I, usize, usize, usize)| f.0)
}

/// The frames' ranges tile `0..len` in order, each `start <= next <= end`.
pub(crate) open spec fn tiles<I>(frames: Seq<(I, usize, usize, usize)>, len: nat) -> bool {
    &&& forall|i: int| 0 <= i < frames.len() ==> #[trigger] frames[i].1 <= frames[i].2 && frames[i].2 <= frames[i].3
    &&& forall|i: int| 0 < i < frames.len() ==> #[trigger] frames[i].1 == frames[i - 1].3
    &&& frames.len() == 0 ==> len == 0
    &&& frames.len() > 0 ==> frames[0].1 == 0 && frames.last().3 == len
}

impl<I> Pull<I> {
    pub(crate) open spec fn wf(&self) -> bool {
        tiles(self.frames@, self.pool@.len()) && ids(self.frames@).no_duplicates()
    }
}

/// Nodes not clean and not on the stack: what the pull may still push.
pub(crate) open spec fn pending<I>(v: Map<I, Record<I>>, frames: Seq<(I, usize, usize, usize)>) -> Set<I> {
    v.dom().filter(|n: I| v[n].state != State::Clean && !ids(frames).contains(n))
}

/// Frames to pop plus sources to look at.
pub(crate) open spec fn work_left<I>(frames: Seq<(I, usize, usize, usize)>) -> nat
    decreases frames.len(),
{
    if frames.len() == 0 { 0 } else {
        work_left(frames.drop_last()) + 1 + (if frames.last().3 >= frames.last().2 { (frames.last().3 - frames.last().2) as nat } else { 0 })
    }
}

proof fn frame_bounds<I>(frames: Seq<(I, usize, usize, usize)>, len: nat)
    requires tiles(frames, len),
    ensures forall|i: int| 0 <= i < frames.len() ==> #[trigger] frames[i].3 <= len,
    decreases frames.len(),
{
    if frames.len() > 0 {
        let init = frames.drop_last();
        assert(tiles(init, frames.last().1 as nat)) by {
            assert forall|i: int| 0 <= i < init.len() implies #[trigger] init[i].1 <= init[i].2 && init[i].2 <= init[i].3 by { assert(init[i] == frames[i]); }
            assert forall|i: int| 0 < i < init.len() implies #[trigger] init[i].1 == init[i - 1].3 by { assert(init[i] == frames[i] && init[i - 1] == frames[i - 1]); }
            if init.len() > 0 { assert(init.last() == frames[frames.len() - 2]); assert(frames[frames.len() - 1].1 == frames[frames.len() - 2].3); }
        }
        frame_bounds(init, frames.last().1 as nat);
        assert forall|i: int| 0 <= i < frames.len() implies #[trigger] frames[i].3 <= len by {
            if i < frames.len() - 1 { assert(init[i] == frames[i]); }
        }
    }
}

proof fn pushed_wf<I>(f0: Seq<(I, usize, usize, usize)>, f1: Seq<(I, usize, usize, usize)>, len0: nat, len1: nat, f: (I, usize, usize, usize))
    requires tiles(f0, len0), ids(f0).no_duplicates(), !ids(f0).contains(f.0), f1 == f0.push(f),
        f.1 == len0, f.2 == len0, f.3 == len1, len0 <= len1,
    ensures tiles(f1, len1), ids(f1).no_duplicates(), ids(f1) == ids(f0).push(f.0),
{
    assert(ids(f1) =~= ids(f0).push(f.0));
    assert forall|i: int| 0 <= i < f1.len() implies #[trigger] f1[i].1 <= f1[i].2 && f1[i].2 <= f1[i].3 by {
        if i < f0.len() { assert(f1[i] == f0[i]); }
    }
    assert forall|i: int| 0 < i < f1.len() implies #[trigger] f1[i].1 == f1[i - 1].3 by {
        if i < f0.len() { assert(f1[i] == f0[i] && f1[i - 1] == f0[i - 1]); }
    }
    assert forall|a: int, b: int| 0 <= a < b < ids(f1).len() implies ids(f1)[a] != ids(f1)[b] by {
        if b == ids(f1).len() - 1 { assert(ids(f0)[a] == ids(f1)[a]); assert(ids(f0).contains(ids(f1)[a])); }
        else { assert(ids(f0)[a] == ids(f1)[a] && ids(f0)[b] == ids(f1)[b]); }
    }
}

proof fn work_update<I>(f0: Seq<(I, usize, usize, usize)>, f1: Seq<(I, usize, usize, usize)>)
    requires f0.len() > 0, f1 == f0.update(f0.len() - 1, (f0.last().0, f0.last().1, (f0.last().2 + 1) as usize, f0.last().3)),
        f0.last().2 < f0.last().3,
    ensures work_left(f1) < work_left(f0), ids(f1) == ids(f0),
{
    assert(f1.drop_last() =~= f0.drop_last());
    assert(ids(f1) =~= ids(f0));
}

proof fn advanced<I>(f0: Seq<(I, usize, usize, usize)>, f1: Seq<(I, usize, usize, usize)>, len: nat)
    requires tiles(f0, len), ids(f0).no_duplicates(), f0.len() > 0, f0.last().2 < f0.last().3,
        f1 == f0.update(f0.len() - 1, (f0.last().0, f0.last().1, (f0.last().2 + 1) as usize, f0.last().3)),
    ensures tiles(f1, len), ids(f1).no_duplicates(), ids(f1) == ids(f0), work_left(f1) < work_left(f0),
{
    work_update(f0, f1);
    assert forall|i: int| 0 <= i < f1.len() implies #[trigger] f1[i].1 <= f1[i].2 && f1[i].2 <= f1[i].3 by {
        if i < f0.len() - 1 { assert(f1[i] == f0[i]); }
    }
    assert forall|i: int| 0 < i < f1.len() implies #[trigger] f1[i].1 == f1[i - 1].3 by {
        assert(f1[i - 1].3 == f0[i - 1].3); assert(f1[i].1 == f0[i].1);
    }
}

proof fn popped_wf<I>(f0: Seq<(I, usize, usize, usize)>, f1: Seq<(I, usize, usize, usize)>, len: nat)
    requires f0.len() > 0, f1 == f0.drop_last(),
        // The caller's facts, restated for the shortened pool.
        forall|i: int| 0 <= i < f0.len() ==> #[trigger] f0[i].1 <= f0[i].2 && f0[i].2 <= f0[i].3,
        forall|i: int| 0 < i < f0.len() ==> #[trigger] f0[i].1 == f0[i - 1].3,
        f0[0].1 == 0, len == f0.last().1, ids(f0).no_duplicates(),
    ensures tiles(f1, len), ids(f1).no_duplicates(), ids(f1) == ids(f0).drop_last(), work_left(f1) < work_left(f0),
{
    assert(ids(f1) =~= ids(f0).drop_last());
    assert forall|i: int| 0 <= i < f1.len() implies #[trigger] f1[i].1 <= f1[i].2 && f1[i].2 <= f1[i].3 by { assert(f1[i] == f0[i]); }
    assert forall|i: int| 0 < i < f1.len() implies #[trigger] f1[i].1 == f1[i - 1].3 by { assert(f1[i] == f0[i] && f1[i - 1] == f0[i - 1]); }
    if f1.len() > 0 { assert(f1.last() == f0[f0.len() - 2]); assert(f0[f0.len() - 1].1 == f0[f0.len() - 2].3); }
    assert forall|a: int, b: int| 0 <= a < b < ids(f1).len() implies ids(f1)[a] != ids(f1)[b] by {
        assert(ids(f0)[a] == ids(f1)[a] && ids(f0)[b] == ids(f1)[b]);
    }
}

/// Pushing a frame for a pending node takes it out of `pending`.
proof fn pushed_pending<I>(v: Map<I, Record<I>>, f1: Seq<(I, usize, usize, usize)>, f2: Seq<(I, usize, usize, usize)>, id: I)
    requires v.dom().finite(), v.contains_key(id), v[id].state != State::Clean, !ids(f1).contains(id),
        f2.len() == f1.len() + 1, f2.subrange(0, f1.len() as int) == f1, f2.last().0 == id,
    ensures pending(v, f2).len() < pending(v, f1).len(),
{
    broadcast use vstd::set::group_set_lemmas, vstd::set_lib::group_set_properties;
    assert(ids(f2) =~= ids(f1).push(id)) by {
        assert forall|m: int| 0 <= m < f1.len() implies ids(f2)[m] == ids(f1)[m] by { assert(f2.subrange(0, f1.len() as int)[m] == f1[m]); }
    }
    assert forall|x: I| #[trigger] ids(f2).contains(x) == (ids(f1).contains(x) || x == id) by {
        let a = ids(f1);
        if ids(f2).contains(x) { let k = choose|k: int| 0 <= k < ids(f2).len() && ids(f2)[k] == x; if k < a.len() { assert(a[k] == x); } }
        if a.contains(x) { let k = choose|k: int| 0 <= k < a.len() && a[k] == x; assert(ids(f2)[k] == x); }
        if x == id { assert(ids(f2)[ids(f2).len() - 1] == id); }
    }
    assert(pending(v, f2) =~= pending(v, f1).remove(id));
    assert(pending(v, f1).contains(id));
    assert(pending(v, f1).subset_of(v.dom()));
    vstd::set_lib::lemma_len_subset(pending(v, f1), v.dom());
}

/// Popping a frame and cleaning its node keeps `pending`.
proof fn popped_pending<I>(v0: Map<I, Record<I>>, v1: Map<I, Record<I>>, f0: Seq<(I, usize, usize, usize)>,
    f1: Seq<(I, usize, usize, usize)>, id: I)
    requires f0.len() > 0, f0.last().0 == id, ids(f0).no_duplicates(), ids(f1) == ids(f0).drop_last(),
        v1.dom() == v0.dom(),
        v0.contains_key(id) ==> v1[id].state == State::Clean,
        forall|n: I| n != id && #[trigger] v0.contains_key(n) ==> v1[n] == v0[n],
    ensures pending(v1, f1) == pending(v0, f0),
{
    let a = ids(f0);
    assert(a[a.len() - 1] == id);
    assert forall|x: I| x != id implies #[trigger] ids(f1).contains(x) == a.contains(x) by {
        if a.contains(x) { let k = choose|k: int| 0 <= k < a.len() && a[k] == x; if k == a.len() - 1 { assert(x == id); } assert(ids(f1)[k] == x); }
        if ids(f1).contains(x) { let k = choose|k: int| 0 <= k < ids(f1).len() && ids(f1)[k] == x; assert(a[k] == x); }
    }
    assert(pending(v1, f1) =~= pending(v0, f0));
}

/// `(c, false)` for `owned[j..]`, last first.
pub(crate) open spec fn kids_from<I>(owned: Seq<I>, j: int) -> Seq<(I, bool)> {
    Seq::new((owned.len() - j) as nat, |m: int| (owned[owned.len() - 1 - m], false))
}

pub(crate) open spec fn kids<I>(owned: Seq<I>) -> Seq<(I, bool)> { kids_from(owned, 0) }

pub(crate) open spec fn wnodes<I>(work: Seq<(I, bool)>) -> Seq<I> { work.map_values(|w: (I, bool)| w.0) }

pub(crate) open spec fn unexpanded<I>(work: Seq<(I, bool)>) -> Seq<(I, bool)> { work.filter(|w: (I, bool)| !w.1) }

/// Listed, or waiting with its owned nodes pushed above it.
pub(crate) open spec fn opened<I>(work: Seq<(I, bool)>, order: Seq<I>, x: I) -> bool {
    order.contains(x) || work.contains((x, true))
}

/// The post-order walk's facts. `placed`: every node pushed so far.
pub(crate) open spec fn posting<I>(v: Map<I, Record<I>>, born: Map<I, nat>, root: I, placed: Set<I>,
    work: Seq<(I, bool)>, order: Seq<I>) -> bool
{
    &&& placed.finite() && placed.subset_of(v.dom()) && v.dom().finite()
    &&& forall|x: I| #[trigger] placed.contains(x) == (order.contains(x) || wnodes(work).contains(x))
    &&& wnodes(work).no_duplicates() && order.no_duplicates()
    &&& forall|x: I| #[trigger] order.contains(x) ==> !wnodes(work).contains(x)
    &&& forall|x: I| #[trigger] placed.contains(x) ==> born[x] > born[root]
        && (v[x].parent == Some(root) || (v[x].parent is Some && opened(work, order, v[x].parent.unwrap())))
    &&& forall|c: I| #[trigger] v[root].owned.contains(c) ==> placed.contains(c)
    &&& forall|x: I, c: I| opened(work, order, x) && #[trigger] v[x].owned.contains(c) ==> placed.contains(c)
    &&& forall|i: int, c: I| 0 <= i < work.len() && work[i].1 && #[trigger] v[work[i].0].owned.contains(c)
        ==> order.contains(c) || exists|j: int| i < j < work.len() && work[j].0 == c
    &&& forall|b: int, c: I| 0 <= b < order.len() && #[trigger] v[order[b]].owned.contains(c)
        ==> exists|a: int| 0 <= a < b && order[a] == c
}

proof fn kids_facts<I>(owned: Seq<I>)
    ensures
        forall|x: I| #[trigger] wnodes(kids(owned)).contains(x) == owned.contains(x),
        owned.no_duplicates() ==> wnodes(kids(owned)).no_duplicates(),
        forall|m: int| 0 <= m < kids(owned).len() ==> !(#[trigger] kids(owned)[m]).1,
        unexpanded(kids(owned)) == kids(owned),
        kids(owned).len() == owned.len(),
{
    let k = kids(owned);
    let n = owned.len();
    assert forall|x: I| #[trigger] wnodes(k).contains(x) == owned.contains(x) by {
        if wnodes(k).contains(x) { let m = choose|m: int| 0 <= m < wnodes(k).len() && wnodes(k)[m] == x; assert(owned[n - 1 - m] == x); }
        if owned.contains(x) { let a = choose|a: int| 0 <= a < n && owned[a] == x; assert(wnodes(k)[n - 1 - a] == x); }
    }
    if owned.no_duplicates() {
        assert forall|a: int, b: int| 0 <= a < b < wnodes(k).len() implies wnodes(k)[a] != wnodes(k)[b] by {
            assert(wnodes(k)[a] == owned[n - 1 - a] && wnodes(k)[b] == owned[n - 1 - b]);
        }
    }
    assert(unexpanded(k) =~= k) by {
        reveal_with_fuel(Seq::filter, 1);
        lemma_filter_all(k);
    }
}

/// Filtering by `!w.1` keeps a sequence of unexpanded items whole.
proof fn lemma_filter_all<I>(k: Seq<(I, bool)>)
    requires forall|m: int| 0 <= m < k.len() ==> !(#[trigger] k[m]).1,
    ensures unexpanded(k) == k,
    decreases k.len(),
{
    reveal_with_fuel(Seq::filter, 1);
    if k.len() > 0 {
        let init = k.drop_last();
        assert forall|m: int| 0 <= m < init.len() implies !(#[trigger] init[m]).1 by { assert(init[m] == k[m]); }
        lemma_filter_all(init);
        assert(k =~= init.push(k.last()));
    } else {
        assert(unexpanded(k) =~= k);
    }
}

proof fn post_start<I>(v: Map<I, Record<I>>, born: Map<I, nat>, next: nat, root: I)
    requires well_formed(v, born, next), v.contains_key(root),
    ensures posting(v, born, root, v[root].owned.to_set(), kids(v[root].owned), Seq::empty()),
{
    let owned = v[root].owned;
    kids_facts(owned);
    let p = owned.to_set();
    let w = kids(owned);
    assert forall|x: I| #[trigger] p.contains(x) == (Seq::<I>::empty().contains(x) || wnodes(w).contains(x)) by {}
    assert forall|x: I, c: I| opened(w, Seq::<I>::empty(), x) && #[trigger] v[x].owned.contains(c) implies p.contains(c) by {
        let m = choose|m: int| 0 <= m < w.len() && w[m] == (x, true);
        assert(!w[m].1);
    }
    assert forall|i: int, c: I| 0 <= i < w.len() && w[i].1 && #[trigger] v[w[i].0].owned.contains(c)
        implies Seq::<I>::empty().contains(c) || exists|j: int| i < j < w.len() && w[j].0 == c by {}
    assert forall|x: I| #[trigger] p.contains(x) implies born[x] > born[root]
        && (v[x].parent == Some(root) || (v[x].parent is Some && opened(w, Seq::<I>::empty(), v[x].parent.unwrap()))) by {}
}

proof fn measure_facts<I>(v: Map<I, Record<I>>, born: Map<I, nat>, root: I, placed: Set<I>, work: Seq<(I, bool)>, order: Seq<I>)
    requires posting(v, born, root, placed, work, order),
    ensures placed.len() <= v.dom().len(),
{
    vstd::set_lib::lemma_len_subset(placed, v.dom());
}

/// Listing the top node, whose owned nodes are all listed.
proof fn post_emit<I>(v: Map<I, Record<I>>, born: Map<I, nat>, root: I, placed: Set<I>, w0: Seq<(I, bool)>, o0: Seq<I>)
    requires posting(v, born, root, placed, w0, o0), w0.len() > 0, w0.last().1,
    ensures posting(v, born, root, placed, w0.drop_last(), o0.push(w0.last().0)),
        unexpanded(w0.drop_last()).len() == unexpanded(w0).len(),
{
    let x = w0.last().0;
    let w = w0.drop_last();
    let o = o0.push(x);
    let top = w0.len() - 1;
    assert(wnodes(w) =~= wnodes(w0).drop_last());
    assert(wnodes(w0)[top] == x);
    assert(w0 =~= w.push(w0.last()));
    assert(unexpanded(w0) == unexpanded(w)) by { reveal_with_fuel(Seq::filter, 1); }
    assert forall|y: I| #[trigger] wnodes(w).contains(y) == (wnodes(w0).contains(y) && y != x) by {
        if wnodes(w).contains(y) { let m = choose|m: int| 0 <= m < wnodes(w).len() && wnodes(w)[m] == y; assert(wnodes(w0)[m] == y); }
        if wnodes(w0).contains(y) && y != x { let m = choose|m: int| 0 <= m < wnodes(w0).len() && wnodes(w0)[m] == y; assert(m != top); assert(wnodes(w)[m] == y); }
    }
    assert forall|y: I| #[trigger] o.contains(y) == (o0.contains(y) || y == x) by {
        if o.contains(y) { let m = choose|m: int| 0 <= m < o.len() && o[m] == y; if m < o0.len() { assert(o0[m] == y); } }
        if o0.contains(y) { let m = choose|m: int| 0 <= m < o0.len() && o0[m] == y; assert(o[m] == y); }
        if y == x { assert(o[o0.len() as int] == x); }
    }
    assert(wnodes(w0).contains(x)) by { assert(wnodes(w0)[top] == x); }
    assert(!o0.contains(x));
    assert forall|y: I| #[trigger] w.contains((y, true)) ==> w0.contains((y, true)) by {
        if w.contains((y, true)) { let m = choose|m: int| 0 <= m < w.len() && w[m] == (y, true); assert(w0[m] == (y, true)); }
    }
    assert forall|y: I| opened(w0, o0, y) implies #[trigger] opened(w, o, y) by {
        if w0.contains((y, true)) && !o0.contains(y) {
            let m = choose|m: int| 0 <= m < w0.len() && w0[m] == (y, true);
            if m == top { assert(y == x); } else { assert(w[m] == (y, true)); }
        }
    }
    assert forall|y: I| opened(w, o, y) implies #[trigger] opened(w0, o0, y) by {
        if y == x { assert(w0[top] == (x, true)) by { assert(w0[top].1); } }
    }
    assert forall|a: int, b: int| 0 <= a < b < o.len() implies o[a] != o[b] by {
        if b == o0.len() { assert(o0.contains(o[a])) by { assert(o0[a] == o[a]); } }
        else { assert(o0[a] == o[a] && o0[b] == o[b]); }
    }
    assert forall|i: int, c: I| 0 <= i < w.len() && w[i].1 && #[trigger] v[w[i].0].owned.contains(c)
        implies o.contains(c) || exists|j: int| i < j < w.len() && w[j].0 == c by {
        assert(w[i] == w0[i]);
        if !o0.contains(c) {
            let j = choose|j: int| i < j < w0.len() && w0[j].0 == c;
            if j == top { assert(c == x); } else { assert(w[j] == w0[j]); }
        }
    }
    assert forall|b: int, c: I| 0 <= b < o.len() && #[trigger] v[o[b]].owned.contains(c)
        implies exists|a: int| 0 <= a < b && o[a] == c by {
        if b < o0.len() {
            assert(o[b] == o0[b]);
            let a = choose|a: int| 0 <= a < b && o0[a] == c;
            assert(o[a] == c);
        } else {
            assert(o[b] == x);
            assert(w0[top].1 && w0[top].0 == x);
            if !o0.contains(c) {
                let j = choose|j: int| top < j < w0.len() && w0[j].0 == c;
            }
            let a = choose|a: int| 0 <= a < o0.len() && o0[a] == c;
            assert(o[a] == c);
        }
    }
    assert forall|y: I| #[trigger] placed.contains(y) implies born[y] > born[root]
        && (v[y].parent == Some(root) || (v[y].parent is Some && opened(w, o, v[y].parent.unwrap()))) by {}
    assert forall|y: I, c: I| opened(w, o, y) && #[trigger] v[y].owned.contains(c) implies placed.contains(c) by {
        assert(opened(w0, o0, y));
    }
}

/// Opening the top node: it stays, marked, with what it owns pushed above.
proof fn post_expand<I>(v: Map<I, Record<I>>, born: Map<I, nat>, next: nat, root: I, placed: Set<I>,
    w0: Seq<(I, bool)>, o0: Seq<I>, w2: Seq<(I, bool)>)
    requires
        well_formed(v, born, next), v.contains_key(root),
        posting(v, born, root, placed, w0, o0), w0.len() > 0, !w0.last().1, v.contains_key(w0.last().0),
        w2 == w0.drop_last().push((w0.last().0, true)) + kids(v[w0.last().0].owned),
    ensures
        posting(v, born, root, placed.union(v[w0.last().0].owned.to_set()), w2, o0),
        placed.union(v[w0.last().0].owned.to_set()).len() == placed.len() + v[w0.last().0].owned.len(),
        unexpanded(w2).len() + 1 == unexpanded(w0).len() + v[w0.last().0].owned.len(),
        w2.len() == w0.len() + v[w0.last().0].owned.len(),
{
    broadcast use vstd::set::group_set_lemmas, vstd::set_lib::group_set_properties;
    let x = w0.last().0;
    let top = w0.len() - 1;
    let owned = v[x].owned;
    let ks = kids(owned);
    kids_facts(owned);
    let base = w0.drop_last();
    let mid = base.push((x, true));
    let kset = owned.to_set();
    let p2 = placed.union(kset);
    assert(w0 =~= base.push(w0.last()));
    assert(wnodes(w0)[top] == x);
    assert(placed.contains(x)) by { assert(wnodes(w0).contains(x)); }
    // x is not open yet: it waits unexpanded, once, and is not listed.
    assert(!opened(w0, o0, x)) by {
        assert(!o0.contains(x)) by { assert(wnodes(w0).contains(x)); }
        if w0.contains((x, true)) {
            let m = choose|m: int| 0 <= m < w0.len() && w0[m] == (x, true);
            assert(m != top);
            assert(wnodes(w0)[m] == wnodes(w0)[top]);
        }
    }
    // So nothing it owns was pushed yet.
    assert forall|c: I| #[trigger] owned.contains(c) implies !placed.contains(c) && v.contains_key(c) && c != root && born[c] > born[root] by {
        assert(v[c].parent == Some(x));
        assert(born[c] > born[x]);
        assert(born[x] > born[root]);
        if placed.contains(c) {
            assert(v[c].parent == Some(root) || opened(w0, o0, x));
            assert(x != root);
        }
    }
    assert(kset.disjoint(placed));
    owned.unique_seq_to_set();
    assert(kset.len() == owned.len());
    vstd::set_lib::lemma_set_disjoint_lens(placed, kset);
    assert(p2 == placed + kset);
    // Unexpanded counts.
    assert(unexpanded(w0) == unexpanded(base).push(w0.last())) by { reveal_with_fuel(Seq::filter, 1); }
    assert(unexpanded(mid) == unexpanded(base)) by { assert(mid.drop_last() =~= base); reveal_with_fuel(Seq::filter, 1); }
    assert(unexpanded(w2) == unexpanded(mid) + unexpanded(ks)) by {
        Seq::filter_distributes_over_add(mid, ks, |w: (I, bool)| !w.1);
    }
    // Node lists.
    assert(wnodes(w2) =~= wnodes(base).push(x) + wnodes(ks));
    assert(wnodes(w0) =~= wnodes(base).push(x));
    let wn2 = wnodes(w2);
    assert forall|y: I| #[trigger] wn2.contains(y) == (wnodes(w0).contains(y) || owned.contains(y)) by {
        let a = wnodes(w0);
        let b = wnodes(ks);
        if wn2.contains(y) {
            let m = choose|m: int| 0 <= m < wn2.len() && wn2[m] == y;
            if m < a.len() { assert(a[m] == y); } else { assert(b[m - a.len()] == y); }
        }
        if a.contains(y) { let m = choose|m: int| 0 <= m < a.len() && a[m] == y; assert(wn2[m] == y); }
        if owned.contains(y) { assert(b.contains(y)); let m = choose|m: int| 0 <= m < b.len() && b[m] == y; assert(wn2[a.len() + m] == y); }
    }
    assert forall|a: int, b: int| 0 <= a < b < wn2.len() implies wn2[a] != wn2[b] by {
        let n0 = wnodes(w0);
        let nk = wnodes(ks);
        if b < n0.len() { assert(n0[a] == wn2[a] && n0[b] == wn2[b]); }
        else if a >= n0.len() { assert(nk[a - n0.len()] == wn2[a] && nk[b - n0.len()] == wn2[b]); }
        else {
            assert(nk[b - n0.len()] == wn2[b]);
            assert(nk.contains(wn2[b]));
            assert(n0[a] == wn2[a]);
            assert(n0.contains(wn2[a]));
        }
    }
    // Open nodes: the old ones and x.
    assert forall|y: I| #[trigger] opened(w2, o0, y) == (opened(w0, o0, y) || y == x) by {
        if w2.contains((y, true)) {
            let m = choose|m: int| 0 <= m < w2.len() && w2[m] == (y, true);
            if m < top { assert(w0[m] == w2[m]); }
            else if m > top { assert(ks[m - w0.len()] == w2[m]); assert(!ks[m - w0.len()].1); }
        }
        if w0.contains((y, true)) {
            let m = choose|m: int| 0 <= m < w0.len() && w0[m] == (y, true);
            assert(m != top);
            assert(w2[m] == w0[m]);
        }
        if y == x { assert(w2[top] == (x, true)); }
    }
    assert forall|y: I| #[trigger] p2.contains(y) == (o0.contains(y) || wn2.contains(y)) by {}
    assert forall|y: I| #[trigger] o0.contains(y) implies !wn2.contains(y) by {
        if owned.contains(y) { assert(!placed.contains(y)); }
    }
    assert forall|y: I| #[trigger] p2.contains(y) implies born[y] > born[root]
        && (v[y].parent == Some(root) || (v[y].parent is Some && opened(w2, o0, v[y].parent.unwrap()))) by {
        if owned.contains(y) { assert(v[y].parent == Some(x)); }
        else if v[y].parent != Some(root) { assert(opened(w0, o0, v[y].parent.unwrap())); }
    }
    assert forall|y: I, c: I| opened(w2, o0, y) && #[trigger] v[y].owned.contains(c) implies p2.contains(c) by {
        if y != x { assert(opened(w0, o0, y)); }
    }
    assert forall|i: int, c: I| 0 <= i < w2.len() && w2[i].1 && #[trigger] v[w2[i].0].owned.contains(c)
        implies o0.contains(c) || exists|j: int| i < j < w2.len() && w2[j].0 == c by {
        if i == top {
            assert(w2[top] == (x, true));
            let b = wnodes(ks);
            assert(b.contains(c));
            let m = choose|m: int| 0 <= m < b.len() && b[m] == c;
            assert(w2[w0.len() + m].0 == c);
        } else if i < top {
            assert(w2[i] == w0[i]);
            if !o0.contains(c) {
                let j = choose|j: int| i < j < w0.len() && w0[j].0 == c;
                if j == top { assert(w2[top].0 == c); } else { assert(w2[j] == w0[j]); }
            }
        } else {
            assert(ks[i - w0.len()] == w2[i]);
            assert(!ks[i - w0.len()].1);
        }
    }
}

/// With nothing left to open, the order is the whole post-order.
proof fn post_done<I>(v: Map<I, Record<I>>, born: Map<I, nat>, root: I, placed: Set<I>, work: Seq<(I, bool)>, order: Seq<I>)
    requires posting(v, born, root, placed, work, order), work.len() == 0,
    ensures
        !order.contains(root),
        forall|x: I| #[trigger] order.contains(x) ==> v.contains_key(x)
            && (v[x].parent == Some(root) || (v[x].parent is Some && order.contains(v[x].parent.unwrap()))),
        forall|c: I| #[trigger] v[root].owned.contains(c) ==> order.contains(c),
{
    assert forall|x: I| !(#[trigger] wnodes(work).contains(x)) by {}
    assert forall|x: I| #[trigger] order.contains(x) implies v.contains_key(x)
        && (v[x].parent == Some(root) || (v[x].parent is Some && order.contains(v[x].parent.unwrap()))) by {
        assert(placed.contains(x));
        if v[x].parent != Some(root) {
            assert(opened(work, order, v[x].parent.unwrap()));
            assert(!work.contains((v[x].parent.unwrap(), true)));
        }
    }
    assert(!order.contains(root)) by { if order.contains(root) { assert(placed.contains(root)); } }
    assert forall|c: I| #[trigger] v[root].owned.contains(c) implies order.contains(c) by { assert(placed.contains(c)); }
}
}
