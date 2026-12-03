//! Shared data and arithmetic for the production postorder preparation.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::units::Num;
use crate::declarations::{Axis, ChildrenLayout, ContentMeasure, LayoutParams, MainAxisCellSize, Margin, Size, TextContent, Xy, X, Y};
use crate::node_flags::{NodeFlags, slot_index};
#[cfg(not(verus_keep_ghost))]
use crate::{placement_geometry::{FloatBounds, RustFloat}, solve::cycle_rules};
#[cfg(not(verus_keep_ghost))]
use crate::solve::dependency_rules;
#[cfg(verus_keep_ghost)]
use crate::{cycles::kernel as cycle_rules, dependencies::rules as dependency_rules, placement::geometry::FloatBounds};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
use cycle_rules::{Kind, N_SLOTS};

#[cfg(verus_keep_ghost)]
verus! {
#[verifier::reject_recursive_types(I)]
pub(crate) struct Order<I> {
    pub live: spec_fn(I) -> bool,
    pub interval: spec_fn(I) -> (nat, nat),
    pub depth: spec_fn(I) -> nat,
    pub parent: spec_fn(I) -> Option<I>,
    pub first: spec_fn(I) -> Option<I>,
    pub sibling: spec_fn(I) -> Option<I>,
}

impl<I> Order<I> {
    pub(crate) open spec fn inside(self, root: I, node: I) -> bool {
        &&& (self.live)(node)
        &&& (self.interval)(root).0 <= (self.interval)(node).0 < (self.interval)(node).1
        &&& (self.interval)(node).1 <= (self.interval)(root).1
    }

    pub(crate) open spec fn child(self, parent: I, node: I) -> bool {
        &&& (self.live)(node)
        &&& (self.parent)(node) == Some(parent)
        &&& (self.interval)(parent).0 < (self.interval)(node).0 < (self.interval)(node).1
        &&& (self.interval)(node).1 <= (self.interval)(parent).1
        &&& (self.depth)(parent) < (self.depth)(node)
    }

    pub(crate) open spec fn ordered(self) -> bool {
        forall |node: I| #[trigger] (self.live)(node) ==> {
            &&& (self.interval)(node).0 < (self.interval)(node).1
            &&& match (self.first)(node) {
                Some(child) => self.child(node, child),
                None => true,
            }
            &&& match (self.parent)(node) {
                Some(parent) => (self.live)(parent) && self.child(parent, node)
                    && match (self.sibling)(node) {
                        Some(next) => self.child(parent, next) && (self.interval)(node).1 <= (self.interval)(next).0,
                        None => true,
                    },
                None => (self.sibling)(node).is_none(),
            }
        }
    }

    /// An interval for a subtree contains its live nodes and only their
    /// in-scope parent and sibling links. The root's outside links are excluded.
    pub(crate) open spec fn closed_subtrees(self) -> bool {
        forall |root: I, node: I| #[trigger] self.inside(root, node) && (self.live)(root) && node != root ==> {
            &&& (self.parent)(node).is_some() && self.inside(root, (self.parent)(node).unwrap())
            &&& (self.sibling)(node).is_some() ==> self.inside(root, (self.sibling)(node).unwrap())
        }
    }

    pub(crate) proof fn node_facts(self, node: I)
        requires self.ordered(), (self.live)(node),
        ensures (self.interval)(node).0 < (self.interval)(node).1,
            (self.first)(node).is_some() ==> self.child(node, (self.first)(node).unwrap()),
            (self.parent)(node).is_some() && (self.sibling)(node).is_some()
                ==> self.child((self.parent)(node).unwrap(), (self.sibling)(node).unwrap())
                    && (self.interval)(node).1 <= (self.interval)((self.sibling)(node).unwrap()).0,
    {}
}

pub(crate) open spec fn frame_live<I>(frame: PrepareFrame<I>, order: Order<I>) -> bool {
    &&& frame.order@ == order
    &&& order.ordered()
    &&& (order.live)(frame.node)
    &&& frame.next.is_some() ==> order.child(frame.node, frame.next.unwrap())
}

