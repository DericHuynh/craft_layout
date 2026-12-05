//! Project placement work and rectangle writes onto the host adapter.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::units::Lu;
use crate::declarations::{LayoutParams, Xy};
use crate::prepare_frame::FrameFloat;
use crate::prepare_nodes::Records;
#[cfg(not(verus_keep_ghost))]
use crate::place::placement_modes::{FreeStyle, GridStyle, ParentStyle, StackStyle, zero_margins};
#[cfg(verus_keep_ghost)]
use crate::placement::modes::{FreeStyle, GridStyle, ParentStyle, StackStyle, zero_margins};
#[cfg(verus_keep_ghost)]
use crate::prepare_frame::FrameWords;
#[cfg(not(verus_keep_ghost))]
use crate::placement_work::{PlacementWork, update_scale_dirty};
#[cfg(verus_keep_ghost)]
use crate::{placement::{PlacementWork, kernel::update_scale_dirty}, prepare_nodes::live};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

pub(crate) type Edges<W> = [[W; 2]; 2];

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) trait OutputModel<I, W> {
    spec fn emitted(&self) -> Seq<(I, Edges<W>, Edges<W>)>;
    spec fn retained(&self) -> bool;
    spec fn rectangles(&self) -> Map<I, (Edges<W>, Edges<W>)>;
}
}

#[cfg(not(verus_keep_ghost))]
pub(crate) trait OutputModel<I, W> {}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait Output<I, W>: OutputModel<I, W> {
    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures final(self).emitted() == old(self).emitted().push((id,
                [absolute.x, absolute.y], [local.x, local.y])),
            final(self).retained() == old(self).retained(),
            old(self).retained() ==> final(self).rectangles() == old(self).rectangles().insert(id,
                ([absolute.x, absolute.y], [local.x, local.y])),
        no_unwind
    ))]
    fn write_output(&mut self, id: I, absolute: Xy<[W; 2]>, local: Xy<[W; 2]>);
}

#[cfg(not(verus_keep_ghost))]
impl<T: crate::Kernel + ?Sized> OutputModel<T::NodeId, Lu> for T {}

#[cfg(not(verus_keep_ghost))]
impl<T: crate::Kernel + ?Sized> Output<T::NodeId, Lu> for T {
    #[inline(always)]
    fn write_output(&mut self, id: T::NodeId, absolute: Xy<[Lu; 2]>, local: Xy<[Lu; 2]>) {
        self.write_output_rect(id, absolute, local);
    }
}

