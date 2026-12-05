//! Shared ordered reads for Wrap's pre-growth extents and the Fill budget.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::units::Lu;
#[cfg(verus_keep_ghost)]
use super::sizing_requests;
#[cfg(not(verus_keep_ghost))]
use crate::solve::sizing_requests;
#[cfg(verus_keep_ghost)]
use crate::{cycles::kernel as slots, fill::kernel as fill, stack_share::kernel as collection};
#[cfg(not(verus_keep_ghost))]
use crate::solve::{cycle_rules as slots, fill_compaction as fill, fill_collection as collection};
use crate::declarations::{FillUnit, Axis as RuleAxis};
use crate::declarations::Size;
use fill::{FillChild, FillNumber, FlexTerm, FloatOps, Terms};
use sizing_requests::{Declarations, target};
use slots::{Kind, N_SLOTS};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) trait ValueModel: Declarations {
    spec fn child_words(&self, child: Self::Id) -> [Lu; N_SLOTS];
}

pub(crate) struct ChildInputs {
    pub layout: crate::declarations::LayoutParams,
    pub values: [Lu; N_SLOTS],
}

spec fn read_inputs<A: ValueModel + ?Sized>(tree: &A, node: A::Id) -> ChildInputs {
    ChildInputs { layout: tree.layout(node), values: tree.child_words(node) }
}

/// The child's own axis for its parent's `vertical`: the other one when the
/// child is turned (`sizing_requests::across`). Every read here is a
/// parent's read of a child, so each is on this axis.
pub(crate) open spec fn axis_of(inputs: ChildInputs, vertical: bool) -> bool {
    sizing_requests::across(vertical, inputs.layout.node.turned)
}

/// A transformed child, as its parent sees it (`GEOMETRY.md` §2.3): an
/// inflexible item that declares only its content, its footprint.
pub(crate) open spec fn transformed(inputs: ChildInputs) -> bool {
    inputs.layout.node.transform is Some
}

/// A transformed child's two local Finals, its footprint's inputs.
pub(crate) open spec fn finals(inputs: ChildInputs) -> [Lu; 2] {
    [inputs.values[slots::slot_index(0, Kind::Final) as int], inputs.values[slots::slot_index(1, Kind::Final) as int]]
}

/// Two runs agree on a child's two local Finals.
pub(crate) open spec fn finals_agree(a: ChildInputs, b: ChildInputs) -> bool {
    finals(a) == finals(b)
}

/// A word of a child as its parent sees it: its footprint along the
/// parent's `vertical` for a transformed child's content and Final, its
/// own word (`input_word`) otherwise.
pub(crate) open spec fn seen_word<F: fill::FloatModel>(inputs: ChildInputs, vertical: bool, kind: Kind) -> Lu {
    if transformed(inputs) && (kind is Regular || kind is Final) {
        F::footprint_value(inputs.layout.node.outline, inputs.layout.node.transform.unwrap().linear, finals(inputs), vertical)
    } else { input_word(inputs, vertical, kind) }
}

pub(crate) open spec fn declaration(inputs: ChildInputs, vertical: bool, kind: Kind) -> Option<Size> {
    if transformed(inputs) { if kind is Regular { Some(Size::FitContent) } else { None } }
    else { sizing_requests::resolved_size(inputs.layout, axis_of(inputs, vertical), kind) }
}

pub(crate) open spec fn input_word(inputs: ChildInputs, vertical: bool, kind: Kind) -> Lu {
    inputs.values[slots::slot_index(axis_of(inputs, vertical) as usize, kind) as int]
}

spec fn word<A: ValueModel + ?Sized, F: fill::FloatModel>(tree: &A, node: A::Id, vertical: bool, kind: Kind) -> Lu {
    seen_word::<F>(read_inputs(tree, node), vertical, kind)
}

spec fn excluded(size: Option<Size>, fractions: bool) -> bool {
    size is Some && (size.unwrap() is Fill || fractions && size.unwrap() is Frac)
}

spec fn bound_input(inputs: ChildInputs, vertical: bool, kind: Kind, fractions: bool) -> Option<Lu> {
    if declaration(inputs, vertical, kind).is_some() && !excluded(declaration(inputs, vertical, kind), fractions) {
        Some(input_word(inputs, vertical, kind))
    } else {
        None
    }
}