pub(crate) open spec fn remaining<I>(frame: PrepareFrame<I>) -> nat {
    match frame.next {
        Some(cursor) => (3 * ((frame.order@.interval)(frame.node).1 - (frame.order@.interval)(cursor).0)) as nat,
        None => 0,
    }
}
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) trait FrameWords {
    spec fn word(value: Num) -> crate::units::Word;
    spec fn decode(word: crate::units::Word) -> Num;

    // RustFloat's bitcasts satisfy this law for every binary32 representation.
    // proofs/frame_float_native.py checks the concrete native implementation.
    proof fn word_roundtrip(value: Num)
        ensures Self::decode(Self::word(value)) == value;

    spec fn count_value(count: u32) -> Num;
    spec fn margin_value(value: Margin) -> Num;
    /// A declared `f32` length in layout units (rounded half to even).
    spec fn length_value(value: f32) -> Num;
    /// A length times a declared `f32` factor (a fraction or ratio).
    spec fn scaled(value: Num, factor: f32) -> Num;
    /// A length over a declared `f32` divisor (a ratio).
    spec fn divided(value: Num, divisor: f32) -> Num;
    /// A declared `f32`'s bit pattern, and back.
    spec fn declared_word(value: f32) -> u32;
    spec fn declared_decode(word: u32) -> f32;
    /// A length as the API publishes it (`f32` pixels), as measurement
    /// requests and published rectangles carry it.
    spec fn published(value: Num) -> f32;

    // `f32::to_bits` and `f32::from_bits` are inverse on every value.
    proof fn declared_roundtrip(value: f32)
        ensures Self::declared_decode(Self::declared_word(value)) == value;

    spec fn sum(left: Num, right: Num) -> Num;
    spec fn difference(left: Num, right: Num) -> Num;
    spec fn product(left: Num, right: Num) -> Num;
    spec fn quotient(left: Num, right: Num) -> Num;
    spec fn number_eq(left: Num, right: Num) -> bool;
    spec fn at_most(left: Num, right: Num) -> bool;
    spec fn magnitude(value: Num) -> Num;

    /// `value` in layout units (`FRAMEWORK.md` §7): 1/64 px, rounded half to
    /// even, saturating at ±2^62 (non-finite values at the limits, NaN at
    /// 0). Sums of units are exact and associative.
    spec fn units(value: Num) -> int;
    /// A sum of units in pixels (±infinity at or past the limits).
    spec fn of_units(units: int) -> Num;

    // RustFloat's conversion saturates; proofs/frame_float_native.py-style
    // checks cover the native code.
    proof fn units_bounded(value: Num)
        ensures -0x4000_0000_0000_0000 <= Self::units(value) <= 0x4000_0000_0000_0000;
}

pub(crate) proof fn same_declared_word<F: FrameWords>(left: f32, right: f32)
    requires F::declared_word(left) == F::declared_word(right),
    ensures left == right,
{
    F::declared_roundtrip(left);
    F::declared_roundtrip(right);
}

pub(crate) proof fn same_float_word<F: FrameWords>(left: Num, right: Num)
    requires F::word(left) == F::word(right),
    ensures left == right,
{
    F::word_roundtrip(left);
    F::word_roundtrip(right);
}

}

