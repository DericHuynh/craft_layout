//! Development-only metadata and snapshots. A report follows the graph's
//! subscriptions. There is no second dependency graph to keep consistent.
use super::*;
use alloc::{collections::VecDeque, string::String};
use core::{fmt, panic::Location};

/// A (family, slot) coordinate, as in [`Cx::running_sources`]. Local to a
/// graph and reusable after disposal. Does not grant access to a value.
pub type CellId = (u32, u32);

fn coordinates(x: Id) -> CellId {
    (fam_of(x), slot_of(x))
}

/// A cell or effect whose dependencies can be inspected. An effect may
/// be inspected even though it is not a value that callers can read.
pub trait DiagnosticTarget<B: Brand>: Copy {
    #[doc(hidden)]
    fn diagnostic_id<M: Mode>(self, cx: &Cx<M, B>) -> u64;
}

macro_rules! targets {
    ($($name:ident),*) => {$(
        impl<T, B: Brand, C: Brand> DiagnosticTarget<C> for $name<T, B> where B: Under<C> {
            fn diagnostic_id<M: Mode>(self, cx: &Cx<M, C>) -> u64 { self.of(cx) }
        }
    )*};
}
targets!(Input, State, Derived, Writable, Async);

impl<B: Brand> DiagnosticTarget<B> for Effect<B> {
    fn diagnostic_id<M: Mode>(self, cx: &Cx<M, B>) -> u64 {
        B::check(self.stamp, cx.root_id());
        #[cfg(feature = "std")]
        if cx.gr().running == PAR {
            par::conflict()
        }
        let fam = &cx.gr().fams[fam_of(self.id) as usize];
        let s = slot_of(self.id);
        assert!(
            fam.made.0.get(s as usize) == Some(&self.made) && !fam.marks.get(DEAD, s),
            "cannot inspect a disposed effect"
        );
        self.id
    }
}

#[derive(Default)]
pub(super) struct Diagnostics {
    clock: u64,
    cells: BTreeMap<Id, Metadata>,
}

struct Metadata {
    name: Option<String>,
    created_at: &'static Location<'static>,
    last_change: u64,
}

impl Diagnostics {
    #[track_caller]
    pub(super) fn created(&mut self, x: Id, name: Option<String>) {
        self.cells.insert(
            x,
            Metadata {
                name,
                created_at: Location::caller(),
                last_change: 0,
            },
        );
    }

    pub(super) fn name(&self, x: Id) -> Option<&str> {
        self.cells.get(&x)?.name.as_deref()
    }

    pub(super) fn forget(&mut self, x: Id) {
        self.cells.remove(&x);
    }

    pub(super) fn changed(&mut self, x: Id) {
        if let Some(meta) = self.cells.get_mut(&x) {
            self.clock += 1;
            meta.last_change = self.clock;
        }
    }
}

/// Marks a position in one graph's notifications. Multiple checkpoints can
/// coexist. Keeping one does not retain old cells or the graph.
#[derive(Debug, Clone, Copy)]
pub struct Checkpoint {
    root: u64,
    clock: u64,
}

/// The graph's current knowledge of a slot, without refreshing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DependencyState {
    /// Up to date.
    Clean,
    /// A direct input changed, or the rule has yet to run.
    Dirty,
    /// An indirect input changed. A dependency's equality check might stop it.
    Check,
    /// Its rule is running.
    Computing,
    /// Disposed.
    Retired,
}

/// One node of a [`DependencyReport`]. Contains no application values.
#[derive(Debug, Clone)]
pub struct Dependency {
    /// What sort of cell it is, and of what type.
    pub kind: String,
    /// The name [`Cx::label`] gave it.
    pub name: Option<String>,
    /// Where it was made.
    pub created_at: Option<&'static Location<'static>>,
    /// Whether it is up to date.
    pub state: DependencyState,
    /// `Some(true)` if the graph reported a change after the checkpoint.
    /// `None` without a checkpoint and for internal slots without metadata.
    pub changed: Option<bool>,
    /// All direct subscriptions at the time of the snapshot.
    pub sources: Vec<CellId>,
    /// First reader on a shortest path back to the requested target.
    via: Option<CellId>,
}

/// Owned, deduplicated snapshot of a target and its transitive dependencies.
/// Format with `{}` for a compact adjacency list, or inspect [`Self::nodes`].
#[derive(Debug, Clone)]
pub struct DependencyReport {
    /// The cell asked about.
    pub target: CellId,
    /// It and every cell it depends on, directly or not.
    pub nodes: BTreeMap<CellId, Dependency>,
}

