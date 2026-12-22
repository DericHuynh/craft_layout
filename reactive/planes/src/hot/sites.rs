//! Reverse index from an edited computation to the live slots it created.
//! Locations are registered on the graph thread, never during parallel pulls.

use super::source;
use crate::{Id, fam_of, id};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;
use core::panic::Location;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

pub type Files = &'static [(&'static str, &'static str)];
type Site = (&'static str, u32, u32);

struct Sources {
    root: &'static str,
    read: fn() -> Files,
    files: Files,
}

static SOURCES: OnceLock<Mutex<Sources>> = OnceLock::new();
pub(super) static REVISION: AtomicU64 = AtomicU64::new(0);
pub(super) static FULL: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
struct Registry {
    live: BTreeMap<Site, usize>,
    // Retain only the latest edit per live site. Even a sleeping graph
    // can catch up without replaying a journal of intermediate versions.
    edited: BTreeMap<Site, u64>,
}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry {
    live: BTreeMap::new(),
    edited: BTreeMap::new(),
});

#[doc(hidden)]
pub fn watch(root: &'static str, read: fn() -> Files) {
    SOURCES.get_or_init(|| {
        Mutex::new(Sources {
            root,
            read,
            files: read(),
        })
    });
}

fn classify(previous: Files, current: Files) -> Option<Vec<Site>> {
    if previous.len() != current.len() {
        return None;
    }
    let mut changes = Vec::new();
    for (&(name, old), &(path, new)) in previous.iter().zip(current) {
        if name != path {
            return None;
        }
        if old != new {
            for (line, column) in source::changes(old, new)? {
                changes.push((name, line, column));
            }
        }
    }
    // No observable source delta may mean a dependency or generated code
    // changed, or the loader could not replace the source reader.
    (!changes.is_empty()).then_some(changes)
}

pub(super) fn installed() {
    let changed = SOURCES.get().and_then(|sources| {
        let mut sources = sources.lock().unwrap();
        let current = (sources.read)();
        let previous = core::mem::replace(&mut sources.files, current);
        classify(previous, current)
    });
    publish(changed);
}

pub(super) fn publish(changes: Option<Vec<Site>>) {
    let mut registry = REGISTRY.lock().unwrap();
    let version = REVISION.load(Ordering::Relaxed) + 1;
    if let Some(changes) =
        changes.filter(|keys| keys.iter().all(|key| registry.live.contains_key(key)))
    {
        for site in changes {
            registry.edited.insert(site, version);
        }
    } else {
        registry.edited.clear();
        FULL.store(version, Ordering::Release);
    }
    REVISION.store(version, Ordering::Release);
}

#[derive(Default)]
pub(crate) struct Sites {
    #[cfg(target_os = "linux")]
    pub(super) rules: super::rules::Bindings,
    slots: BTreeMap<Site, BTreeSet<Id>>,
    locations: BTreeMap<Id, Site>,
}

impl Sites {
    pub(crate) fn insert(&mut self, location: &'static Location<'static>, slot: Id) {
        let Some(sources) = SOURCES.get() else { return };
        let file = location.file();
        // Cargo usually supplies src/... in the binary crate. An absolute
        // name is also possible with a custom rustc invocation.
        let sources = sources.lock().unwrap();
        let relative = file
            .strip_prefix(sources.root)
            .and_then(|path| path.strip_prefix(std::path::MAIN_SEPARATOR))
            .unwrap_or_else(|| file.strip_prefix("./").unwrap_or(file));
        let Ok(index) = sources
            .files
            .binary_search_by_key(&relative, |&(name, _)| name)
        else {
            return;
        };
        let site = (sources.files[index].0, location.line(), location.column());
        drop(sources);
        self.register(site, slot);
    }

    fn register(&mut self, site: Site, slot: Id) {
        let ids = self.slots.entry(site).or_default();
        if ids.is_empty() {
            *REGISTRY.lock().unwrap().live.entry(site).or_default() += 1;
        }
        ids.insert(slot);
        let previous = self.locations.insert(slot, site);
        debug_assert!(previous.is_none());
    }

    pub(crate) fn remove(&mut self, slot: Id) {
        #[cfg(target_os = "linux")]
        self.rules.remove(slot);
        if let Some(site) = self.locations.remove(&slot) {
            let ids = self.slots.get_mut(&site).unwrap();
            ids.remove(&slot);
            if ids.is_empty() {
                self.slots.remove(&site);
                REGISTRY.lock().unwrap().release(site);
            }
        }
    }

    pub(crate) fn remove_family(&mut self, family: u32) {
        #[cfg(target_os = "linux")]
        self.rules.remove_family(family);
        let first = id(family, 0);
        while let Some((&slot, _)) = self.locations.range(first..).next() {
            if fam_of(slot) != family {
                break;
            }
            self.remove(slot);
        }
    }

    pub(super) fn affected(&self, since: u64) -> Option<Vec<Id>> {
        let registry = REGISTRY.lock().unwrap();
        if since < FULL.load(Ordering::Acquire) {
            return None;
        }
        let mut roots = Vec::new();
        for (site, &version) in &registry.edited {
            if version > since
                && let Some(slots) = self.slots.get(site)
            {
                roots.extend(slots);
            }
        }
        Some(roots)
    }
}

impl Registry {
    fn release(&mut self, site: Site) {
        let count = self.live.get_mut(&site).unwrap();
        *count -= 1;
        if *count == 0 {
            self.live.remove(&site);
            self.edited.remove(&site);
        }
    }
}

impl Drop for Sites {
    fn drop(&mut self) {
        if self.slots.is_empty() {
            return;
        }
        let mut registry = REGISTRY.lock().unwrap();
        for &site in self.slots.keys() {
            registry.release(site);
        }
    }
}

#[cfg(test)]
#[path = "topology.rs"]
mod tests;