spec fn bound<A: ValueModel + ?Sized>(
    tree: &A, node: A::Id, vertical: bool, kind: Kind, fractions: bool,
) -> Option<Lu> {
    bound_input(read_inputs(tree, node), vertical, kind, fractions)
}

/// Whether its size comes from its line's share: a `Fill` declaration, or
/// a flex item (`SizeBase::Flex`).
pub(crate) closed spec fn inputs_use_fill(inputs: ChildInputs, vertical: bool) -> bool {
    flexes(inputs, vertical) ||
    excluded(declaration(inputs, vertical, Kind::Regular), false) ||
    excluded(declaration(inputs, vertical, Kind::Min), false) ||
    excluded(declaration(inputs, vertical, Kind::Max), false)
}

pub(crate) closed spec fn has_fill<A: ValueModel + ?Sized>(tree: &A, node: A::Id, vertical: bool) -> bool {
    inputs_use_fill(read_inputs(tree, node), vertical)
}

pub(crate) closed spec fn inputs_before_growth<F: fill::FloatModel>(
    inputs: ChildInputs, vertical: bool, fractions: bool,
) -> Lu {
    let size = if excluded(declaration(inputs, vertical, Kind::Regular), fractions) {
        Lu::ZERO
    } else {
        seen_word::<F>(inputs, vertical, Kind::Regular)
    };
    let min = match bound_input(inputs, vertical, Kind::Min, fractions) {
        Some(min) if declaration(inputs, vertical, Kind::Min) == Some(Size::Automatic)
            && (declaration(inputs, vertical, Kind::Regular) matches Some(Size::Pixels(_))) => Some(F::minimum(min, size)),
        other => other,
    };
    let min = automatic_under_max::<F>(inputs, vertical, min, bound_input(inputs, vertical, Kind::Max, fractions));
    // A flex item's hypothetical size starts from its basis.
    let size = rule_of(inputs, vertical).base.basis_of(size);
    let capped = match bound_input(inputs, vertical, Kind::Max, fractions) {
        Some(max) => F::minimum(size, max),
        None => size,
    };
    match min {
        Some(min) => F::maximum(capped, min),
        None => capped,
    }
}

pub(crate) closed spec fn before_growth<A: ValueModel + ?Sized, F: fill::FloatModel>(
    tree: &A, node: A::Id, vertical: bool, fractions: bool,
) -> Lu {
    inputs_before_growth::<F>(read_inputs(tree, node), vertical, fractions)
}

/// An automatic minimum capped by a definite maximum (css-flexbox §4.5).
pub(crate) open spec fn automatic_under_max<F: fill::FloatModel>(inputs: ChildInputs, vertical: bool, min: Option<Lu>, max: Option<Lu>) -> Option<Lu> {
    match (min, max) {
        (Some(min), Some(max)) if declaration(inputs, vertical, Kind::Min) == Some(Size::Automatic)
            && (declaration(inputs, vertical, Kind::Max) matches Some(Size::Pixels(_))) => Some(F::minimum(min, max)),
        (min, _) => min,
    }
}

/// The child's size rule along `vertical`, as its parent reads it.
pub(crate) open spec fn rule_of(inputs: ChildInputs, vertical: bool) -> crate::declarations::SizeRule {
    if axis_of(inputs, vertical) { inputs.layout.rules.rule.y } else { inputs.layout.rules.rule.x }
}

/// A flex item, as its stack reads it (`SizeBase::Flex`); a transformed
/// child is read by its footprint instead.
pub(crate) open spec fn flexes(inputs: ChildInputs, vertical: bool) -> bool {
    inputs.layout.flexes_on(if axis_of(inputs, vertical) { crate::declarations::Axis::Y } else { crate::declarations::Axis::X })
}

