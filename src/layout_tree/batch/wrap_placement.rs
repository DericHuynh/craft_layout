//! Admit stable Wrap runs to the ordinary prepared placement sweep.

use super::{Frame, Host, Node, NodeKey};
use crate::solve::Kind;
use crate::{Arrange, Axis, LayoutParams, NodeLayoutData, Pos, Size, Kernel};

impl Frame {
    pub(super) fn prepare_wrap_placement(&mut self) {
        self.ready_wrap_placement = false;
        if !self.data.has_flow {
            return;
        }
        for &parent in &self.visible {
            let params = &self.params[parent];
            // A wrap that starts its lines: the memo's specialization.
            let Some(crate::arrangement::Wrap { axis, arrange: Arrange::Start, spacing: _, lines }) = crate::arrangement::wrap(&params.layout.arrangement)
            else {
                continue;
            };
            if !matches!(params.rules.size[axis.other()], Size::FitContent)
                || !self.params.extensions(parent).placement_within(crate::specializations::GREEDY_WRAP)
                || params.layout.origin_flipped.x
                || params.layout.origin_flipped.y
            {
                continue;
            }
            let Some(first) = self.nodes[parent].and_then(Node::first) else {
                continue;
            };
            let mut next = Some(first);
            while let Some(child) = next {
                let params = &self.params[child];
                let rise = params.rules.size[axis.other()];
                if params.node.disabled
                    || params.item.free_placement
                    || !self.params.extensions(child).placement_within(crate::specializations::WRAP_PLACEMENT_CHILD)
                    || !nonnegative_pixels(params.rules.size[axis])
                    || !(matches!(rise, Size::Fill) || nonnegative_pixels(rise))
                    || !unbounded(params)
                    || !crate::place::placement_modes::zero_margins(params)
                    || !matches!(params.item.position[axis.other()], Pos::Start)
                {
                    break;
                }
                next = self.nodes[child].and_then(Node::next);
            }
            if next.is_none() {
                self.records[parent].prepared_placement |= NodeLayoutData::PREPARED_WRAP_START;
                self.ready_wrap_placement = !self.any_turned;
            }
        }
    }
}

impl<A: Kernel<NodeId = NodeKey>> Host<'_, A> {
    #[inline(always)]
    pub(super) fn reset_wrap_output(&mut self, node: usize) {
        crate::sizing_pass::reset_wrap_items(self, node);
        if self.prepare_wrap_output {
            self.record_mut(node).prepared_placement &= !NodeLayoutData::PREPARED_WRAP;
        }
    }

    // Placement reads only line words stamped by this completed Flow step.
    #[inline(always)]
    pub(super) fn finish_wrap_output(&mut self, node: usize, axis: Axis, kind: Kind) {
        if self.prepare_wrap_output
            && kind == Kind::Flow
            && self.record(node).prepared_placement & NodeLayoutData::PREPARED_WRAP_START != 0
            && crate::arrangement::wrap(&self.params[node].layout.arrangement).is_some_and(|wrap| wrap.axis != axis)
        {
            self.record_mut(node).prepared_placement |= NodeLayoutData::PREPARED_WRAP;
        }
    }
}

fn nonnegative_pixels(size: Size) -> bool {
    matches!(size, Size::Pixels(value) if value.is_finite() && value >= crate::Lu::ZERO)
}

fn unbounded(params: &LayoutParams) -> bool {
    params.rules.min.x.is_none()
        && params.rules.min.y.is_none()
        && params.rules.max.x.is_none()
        && params.rules.max.y.is_none()
}
