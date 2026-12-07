//! A context any thread may use: a `Cx<Shared>` behind a lock.

use crate::{Cx, Shared};
use std::sync::{Arc, Mutex, MutexGuard};

/// A context shared by threads (`Clone + Send + Sync`): a [`Cx<Shared>`]
/// behind a lock, so every value, rule and effect in it is `Send`. A read
/// takes the lock too: it may refresh. Effects run on the thread whose
/// `write` delivers them, in creation order.
#[derive(Clone, Default)]
pub struct SharedCx(Arc<Mutex<Cx<Shared>>>);

impl SharedCx {
    pub fn new() -> Self { SharedCx(Arc::new(Mutex::new(Cx::new()))) }

    fn lock(&self) -> MutexGuard<'_, Cx<Shared>> {
        // A panic in a rule leaves the graph as consistent as a panic in a
        // single-threaded context does: the lock's poison is not ours.
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Makes or changes cells; the effects their changes reach run after,
    /// on this thread.
    pub fn write<R>(&self, f: impl FnOnce(&mut Cx<Shared>) -> R) -> R {
        let mut cx = self.lock();
        let r = f(&mut cx);
        cx.flush();
        r
    }

    /// Reads cells.
    pub fn read<R>(&self, f: impl FnOnce(&Cx<Shared>) -> R) -> R {
        let cx = self.lock();
        f(&cx)
    }
}

// ---------------------------------------------------------------- writers

use crate::{Brand, Mode};
use alloc::boxed::Box;
use alloc::vec::Vec;

/// An edit sent from another thread.
type Edit<M, B> = Box<dyn FnOnce(&mut Cx<M, B>) + Send>;

/// A context's edits from other threads, and how to wake its thread.
pub(crate) struct Inbox<M: Mode, B: Brand> {
    edits: Mutex<Vec<Edit<M, B>>>,
    wake: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
}

/// Sends edits to a context from any thread (`Clone + Send + Sync`): they
/// are queued, and applied on the context's own thread, in the order sent,
/// at its next flush (`flush`, a transaction's end, a store's `write`) or
/// `receive`. The context may be [`Local`](crate::Local): an edit is `Send`,
/// what it makes there need not be.
pub struct Writer<M: Mode, B: Brand>(Arc<Inbox<M, B>>);

impl<M: Mode, B: Brand> Clone for Writer<M, B> {
    fn clone(&self) -> Self { Writer(self.0.clone()) }
}

impl<M: Mode, B: Brand> Writer<M, B> {
    /// Queues `edit` and wakes the context's thread.
    pub fn send(&self, edit: impl FnOnce(&mut Cx<M, B>) + Send + 'static) {
        self.0.edits.lock().unwrap_or_else(|p| p.into_inner()).push(Box::new(edit));
        if let Some(wake) = &*self.0.wake.lock().unwrap_or_else(|p| p.into_inner()) { wake(); }
    }

    /// Queues writing `v` to input `h`.
    pub fn write<T: Send + 'static>(&self, h: crate::Input<T, B>, v: T) {
        self.send(move |cx| cx[h] = v);
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// A writer for this context: other threads send edits through it.
    pub fn writer(&mut self) -> Writer<M, B> {
        let inbox = self.inbox();
        Writer(inbox)
    }

    /// Calls `wake` (from the sending thread) whenever an edit is sent: to
    /// have this context's thread flush (schedule a frame, a Dioxus update).
    pub fn on_sent(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        *self.inbox().wake.lock().unwrap_or_else(|p| p.into_inner()) = Some(Box::new(wake));
    }

    fn inbox(&mut self) -> Arc<Inbox<M, B>> {
        self.g.get_mut().inbox.get_or_insert_with(|| Arc::new(Inbox { edits: Mutex::new(Vec::new()), wake: Mutex::new(None) })).clone()
    }

    /// Applies the edits other threads sent, in the order sent, in one
    /// transaction (the flush runs the effects they reach); how many.
    pub fn receive(&mut self) -> usize {
        let Some(inbox) = self.g.get_mut().inbox.clone() else { return 0 };
        let edits = core::mem::take(&mut *inbox.edits.lock().unwrap_or_else(|p| p.into_inner()));
        let n = edits.len();
        if n == 0 { return 0; }
        self.g.get_mut().depth += 1;
        for edit in edits { edit(self); }
        self.g.get_mut().depth -= 1;
        if self.g.get_mut().depth == 0 { self.flush(); }
        n
    }
}