pub(crate) closed spec fn inputs_fill_terms<F: fill::FloatModel>(
    inputs: ChildInputs, vertical: bool, weight: Lu,
) -> Terms<FillNumber<F>> {
    if flexes(inputs, vertical) {
        let size = seen_word::<F>(inputs, vertical, Kind::Regular);
        let basis = rule_of(inputs, vertical).base.basis_of(size);
        let min = match bound_input(inputs, vertical, Kind::Min, false) {
            Some(min) if declaration(inputs, vertical, Kind::Min) == Some(Size::Automatic)
                && (declaration(inputs, vertical, Kind::Regular) matches Some(Size::Pixels(_))) => Some(F::minimum(min, size)),
            other => other,
        };
        let min = automatic_under_max::<F>(inputs, vertical, min, bound_input(inputs, vertical, Kind::Max, false));
        Terms::Flex(fill::FlexTerm {
            basis,
            min,
            max: bound_input(inputs, vertical, Kind::Max, false),
            grow: weight,
            shrink: match rule_of(inputs, vertical).base { crate::declarations::SizeBase::Flex { shrink, .. } => shrink, _ => Lu::ZERO },
        })
    } else if inputs_use_fill(inputs, vertical) {
        let content = if excluded(declaration(inputs, vertical, Kind::Regular), false) {
            None
        } else {
            Some(seen_word::<F>(inputs, vertical, Kind::Regular))
        };
        let min = bound_input(inputs, vertical, Kind::Min, false);
        let max = bound_input(inputs, vertical, Kind::Max, false);
        if content.is_some() || min.is_some() || max.is_some() {
            let capped = content.is_some() && excluded(declaration(inputs, vertical, Kind::Max), false);
            let rule = if axis_of(inputs, vertical) { inputs.layout.rules.rule.y } else { inputs.layout.rules.rule.x };
            let weight = content_weight::<F>(rule.fill_unit is Content, content, weight);
            Terms::Constrained(FillNumber::new(weight), FillChild::bounds::<F>(content, min, max, capped, weight))
        } else {
            Terms::Unconstrained(FillNumber::new(weight))
        }
    } else {
        Terms::Fixed(FillNumber::new(seen_word::<F>(inputs, vertical, Kind::Final)))
    }
}

/// The weight a child shares with: `weight`, times its content when it
/// counts its share in units of its content (`FillUnit::Content`)
/// and that content is positive. An empty item keeps its weight: it is
/// capped at nothing anyway, and a zero weight would leave a share of zero
/// for the items frozen before it.
pub(crate) open spec fn content_weight<F: fill::FloatModel>(by_content: bool, content: Option<Lu>, weight: Lu) -> Lu {
    match content {
        Some(size) if by_content && F::less(Lu::ZERO, size) => F::product(weight, size),
        _ => weight,
    }
}

pub(crate) closed spec fn planned_terms<A: ValueModel + ?Sized, F: fill::FloatModel>(
    tree: &A, node: A::Id, vertical: bool, weight: Lu,
) -> Terms<FillNumber<F>> {
    inputs_fill_terms::<F>(read_inputs(tree, node), vertical, weight)
}
}

#[cfg(not(verus_keep_ghost))]
pub(crate) trait ValueModel: Declarations {}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait Values: ValueModel {
    #[cfg_attr(verus_keep_ghost, verus_spec(words =>
        ensures *words == self.child_words(node),
        no_unwind
    ))]
    fn words(&self, node: Self::Id) -> &[Lu; N_SLOTS];
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(returns word::<A, F>(tree, node, vertical, kind), no_unwind))]
fn read<A: Values + ?Sized, F: FloatOps + crate::geometry::ShapeFloat>(tree: &A, node: A::Id, vertical: bool, kind: Kind) -> Lu {
    let params = tree.params(node);
    if let Some(transform) = params.node.transform {
        if matches!(kind, Kind::Regular | Kind::Final) {
            let words = tree.words(node);
            let size = [slots::read_slot(words, 0, Kind::Final), slots::read_slot(words, 1, Kind::Final)];
            return F::footprint(params.node.outline, transform.linear, size, vertical);
        }
    }
    slots::read_slot(tree.words(node), child_axis(tree, node, vertical) as usize, kind)
}

/// The child's own axis for its parent's `vertical` (`axis_of`).
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(axis => ensures axis == sizing_requests::across(vertical, tree.layout(node).node.turned), no_unwind))]
fn child_axis<A: ValueModel + ?Sized>(tree: &A, node: A::Id, vertical: bool) -> bool {
    sizing_requests::across(vertical, tree.params(node).node.turned)
}