#[cfg(not(verus_keep_ghost))]
pub(crate) trait FrameWords {}
#[cfg(not(verus_keep_ghost))]
impl<T> FrameWords for T {}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait FrameFloat: FloatBounds + FrameWords + crate::geometry::ShapeFloat {
    #[cfg_attr(verus_keep_ghost, verus_spec(pixels => ensures pixels == Self::margin_value(value), no_unwind))]
    fn margin(value: Margin) -> Num;

    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == Self::length_value(value), no_unwind))]
    fn length(value: f32) -> Num;

    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == Self::scaled(value, factor), no_unwind))]
    fn scale(value: Num, factor: f32) -> Num;

    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == Self::divided(value, divisor), no_unwind))]
    fn divide_by(value: Num, divisor: f32) -> Num;

    #[cfg_attr(verus_keep_ghost, verus_spec(word => ensures word == Self::declared_word(value), no_unwind))]
    fn declared_bits(value: f32) -> u32;

    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == Self::sum(left, right), no_unwind))]
    fn add(left: Num, right: Num) -> Num;

    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == Self::difference(left, right), no_unwind))]
    fn subtract(left: Num, right: Num) -> Num;

    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == Self::product(left, right), no_unwind))]
    fn multiply(left: Num, right: Num) -> Num;

    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == Self::quotient(left, right), no_unwind))]
    fn divide(left: Num, right: Num) -> Num;

    #[cfg_attr(verus_keep_ghost, verus_spec(zero => ensures zero == (crate::units::word_zero(Self::word(value))), no_unwind))]
    fn is_zero(value: Num) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(nonzero =>
        ensures nonzero == (crate::units::word_positive(Self::word(value))), no_unwind))]
    fn positive(value: Num) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(finite => ensures finite == Self::finite_word(value), no_unwind))]
    fn finite(value: Num) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(bits => ensures bits == Self::word(value), no_unwind))]
    fn bits(value: Num) -> crate::units::Word;

    #[cfg_attr(verus_keep_ghost, verus_spec(value =>
        ensures Self::word(value) == word, value == Self::decode(word), no_unwind
    ))]
    fn from_word(word: crate::units::Word) -> Num;

    #[cfg_attr(verus_keep_ghost, verus_spec(value => ensures value == Self::count_value(count), no_unwind))]
    fn from_count(count: u32) -> Num;

    #[cfg_attr(verus_keep_ghost, verus_spec(equal => ensures equal == Self::number_eq(left, right), no_unwind))]
    fn equal_numbers(left: Num, right: Num) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(within => ensures within == Self::at_most(left, right), no_unwind))]
    fn less_or_equal(left: Num, right: Num) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(before =>
        ensures before == (Self::at_most(left, right) && !Self::number_eq(left, right)), no_unwind
    ))]
    fn less_than(left: Num, right: Num) -> bool;

    #[cfg_attr(verus_keep_ghost, verus_spec(abs => ensures abs == Self::magnitude(value), no_unwind))]
    fn absolute(value: Num) -> Num;

    #[cfg_attr(verus_keep_ghost, verus_spec(units => ensures units as int == Self::units(value), no_unwind))]
    fn to_units(value: Num) -> i128;

    #[cfg_attr(verus_keep_ghost, verus_spec(value => ensures value == Self::of_units(units as int), no_unwind))]
    fn from_units(units: i128) -> Num;
}

/// Where units saturate in exact sums.
pub(crate) const UNIT_LIMIT: i128 = 1 << 62;

#[cfg(not(verus_keep_ghost))]
impl FrameFloat for RustFloat {
    #[inline(always)]
    fn margin(value: Margin) -> Num { crate::units::from_px(value.pixels()) }

    #[inline(always)]
    fn length(value: f32) -> Num { crate::units::from_px(value) }

    #[inline(always)]
    fn scale(value: Num, factor: f32) -> Num { crate::units::scale(value, factor) }

    #[inline(always)]
    fn divide_by(value: Num, divisor: f32) -> Num { crate::units::divide_by(value, divisor) }

    #[inline(always)]
    fn declared_bits(value: f32) -> u32 { value.to_bits() }

    #[inline(always)]
    fn add(left: Num, right: Num) -> Num { left.add(right) }

    #[inline(always)]
    fn subtract(left: Num, right: Num) -> Num { left.sub(right) }

    #[inline(always)]
    fn multiply(left: Num, right: Num) -> Num { left.mul(right) }

    #[inline(always)]
    fn divide(left: Num, right: Num) -> Num { left.div(right) }

    #[inline(always)]
    fn is_zero(value: Num) -> bool { value.0 == 0 }

    #[inline(always)]
    fn positive(value: Num) -> bool { value.0 > 0 }

    #[inline(always)]
    fn finite(value: Num) -> bool { value.is_finite() }

    #[inline(always)]
    fn bits(value: Num) -> crate::units::Word { value.to_bits() }

    #[inline(always)]
    fn from_word(word: crate::units::Word) -> Num { Num::from_bits(word) }

    #[inline(always)]
    fn from_count(count: u32) -> Num { Num::count(count) }

    #[inline(always)]
    fn equal_numbers(left: Num, right: Num) -> bool { left == right }

    #[inline(always)]
    fn less_or_equal(left: Num, right: Num) -> bool { left <= right }

    #[inline(always)]
    fn less_than(left: Num, right: Num) -> bool { left < right }

    #[inline(always)]
    fn absolute(value: Num) -> Num { value.abs() }

    #[inline(always)]
    fn to_units(value: Num) -> i128 { (value.0 as i128).clamp(-UNIT_LIMIT, UNIT_LIMIT) }

    #[inline(always)]
    fn from_units(units: i128) -> Num {
        if units >= UNIT_LIMIT { Num::INFINITY }
        else if units <= -UNIT_LIMIT { Num::NEG_INFINITY }
        else { crate::units::Lu(units as i64) }
    }
}

#[derive(Clone, Copy)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
pub(crate) struct KnownAxis {
    pub axis: Axis,
    pub size: Num,
    // Dependency rank of the Regular slot.
    pub rank: u16,
}