impl DependencyReport {
    /// A shortest dependency path, target first. Returns `None` if the
    /// source was not among this target's subscriptions.
    pub fn path_to(&self, source: CellId) -> Option<Vec<CellId>> {
        let mut path = Vec::new();
        let mut at = source;
        loop {
            if path.len() >= self.nodes.len() {
                return None;
            }
            path.push(at);
            if at == self.target {
                break;
            }
            at = self.nodes.get(&at)?.via?;
        }
        path.reverse();
        Some(path)
    }
}

impl fmt::Display for DependencyReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (family, slot) = self.target;
        writeln!(f, "Dependencies of [{family}:{slot}]")?;
        for (&(family, slot), node) in &self.nodes {
            write!(f, "[{family}:{slot}] {}", node.kind)?;
            if let Some(name) = &node.name {
                write!(f, " {name}")?;
            }
            write!(f, " {:?}", node.state)?;
            if node.changed == Some(true) {
                write!(f, " changed")?;
            }
            if let Some(site) = node.created_at {
                write!(f, " at {site}")?;
            }
            if !node.sources.is_empty() {
                write!(f, " <-")?;
                for (family, slot) in &node.sources {
                    write!(f, " [{family}:{slot}]")?;
                }
            }
            writeln!(f)?;
        }
        Ok(())
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// Give a cell or effect a diagnostic name. Model fields are named
    /// automatically. Names are discarded on disposal.
    pub fn label(&mut self, h: impl DiagnosticTarget<B>, name: impl Into<String>) {
        let x = h.diagnostic_id(self);
        let meta = self
            .g
            .get_mut()
            .diagnostics
            .cells
            .get_mut(&x)
            .expect("cannot label a disposed cell");
        meta.name = Some(name.into());
    }

    /// The coordinates of a cell in a dependency report for this graph.
    pub fn cell_id(&self, h: impl DiagnosticTarget<B>) -> CellId {
        coordinates(h.diagnostic_id(self))
    }

    /// Start a change comparison, without refreshing the graph.
    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            root: self.root_id(),
            clock: self.gr().diagnostics.clock,
        }
    }

    /// Inspect the target's last subscriptions, recursively, without running
    /// rules or subscribing the caller. A never-read lazy rule has no edges.
    pub fn explain(&self, h: impl DiagnosticTarget<B>) -> DependencyReport {
        self.snapshot_dependencies(h.diagnostic_id(self), None)
    }

    /// Like [`Self::explain`], marking nodes that signalled changes since
    /// `start`. Includes first evaluations and mutable access. Equality
    /// cutoffs suppress notifications. This describes the *current* graph,
    /// not a history of edges a conditional rule has already dropped.
    pub fn explain_since(
        &self,
        h: impl DiagnosticTarget<B>,
        start: Checkpoint,
    ) -> DependencyReport {
        assert_eq!(
            self.root_id(),
            start.root,
            "checkpoint belongs to another graph"
        );
        self.snapshot_dependencies(h.diagnostic_id(self), Some(start))
    }

    fn snapshot_dependencies(&self, x: Id, start: Option<Checkpoint>) -> DependencyReport {
        let g = self.gr();
        // A worker can be changing another slot's marks. Retry outside
        // the parallel pass, like other operations requiring serial access.
        #[cfg(feature = "std")]
        if g.running == PAR {
            par::conflict()
        }
        let mut nodes = BTreeMap::new();
        let mut queue = VecDeque::from([(x, None)]);
        while let Some((x, via)) = queue.pop_front() {
            let key @ (family, slot) = coordinates(x);
            let alloc::collections::btree_map::Entry::Vacant(entry) = nodes.entry(key) else {
                continue;
            };
            let fam = g.fams.0.get(family as usize).expect("invalid cell family");
            let state = if slot as usize >= fam.readers.len() || fam.marks.get(DEAD, slot) {
                DependencyState::Retired
            } else if fam.marks.get(COMPUTING, slot) {
                DependencyState::Computing
            } else if fam.marks.get(DIRTY, slot) {
                DependencyState::Dirty
            } else if fam.marks.get(CHECK, slot) {
                DependencyState::Check
            } else {
                DependencyState::Clean
            };
            let mut sources = Vec::new();
            if state != DependencyState::Retired && (slot as usize) < fam.sources.len() {
                for &source in Self::sources_of(g, x) {
                    sources.push(coordinates(source));
                    queue.push_back((source, Some(key)));
                }
            }
            let meta = g.diagnostics.cells.get(&x);
            entry.insert(Dependency {
                kind: alloc::format!("{:?}", fam.kind),
                name: meta.and_then(|m| m.name.clone()),
                created_at: meta.map(|m| m.created_at),
                state,
                changed: meta
                    .zip(start)
                    .map(|(m, start)| m.last_change > start.clock),
                sources,
                via,
            });
        }
        DependencyReport {
            target: coordinates(x),
            nodes,
        }
    }
}
