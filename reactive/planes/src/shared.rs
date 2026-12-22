//! A context any thread may use: a `Cx<Shared>` behind a lock.

use crate::{Cx, Shared};
use core::cell::RefCell;
use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

/// A lock its own thread passes again (`std`'s `ReentrantLock` is not
/// stable yet).
struct Lock<T> {
    lock: Mutex<()>,
    /// The thread that has it (`thread`), or 0.
    owner: AtomicUsize,
    value: T,
}

// SAFETY: `with` alone reaches the value, and lends it to the one thread
// that has the lock.
unsafe impl<T: Send> Sync for Lock<T> {}
// A panic in a rule leaves the graph as consistent as a panic in a
// single-threaded context does: the lock's poison is not ours.
impl<T> std::panic::UnwindSafe for Lock<T> {}
impl<T> std::panic::RefUnwindSafe for Lock<T> {}

/// This thread: an address of its own, never 0.
fn thread() -> usize {
    std::thread_local! { static HERE: u8 = const { 0 }; }
    HERE.with(|here| (here as *const u8).addr())
}

impl<T> Lock<T> {
    /// Whether this thread has the lock. (It alone writes its own address,
    /// and 0 over it as it leaves: it reads its own only while it is in.)
    fn mine(&self) -> bool { self.owner.load(Relaxed) == thread() }

    /// `f` on the value, once no other thread has it.
    fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        struct Leave<'a>(&'a AtomicUsize);
        impl Drop for Leave<'_> { fn drop(&mut self) { self.0.store(0, Relaxed) } }
        if self.mine() { return f(&self.value); }
        let _lock = self.lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        self.owner.store(thread(), Relaxed);
        // (Dropped before the lock.)
        let _leave = Leave(&self.owner);
        f(&self.value)
    }
}

/// A context shared by threads (`Clone + Send + Sync`): a [`Cx<Shared>`]
/// behind a lock, so every value, rule and effect in it is `Send`. A read
/// takes the lock too: it may refresh. Effects run on the thread whose
/// `write` delivers them, in creation order.
///
/// A thread may [`read`](Self::read) inside its own `read`. Anything else
/// inside its own `read` or `write` (in an effect too: a `write` delivers
/// it; in a rule `settle` runs, on whichever thread) panics: use the `cx`
/// the closure is given.
#[derive(Clone)]
pub struct SharedCx(Arc<Lock<RefCell<Cx<Shared>>>>);

impl Default for SharedCx {
    fn default() -> Self { Self::new() }
}

impl SharedCx {
    /// An empty context.
    pub fn new() -> Self { SharedCx(Arc::new(Lock { lock: Mutex::new(()), owner: AtomicUsize::new(0), value: RefCell::new(Cx::new()) })) }

    /// Whether this thread is in a `read` or `write`.
    pub(crate) fn inside(&self) -> bool { self.0.mine() }

    /// Whether this thread runs a rule of the context for a `settle`, in a
    /// `write` of the thread that waits for it. (Its address alone.)
    fn settling(&self) -> bool { crate::par::settling(self.0.value.as_ptr().addr()) }

    /// Makes or changes cells; the effects their changes reach run after,
    /// on this thread.
    #[track_caller]
    pub fn write<R>(&self, f: impl FnOnce(&mut Cx<Shared>) -> R) -> R {
        if self.inside() || self.settling() { panic!("a shared context written inside its own `read` or `write`: use the `cx` a `write` or an effect is given, or write after the `read`") }
        self.0.with(|cx| {
            let mut cx = cx.borrow_mut();
            let r = f(&mut cx);
            cx.flush();
            r
        })
    }

    /// Reads cells.
    #[track_caller]
    pub fn read<R>(&self, f: impl FnOnce(&Cx<Shared>) -> R) -> R {
        let written = if self.inside() { self.0.with(|cx| cx.try_borrow().is_err()) } else { self.settling() };
        if written { panic!("a shared context read inside its own `write`: use the `cx` the `write`, or its effect or rule, is given") }
        self.0.with(|cx| f(&cx.borrow()))
    }
}

// ---------------------------------------------------------------- writers

use crate::tasks::{Caught, catch, rethrow};
use crate::{Brand, Mode};
use alloc::boxed::Box;
use alloc::vec::Vec;

/// A context's edits from other threads, and how to wake its thread. The
/// edits are a lock-free stack: a send pushes one (a compare and swap of
/// the head), `receive` takes them all at once (a swap) and turns them
/// around, into the order sent. Nothing is ever popped one at a time, so a
/// node never comes back to the head (no ABA).
pub(crate) struct Inbox<M: Mode, B: Brand> {
    edits: core::sync::atomic::AtomicPtr<Head<M, B>>,
    /// Set once (`on_sent`).
    wake: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>>,
    /// The context has ended: nothing takes the edits any more.
    closed: core::sync::atomic::AtomicBool,
}

/// A sent edit: one allocation, the edit in place after its header (the
/// one sent before it, and how to run or drop the edit).
struct Head<M: Mode, B: Brand> {
    next: *mut Head<M, B>,
    /// Runs the edit on `Some(cx)`, or drops it on `None`; frees the node.
    take: unsafe fn(*mut Head<M, B>, Option<&mut Cx<M, B>>),
}

#[repr(C)]
struct Node<M: Mode, B: Brand, F> { head: Head<M, B>, edit: F }

/// Runs (or drops) node `p`'s edit and frees it.
unsafe fn take<M: Mode, B: Brand, F: FnOnce(&mut Cx<M, B>)>(p: *mut Head<M, B>, cx: Option<&mut Cx<M, B>>) {
    // SAFETY: `p` is a `Node<M, B, F>` made by `Box::into_raw` (`repr(C)`:
    // its header first), taken once.
    let node = unsafe { Box::from_raw(p as *mut Node<M, B, F>) };
    if let Some(cx) = cx { (node.edit)(cx); }
}

