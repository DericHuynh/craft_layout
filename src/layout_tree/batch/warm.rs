//! Preclassified execution used to recompute every nonconstant producer.

mod fill_axis;
mod flex;
mod ratio;
mod runs;
pub(super) use runs::Runs;

use crate::units::Lu;
use super::stack_fit::StackFit;
use super::stack_shares::StackShares;
use super::wrap_leaves;
use super::{
    Axis, ChildrenLayout, DirectSize, Frame, GridFillTrack, Host, Kernel, Kind, LayoutParams,
    MainAxisCellSize, Node, NodeFlags, NodeKey, ScheduledSlot, Size, UNSOLVED, Xy,
    sizing_finish, sizing_requests, slot_index,
};
use super::{wrap_leaves::Program};
use crate::placement_geometry::{FloatBounds, RustFloat};
use crate::solve::Solve;

const HAS_MIN: u32 = 1;
const HAS_MAX: u32 = 2;
const CHECK_INTRINSIC: u32 = 4;

#[derive(Debug, Clone, Copy)]
pub(super) struct WarmSlot {
    pub(super) row: u32,
    // Parent row for dependent sizing, or bound flags for BoundedFinal.
    pub(super) parent: u32,
    pub(super) index: u8,
    pub(super) kind: Kind,
    pub(super) axis: Axis,
    pub(super) op: DirectSize,
}

impl Frame {
    /// Compile the forced warm sweep's programs as its first sweep needs
    /// them. Each program keeps its own compiled state in memory.
    pub(super) fn prepare_warm(&mut self) {
        if self.warm_needs_compile {
            self.warm_needs_compile = false;
            self.compile_warm_execution();
            self.wrap_leaves = Program::compile(self);
            if let Some(program) = &self.wrap_leaves {
                program.reserve_packed(&mut self.data);
            }
        }
        if self.warm_execution.is_none() {
            return;
        }
        self.prepare_stack_fit();
        // Shares read only declarations and placed child counts.
        self.stack_shares
            .compile(&self.execution, &self.vertices, &self.nodes, &self.params, &self.records);
        // A forced warm sweep prepares wrap output exactly when the frame's
        // wrap placement is ready, and its runs cover the slots it executes.
        let wraps = self
            .wrap_leaves
            .as_ref()
            .filter(|_| self.ready_wrap_placement);
        let executed = match (wraps, &self.warm_execution) {
            (Some(program), _) => program.slots.as_slice(),
            (None, Some(warm)) => warm.as_slice(),
            (None, None) => return,
        };
        self.warm_runs.compile(executed, &self.params);
    }

    // Reserve a sweep for a retained graph. An allocation failure leaves
    // the ordinary ordered execution available.
    pub(super) fn compile_warm_execution(&mut self) {
        let mut warm = self.warm_execution.take().unwrap_or_default();
        warm.clear();
        let count = self.execution.iter().filter(|slot| !slot.prepared).count();
        if warm.try_reserve_exact(count).is_err() {
            return;
        }
        for slot in self.execution.iter().filter(|slot| !slot.prepared) {
            let Ok(row) = u32::try_from(self.vertices.row(slot.vertex)) else { return };
            let axis = if slot.vertical { Axis::Y } else { Axis::X };
            let (op, parent) = self.warm_op(row as usize, axis, slot.kind, slot);
            warm.push(WarmSlot {
                row,
                parent,
                index: slot_index(axis, slot.kind) as u8,
                axis,
                kind: slot.kind,
                op,
            });
        }
        self.warm_execution = Some(warm);
    }

