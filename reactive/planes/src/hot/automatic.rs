//! Automatic development reload. The compiler owns closures, captures and
//! dispatch. A revision contains only owned data accepted by the same
//! lowering used by #[view]. No code or pointers cross the source boundary.
#![forbid(unsafe_code)]

mod adoption;
mod compatibility;
mod epoch;
mod formula;
mod routing;
// Links to craft_macros' sources: one parser for the compiler and the watcher,
// and a packaged crate that holds it.
#[path = "shared/automatic.rs"]
mod syntax;
mod watch;

use crate::{Brand, Cx, Derived, Id, Mode};
use core::sync::atomic::{AtomicU64, Ordering};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::prelude::v1::*;
use std::sync::{Arc, Mutex};
pub use syntax::{Edit, StaticNode};
pub use watch::AutoWatcher;

impl Edit {
    #[doc(hidden)]
    pub fn string(&self, value: &str) -> String {
        match self {
            Self::Uppercase(true) => value.to_uppercase(),
            _ => value.to_owned(),
        }
    }

    #[doc(hidden)]
    pub fn test(&self, value: bool) -> bool {
        formula::predicate(value, matches!(self, Self::Predicate(true)))
    }

    #[doc(hidden)]
    pub fn calculate(&self, x: impl FnOnce() -> u64, y: impl FnOnce() -> u64) -> Option<u64> {
        let Self::Affine { factor, swap, add } = *self else {
            return None;
        };
        // Read in the edited source order. The optional second read is
        // itself a dependency; evaluating it eagerly changes the graph.
        let (x, y) = if swap {
            let base = y();
            base.checked_mul(factor)?;
            (x(), base)
        } else {
            let base = x();
            base.checked_mul(factor)?;
            (base, y())
        };
        formula::affine(x, y, factor, swap, add)
    }
}

type Key = (PathBuf, String, usize);
// A sparse delta from the executable, never from the last save. Keep the
// expected seed too, so different builds of a view can't adopt each other's data.
type Table = BTreeMap<Key, (Edit, Edit)>;

struct Hub {
    active: bool,
    store: epoch::Store<Arc<Table>>,
}

static HUB: Mutex<Hub> = Mutex::new(Hub {
    active: false,
    store: epoch::Store {
        latest: 0,
        head: 0,
        data: None,
    },
});
static PUBLISHED: AtomicU64 = AtomicU64::new(0);

impl Hub {
    fn finish(&mut self, ticket: (u64, u64), candidate: Option<Table>) -> Option<u64> {
        let head = self.store.finish(ticket, candidate.map(Arc::new))?;
        PUBLISHED.store(head, Ordering::Release);
        Some(head)
    }
}

pub(crate) struct Bindings {
    seen: u64,
    data: Option<Arc<Table>>,
    slots: BTreeMap<Id, Arc<Key>>,
}

impl Default for Bindings {
    fn default() -> Self {
        let hub = HUB.lock().unwrap();
        Self {
            seen: hub.store.head,
            data: hub.store.data.clone(),
            slots: BTreeMap::new(),
        }
    }
}

impl Bindings {
    pub(crate) fn remove(&mut self, slot: Id) {
        self.slots.remove(&slot);
    }
    pub(crate) fn remove_family(&mut self, family: u32) {
        self.slots.retain(|&slot, _| crate::fam_of(slot) != family);
    }

    fn lookup(&self, key: &Key, seed: fn() -> Edit) -> Edit {
        let original = seed();
        if let Some((before, after)) = self.data.as_ref().and_then(|t| t.get(key)) {
            if before == &original {
                return after.clone();
            }
        }
        original
    }

    fn advance(&mut self) -> Vec<Id> {
        let (head, next) = {
            let hub = HUB.lock().unwrap();
            (hub.store.head, hub.store.data.clone())
        };
        let mut sites = BTreeMap::new();
        let mut changed = Vec::new();
        let mut slots = Vec::new();
        let mut registrations = Vec::new();
        for (&slot, key) in &self.slots {
            let index = sites.entry(key).or_insert_with(|| {
                let index = changed.len();
                changed.push(
                    self.data.as_ref().and_then(|t| t.get(key.as_ref()))
                        != next.as_ref().and_then(|t| t.get(key.as_ref())),
                );
                index
            });
            slots.push(slot);
            registrations.push(*index);
        }
        adoption::advance(
            &mut self.seen,
            &mut self.data,
            head,
            next,
            &changed,
            &registrations,
            &slots,
        )
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    #[doc(hidden)]
    pub fn __auto(
        &mut self,
        root: &str,
        file: &str,
        name: &str,
        index: usize,
        seed: fn() -> Edit,
    ) -> Derived<Edit, B> {
        let key = Arc::new((Path::new(root).join(file), name.to_owned(), index));
        let site = key.clone();
        let cell = self.derive_in(move |cx| cx.gr().automatic.lookup(&site, seed));
        self.g.get_mut().automatic.slots.insert(cell.id, key);
        cell
    }

    pub(crate) fn auto_boundary(&mut self) {
        let g = self.g.get_mut();
        if !epoch::adopt(
            g.automatic.seen,
            PUBLISHED.load(Ordering::Acquire),
            g.depth,
            g.sc.flushing,
            g.sc.building != crate::scope::ROOT,
            !crate::outside(g.running),
        ) {
            return;
        }
        for slot in g.automatic.advance() {
            Self::reload_slot(g, crate::fam_of(slot), crate::slot_of(slot));
        }
        self.propagate();
    }
}