impl<M: Mode, B: Brand> Inbox<M, B> {
    fn new() -> Self { Inbox { edits: core::sync::atomic::AtomicPtr::new(core::ptr::null_mut()), wake: std::sync::OnceLock::new(), closed: core::sync::atomic::AtomicBool::new(false) } }

    fn push<F: FnOnce(&mut Cx<M, B>) + Send + 'static>(&self, edit: F) {
        use core::sync::atomic::Ordering::{Relaxed, Release};
        let node = Box::into_raw(Box::new(Node { head: Head { next: core::ptr::null_mut(), take: take::<M, B, F> }, edit })) as *mut Head<M, B>;
        let mut head = self.edits.load(Relaxed);
        loop {
            // SAFETY: `node` is this thread's until the swap publishes it.
            unsafe { (*node).next = head };
            match self.edits.compare_exchange_weak(head, node, Release, Relaxed) {
                Ok(_) => return,
                Err(now) => head = now,
            }
        }
    }

    /// The context ends: what was sent and not taken is dropped unrun, as
    /// is what is sent from now on.
    pub(crate) fn close(&self) {
        self.closed.store(true, core::sync::atomic::Ordering::SeqCst);
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        self.drop_edits();
    }

    /// Drops the edits sent, unrun: all of them, then the first panic of
    /// one's drop goes on.
    fn drop_edits(&self) {
        let mut thrown = None;
        // SAFETY: each taken once.
        for p in self.take() { if let Err(p) = catch(|| unsafe { ((*p).take)(p, None) }) { thrown.get_or_insert(p); } }
        if let Some(p) = thrown { rethrow(p) }
    }

    /// Every edit sent so far, in the order sent (the stack's newest first,
    /// turned around).
    fn take(&self) -> Vec<*mut Head<M, B>> {
        let mut p = self.edits.swap(core::ptr::null_mut(), core::sync::atomic::Ordering::Acquire);
        let mut nodes = Vec::new();
        while !p.is_null() {
            nodes.push(p);
            // SAFETY: the swap made the list this thread's.
            p = unsafe { (*p).next };
        }
        nodes.reverse();
        nodes
    }
}

impl<M: Mode, B: Brand> Drop for Inbox<M, B> {
    fn drop(&mut self) { self.drop_edits() }
}

// SAFETY: the stack holds `Send` edits, reached only through the atomic
// head (pushed by any thread, taken whole by one).
unsafe impl<M: Mode, B: Brand> Send for Inbox<M, B> {}
unsafe impl<M: Mode, B: Brand> Sync for Inbox<M, B> {}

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
    /// Queues `edit` and wakes the context's thread. Once the context has
    /// ended, `edit` is dropped.
    pub fn send(&self, edit: impl FnOnce(&mut Cx<M, B>) + Send + 'static) {
        use core::sync::atomic::Ordering::SeqCst;
        if self.0.closed.load(SeqCst) { return; }
        self.0.push(edit);
        // Closed since: `close` may have looked before the push. (Its
        // store is before its look, the push before this load: one of the
        // two takes the edit.)
        core::sync::atomic::fence(SeqCst);
        if self.0.closed.load(SeqCst) { return self.0.drop_edits(); }
        if let Some(wake) = self.0.wake.get() { wake(); }
    }

    /// Queues writing `v` to input `h`.
    pub fn write<T: Send + 'static, H: crate::Under<B> + 'static>(&self, h: crate::Input<T, H>, v: T) where B: 'static {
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
    /// Set once: senders read it without a lock.
    pub fn on_sent(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        if self.inbox().wake.set(Box::new(wake)).is_err() { panic!("a context's `on_sent` is set once"); }
    }

    fn inbox(&mut self) -> Arc<Inbox<M, B>> {
        self.g.get_mut().inbox.get_or_insert_with(|| Arc::new(Inbox::new())).clone()
    }

    /// Applies the edits other threads sent, in the order sent, in one
    /// transaction (the flush runs the effects they reach); how many. An
    /// edit that panics, or stops at an async cell with no answer, stops no
    /// other: every one is applied (what it wrote before the panic stays),
    /// their effects are delivered, and the first panic goes on. A flush
    /// takes the edits the same way.
    pub fn receive(&mut self) -> usize {
        let edits = self.sent();
        if edits.is_empty() { return 0; }
        let (n, mut thrown) = (edits.len(), None);
        // (The transaction's own flush may panic too.)
        let flushed = catch(|| self.transaction(|cx| thrown = cx.apply_sent(edits)));
        if let Some(p) = thrown.or(flushed.err()) { rethrow(p) }
        n
    }

    /// The edits sent so far, for `apply_sent`.
    fn sent(&mut self) -> Vec<*mut Head<M, B>> { self.g.get_mut().inbox.as_ref().map_or(Vec::new(), |inbox| inbox.take()) }

    /// Applies `edits`; the first panic of one.
    fn apply_sent(&mut self, edits: Vec<*mut Head<M, B>>) -> Option<Caught> {
        let mut thrown = None;
        for p in edits {
            // SAFETY: taken once, run once.
            if let Err(p) = catch(|| unsafe { ((*p).take)(p, Some(&mut *self)) }) {
                self.reset_frames();
                thrown.get_or_insert(p);
            }
        }
        thrown
    }

    /// `receive` in a flush, which goes on whatever panicked: the first
    /// panic.
    pub(crate) fn receive_in_flush(&mut self) -> Option<Caught> {
        let edits = self.sent();
        self.without_delivery(|cx| cx.apply_sent(edits))
    }
}
