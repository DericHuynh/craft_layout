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