#[derive(Clone, Copy)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
pub(crate) struct KnownStack {
    pub own: KnownAxis,
    // The main-axis Fill share or the available cross-axis extent.
    pub child_space: Option<Num>,
}

#[derive(Clone, Copy)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
#[cfg_attr(verus_keep_ghost, verifier::reject_recursive_types(I))]
pub(crate) struct PrepareFrame<I> {
    pub(crate) node: I,
    pub(crate) next: Option<I>,
    pub(crate) stack_axis: Option<Axis>,
    pub(crate) spacing: Num,
    pub(crate) pixel_fit_axis: Option<Axis>,
    pub(crate) extent: Num,
    pub(crate) fit_level: u16,
    pub(crate) fixed_cross: Option<(Axis, Num)>,
    pub(crate) known: Option<KnownStack>,
    pub(crate) n_placed_children: u32,
    pub(crate) n_nodes: u32,
    pub(crate) flags: u32,
    #[cfg(verus_keep_ghost)]
    pub(crate) order: Ghost<Order<I>>,
}

impl<I> PrepareFrame<I> {
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures final(self).node == old(self).node, final(self).next == old(self).next,
            final(self).order@ == old(self).order@,
            final(self).n_nodes == if old(self).n_nodes + child_nodes <= u32::MAX {
                old(self).n_nodes + child_nodes
            } else { u32::MAX as int },
        no_unwind
    ))]
    pub(crate) fn include_child<F: FrameFloat>(&mut self, params: &LayoutParams, child_nodes: u32, needs_solve: bool,
        fit_child: Option<(Num, u16)>,
    ) {
        self.n_nodes = cycle_rules::add_count(self.n_nodes, child_nodes);
        if needs_solve {
            self.flags |= NodeFlags::DESCENDANTS_NEED_SOLVE;
        }
        if let Some(axis) = self.pixel_fit_axis {
            if !params.disabled && !params.free_placement {
                let extent = if params.min_size.component(axis).is_none() && params.max_size.component(axis).is_none() {
                    match *params.size.component(axis) {
                        Size::Pixels(size) => Some((F::length(size), 0)),
                        Size::FitContent => fit_child,
                        _ => None,
                    }
                } else { None };
                match extent {
                    Some((size, _level)) => {
                        let [start, end] = *params.margin.component(axis);
                        let margin = F::margin(start).add(F::margin(end));
                        let child_extent = if margin.0 == 0 { size } else { size.add(margin) };
                        self.extent = match self.stack_axis {
                            Some(main) if main.index() == axis.index() => self.extent.add(child_extent),
                            _ => F::max(self.extent, child_extent),
                        };
                        { self.fit_level = dependency_rules::include_level(self.fit_level, _level); }
                    }
                    _ => self.pixel_fit_axis = None,
                }
            }
        }
        summarize_child(params, &mut self.n_placed_children, &mut self.flags);
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns child_flag_mask(params), no_unwind))]
pub(crate) fn child_flag_mask(params: &LayoutParams) -> u32 {
    let x = if params.size.x.is_flex() { NodeFlags::FLEX_CHILD_X } else { 0 };
    let y = if params.size.y.is_flex() { NodeFlags::FLEX_CHILD_Y } else { 0 };
    let spans = if crate::declarations::grid_searched(params) { NodeFlags::GRID_SPANS } else { 0 };
    x | y | spans
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures
        *final(n_placed) == if !params.disabled && !params.free_placement && *old(n_placed) < u32::MAX {
            *old(n_placed) + 1
        } else { *old(n_placed) as int },
        *final(flags) == if !params.disabled && !params.free_placement {
            *old(flags) | child_flag_mask(params)
        } else { *old(flags) },
    no_unwind
))]
pub(crate) fn summarize_child(params: &LayoutParams, n_placed: &mut u32, flags: &mut u32) {
    if !params.disabled && !params.free_placement {
        *n_placed = cycle_rules::add_count(*n_placed, 1);
        *flags |= child_flag_mask(params);
    }
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) open spec fn pixel_decl<F: FrameWords>(params: LayoutParams, axis: Axis) -> Option<Num> {
    match if axis is X { params.size.x } else { params.size.y } {
        Size::Pixels(pixels) => Some(F::length_value(pixels)),
        _ => None,
    }
}