/// Whether it is a flex item along its parent's `vertical` (`flexes`).
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out == flexes(read_inputs(tree, node), vertical), no_unwind))]
fn flex_item<A: ValueModel + ?Sized>(tree: &A, node: A::Id, vertical: bool) -> bool {
    tree.params(node).flexes_on(if child_axis(tree, node, vertical) { RuleAxis::Y } else { RuleAxis::X })
}

/// The child's declaration for its parent's `vertical`, on its own axis.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(size =>
    ensures size == declaration(read_inputs(tree, node), vertical, kind),
    no_unwind
))]
fn declared_size<A: ValueModel + ?Sized>(tree: &A, node: A::Id, vertical: bool, kind: Kind) -> Option<Size> {
    if tree.params(node).node.transform.is_some() {
        return if matches!(kind, Kind::Regular) { Some(Size::FitContent) } else { None };
    }
    sizing_requests::read_declaration(tree, target(node, child_axis(tree, node, vertical), kind))
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(returns excluded(size, fractions), no_unwind))]
fn skips(size: Option<Size>, fractions: bool) -> bool {
    if let Some(size) = size {
        size.is_fill() || (fractions && matches!(size, Size::Frac(_)))
    } else {
        false
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires kind is Min || kind is Max,
    ensures result == bound(tree, node, vertical, kind, fractions),
    no_unwind
))]
fn read_bound<A: Values + ?Sized, F: FloatOps + crate::geometry::ShapeFloat>(tree: &A, node: A::Id, vertical: bool, kind: Kind, fractions: bool) -> Option<Lu> {
    let declared = declared_size(tree, node, vertical, kind);
    if declared.is_some() && !skips(declared, fractions) {
        Some(read::<A, F>(tree, node, vertical, kind))
    } else {
        None
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(returns has_fill(tree, node, vertical), no_unwind))]
pub(crate) fn any_fill<A: ValueModel + ?Sized>(tree: &A, node: A::Id, vertical: bool) -> bool {
    flex_item(tree, node, vertical) ||
    skips(declared_size(tree, node, vertical, Kind::Regular), false) ||
    skips(declared_size(tree, node, vertical, Kind::Min), false) ||
    skips(declared_size(tree, node, vertical, Kind::Max), false)
}

