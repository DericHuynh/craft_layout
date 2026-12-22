//! Native development rules. No host references, Rust closures or drop glue
//! cross the module boundary. A graph adopts one immutable table per flush.
use super::native;
use crate::{Brand, Cx, Derived, Id, Mode, fam_of, id};
use core::sync::atomic::{AtomicU64, Ordering};
use std::collections::{BTreeMap, BTreeSet};
use std::prelude::v1::*;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

mod compiler;
mod watch;
pub use watch::Watcher;

/// A stable operation ID, logical schema and two named scalar parameters.
/// The final argument is the normal, statically compiled implementation.
pub struct Rule {
    id: &'static str,
    schema: u64,
    name: &'static str,
    args: [&'static str; 2],
    original: fn(u64, u64) -> u64,
}

impl Rule {
    /// Declare once as a static. Increase the schema and restart when the
    /// meaning of either parameter or the result changes.
    pub const fn new(
        id: &'static str,
        schema: u64,
        name: &'static str,
        args: [&'static str; 2],
        original: fn(u64, u64) -> u64,
    ) -> Self {
        Self {
            id,
            schema,
            name,
            args,
            original,
        }
    }
}

struct Module {
    generation: u64,
    // This handle must outlive every function pointer, including those
    // cloned into an in-flight operation or cached by a sleeping graph.
    _library: libloading::Library,
    functions: Vec<extern "C" fn(u64, u64) -> u64>,
}

/// A callable from one generation. Cloning pins that generation until drop.
#[derive(Clone)]
pub struct Function {
    rule: &'static Rule,
    loaded: Option<(Arc<Module>, usize)>,
}

impl Function {
    /// Call the pure scalar rule. Only the host constructs this handle.
    #[inline]
    pub fn call(&self, first: u64, second: u64) -> u64 {
        match &self.loaded {
            Some((module, slot)) => (module.functions[*slot])(first, second),
            None => (self.rule.original)(first, second),
        }
    }

