//! Residue islands (`FRAMEWORK.md` §4.4.1): subtrees an ordered frame leaves
//! to keru's depth-first solver.
//!
//! An island is the subtree under a grid by column width, root included. A
//! width grid's column count reads its own width, so its content height
//! reads its width through its items: a read the static visit sequence
//! cannot order item by item. From outside, though, the island is a leaf
//! whose content size across its columns reads its size along them, like a
//! wrapping paragraph (`grammar_locality::reads_into_subtrees`: nothing
//! outside a subtree reads into it except through its root). So:
//!
//! - **Certification** sees each root as such a leaf (`Islands::view`): no
//!   children, content measured height-for-width (or width-for-height for a
//!   grid laid along Y). The island's rows other than the root have no
//!   live slots in the plan.
//! - **Evaluation**: when the static sequence reaches one of a root's
//!   slots, every slot of its island is marked unsolved and the slot is
//!   demanded from the depth-first solver (`Solve::solve_slot`), which reads
//!   the region's slots the sequence has computed by then. After a pass,
//!   when every slot the island reads outside itself is computed, the
//!   island is evaluated as the full solve evaluates a tree: reset, then the
//!   sizing pass from its root (`sizing_pass::solve_subtree`), which reaches
//!   fill items through their parent's fill pass.
//! - **Edits** inside an island queue its root.
//!
//! The leaf view is the abstraction the design's first obligation states:
//! its reads must cover what the island reaches outside itself. It is
//! checked against the scheduler (`tests/ordered_grids.rs`), not proved.

use alloc::collections::BTreeMap;
#[allow(unused_imports)]
use alloc::vec::Vec;
use crate::{Axis, ChildrenLayout, ContentMeasure, LayoutParams, MainAxisCellSize};

use super::{Node, ParamsColumn};

#[derive(Debug, Default)]
pub(super) struct Islands {
    /// Each island's rows, its root first.
    rows: Vec<Vec<usize>>,
    /// The island of each row in one.
    of: BTreeMap<usize, usize>,
    /// The roots as certification sees them.
    view: BTreeMap<usize, LayoutParams>,
}

/// Whether `params` lays its children out by column width.
fn by_width(params: &LayoutParams) -> Option<Axis> {
    match params.children_layout {
        ChildrenLayout::Grid { columns: MainAxisCellSize::Width(_) | MainAxisCellSize::FitWidth(_), main_axis, spacing_x: _, spacing_y: _, backfill: _, lanes: _ } => Some(main_axis),
        _ => None,
    }
}

impl Islands {
    pub(super) fn clear(&mut self) {
        self.rows.clear();
        self.of.clear();
        self.view.clear();
    }

    pub(super) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The islands of a frame whose rows come parents first: each grid by
    /// column width outside every island roots one.
    pub(super) fn find(&mut self, rows: impl Iterator<Item = usize>, nodes: &[Option<Node>], params: &ParamsColumn) {
        self.clear();
        for row in rows {
            let parent = nodes[row].and_then(Node::parent);
            if let Some(&island) = parent.and_then(|p| self.of.get(&p)) {
                self.rows[island].push(row);
                self.of.insert(row, island);
            } else if let Some(main) = by_width(&params[row]) {
                let island = self.rows.len();
                self.rows.push(alloc::vec![row]);
                self.of.insert(row, island);
                let measure = if main == Axis::X { ContentMeasure::HeightForWidth } else { ContentMeasure::WidthForHeight };
                self.view.insert(row, LayoutParams { children_layout: ChildrenLayout::Free, content_measure: measure, ..params[row] });
            }
        }
    }

    /// The root's parameters as certification sees them.
    pub(super) fn view(&self, row: usize) -> Option<&LayoutParams> {
        self.view.get(&row)
    }

    pub(super) fn is_root(&self, row: usize) -> bool {
        self.view.contains_key(&row)
    }

    /// Whether the row lies inside an island, below its root.
    pub(super) fn is_interior(&self, row: usize) -> bool {
        self.of.contains_key(&row) && !self.is_root(row)
    }

    /// The root of the row's island.
    pub(super) fn root_of(&self, row: usize) -> Option<usize> {
        self.of.get(&row).map(|&island| self.rows[island][0])
    }

    /// The rows of the island rooted at `root`.
    pub(super) fn rows_of(&self, root: usize) -> &[usize] {
        self.of.get(&root).map_or(&[], |&island| &self.rows[island][..])
    }

    /// Every island's rows.
    pub(super) fn all(&self) -> impl Iterator<Item = &[usize]> {
        self.rows.iter().map(|rows| &rows[..])
    }
}