    fn warm_op(
        &self,
        node: usize,
        axis: Axis,
        kind: Kind,
        slot: &ScheduledSlot,
    ) -> (DirectSize, u32) {
        let style = &self.params[node];
        if !matches!(slot.direct, DirectSize::Generic) {
            return (slot.direct, slot.parent);
        }
        if kind == Kind::Final
            && self.params.extensions(node).sizing_within(crate::specializations::WARM_FINAL)
            && !matches!(style.layout.arrangement, ChildrenLayout::Grid {
                main_axis, columns: MainAxisCellSize::Width(_) | MainAxisCellSize::FitWidth(_), spacing_x: _, spacing_y: _, backfill: _, lanes: _ } if main_axis == axis)
            && !crate::grid_content::templated(*style, axis == Axis::Y)
        {
            // Bound presence and declaration kind are stable for the
            // lifetime of the captured graph. Their values still vary.
            let bounds = u32::from(style.rules.min[axis].is_some()) * HAS_MIN
                | u32::from(style.rules.max[axis].is_some()) * HAS_MAX
                | u32::from(matches!(style.rules.size[axis], Size::FitContent)) * CHECK_INTRINSIC;
            return (DirectSize::BoundedFinal, bounds);
        }
        if kind == Kind::EvenShare && crate::arrangement::stack(&style.layout.arrangement).is_some()
        {
            return (DirectSize::StackShare, 0);
        }
        let declaration = scalar_declaration(style, axis, kind);
        match declaration {
            Some(Size::Pixels(_)) => (DirectSize::Pixels, 0),
            // Across a flex line a ratio reads the basis (`sizing_requests::ratio_source`).
            Some(Size::AspectRatio(_)) if !style.flexes_on(axis.other()) => (DirectSize::Ratio, 0),
            Some(Size::Fill | Size::Frac(_)) => {
                let fill = matches!(declaration, Some(Size::Fill));
                let Some(parent) = self.nodes[node].and_then(Node::parent) else {
                    return (
                        if fill {
                            DirectSize::ViewportFill
                        } else {
                            DirectSize::ViewportFrac
                        },
                        0,
                    );
                };
                let Ok(packed_parent) = u32::try_from(parent) else {
                    return (DirectSize::Generic, 0);
                };
                let (fill_op, frac_op) = if style.item.free_placement {
                    // Out of the flow: the parent's box less its margins.
                    (DirectSize::ParentFillMargins, DirectSize::ParentFrac)
                } else {
                    // The parent's specialization (`arrangement`).
                    let layout = &self.params[parent].layout.arrangement;
                    if matches!(layout, ChildrenLayout::Free) {
                        (DirectSize::ParentFill, DirectSize::ParentFrac)
                    } else if let Some(stack) = crate::arrangement::stack(layout) {
                        if stack.axis == axis {
                            (DirectSize::StackFill, DirectSize::StackFrac)
                        } else {
                            (DirectSize::ParentFillMargins, DirectSize::ParentFrac)
                        }
                    } else if crate::arrangement::equal_cells(&self.params[parent]) {
                        (DirectSize::GridFill, DirectSize::Generic)
                    } else {
                        // A wrap, or tracks that differ per column or row.
                        (DirectSize::Generic, DirectSize::Generic)
                    }
                };
                (if fill { fill_op } else { frac_op }, packed_parent)
            }
            _ => (DirectSize::Generic, 0),
        }
    }
}

fn scalar_declaration(style: &LayoutParams, axis: Axis, kind: Kind) -> Option<Size> {
    match kind {
        Kind::Regular => Some(style.rules.size[axis]),
        Kind::Min => style.rules.min[axis],
        Kind::Max => style.rules.max[axis],
        _ => None,
    }
}

pub(super) fn execute<A: Kernel<NodeId = NodeKey>>(
    host: &mut Host<'_, A>,
    warm: &[WarmSlot],
    shares: &StackShares,
    grid_tracks: &mut Xy<Option<GridFillTrack>>,
    stack_fit: &StackFit,
    runs: &Runs,
    wrap_leaves: Option<&wrap_leaves::Program>,
) {
    let mut start = 0;
    for group in &runs.groups {
        execute_slots(
            host,
            &warm[start..group.start],
            shares,
            grid_tracks,
            stack_fit,
            wrap_leaves,
        );
        if !group.execute(host) {
            execute_slots(
                host,
                &warm[group.start..group.end],
                shares,
                grid_tracks,
                stack_fit,
                wrap_leaves,
            );
        }
        start = group.end;
    }
    execute_slots(
        host,
        &warm[start..],
        shares,
        grid_tracks,
        stack_fit,
        wrap_leaves,
    );
}

