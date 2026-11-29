#![allow(dead_code)]

mod browser;
mod cad;
mod compositor;
mod craft_layout_helpers;
mod owned_adapter;

use harness_common::pangui_template::{self, LayoutNode};
use harness_common::{NodeOutput, Solver, extent};
use craft_layout::{BatchLayoutStats, LayoutTree, NodeId, TreeError, Xy, measure_monospace_text};
use craft_layout_helpers::CraftLayoutTree;
use owned_adapter::OwnedCraftLayoutTree;

struct Dense(CraftLayoutTree);
struct Owned(OwnedCraftLayoutTree, bool);
struct Real(Case, bool);

fn output(edges: impl IntoIterator<Item = [u32; 4]>) -> Vec<NodeOutput> {
    edges
        .into_iter()
        .map(|bits| NodeOutput(Some(bits), 0))
        .collect()
}

impl Solver for Dense {
    fn solve(&mut self) {
        self.0.compute_layout();
    }

    fn output(&self) -> Vec<NodeOutput> {
        output(self.0.rectangle_bits())
    }
}

/// Snapshots built with the `legacy` feature predate the removal of the owned
/// full solver. Their batch entry shared that solver's first pass, so a first
/// solve reported no batch work. Every current frame runs on the batch
/// scheduler, so the first solve captures the dependency graph.
fn check_first(stats: BatchLayoutStats) {
    #[cfg(feature = "legacy")]
    assert_eq!(stats, BatchLayoutStats::default(), "unexpected first Batch statistics");
    #[cfg(not(feature = "legacy"))]
    assert!(stats.rebuilt_graph, "first solve did not capture a graph: {stats:?}");
}

/// The owned full solver, which only `legacy` snapshots still have.
fn owned_full<R>(_solve: impl FnOnce() -> R) {
    #[cfg(feature = "legacy")]
    std::hint::black_box(_solve());
    #[cfg(not(feature = "legacy"))]
    panic!("this build has no owned full solver; compare its batch mode instead");
}

impl Solver for Owned {
    fn solve(&mut self) {
        if self.1 {
            check_first(self.0.compute_batch().unwrap());
        } else {
            #[cfg(feature = "legacy")]
            owned_full(|| self.0.compute_owned());
            #[cfg(not(feature = "legacy"))]
            owned_full(|| ());
        }
    }

    fn output(&self) -> Vec<NodeOutput> {
        output(self.0.rectangle_bits())
    }
}

impl Solver for Real {
    fn solve(&mut self) {
        if self.1 {
            check_first(self.0.layout_batch());
        } else {
            #[cfg(feature = "legacy")]
            owned_full(|| self.0.layout_owned());
            #[cfg(not(feature = "legacy"))]
            owned_full(|| ());
        }
    }

    fn output(&self) -> Vec<NodeOutput> {
        assert!(
            self.0.tree.warnings().is_empty(),
            "{} warnings",
            self.0.name
        );
        let mut result = Vec::new();
        let mut pending = vec![self.0.tree.root()];
        while let Some(id) = pending.pop() {
            let rect = match self.0.tree.layout(&id) {
                Ok(rect) => {
                    let edges = [rect.x[0], rect.x[1], rect.y[0], rect.y[1]];
                    assert!(edges.iter().all(|edge| edge.is_finite()));
                    Some(edges.map(f32::to_bits))
                }
                Err(TreeError::LayoutUnavailable) => None,
                Err(error) => panic!("{id:?}: {error}"),
            };
            let first = pending.len();
            pending.extend(self.0.tree.children(&id).unwrap().map(NodeId::from));
            pending[first..].reverse();
            result.push(NodeOutput(rect, pending.len() - first));
        }
        result
    }
}

pub fn owned(template: &LayoutNode, mode: bool) -> Box<dyn Solver> {
    let tree = OwnedCraftLayoutTree::new(template, extent(template.width), extent(template.height))
        .unwrap();
    Box::new(Owned(tree, mode))
}

pub fn dense(template: &LayoutNode) -> Box<dyn Solver> {
    let tree =
        CraftLayoutTree::new(template, extent(template.width), extent(template.height)).unwrap();
    Box::new(Dense(tree))
}

fn cases() -> impl Iterator<Item = Case> {
    browser::cases()
        .into_iter()
        .chain(cad::cases())
        .chain(compositor::cases())
}

pub fn real(name: &str, batch: bool) -> Box<dyn Solver> {
    Box::new(Real(cases().find(|case| case.name == name).unwrap(), batch))
}

pub fn names() -> Vec<&'static str> {
    cases().map(|case| case.name).collect()
}

type Edit = dyn FnMut(&mut LayoutTree<String>, usize) -> Xy<f32>;

struct Case {
    name: &'static str,
    period: usize,
    tree: LayoutTree<String>,
    viewport: Xy<f32>,
    edit: Box<Edit>,
}

impl Case {
    fn layout_batch(&mut self) -> BatchLayoutStats {
        #[cfg(feature = "legacy")]
        let result = self.tree.solve_layout_batch_with_measure(self.viewport, measure_monospace_text);
        #[cfg(not(feature = "legacy"))]
        let result = self.tree.solve_layout_with_measure(self.viewport, measure_monospace_text);
        result.unwrap_or_else(|error| panic!("{} batch layout: {error}", self.name))
    }

    #[cfg(feature = "legacy")]
    fn layout_owned(&mut self) -> craft_layout::IncrementalRelayoutOutcome {
        self.tree.solve_layout_with_measure(self.viewport, measure_monospace_text)
    }
}