/// The ordinary and checked sinks put the same axis order on the host call.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures final(host).emitted() == old(host).emitted().push((id, absolute, local)),
        final(host).retained() == old(host).retained(),
        old(host).retained() ==> final(host).rectangles() == old(host).rectangles().insert(id, (absolute, local)),
    no_unwind
))]
pub(crate) fn publish<I, W: Copy, T: Output<I, W> + ?Sized>(
    host: &mut T, id: I, absolute: Edges<W>, local: Edges<W>,
) {
    let [x, y] = absolute;
    let [local_x, local_y] = local;
    #[cfg(verus_keep_ghost)]
    proof! {
        assert([x, y] =~= absolute);
        assert([local_x, local_y] =~= local);
    }
    host.write_output(id, Xy::new(x, y), Xy::new(local_x, local_y));
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(size =>
    requires live(tree, id),
    ensures size@[0] == tree.layout_record(id).values@[crate::cycles::kernel::slot_index(
            0, crate::cycles::kernel::Kind::Final) as int],
        size@[1] == tree.layout_record(id).values@[crate::cycles::kernel::slot_index(
            1, crate::cycles::kernel::Kind::Final) as int],
    no_unwind
))]
pub(crate) fn size<T: Records + ?Sized>(tree: &T, id: T::Id) -> [Lu; 2] {
    let size = tree.record(id).size();
    [size.x, size.y]
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(lines =>
    requires live(tree, id),
    ensures lines@[0] == tree.layout_record(id).values@[crate::cycles::kernel::slot_index(
            0, crate::cycles::kernel::Kind::EvenShare) as int],
        lines@[1] == tree.layout_record(id).values@[crate::cycles::kernel::slot_index(
            1, crate::cycles::kernel::Kind::Flow) as int],
    no_unwind
))]
pub(crate) fn grid_lines<T: Records + ?Sized>(tree: &T, id: T::Id) -> [Lu; 2] {
    let lines = tree.record(id).grid_lines();
    [lines.x, lines.y]
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(cell =>
    requires live(tree, id),
    ensures T::Float::word(cell@[0]) == tree.layout_record(id).parent_flow@[0],
        T::Float::word(cell@[1]) == tree.layout_record(id).parent_flow@[1],
    no_unwind
))]
pub(crate) fn grid_cell<T: Records + ?Sized>(tree: &T, id: T::Id) -> [Lu; 2] {
    let cell = tree.record(id).grid_cell::<T::Float>();
    [cell.x, cell.y]
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) open spec fn free_style_from(params: LayoutParams) -> FreeStyle {
    FreeStyle {
        pos: [params.item.position.x, params.item.position.y],
        anchor: [params.item.anchor.x, params.item.anchor.y],
        overflow: [params.item.window_overflow.x, params.item.window_overflow.y],
        margin: [params.item.margin.x, params.item.margin.y],
        margins_move: params.item.free_margins,
    }
}
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(returns free_style_from(*params), no_unwind))]
pub(crate) fn free_style(params: &LayoutParams) -> FreeStyle {
    FreeStyle {
        pos: [params.item.position.x, params.item.position.y], anchor: [params.item.anchor.x, params.item.anchor.y],
        overflow: [params.item.window_overflow.x, params.item.window_overflow.y],
        margin: [params.item.margin.x, params.item.margin.y],
        margins_move: params.item.free_margins,
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(edge =>
    ensures edge == if horizontal { window.x } else { window.y }, no_unwind
))]
pub(crate) fn window_axis(window: &Xy<Lu>, horizontal: bool) -> Lu {
    if horizontal { window.x } else { window.y }
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) open spec fn stack_inputs<F: FrameFloat>(style: StackStyle, params: LayoutParams) -> bool {
    &&& style.disabled == params.node.disabled && style.free == params.item.free_placement
    &&& style.pos == [params.item.position.x, params.item.position.y] && style.anchor == [params.item.anchor.x, params.item.anchor.y]
    &&& style.margin == [[F::margin_value(params.item.margin.x[0]), F::margin_value(params.item.margin.x[1])],
        [F::margin_value(params.item.margin.y[0]), F::margin_value(params.item.margin.y[1])]]
    &&& style.zero_margins == crate::placement::modes::no_margins(params)
    &&& style.safe == [params.item.safe.x, params.item.safe.y]
}
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(style => ensures stack_inputs::<F>(style, *params), no_unwind))]
pub(crate) fn stack_style<F: FrameFloat>(params: &LayoutParams) -> StackStyle {
    let [left, right] = params.item.margin.x;
    let [top, bottom] = params.item.margin.y;
    StackStyle {
        disabled: params.node.disabled, free: params.item.free_placement,
        pos: [params.item.position.x, params.item.position.y], anchor: [params.item.anchor.x, params.item.anchor.y],
        margin: [[F::margin(left), F::margin(right)], [F::margin(top), F::margin(bottom)]],
        zero_margins: zero_margins(params),
        safe: [params.item.safe.x, params.item.safe.y],
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(style =>
    ensures stack_inputs::<F>(style.align, *params), style.span == [params.item.grid_span.x, params.item.grid_span.y],
    no_unwind
))]
pub(crate) fn grid_style<F: FrameFloat>(params: &LayoutParams) -> GridStyle {
    GridStyle { align: stack_style::<F>(params), span: [params.item.grid_span.x, params.item.grid_span.y] }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(style =>
    ensures style.layout == params.layout.arrangement,
        style.padding == [[(params.rules.padding.x[0]), (params.rules.padding.x[1])],
            [(params.rules.padding.y[0]), (params.rules.padding.y[1])]],
        style.flipped == [params.layout.origin_flipped.x, params.layout.origin_flipped.y],
        style.contour == params.layout.contour_spacing, style.items is None,
        style.safe_arrange == params.layout.safe_arrange,
    no_unwind
))]
pub(crate) fn parent_style<F: FrameFloat>(params: &LayoutParams) -> ParentStyle {
    ParentStyle {
        layout: params.layout.arrangement,
        padding: [[(params.rules.padding.x[0]), (params.rules.padding.x[1])], [(params.rules.padding.y[0]), (params.rules.padding.y[1])]],
        flipped: [params.layout.origin_flipped.x, params.layout.origin_flipped.y],
        contour: params.layout.contour_spacing,
        items: None,
        safe_arrange: params.layout.safe_arrange,
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(mark =>
    requires live(tree, id),
    ensures mark == tree.layout_record(id).placement,
    no_unwind
))]
pub(crate) fn read_work<T: Records + ?Sized>(tree: &T, id: T::Id) -> PlacementWork {
    tree.record(id).placement
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires live(old(tree), id),
    ensures final(tree).order() == old(tree).order(),
        final(tree).layout_record(id) == (crate::node_data::NodeLayoutData {
            placement: PlacementWork::Clean, ..old(tree).layout_record(id)
        }),
        forall|other: T::Id| other != id ==> #[trigger] final(tree).layout_record(other) == old(tree).layout_record(other),
    no_unwind
))]
pub(crate) fn clear_work<T: Records + ?Sized>(tree: &mut T, id: T::Id) {
    tree.edit(id).placement = PlacementWork::Clean;
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) open spec fn scale_word<F: FrameFloat>(scale: Option<crate::units::Factor>) -> Option<u64> {
    match scale { Some(value) => Some(value.0 as u64), None => None }
}
}

/// A sequence of scale edits keeps the placement flag set until placement.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures *final(current) == next,
        *final(dirty) == update_scale_dirty(*old(dirty), scale_word::<F>(*old(current)) != scale_word::<F>(next)),
    no_unwind
))]
pub(crate) fn set_scale<F: FrameFloat>(current: &mut Option<crate::units::Factor>, dirty: &mut bool, next: Option<crate::units::Factor>) {
    let changed = match (*current, next) {
        (Some(current), Some(next)) => current.to_bits() != next.to_bits(),
        (None, None) => false,
        _ => true,
    };
    *dirty = update_scale_dirty(*dirty, changed);
    *current = next;
}