fn execute_slots<A: Kernel<NodeId = NodeKey>>(
    host: &mut Host<'_, A>,
    warm: &[WarmSlot],
    shares: &StackShares,
    grid_tracks: &mut Xy<Option<GridFillTrack>>,
    stack_fit: &StackFit,
    wrap_leaves: Option<&wrap_leaves::Program>,
) {
    for &slot in warm {
        let node = slot.row as usize;
        let parent = slot.parent as usize;
        let axis = slot.axis;
        let value = match slot.op {
            DirectSize::WrapLeaves => {
                if let Some(program) = wrap_leaves {
                    program.run(host, parent);
                    continue;
                }
                None
            }
            DirectSize::Generic if slot.kind == Kind::Regular => {
                stack_fit.measure(host.records, node, axis)
            }
            DirectSize::Final | DirectSize::IntrinsicFinal => {
                if host.records[node].try_finish_unbounded_final::<RustFloat>(
                    axis,
                    matches!(slot.op, DirectSize::IntrinsicFinal),
                ) {
                    continue;
                }
                None
            }
            DirectSize::BoundedFinal => {
                let record = &host.records[node];
                let bounds = slot.parent;
                let min =
                    (bounds & HAS_MIN != 0).then(|| record.values[slot_index(axis, Kind::Min)]);
                let max =
                    (bounds & HAS_MAX != 0).then(|| record.values[slot_index(axis, Kind::Max)]);
                let size = sizing_finish::clamp::<RustFloat>(
                    record.values[slot_index(axis, Kind::Regular)],
                    min,
                    max,
                );
                // Keep the usual warning order and conditions for uncommon
                // conflicting, collapsed, and nonfinite Final values.
                if matches!((min, max), (Some(min), Some(max)) if min > max)
                    || !size.is_finite()
                    || (bounds & CHECK_INTRINSIC != 0
                        && record.flags.0 & NodeFlags::flex_child(axis) != 0)
                {
                    None
                } else {
                    Some(size)
                }
            }
            DirectSize::StackShare => shares.resolve(node, axis, &host.records[node]),
            DirectSize::Pixels => match scalar_declaration(&host.params[node], axis, slot.kind) {
                Some(Size::Pixels(value)) => Some(value),
                _ => None,
            },
            DirectSize::Ratio => match scalar_declaration(&host.params[node], axis, slot.kind) {
                Some(Size::AspectRatio(ratio)) => {
                    Some(crate::prepare_leaf::aspect_size::<RustFloat>(
                        axis,
                        host.records[node].values[slot_index(axis.other(), Kind::Final)],
                        ratio,
                    ))
                }
                _ => None,
            },
            DirectSize::ViewportFrac | DirectSize::ParentFrac | DirectSize::StackFrac => {
                match scalar_declaration(&host.params[node], axis, slot.kind) {
                    Some(Size::Frac(fraction)) => {
                        let extent = match slot.op {
                            DirectSize::ViewportFrac => host.data.window_size[axis],
                            DirectSize::ParentFrac => super::direct::parent_inner(&*host, parent, axis),
                            _ => {
                                let spacing = crate::arrangement::stack(&host.params[parent].layout.arrangement).map_or(Lu::ZERO, |stack| stack.spacing);
                                let count = host.records[parent].n_placed_children;
                                let gaps =
                                    sizing_finish::stack_gap_total::<RustFloat>(spacing, count);
                                RustFloat::max(super::direct::parent_inner(&*host, parent, axis) - gaps, Lu::ZERO)
                            }
                        };
                        Some(extent.scale(fraction))
                    }
                    _ => None,
                }
            }
            mode => super::direct::direct_fill(&*host, mode, node, parent, axis, &mut grid_tracks[axis]),
        };
        if let Some(value) = value {
            host.records[node].publish_slot(slot.index as usize, value);
        } else {
            host.records[node]
                .flags
                .set_state(axis, slot.kind, UNSOLVED);
            if slot.kind == Kind::EvenShare
                && crate::arrangement::wrap(&host.params[node].layout.arrangement).is_some()
            {
                host.reset_wrap_output(node);
            }
            host.finish_numeric_slot(sizing_requests::target(node, axis == Axis::Y, slot.kind));
            host.finish_wrap_output(node, axis, slot.kind);
        }
    }
}