    /// Zero denotes the statically linked implementation.
    pub fn generation(&self) -> u64 {
        self.loaded.as_ref().map_or(0, |(m, _)| m.generation)
    }
}

impl PartialEq for Function {
    fn eq(&self, other: &Self) -> bool {
        core::ptr::eq(self.rule, other.rule) && self.generation() == other.generation()
    }
}

type Table = BTreeMap<&'static str, Function>;
static REVISION: AtomicU64 = AtomicU64::new(0);
static NEXT: AtomicU64 = AtomicU64::new(1);
static HUB: Mutex<Hub> = Mutex::new(Hub {
    table: None,
    owners: BTreeMap::new(),
    retired: Vec::new(),
});

struct Hub {
    table: Option<Arc<Table>>,
    owners: BTreeMap<&'static str, u64>,
    retired: Vec<Weak<Module>>,
}

impl Hub {
    fn replace(&mut self, table: Table) {
        self.table = Some(Arc::new(table));
        REVISION.fetch_add(1, Ordering::Release);
    }
}

/// Measurements for one successfully prepared and published rule module.
/// Graph adoption happens on each host's next outer flush.
#[derive(Debug)]
pub struct Report {
    /// How many modules were published before it, and itself.
    pub generation: u64,
    /// The module's size.
    pub bytes: u64,
    /// How long it took to compile.
    pub build: Duration,
    /// How long it took to load.
    pub load: Duration,
}

struct Session {
    id: u64,
    rules: Vec<&'static Rule>,
    parent: u64,
}

impl Session {
    fn reserve(rules: &[&'static Rule]) -> Result<Self, String> {
        let mut hub = HUB.lock().unwrap();
        let mut ids = BTreeSet::new();
        let mut names = BTreeSet::new();
        if rules.is_empty() {
            return Err("a rule module needs at least one export".into());
        }
        for rule in rules {
            if rule.id.is_empty()
                || !ids.insert(rule.id)
                || !names.insert(rule.name)
                || hub.owners.contains_key(rule.id)
            {
                return Err(std::format!("duplicate or invalid rule {}", rule.id));
            }
        }
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        for rule in rules {
            hub.owners.insert(rule.id, id);
        }
        Ok(Self {
            id,
            rules: rules.to_vec(),
            parent: 0,
        })
    }

    fn publish(&mut self, generation: u64, build: compiler::Build) -> Result<Report, String> {
        let mut hub = HUB.lock().unwrap();
        let mut table = hub.table.as_deref().cloned().unwrap_or_default();
        if generation <= self.parent
            || self.rules.len() != build.functions.len()
            || self.rules.iter().any(|rule| {
                hub.owners.get(rule.id) != Some(&self.id)
                    || table.get(rule.id).map_or(0, Function::generation) != self.parent
            })
        {
            return Err("stale or incomplete module".into());
        }
        // A forgotten window or future can hold a mapping indefinitely.
        // Stop accepting edits before allowing unbounded retained code.
        hub.retired.retain(|module| module.strong_count() > 0);
        if hub.retired.len() >= 64 {
            return Err("64 rule generations still live, restart the development host".into());
        }
        let module = Arc::new(Module {
            generation,
            _library: build.library,
            functions: build.functions,
        });
        if let Some((old, _)) = table
            .get(self.rules[0].id)
            .and_then(|entry| entry.loaded.as_ref())
        {
            hub.retired.push(Arc::downgrade(old));
        }
        for (slot, &rule) in self.rules.iter().enumerate() {
            table.insert(
                rule.id,
                Function {
                    rule,
                    loaded: Some((module.clone(), slot)),
                },
            );
        }
        self.parent = generation;
        hub.replace(table);
        Ok(Report {
            generation,
            bytes: build.bytes,
            build: build.build,
            load: build.load,
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let mut hub = HUB.lock().unwrap();
        let mut table = hub.table.as_deref().cloned().unwrap_or_default();
        let mut changed = false;
        let retiring = table
            .get(self.rules[0].id)
            .and_then(|entry| entry.loaded.as_ref())
            .map(|(module, _)| Arc::downgrade(module));
        for rule in &self.rules {
            if hub.owners.get(rule.id) == Some(&self.id) {
                hub.owners.remove(rule.id);
                changed |= table.remove(rule.id).is_some();
            }
        }
        if changed {
            if let Some(retiring) = retiring {
                hub.retired.push(retiring);
            }
            hub.replace(table);
            drop(hub);
            native::wake();
        }
    }
}

pub(super) struct Bindings {
    seen: u64,
    table: Option<Arc<Table>>,
    slots: BTreeMap<Id, &'static Rule>,
}

impl Default for Bindings {
    fn default() -> Self {
        let mut bindings = Self {
            seen: 0,
            table: None,
            slots: BTreeMap::new(),
        };
        bindings.advance();
        bindings
    }
}

impl Bindings {
    fn lookup(&self, rule: &'static Rule) -> Function {
        if let Some(entry) = self.table.as_ref().and_then(|map| map.get(rule.id)) {
            assert!(
                core::ptr::eq(rule, entry.rule),
                "conflicting rule declarations for {}",
                rule.id
            );
            return entry.clone();
        }
        Function { rule, loaded: None }
    }

    pub(super) fn remove(&mut self, slot: Id) {
        self.slots.remove(&slot);
    }

    pub(super) fn remove_family(&mut self, family: u32) {
        while let Some((&slot, _)) = self.slots.range(id(family, 0)..).next() {
            if fam_of(slot) != family {
                break;
            }
            self.remove(slot);
        }
    }

    pub(super) fn advance(&mut self) -> Vec<Id> {
        if self.seen == REVISION.load(Ordering::Acquire) {
            return Vec::new();
        }
        let hub = HUB.lock().unwrap();
        self.seen = REVISION.load(Ordering::Relaxed);
        let next = hub.table.clone();
        drop(hub);
        let old = core::mem::replace(&mut self.table, next);
        let mut changed = Vec::new();
        for (&slot, rule) in &self.slots {
            let before = old.as_ref().and_then(|m| m.get(rule.id));
            let after = self.table.as_ref().and_then(|m| m.get(rule.id));
            if before != after {
                changed.push(slot);
            }
        }
        changed
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// A tracked function. Read it like any other cell. All dependent
    /// derivations, effects and async inputs follow ordinary Planes rules.
    /// Always declare each logical ID with one static Rule.
    pub fn rule(&mut self, rule: &'static Rule) -> Derived<Function, B> {
        let cell = self.derive_in(move |cx| cx.gr().code_sites.rules.lookup(rule));
        self.g
            .get_mut()
            .code_sites
            .rules
            .slots
            .insert(cell.id, rule);
        cell
    }
}
