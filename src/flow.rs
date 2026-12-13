#[allow(unused_imports)]
use crate::units::Lu;
use crate::*;

#[inline]
pub(crate) fn margins(params: &LayoutParams, axis: Axis) -> [Lu; 2] {
    params.item.margin[axis].map(Margin::length)
}

pub(crate) use crate::place::stack_line::with_margin;

#[path = "wrap_lines.rs"]
pub(crate) mod wrap_lines;
use wrap_lines::{LineModel, LineSource};
#[path = "wrap_metrics.rs"]
pub(crate) mod wrap_metrics;

pub(crate) struct SolverLine<'a, T: ?Sized, const MARKS_READY: bool> {
    tree: &'a T,
    axis: Axis,
    spacing: Lu,
}

impl<T: ?Sized, const MARKS_READY: bool> Clone for SolverLine<'_, T, MARKS_READY> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: ?Sized, const MARKS_READY: bool> Copy for SolverLine<'_, T, MARKS_READY> {}

impl<'a, T: ?Sized, const MARKS_READY: bool> SolverLine<'a, T, MARKS_READY> {
    #[inline(always)]
    pub(crate) fn new(tree: &'a T, axis: Axis, spacing: Lu) -> Self {
        Self { tree, axis, spacing }
    }
}

impl<T: Solve + ?Sized, const MARKS_READY: bool> LineModel for SolverLine<'_, T, MARKS_READY> {
    type Id = T::NodeId;
    type Metric = Lu;
}

impl<T: Solve + ?Sized, const MARKS_READY: bool> LineSource for SolverLine<'_, T, MARKS_READY> {
    #[inline]
    fn in_flow(&self, child: Self::Id) -> bool {
        let params = self.tree.node_layout_params(child);
        !params.node.disabled && !params.item.free_placement
    }

    #[inline]
    fn marked(&self, child: Self::Id) -> bool {
        MARKS_READY && self.tree.node_layout_data(child).flags.starts_wrap_line()
    }

    #[inline]
    fn fills(&self, child: Self::Id) -> bool {
        // `sizing_child` maps the parent's axis to the child's own.
        self.tree.any_size_is_fill(child, self.axis)
    }

    #[inline]
    fn sibling(&self, child: Self::Id) -> Option<Self::Id> {
        self.tree.next_sibling(child)
    }

    #[inline]
    fn extent(&self, child: Self::Id, base: bool) -> Lu {
        // Its size as the line sees it (its own axis, or its footprint);
        // its margins on the line's.
        let size = if base {
            self.tree.wrap_fill_base(child, self.axis)
        } else {
            self.tree.seen_final(child, self.axis)
        };
        let [start, end] = margins(self.tree.node_layout_params(child), self.axis);
        with_margin(size, start + end)
    }

    #[inline]
    fn cross_extent(&self, child: Self::Id) -> Lu {
        let axis = self.axis.other();
        let [start, end] = margins(self.tree.node_layout_params(child), axis);
        with_margin(self.tree.pre_grow_size(child, axis), start + end)
    }

    #[inline]
    fn empty_extent(&self) -> Lu { Lu::ZERO }

    #[inline]
    fn append_extent(&self, main: Lu, extent: Lu) -> Lu { wrap_lines::extend_main(main, self.spacing, extent) }

    #[inline]
    fn max_cross(&self, cross: Lu, extent: Lu) -> Lu { cross.max(extent) }

    #[inline]
    fn exceeds_limit(&self, main: Lu, limit: Lu) -> bool { wrap_lines::beyond_limit(main, limit) }
}

pub(crate) struct WrapRecords<'a, T: ?Sized> {
    pub(crate) tree: &'a mut T,
}

impl<T: Kernel + ?Sized> wrap_metrics::CacheModel for WrapRecords<'_, T> {
    type Id = T::NodeId;
}

impl<T: Kernel + ?Sized> wrap_metrics::LineCache for WrapRecords<'_, T> {
    #[inline]
    fn same_cursor(&self, next: Option<Self::Id>, stop: Option<Self::Id>) -> bool {
        next == stop
    }

    #[inline]
    fn row(&self, child: Self::Id) -> (Option<Self::Id>, bool) {
        let params = self.tree.node_layout_params(child);
        (self.tree.next_sibling(child), !params.node.disabled && !params.item.free_placement)
    }

    #[inline]
    fn set_line_bits(&mut self, child: Self::Id, metric: wrap_metrics::Metric, bits: crate::units::Word) {
        self.tree.node_layout_data_mut(child).set_wrap_metric(metric, bits);
    }
}

impl<T: Kernel + ?Sized> wrap_metrics::LineRecordAccess for WrapRecords<'_, T> {
    #[inline(always)]
    fn finish(self) {}
}