/// An automatic minimum capped by a definite maximum (css-flexbox §4.5).
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(returns automatic_under_max::<F>(read_inputs(tree, node), vertical, min, max), no_unwind))]
fn capped_automatic<A: Values + ?Sized, F: FloatOps + crate::geometry::ShapeFloat>(tree: &A, node: A::Id, vertical: bool, min: Option<Lu>, max: Option<Lu>) -> Option<Lu> {
    match (min, max) {
        (Some(min), Some(max)) if matches!(declared_size(tree, node, vertical, Kind::Min), Some(Size::Automatic))
            && matches!(declared_size(tree, node, vertical, Kind::Max), Some(Size::Pixels(_))) => Some(F::min(min, max)),
        (min, _) => min,
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(returns before_growth::<A, F>(tree, node, vertical, fractions), no_unwind))]
pub(crate) fn pre_growth<A: Values + ?Sized, F: FloatOps + crate::geometry::ShapeFloat>(tree: &A, node: A::Id, vertical: bool, fractions: bool) -> Lu {
    let declared = declared_size(tree, node, vertical, Kind::Regular);
    let size = if skips(declared, fractions) { Lu::ZERO } else { read::<A, F>(tree, node, vertical, Kind::Regular) };
    let min = read_bound::<A, F>(tree, node, vertical, Kind::Min, fractions);
    let max = read_bound::<A, F>(tree, node, vertical, Kind::Max, fractions);
    // An automatic minimum is capped by a definite size that is the
    // node's declared one, as its Final caps it (CSS's specified size
    // suggestion).
    let min = match min {
        Some(min) if matches!(declared_size(tree, node, vertical, Kind::Min), Some(Size::Automatic))
            && matches!(declared, Some(Size::Pixels(_))) => Some(F::min(min, size)),
        other => other,
    };
    let min = capped_automatic::<A, F>(tree, node, vertical, min, max);
    // A flex item's hypothetical size starts from its basis.
    let size = tree.params(node).rules.rule.component(if child_axis(tree, node, vertical) { RuleAxis::Y } else { RuleAxis::X }).base.basis_of(size);
    let size = match max { Some(max) => F::min(size, max), None => size };
    match min { Some(min) => F::max(size, min), None => size }
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(returns planned_terms::<A, F>(tree, node, vertical, weight), no_unwind))]
pub(crate) fn fill_terms<A: Values + ?Sized, F: FloatOps + crate::geometry::ShapeFloat>(tree: &A, node: A::Id, vertical: bool, weight: Lu) -> Terms<FillNumber<F>> {
    // A flex item: its basis (its Regular), its declared bounds and its
    // factors; never its Final, which reads the share.
    let rule = tree.params(node).rules.rule.component(if child_axis(tree, node, vertical) { RuleAxis::Y } else { RuleAxis::X });
    if flex_item(tree, node, vertical) {
        let shrink = match rule.base { crate::declarations::SizeBase::Flex { shrink, .. } => shrink, _ => Lu::ZERO };
        let size = read::<A, F>(tree, node, vertical, Kind::Regular);
        let basis = rule.base.basis_of(size);
        // An automatic minimum is capped by a definite size (CSS's
        // specified size suggestion), as its Final caps it.
        let min = match read_bound::<A, F>(tree, node, vertical, Kind::Min, false) {
            Some(min) if matches!(declared_size(tree, node, vertical, Kind::Min), Some(Size::Automatic))
                && matches!(declared_size(tree, node, vertical, Kind::Regular), Some(Size::Pixels(_))) => Some(F::min(min, size)),
            other => other,
        };
        let max = read_bound::<A, F>(tree, node, vertical, Kind::Max, false);
        let min = capped_automatic::<A, F>(tree, node, vertical, min, max);
        return Terms::Flex(FlexTerm {
            basis,
            min,
            max,
            grow: weight,
            shrink,
        });
    }
    if any_fill(tree, node, vertical) {
        let declared = declared_size(tree, node, vertical, Kind::Regular);
        let content = if skips(declared, false) { None } else { Some(read::<A, F>(tree, node, vertical, Kind::Regular)) };
        let min = read_bound::<A, F>(tree, node, vertical, Kind::Min, false);
        let max = read_bound::<A, F>(tree, node, vertical, Kind::Max, false);
        if collection::has_constraint(content, min, max) {
            let capped = content.is_some() && skips(declared_size(tree, node, vertical, Kind::Max), false);
            let weight = match content {
                Some(size) if matches!(tree.params(node).rules.rule.component(if child_axis(tree, node, vertical) { RuleAxis::Y } else { RuleAxis::X }).fill_unit, FillUnit::Content)
                    && F::below(Lu::ZERO, size) => F::multiply(weight, size),
                _ => weight,
            };
            Terms::Constrained(FillNumber::new(weight), FillChild::new_with::<F>(content, min, max, capped, weight))
        } else {
            Terms::Unconstrained(FillNumber::new(weight))
        }
    } else {
        Terms::Fixed(FillNumber::new(read::<A, F>(tree, node, vertical, Kind::Final)))
    }
}