pub(crate) open spec fn pixel_final<F: FrameFloat>(
    params: LayoutParams, axis: Axis, width_grid_axis: Option<Axis>,
) -> bool {
    let declaration = pixel_decl::<F>(params, axis);
    declaration.is_some() && cycle_rules::ready_pixel_finals(
        F::finite_word(declaration.unwrap()),
        (if axis is X { params.min_size.x } else { params.min_size.y }).is_some(),
        (if axis is X { params.max_size.x } else { params.max_size.y }).is_some(),
        (width_grid_axis.is_some() && width_grid_axis.unwrap().index() == axis.index())
            || crate::grid_content::templated(params, axis is Y),
    )
}

pub(crate) open spec fn pixel_slots<F: FrameFloat>(values: [Num; N_SLOTS], axis: Axis) -> (crate::units::Word, crate::units::Word) {
    (F::word(values[cycle_rules::slot_index(axis.index(), Kind::Regular) as int]),
     F::word(values[cycle_rules::slot_index(axis.index(), Kind::Final) as int]))
}

proof fn pixel_write_preserves_upper(before: u32, after: u32, index: usize)
    requires index < 4, after & !(3u32 << (2 * index)) == before & !(3u32 << (2 * index)),
    ensures after & !0xffu32 == before & !0xffu32,
{
    assert(after & !0xffu32 == before & !0xffu32) by (bit_vector)
        requires index < 4, after & !(3u32 << (2 * index)) == before & !(3u32 << (2 * index));
}
}

/// Initial preparation of an independent, explicitly declared pixel slot.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(ready =>
    ensures ready == pixel_final::<F>(*params, axis, width_grid_axis),
        ({
            let reg = cycle_rules::slot_index(axis.index(), Kind::Regular) as int;
            let fin = cycle_rules::slot_index(axis.index(), Kind::Final) as int;
            let value = pixel_decl::<F>(*params, axis);
            let regular = if value.is_some() { old(values)@.update(reg, value.unwrap()) } else { old(values)@ };
            &&& final(values)@ == if ready { regular.update(fin, value.unwrap()) } else { regular }
            &&& *final(flags) & !0xffu32 == *old(flags) & !0xffu32
            &&& value.is_some() ==> cycle_rules::read_state(*final(flags), reg as u32) == cycle_rules::SOLVED
            &&& ready ==> cycle_rules::read_state(*final(flags), fin as u32) == cycle_rules::SOLVED
            &&& forall |i: u32| i < N_SLOTS && (i != reg || value.is_none()) && (i != fin || !ready) ==>
                #[trigger] cycle_rules::read_state(*final(flags), i) == cycle_rules::read_state(*old(flags), i)
        }),
    no_unwind
))]
fn seed_axis<F: FrameFloat>(
    params: &LayoutParams, axis: Axis, width_grid_axis: Option<Axis>,
    flags: &mut u32, values: &mut [Num; N_SLOTS],
) -> bool {
    let Size::Pixels(pixels) = *params.size.component(axis) else { return false; };
    let pixels = F::length(pixels);
    let regular = slot_index(axis, Kind::Regular);
    #[cfg(verus_keep_ghost)]
    let before = *flags;
    cycle_rules::publish_finished_slot(flags, values, regular, pixels);
    #[cfg(verus_keep_ghost)]
    proof! { pixel_write_preserves_upper(before, *flags, regular); }
    let grid_depends_on_axis = match width_grid_axis {
        Some(main) => main.index() == axis.index(),
        None => false,
    } || crate::grid_content::templated(*params, matches!(axis, Axis::Y));
    if !cycle_rules::ready_pixel_finals(
        F::finite(pixels), params.min_size.component(axis).is_some(), params.max_size.component(axis).is_some(),
        grid_depends_on_axis,
    ) {
        return false;
    }
    let final_index = slot_index(axis, Kind::Final);
    #[cfg(verus_keep_ghost)]
    let previous = *flags;
    cycle_rules::publish_finished_slot(flags, values, final_index, pixels);
    #[cfg(verus_keep_ghost)]
    proof! { pixel_write_preserves_upper(previous, *flags, final_index); }
    true
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(ready =>
    ensures ready == (pixel_final::<F>(*params, X, width_grid_axis)
                       && pixel_final::<F>(*params, Y, width_grid_axis)),
        ready ==> ({
            let x = F::word(pixel_decl::<F>(*params, X).unwrap());
            let y = F::word(pixel_decl::<F>(*params, Y).unwrap());
            &&& pixel_slots::<F>(*final(values), X) == (x, x)
            &&& pixel_slots::<F>(*final(values), Y) == (y, y)
            &&& *final(flags) == (*old(flags) & !0xffu32) | 0xaau32
        }),
    no_unwind
))]
pub(crate) fn seed_pixels<F: FrameFloat>(
    params: &LayoutParams, width_grid_axis: Option<Axis>,
    flags: &mut u32, values: &mut [Num; N_SLOTS],
) -> bool {
    let x = seed_axis::<F>(params, X, width_grid_axis, flags, values);
    let y = seed_axis::<F>(params, Y, width_grid_axis, flags, values);
    #[cfg(verus_keep_ghost)]
    proof! {
        if x && y {
            let result = *flags;
            let before = *old(flags);
            assert(cycle_rules::read_state(result, 0) == cycle_rules::SOLVED);
            assert(cycle_rules::read_state(result, 1) == cycle_rules::SOLVED);
            assert(cycle_rules::read_state(result, 2) == cycle_rules::SOLVED);
            assert(cycle_rules::read_state(result, 3) == cycle_rules::SOLVED);
            assert(cycle_rules::SOLVED == 2) by (compute_only);
            assert(cycle_rules::read_state(result, 0) == (result >> 0u32) & 3);
            assert((result >> 0u32) == result) by (bit_vector);
            assert(result & 3 == 2);
            assert(cycle_rules::read_state(result, 1) == (result >> 2u32) & 3);
            assert(cycle_rules::read_state(result, 2) == (result >> 4u32) & 3);
            assert(cycle_rules::read_state(result, 3) == (result >> 6u32) & 3);
            assert(result == (before & !0xffu32) | 0xaau32) by (bit_vector) requires
                result & !0xffu32 == before & !0xffu32, result & 3 == 2,
                (result >> 2) & 3 == 2, (result >> 4) & 3 == 2, (result >> 6) & 3 == 2;
        }
    }
    x && y
}

