//! Long stacks keep their children's extents summed (`docs/history/FRAMEWORK.md` §5.3,
//! F3): a sum tree per stack and axis, in layout units, so the stack's
//! content size (`sizing_finish::intrinsic::fit_stack`) reads the total in
//! O(1) and a child's change costs O(log n), not a scan of every child.
//!
//! The sum is of each child's contribution by the kernel's own step
//! (`solve::stack_child_units`), so it is the scan's value. A fraction among
//! the children makes the total unavailable (the fit iterates them).
//!
//! The tree keeps the children in their order (`docs/history/FRAMEWORK.md` §6.1), so its
//! prefixes are offsets along the stack (`child_at`): a new child goes after
//! its previous sibling, and a reorder drops the parent's trees, built again
//! in the new order by the next scan.
//!
//! When it is kept: in ordered frames, from a stack's first scan with at
//! least `SUMMED_FROM` children. A child's entry follows every slot of the
//! child the sweep computes; splices insert and remove entries; anything
//! else that could change a contribution without a slot (a margin edit,
//! visibility) drops the tree, which the next scan builds again.

use alloc::collections::BTreeMap;
use crate::sum_tree::{SumTree, Summary};
use crate::sizing_finish::intrinsic::StackContribution as Contribution;

/// A stack is summed from this many children (D3).
pub(super) const SUMMED_FROM: usize = 32;

/// A child's contribution: its units, or a fraction.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Units {
    units: i128,
    fractions: u32,
    /// How many children: the gaps between them.
    count: u32,
}

impl Summary for Units {
    const ZERO: Self = Units { units: 0, fractions: 0, count: 0 };
    fn add(self, other: Self) -> Self {
        Units { units: self.units + other.units, fractions: self.fractions + other.fractions, count: self.count + other.count }
    }
}

impl Units {
    pub(super) fn of(contribution: Contribution) -> Self {
        match contribution {
            Contribution::OutOfFlow => Units::ZERO,
            Contribution::Units(units) => Units { units, fractions: 0, count: 1 },
            Contribution::Fraction => Units { units: 0, fractions: 1, count: 1 },
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct StackSums {
    trees: BTreeMap<(usize, bool), SumTree<Units>>,
    /// Per row: bit 0 when summed across, bit 1 when summed down; what
    /// `has` reads, so the sweep's test per slot is a load.
    summed: alloc::vec::Vec<u8>,
}

impl core::fmt::Debug for SumTree<Units> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "SumTree({} items)", self.len())
    }
}

impl StackSums {
    pub(super) fn is_empty(&self) -> bool { self.trees.is_empty() }

    pub(super) fn clear(&mut self) { self.trees.clear(); self.summed.clear(); }

    /// The children in the tree's order (checked against the links in
    /// debug builds).
    #[cfg(debug_assertions)]
    pub(super) fn order(&self, row: usize, vertical: bool) -> Option<alloc::vec::Vec<u32>> {
        Some(self.trees.get(&(row, vertical))?.ids())
    }

    /// The child an offset along the stack falls in, from the start of its
    /// first child, in units, with `spacing` units between children: the
    /// first child whose extent and the gap after it reach past the offset
    /// (a gap belongs to the child before it). `None` past the last child,
    /// with a fraction among them, or when the stack is not summed.
    pub(super) fn child_at(&self, row: usize, vertical: bool, offset: i128, spacing: i128) -> Option<usize> {
        let tree = self.trees.get(&(row, vertical))?;
        if tree.total().fractions != 0 {
            return None;
        }
        let (index, _) = tree.seek(|through| through.units + spacing * i128::from(through.count) > offset)?;
        tree.id_at(index).map(|id| id as usize)
    }

    fn mark(&mut self, row: usize, vertical: bool, on: bool) {
        if row >= self.summed.len() {
            if !on { return; }
            self.summed.resize(row + 1, 0);
        }
        let bit = 1u8 << u8::from(vertical);
        if on { self.summed[row] |= bit } else { self.summed[row] &= !bit }
    }

    /// The stack's fixed extent in units, if summed and fraction-free.
    pub(super) fn total(&self, row: usize, vertical: bool) -> Option<i128> {
        let total = self.trees.get(&(row, vertical))?.total();
        (total.fractions == 0).then_some(total.units)
    }

    #[inline]
    pub(super) fn has(&self, row: usize, vertical: bool) -> bool {
        self.summed.get(row).is_some_and(|&bits| bits & (1u8 << u8::from(vertical)) != 0)
    }

    /// Whether any of `row`'s axes is summed.
    #[inline]
    pub(super) fn has_any(&self, row: usize) -> bool {
        self.summed.get(row).is_some_and(|&bits| bits != 0)
    }

    /// Forget `row`'s trees.
    pub(super) fn drop_row(&mut self, row: usize) {
        if !self.has_any(row) { return; }
        self.trees.remove(&(row, false));
        self.trees.remove(&(row, true));
        self.summed[row] = 0;
    }

    /// Sum `parent`'s children along `vertical`.
    pub(super) fn build(&mut self, parent: usize, vertical: bool, children: impl Iterator<Item = (usize, Contribution)>) {
        let mut tree = SumTree::new();
        for (child, contribution) in children {
            let at = tree.len();
            tree.insert(at, child as u32, Units::of(contribution));
        }
        self.trees.insert((parent, vertical), tree);
        self.mark(parent, vertical, true);
    }

    /// `child`'s contribution to `parent`'s sum along `vertical` is now
    /// this. A child the tree does not hold drops it: where it goes is not
    /// known here (`insert_after` knows).
    pub(super) fn set(&mut self, parent: usize, vertical: bool, child: usize, contribution: Contribution) {
        if !self.has(parent, vertical) { return; }
        let Some(tree) = self.trees.get_mut(&(parent, vertical)) else { return };
        let units = Units::of(contribution);
        if tree.contains(child as u32) {
            if tree.get(child as u32) != Some(units) {
                tree.update(child as u32, units);
            }
        } else {
            self.trees.remove(&(parent, vertical));
            self.mark(parent, vertical, false);
        }
    }

    /// A new `child` of `parent`, after its sibling `after` (first when
    /// `None`). A tree that does not hold `after` is dropped.
    pub(super) fn insert_after(&mut self, parent: usize, vertical: bool, child: usize, after: Option<usize>, contribution: Contribution) {
        let Some(tree) = self.trees.get_mut(&(parent, vertical)) else { return };
        if tree.contains(child as u32) {
            return self.set(parent, vertical, child, contribution);
        }
        let at = match after {
            None => Some(0),
            Some(sibling) => tree.index_of(sibling as u32).map(|i| i + 1),
        };
        match at {
            Some(at) => tree.insert(at, child as u32, Units::of(contribution)),
            None => {
                self.trees.remove(&(parent, vertical));
                self.mark(parent, vertical, false);
            }
        }
    }

    /// `child` left `parent`.
    pub(super) fn remove(&mut self, parent: usize, child: usize) {
        if !self.has_any(parent) { return; }
        for vertical in [false, true] {
            if let Some(tree) = self.trees.get_mut(&(parent, vertical)) {
                tree.remove(child as u32);
            }
        }
    }
}