#[cfg(verus_keep_ghost)]
verus! {
/// The words a child's fill terms read along `vertical`: with a Fill
/// declaration, each declared Regular, Min or Max that is not Fill; with
/// none, its Final.
pub(crate) open spec fn fill_reads(inputs: ChildInputs, vertical: bool, kind: Kind) -> bool {
    // A transformed child's reads are its two Finals (`finals_agree`).
    !transformed(inputs) && {
    let resolved = |k: Kind| declaration(inputs, vertical, k);
    let fills = |k: Kind| resolved(k) is Some && resolved(k).unwrap() is Fill;
    // A flex item's terms read its declarations too, never its Final.
    if flexes(inputs, vertical) || fills(Kind::Regular) || fills(Kind::Min) || fills(Kind::Max) {
        (kind is Regular || kind is Min || kind is Max) && resolved(kind) is Some && !(resolved(kind).unwrap() is Fill)
    } else {
        kind is Final
    }
    }
}

/// A child's fill terms read only its layout, flag bits and `fill_reads`
/// words.
pub(crate) proof fn fill_terms_local<F: fill::FloatModel>(a: ChildInputs, b: ChildInputs, vertical: bool, weight: Lu)
    requires
        super::sizing_finish::same_fields(a.layout, b.layout), transformed(a) ==> finals_agree(a, b),
        forall|kind: Kind| #[trigger] fill_reads(a, vertical, kind) ==> input_word(a, vertical, kind) == input_word(b, vertical, kind),
    ensures inputs_fill_terms::<F>(a, vertical, weight) == inputs_fill_terms::<F>(b, vertical, weight),
{
    sizing_requests::regular_is_present(a.layout, axis_of(a, vertical));
    assert(declaration(a, vertical, Kind::Regular) == declaration(b, vertical, Kind::Regular));
    assert(declaration(a, vertical, Kind::Min) == declaration(b, vertical, Kind::Min));
    assert(declaration(a, vertical, Kind::Max) == declaration(b, vertical, Kind::Max));
    if inputs_use_fill(a, vertical) {
        assert(fill_reads(a, vertical, Kind::Regular) ==> input_word(a, vertical, Kind::Regular) == input_word(b, vertical, Kind::Regular));
        assert(fill_reads(a, vertical, Kind::Min) ==> input_word(a, vertical, Kind::Min) == input_word(b, vertical, Kind::Min));
        assert(fill_reads(a, vertical, Kind::Max) ==> input_word(a, vertical, Kind::Max) == input_word(b, vertical, Kind::Max));
        assert(bound_input(a, vertical, Kind::Min, false) == bound_input(b, vertical, Kind::Min, false));
        assert(bound_input(a, vertical, Kind::Max, false) == bound_input(b, vertical, Kind::Max, false));
    } else if !transformed(a) {
        assert(fill_reads(a, vertical, Kind::Final));
    }
}

/// The words a child's pre-growth extent reads along `vertical`: each
/// declared Regular, Min and Max that is not Fill (nor Frac, with
/// `fractions`).
pub(crate) open spec fn growth_reads(inputs: ChildInputs, vertical: bool, fractions: bool, kind: Kind) -> bool {
    let resolved = declaration(inputs, vertical, kind);
    &&& !transformed(inputs)
    &&& kind is Regular || kind is Min || kind is Max
    &&& resolved is Some
    &&& !(resolved.unwrap() is Fill || (fractions && resolved.unwrap() is Frac))
}

pub(crate) proof fn before_growth_local<F: fill::FloatModel>(a: ChildInputs, b: ChildInputs, vertical: bool, fractions: bool)
    requires
        super::sizing_finish::same_fields(a.layout, b.layout), transformed(a) ==> finals_agree(a, b),
        forall|kind: Kind| #[trigger] growth_reads(a, vertical, fractions, kind) ==> input_word(a, vertical, kind) == input_word(b, vertical, kind),
    ensures inputs_before_growth::<F>(a, vertical, fractions) == inputs_before_growth::<F>(b, vertical, fractions),
{
    sizing_requests::regular_is_present(a.layout, axis_of(a, vertical));
    assert(growth_reads(a, vertical, fractions, Kind::Regular) ==> input_word(a, vertical, Kind::Regular) == input_word(b, vertical, Kind::Regular));
    assert(growth_reads(a, vertical, fractions, Kind::Min) ==> input_word(a, vertical, Kind::Min) == input_word(b, vertical, Kind::Min));
    assert(growth_reads(a, vertical, fractions, Kind::Max) ==> input_word(a, vertical, Kind::Max) == input_word(b, vertical, Kind::Max));
    assert(bound_input(a, vertical, Kind::Min, fractions) == bound_input(b, vertical, Kind::Min, fractions));
    assert(bound_input(a, vertical, Kind::Max, fractions) == bound_input(b, vertical, Kind::Max, fractions));
}

/// A child uses Fill exactly when one of its declarations is Fill; its
/// fill reads are then its pre-growth reads.
pub(crate) proof fn fill_reads_growth(inputs: ChildInputs, vertical: bool)
    ensures
        !transformed(inputs) ==> inputs_use_fill(inputs, vertical) == !fill_reads(inputs, vertical, Kind::Final),
        transformed(inputs) ==> !inputs_use_fill(inputs, vertical),
        inputs_use_fill(inputs, vertical) ==> forall|kind: Kind| #[trigger] growth_reads(inputs, vertical, false, kind)
            == fill_reads(inputs, vertical, kind),
{
}
} // verus!