/// Determine which axis can be resolved by folding independent pixel children.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
pub(crate) fn pixel_fit(params: &LayoutParams, stack_axis: Option<Axis>) -> Option<Axis> {
    let Some(main) = stack_axis else { return None; };
    if !matches!(params.text, TextContent::None) || !matches!(params.content_measure, ContentMeasure::None) {
        return None;
    }
    let cross = main.other();
    if matches!(*params.size.component(cross), Size::FitContent) { Some(cross) }
    else if matches!(*params.size.component(main), Size::FitContent) { Some(main) }
    else { None }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
pub(crate) fn stack_cross_pixels<F: FrameFloat>(
    params: &LayoutParams, mode: ChildrenLayout,
) -> Option<(Axis, Num)> {
    let ChildrenLayout::Sequence { axis, lines: None, arrange: _, spacing: _ } = mode else { return None; };
    let cross = axis.other();
    match *params.size.component(cross) {
        Size::Pixels(size) if F::finite(F::length(size)) && params.min_size.component(cross).is_none()
            && params.max_size.component(cross).is_none() => Some((cross, F::length(size))),
        _ => None,
    }
}

impl<I> PrepareFrame<I> {
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    pub(crate) fn mode_flags(&self, children_layout: ChildrenLayout) -> (u32, u32, Option<Axis>) {
        let mut flags = self.flags;
        let count = self.n_placed_children;
        if children_layout.wraps() {
            flags |= NodeFlags::WRAP_CONTAINER;
        }
        let width_grid_axis = match children_layout {
            ChildrenLayout::Grid { columns: MainAxisCellSize::Width(_) | MainAxisCellSize::FitWidth(_), main_axis, spacing_x: _, spacing_y: _, backfill: _, lanes: _ } => Some(main_axis),
            _ => None,
        };
        (flags, count, width_grid_axis)
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
pub(crate) fn publish_fit<F: FrameFloat>(
    axis: Axis, child_extent: Num, image: Option<Xy<f32>>, stack_axis: Option<Axis>,
    spacing: Num, count: u32, padding: Num, flags: &mut u32, values: &mut [Num; N_SLOTS],
) {
    let own = match image { Some(extent) => F::max(Num::ZERO, F::length(*extent.component(axis))), None => Num::ZERO };
    let gaps = match stack_axis {
        Some(main) if main.index() == axis.index() => F::multiply(spacing, F::max(F::subtract(F::from_count(count), Num::ONE), Num::ZERO)),
        _ => Num::ZERO,
    };
    let index = slot_index(axis, Kind::Regular);
    cycle_rules::publish_finished_slot(flags, values, index, F::add(F::add(F::max(child_extent, own), gaps), padding));
}

