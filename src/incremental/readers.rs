//! Emit the native numeric queue's reverse sizing requests.
#![allow(unexpected_cfgs)]

use crate::declarations::{Axis, ChildrenLayout, LayoutParams, Size, X, Xy, Y};
use crate::arrangement::{Phase, counted_axis_of, layout_reads_of, line_axis_of, share_axis_of};
#[cfg(verus_keep_ghost)]
use crate::arrangement::{counted_axis, layout_reads, line_axis, share_axis};
#[cfg(verus_keep_ghost)]
use crate::{cycles::kernel as cycle_rules, dependencies::rules as dependency_rules};
#[cfg(verus_keep_ghost)]
use crate::dependencies::registration as registration_rules;
#[cfg(not(verus_keep_ghost))]
use crate::solve::{cycle_rules, dependency_rules};
#[cfg(not(verus_keep_ghost))]
use super::registration_rules;
use cycle_rules::Kind;
use dependency_rules::Input;
use registration_rules::{AxisEdits, Context, Seeds, declaration_changed};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The sizing inputs that changed. Placement reads the current parameters.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
pub(crate) struct NodeChange {
    pub declared: u8,
    pub inner: Xy<bool>,
    pub margin: Xy<bool>,
    pub fill_weight: bool,
    pub content: bool,
}

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) enum Filter {
    Flexible,
    FitContent,
    Own { intrinsic: bool, fill: bool },
    ParentFinal { in_stack: bool },
}

impl Filter {
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.accepts(size), no_unwind))]
    pub(crate) fn accepts(self, size: Size) -> bool {
        match self {
            Self::Flexible => size.is_flex(),
            Self::FitContent => matches!(size, Size::FitContent | Size::MinContent | Size::Automatic),
            Self::Own { intrinsic, fill } => intrinsic && matches!(size, Size::FitContent | Size::MinContent | Size::Automatic) || fill && size.is_fill(),
            Self::ParentFinal { in_stack } => matches!(size.dependency_form().input(in_stack), Input::ParentFinal),
        }
    }
}

#[cfg(not(verus_keep_ghost))]
pub(crate) trait Model {
    type Id: Copy;
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) struct Links<I> {
    pub live: Set<I>,
    pub children: Map<I, Seq<I>>,
    pub parents: Map<I, Option<I>>,
}

impl<I> Links<I> {
    pub(crate) open spec fn valid(self) -> bool {
        forall |parent: I, i: int| self.live.contains(parent) && 0 <= i < self.children[parent].len()
            ==> self.live.contains(#[trigger] self.children[parent][i])
    }

    pub(crate) open spec fn child(self, parent: I, index: int) -> Option<I> {
        if 0 <= index < self.children[parent].len() { Some(self.children[parent][index]) } else { None }
    }
}

#[verifier::reject_recursive_types(I)]
pub(crate) struct ReaderInputs<I> {
    pub links: Links<I>,
    pub parameters: spec_fn(I) -> LayoutParams,
    pub declaration: spec_fn(I, Axis, Kind) -> Option<Size>,
}

pub(crate) trait Model {
    type Id: Copy;
    spec fn inputs(&self) -> ReaderInputs<Self::Id>;
    spec fn seeded(&self) -> Seq<(Self::Id, Axis, Kind)>;
}

pub(crate) open spec fn filtered_kinds<I>(
    inputs: ReaderInputs<I>, node: I, axis: Axis, filter: Filter, count: nat,
) -> Seq<(I, Axis, Kind)>
    decreases count
{
    if count == 0 { Seq::empty() }
    else {
        let index = count - 1;
        let earlier = filtered_kinds(inputs, node, axis, filter, index as nat);
        let kind = cycle_rules::declared_kind(index as usize);
        if let Some(kind) = kind {
            if let Some(size) = (inputs.declaration)(node, axis, kind) {
                if filter.accepts(size) { earlier.push((node, axis, kind)) } else { earlier }
            } else { earlier }
        } else { earlier }
    }
}

pub(crate) open spec fn stack_parent_of<I>(inputs: ReaderInputs<I>, node: I, axis: Axis) -> Option<I> {
    match inputs.links.parents[node] {
        Some(parent) if same_axis(share_axis((inputs.parameters)(parent).layout.arrangement), axis)
            && !(inputs.parameters)(node).item.free_placement => Some(parent),
        _ => None,
    }
}




pub(crate) open spec fn has_fill<I>(inputs: ReaderInputs<I>, node: I, axis: Axis) -> bool {
    (inputs.declaration)(node, axis, Kind::Regular) == Some(Size::Fill)
        || (inputs.declaration)(node, axis, Kind::Min) == Some(Size::Fill)
        || (inputs.declaration)(node, axis, Kind::Max) == Some(Size::Fill)
}



pub(crate) open spec fn content_requests<I>(inputs: ReaderInputs<I>, node: I) -> Seq<(I, Axis, Kind)> {
    if (inputs.parameters)(node).node.disabled {
        Seq::empty()
    } else {
        filtered_kinds(inputs, node, X, Filter::FitContent, 3)
            + filtered_kinds(inputs, node, Y, Filter::FitContent, 3)
    }
}



pub(crate) open spec fn masked_declarations<I>(node: I, axis: Axis, mask: u8) -> Seq<(I, Axis, Kind)> {
    let regular = if declaration_changed(mask, cycle_rules::slot_index(axis.index(), Kind::Regular)) {
        seq![(node, axis, Kind::Regular)]
    } else { Seq::empty() };
    let lower = if declaration_changed(mask, cycle_rules::slot_index(axis.index(), Kind::Min)) {
        regular.push((node, axis, Kind::Min))
    } else { regular };
    if declaration_changed(mask, cycle_rules::slot_index(axis.index(), Kind::Max)) {
        lower.push((node, axis, Kind::Max))
    } else { lower }
}

pub(crate) open spec fn changed_fraction<I>(inputs: ReaderInputs<I>, node: I, axis: Axis, mask: u8) -> bool {
    declaration_changed(mask, cycle_rules::slot_index(axis.index(), Kind::Regular))
        && (if axis is X { (inputs.parameters)(node).rules.size.x } else { (inputs.parameters)(node).rules.size.y }) is Frac
}

#[verifier::opaque]
pub(crate) open spec fn axis_edit_seeds<I>(
    inputs: ReaderInputs<I>, node: I, axis: Axis, change: NodeChange, fraction: bool,
    parent: Option<SeedParent<I>>, stack: Option<Axis>, grid: Option<Axis>,
) -> Seeds {
    // A turned node lies on its parent's other axis, and a transformed one
    // on both (`LayoutParams::reframed`): what its parent reads of it on
    // either axis (its margins, its weight) reaches both of its own.
    let reframed = (inputs.parameters)(node).reframed();
    let axis_inputs = AxisEdits {
        inner: if axis is X { change.inner.x } else { change.inner.y },
        other_inner: if axis is X { change.inner.y } else { change.inner.x },
        content: change.content,
        margin: if reframed { change.margin.x || change.margin.y } else if axis is X { change.margin.x } else { change.margin.y },
        weight: change.fill_weight,
        regular_fraction: fraction,
    };
    let (placed_parent, parent_stack) = match parent {
        Some(parent) => (
            layout_reads(parent.layout, Phase::Allocate, axis is Y).margins
                || reframed && layout_reads(parent.layout, Phase::Allocate, !(axis is Y)).margins,
            share_axis(parent.layout),
        ),
        None => (false, None),
    };
    axis_inputs.seeds(Context {
        in_flow: !(inputs.parameters)(node).item.free_placement,
        placed_parent, parent_stack_axis: same_axis(parent_stack, axis) || reframed && parent_stack.is_some(),
        stack_axis: same_axis(stack, axis), width_grid: grid.is_some(), grid_main: same_axis(grid, axis),
        wraps_text: (inputs.parameters)(node).text_wraps_on(axis),
        parent_templated: match parent {
            Some(parent) => crate::grid_content::templated((inputs.parameters)(parent.id), axis is Y)
                || reframed && crate::grid_content::templated((inputs.parameters)(parent.id), !(axis is Y)),
            None => false,
        },
        chain_link: match parent {
            Some(parent) => layout_reads(parent.layout, Phase::Allocate, !(axis is Y)).chain
                || reframed && layout_reads(parent.layout, Phase::Allocate, axis is Y).chain,
            None => false,
        },
        templated: crate::grid_content::templated((inputs.parameters)(node), axis is Y),
    })
}

#[verifier::opaque]
pub(crate) open spec fn edit_axis_requests<I>(
    inputs: ReaderInputs<I>, node: I, axis: Axis, work: Seeds, parent: Option<SeedParent<I>>,
) -> Seq<(I, Axis, Kind)> {
    let own = if work.own_intrinsic || work.own_fill {
        filtered_kinds(inputs, node, axis, Filter::Own { intrinsic: work.own_intrinsic, fill: work.own_fill }, 3)
    } else { Seq::empty() };
    let with_final = if work.own_final { own.push((node, axis, Kind::Final)) } else { own };
    let with_share = if work.own_share { with_final.push((node, axis, Kind::EvenShare)) } else { with_final };
    if let Some(parent) = parent {
        let with_intrinsic = if work.parent_intrinsic {
            with_share + filtered_kinds(inputs, parent.id, axis, Filter::FitContent, 3)
        } else { with_share };
        let with_parent_share = if work.parent_share { with_intrinsic.push((parent.id, axis, Kind::EvenShare)) } else { with_intrinsic };
        if work.parent_final { with_parent_share.push((parent.id, axis, Kind::Final)) } else { with_parent_share }
    } else { with_share }
}

pub(crate) open spec fn available_child_requests<I>(
    inputs: ReaderInputs<I>, child: I, stack: Option<Axis>, horizontal: bool, vertical: bool,
) -> Seq<(I, Axis, Kind)> {
    let in_flow = !(inputs.parameters)(child).item.free_placement;
    // A turned child reads its parent on the other axis, and a transformed
    // one on both (`LayoutParams::reframed`): either of the parent's axes
    // reaches both of its own, and its Fill reads its budget, not a share.
    let reframed = (inputs.parameters)(child).reframed();
    let x = if horizontal || reframed && vertical {
        filtered_kinds(inputs, child, X, Filter::ParentFinal { in_stack: !reframed && same_axis(stack, X) && in_flow }, 3)
    } else { Seq::empty() };
    let y = if vertical || reframed && horizontal {
        filtered_kinds(inputs, child, Y, Filter::ParentFinal { in_stack: !reframed && same_axis(stack, Y) && in_flow }, 3)
    } else { Seq::empty() };
    if (inputs.parameters)(child).node.disabled { Seq::empty() } else { x + y }
}

pub(crate) open spec fn available_requests<I>(
    inputs: ReaderInputs<I>, parent: I, stack: Option<Axis>, horizontal: bool, vertical: bool, count: nat,
) -> Seq<(I, Axis, Kind)>
    decreases count
{
    if count == 0 { Seq::empty() }
    else {
        available_requests(inputs, parent, stack, horizontal, vertical, (count - 1) as nat)
            + available_child_requests(inputs, inputs.links.children[parent][count - 1], stack, horizontal, vertical)
    }
}

pub(crate) open spec fn edited_parent<I>(inputs: ReaderInputs<I>, node: I) -> Option<SeedParent<I>> {
    match inputs.links.parents[node] {
        Some(id) => Some(SeedParent { id, layout: (inputs.parameters)(id).layout.arrangement }),
        None => None,
    }
}

#[verifier::opaque]
pub(crate) open spec fn extra_edit_requests<I>(
    inputs: ReaderInputs<I>, node: I, change: NodeChange, horizontal: bool, vertical: bool,
) -> Seq<(I, Axis, Kind)> {
    let parent = edited_parent(inputs, node);
    let layout = (inputs.parameters)(node).layout.arrangement;
    let stack = share_axis(layout);
    let grid = counted_axis(layout);
    let x = axis_edit_seeds(inputs, node, X, change, horizontal, parent, stack, grid);
    let y = axis_edit_seeds(inputs, node, Y, change, vertical, parent, stack, grid);
    let local = edit_axis_requests(inputs, node, X, x, parent) + edit_axis_requests(inputs, node, Y, y, parent);
    if x.child_available || y.child_available {
        local + available_requests(inputs, node, stack, x.child_available, y.child_available,
            inputs.links.children[node].len())
    } else { local }
}

pub(crate) open spec fn has_extra_edits(change: NodeChange, horizontal: bool, vertical: bool) -> bool {
    change.inner.x || change.inner.y || change.margin.x || change.margin.y
        || change.content || change.fill_weight || horizontal || vertical
}

pub(crate) open spec fn declaration_requests<I>(inputs: ReaderInputs<I>, node: I, change: NodeChange)
    -> Seq<(I, Axis, Kind)>
{
    if (inputs.parameters)(node).node.disabled { Seq::empty() }
    else {
        let direct = edited_declarations(node, change);
        let x = changed_fraction(inputs, node, X, change.declared);
        let y = changed_fraction(inputs, node, Y, change.declared);
        if has_extra_edits(change, x, y) {
            direct + extra_edit_requests(inputs, node, change, x, y)
        } else { direct }
    }
}

pub(crate) open spec fn edited_declarations<I>(node: I, change: NodeChange) -> Seq<(I, Axis, Kind)> {
    masked_declarations(node, X, change.declared) + masked_declarations(node, Y, change.declared)
}





fn remember_seeds<S: Model + ?Sized>(source: &S) -> (prior: Ghost<Seq<(S::Id, Axis, Kind)>>)
    ensures prior@ == source.seeded(),
    no_unwind
{
    Ghost(source.seeded())
}

fn first_index() -> (index: Ghost<int>)
    ensures index@ == 0,
    no_unwind
{
    Ghost(0int)
}

fn next_index(index: Ghost<int>) -> (next: Ghost<int>)
    ensures next@ == index@ + 1,
    no_unwind
{
    Ghost(index@ + 1)
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait Access: Model {
    #[cfg_attr(verus_keep_ghost, verus_spec(params =>
        requires self.inputs().links.live.contains(node),
        ensures *params == (self.inputs().parameters)(node),
        no_unwind
    ))]
    fn parameters(&self, node: Self::Id) -> &LayoutParams;

    #[cfg_attr(verus_keep_ghost, verus_spec(size =>
        requires self.inputs().links.live.contains(node),
        ensures size == (self.inputs().declaration)(node, axis, kind),
        no_unwind
    ))]
    fn read_declaration(&self, node: Self::Id, axis: Axis, kind: Kind) -> Option<Size>;

    #[cfg_attr(verus_keep_ghost, verus_spec(parent =>
        requires self.inputs().links.live.contains(node),
        ensures parent == self.inputs().links.parents[node],
            parent.is_some() ==> self.inputs().links.live.contains(parent.unwrap()),
        no_unwind
    ))]
    fn parent_id(&self, node: Self::Id) -> Option<Self::Id>;

    #[cfg_attr(verus_keep_ghost, verus_spec(child =>
        requires self.inputs().links.live.contains(node),
        ensures child == self.inputs().links.child(node, 0),
        no_unwind
    ))]
    fn first_id(&self, node: Self::Id) -> Option<Self::Id>;

    #[cfg_attr(verus_keep_ghost, verus_spec(sibling =>
        requires self.inputs().links.live.contains(node), self.inputs().links.child(parent, index@) == Some(node),
        ensures sibling == self.inputs().links.child(parent, index@ + 1),
        no_unwind
    ))]
    fn following_id(
        &self, node: Self::Id,
        #[cfg(verus_keep_ghost)] parent: Self::Id,
        #[cfg(verus_keep_ghost)] index: Ghost<int>,
    ) -> Option<Self::Id>;

    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires old(self).inputs().links.live.contains(node),
        ensures final(self).inputs() == old(self).inputs(), final(self).seeded() == old(self).seeded().push((node, axis, kind)),
        no_unwind
    ))]
    fn enqueue(&mut self, node: Self::Id, axis: Axis, kind: Kind);
}

/// Read exactly Regular, Min and Max, in their original scheduling order.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires old(source).inputs().links.live.contains(node),
    ensures final(source).inputs() == old(source).inputs(),
        final(source).seeded() == old(source).seeded() + filtered_kinds(old(source).inputs(), node, axis, filter, 3),
    no_unwind
))]
pub(crate) fn declarations<S: Access + ?Sized>(source: &mut S, node: S::Id, axis: Axis, filter: Filter) {
    #[cfg(verus_keep_ghost)]
    let prior = remember_seeds(source);
    let mut index = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant index <= 3, source.inputs() == old(source).inputs(), source.inputs().links.live.contains(node),
            prior@ == old(source).seeded(),
            source.seeded() == prior@ + filtered_kinds(old(source).inputs(), node, axis, filter, index as nat),
        decreases 3 - index,
    ))]
    while index < 3 {
        let Some(kind) = cycle_rules::declared_kind(index) else { return; };
        let size = source.read_declaration(node, axis, kind);
        if let Some(size) = size {
            if filter.accepts(size) {
                source.enqueue(node, axis, kind);
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            let result = filtered_kinds(old(source).inputs(), node, axis, filter, (index + 1) as nat);
            assert(source.seeded() =~= prior@ + result);
        }
        index += 1;
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns same_axis(found, axis), no_unwind))]
pub(crate) fn same_axis(found: Option<Axis>, axis: Axis) -> bool {
    match found {
        Some(found) => found.index() == axis.index(),
        None => false,
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires old(source).inputs().links.valid(), old(source).inputs().links.live.contains(parent),
    ensures final(source).inputs() == old(source).inputs(),
        final(source).seeded() == old(source).seeded() + available_requests(
            old(source).inputs(), parent, stack, horizontal, vertical, old(source).inputs().links.children[parent].len()),
    no_unwind
))]
fn request_children<S: Access + ?Sized>(
    source: &mut S, parent: S::Id, stack: Option<Axis>, horizontal: bool, vertical: bool,
) {
    let mut next = source.first_id(parent);
    #[cfg(verus_keep_ghost)]
    let mut index = first_index();
    #[cfg(verus_keep_ghost)]
    let prior = remember_seeds(source);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant source.inputs() == old(source).inputs(), source.inputs().links.valid(),
            source.inputs().links.live.contains(parent), next == source.inputs().links.child(parent, index@),
            0 <= index@ <= source.inputs().links.children[parent].len(),
            prior@ == old(source).seeded(),
            source.seeded() == prior@ + available_requests(source.inputs(), parent, stack, horizontal, vertical, index@ as nat),
        decreases source.inputs().links.children[parent].len() - index@,
    ))]
    loop {
        let Some(child) = next else { return; };
        #[cfg(verus_keep_ghost)]
        proof! { assert(child == source.inputs().links.children[parent][index@]); }
        next = source.following_id(
            child,
            #[cfg(verus_keep_ghost)] parent,
            #[cfg(verus_keep_ghost)] index,
        );
        if !source.parameters(child).node.disabled {
            let in_flow = !source.parameters(child).item.free_placement;
            let reframed = source.parameters(child).reframed();
            if horizontal || reframed && vertical {
                let in_stack = !reframed && same_axis(stack, X) && in_flow;
                declarations(source, child, X, Filter::ParentFinal { in_stack });
            }
            if vertical || reframed && horizontal {
                let in_stack = !reframed && same_axis(stack, Y) && in_flow;
                declarations(source, child, Y, Filter::ParentFinal { in_stack });
            }
        }
        #[cfg(verus_keep_ghost)]
        {
            proof! {
                let result = available_requests(source.inputs(), parent, stack, horizontal, vertical, (index@ + 1) as nat);
                assert(source.seeded() =~= prior@ + result);
            }
            index = next_index(index);
        }
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(fraction =>
    requires old(source).inputs().links.live.contains(node),
    ensures final(source).inputs() == old(source).inputs(),
        fraction == changed_fraction(old(source).inputs(), node, axis, mask),
        final(source).seeded() == old(source).seeded() + masked_declarations(node, axis, mask),
    no_unwind
))]
fn changed_declarations<S: Access + ?Sized>(source: &mut S, node: S::Id, axis: Axis, mask: u8) -> bool {
    let mut fraction = false;
    if declaration_changed(mask, cycle_rules::slot_index(axis.index(), Kind::Regular)) {
        source.enqueue(node, axis, Kind::Regular);
        fraction = matches!(source.parameters(node).rules.size.component(axis), Size::Frac(_));
    }
    if declaration_changed(mask, cycle_rules::slot_index(axis.index(), Kind::Min)) {
        source.enqueue(node, axis, Kind::Min);
    }
    if declaration_changed(mask, cycle_rules::slot_index(axis.index(), Kind::Max)) {
        source.enqueue(node, axis, Kind::Max);
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(source.seeded() =~= old(source).seeded() + masked_declarations(node, axis, mask)); }
    fraction
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
#[derive(Clone, Copy)]
pub(crate) struct SeedParent<I> {
    pub(crate) id: I,
    pub(crate) layout: ChildrenLayout,
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(work =>
    requires old(source).inputs().links.live.contains(node),
        parent.is_some() ==> old(source).inputs().links.live.contains(parent.unwrap().id),
    ensures final(source).inputs() == old(source).inputs(),
        work == axis_edit_seeds(old(source).inputs(), node, axis, change, fraction, parent, stack, grid),
        final(source).seeded() == old(source).seeded() + edit_axis_requests(old(source).inputs(), node, axis, work, parent),
    no_unwind
))]
fn seed_axis<S: Access + ?Sized>(
    source: &mut S, node: S::Id, axis: Axis, change: NodeChange, fraction: bool,
    parent: Option<SeedParent<S::Id>>, stack: Option<Axis>, grid: Option<Axis>,
) -> Seeds {
    let vertical = matches!(axis, Axis::Y);
    let reframed = source.parameters(node).reframed();
    let (placed_parent, parent_stack) = match parent {
        Some(parent) => (
            layout_reads_of(&parent.layout, Phase::Allocate, vertical).margins
                || reframed && layout_reads_of(&parent.layout, Phase::Allocate, !vertical).margins,
            share_axis_of(&parent.layout),
        ),
        None => (false, None),
    };
    let params = source.parameters(node);
    let inputs = AxisEdits {
        inner: *change.inner.component(axis), other_inner: *change.inner.component(axis.other()),
        content: change.content,
        margin: if reframed { change.margin.x || change.margin.y } else { *change.margin.component(axis) },
        weight: change.fill_weight,
        regular_fraction: fraction,
    };
    let work = inputs.seeds(Context {
        in_flow: !params.item.free_placement, placed_parent, parent_stack_axis: same_axis(parent_stack, axis) || reframed && parent_stack.is_some(),
        stack_axis: same_axis(stack, axis), width_grid: grid.is_some(), grid_main: same_axis(grid, axis),
        wraps_text: params.text_wraps_on(axis),
        parent_templated: match parent {
            Some(parent) => crate::grid_content::templated(*source.parameters(parent.id), vertical)
                || reframed && crate::grid_content::templated(*source.parameters(parent.id), !vertical),
            None => false,
        },
        chain_link: match parent {
            Some(parent) => layout_reads_of(&parent.layout, Phase::Allocate, !vertical).chain
                || reframed && layout_reads_of(&parent.layout, Phase::Allocate, vertical).chain,
            None => false,
        },
        templated: crate::grid_content::templated(*params, vertical),
    });
    if work.own_intrinsic || work.own_fill {
        declarations(source, node, axis, Filter::Own { intrinsic: work.own_intrinsic, fill: work.own_fill });
    }
    if work.own_final { source.enqueue(node, axis, Kind::Final); }
    if work.own_share { source.enqueue(node, axis, Kind::EvenShare); }
    if let Some(parent) = parent {
        if work.parent_intrinsic { declarations(source, parent.id, axis, Filter::FitContent); }
        if work.parent_share { source.enqueue(parent.id, axis, Kind::EvenShare); }
        if work.parent_final { source.enqueue(parent.id, axis, Kind::Final); }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(work == axis_edit_seeds(old(source).inputs(), node, axis, change, fraction, parent, stack, grid)) by {
            reveal(axis_edit_seeds);
        };
        assert(source.seeded() =~= old(source).seeded() + edit_axis_requests(old(source).inputs(), node, axis, work, parent)) by {
            reveal(edit_axis_requests);
        };
    }
    work
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires old(source).inputs().links.valid(), old(source).inputs().links.live.contains(node),
    ensures final(source).inputs() == old(source).inputs(),
        final(source).seeded() == old(source).seeded()
            + extra_edit_requests(old(source).inputs(), node, change, horizontal, vertical),
    no_unwind
))]
fn seed_additional_edits<S: Access + ?Sized>(
    source: &mut S, node: S::Id, change: NodeChange, horizontal: bool, vertical: bool,
) {
    let parent = match source.parent_id(node) {
        Some(id) => Some(SeedParent { id, layout: source.parameters(id).layout.arrangement }),
        None => None,
    };
    let layout = source.parameters(node).layout.arrangement;
    let stack = share_axis_of(&layout);
    let grid = counted_axis_of(&layout);
    let x = seed_axis(source, node, X, change, horizontal, parent, stack, grid);
    let y = seed_axis(source, node, Y, change, vertical, parent, stack, grid);
    if x.child_available || y.child_available {
        request_children(source, node, stack, x.child_available, y.child_available);
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        let input = old(source).inputs();
        assert(parent == edited_parent(input, node));
        assert(grid == counted_axis((input.parameters)(node).layout.arrangement));
        let local = edit_axis_requests(input, node, X, x, parent) + edit_axis_requests(input, node, Y, y, parent);
        let additional = if x.child_available || y.child_available {
            local + available_requests(input, node, stack, x.child_available, y.child_available,
                input.links.children[node].len())
        } else { local };
        assert(additional =~= extra_edit_requests(input, node, change, horizontal, vertical)) by {
            reveal(extra_edit_requests);
        };
        assert(source.seeded() =~= old(source).seeded() + additional);
    }
}

/// Seed concrete declarations, then notify affected siblings and children.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires old(source).inputs().links.valid(), old(source).inputs().links.live.contains(node),
    ensures final(source).inputs() == old(source).inputs(),
        final(source).seeded() == old(source).seeded() + declaration_requests(old(source).inputs(), node, change),
        (old(source).inputs().parameters)(node).node.disabled ==> final(source).seeded() == old(source).seeded(),
        !(old(source).inputs().parameters)(node).node.disabled ==>
            final(source).seeded().take((old(source).seeded().len() + edited_declarations(node, change).len()) as int)
                == old(source).seeded() + edited_declarations(node, change),
    no_unwind
))]
pub(crate) fn edited<S: Access + ?Sized>(source: &mut S, node: S::Id, change: NodeChange) {
    if source.parameters(node).node.disabled {
        return;
    }
    let horizontal = changed_declarations(source, node, X, change.declared);
    let vertical = changed_declarations(source, node, Y, change.declared);
    #[cfg(verus_keep_ghost)]
    proof! { assert(source.seeded() =~= old(source).seeded() + edited_declarations(node, change)); }
    if !change.inner.x && !change.inner.y && !change.margin.x && !change.margin.y
        && !change.content && !change.fill_weight && !horizontal && !vertical
    {
        return;
    }
    seed_additional_edits(source, node, change, horizontal, vertical);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(source.seeded() =~= old(source).seeded() + declaration_requests(old(source).inputs(), node, change));
    }
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires old(source).inputs().links.live.contains(node),
    ensures final(source).inputs() == old(source).inputs(),
        final(source).seeded() == old(source).seeded() + content_requests(old(source).inputs(), node),
    no_unwind
))]
pub(crate) fn content_edited<S: Access + ?Sized>(source: &mut S, node: S::Id) {
    if !source.parameters(node).node.disabled {
        declarations(source, node, X, Filter::FitContent);
        declarations(source, node, Y, Filter::FitContent);
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(source.seeded() =~= old(source).seeded() + content_requests(old(source).inputs(), node)); }
}

#[cfg(verus_keep_ghost)]
verus! {

pub(crate) open spec fn wrap_cross_axis(axis: Axis) -> Axis {
    if axis is X { Y } else { X }
}

/// The Wrap-specific suffix of the ordinary ranked notification.
pub(crate) open spec fn wrap_readers<I>(inputs: ReaderInputs<I>, node: I, axis: Axis, kind: Kind)
    -> Seq<(I, Axis, Kind)>
{
    let style = (inputs.parameters)(node);
    let own = match line_axis(style.layout.arrangement) {
        Some(main) => {
            if kind is EvenShare && main.index() == axis.index() {
                seq![(node, wrap_cross_axis(axis), Kind::Flow)]
            } else if kind is Flow && main.index() != axis.index() {
                filtered_kinds(inputs, node, axis, Filter::FitContent, 3)
            } else { Seq::empty() }
        }
        None => Seq::empty(),
    };
    let parent_requests =
        if !(kind is Regular || kind is Min || kind is Max) || style.item.free_placement || style.node.disabled {
            Seq::empty()
        } else {
            match (inputs.links.parents[node], (inputs.declaration)(node, axis, kind)) {
                (Some(parent), Some(size)) => match line_axis((inputs.parameters)(parent).layout.arrangement) {
                    Some(main) => {
                        if main.index() != axis.index() && size.dependency_form().contributes_to_intrinsic() {
                            seq![(parent, axis, Kind::Flow)]
                        } else { Seq::empty() }
                    }
                    None => Seq::empty(),
                },
                _ => Seq::empty(),
            }
        };
    own + parent_requests
}

/// The cross-flow producer explicitly reads the main EvenShare request.
/// Rebuilding share side words therefore wakes that producer even if its
/// ordinary scalar word is unchanged.
pub(crate) proof fn native_wrap_share_requests_flow<I: Copy>(
    inputs: ReaderInputs<I>, topology: crate::dependencies::sizing_requests::Topology<I>,
    node: I, main: Axis,
)
    requires
        line_axis((inputs.parameters)(node).layout.arrangement) == Some(main),
        (topology.flow_mode)(node) == crate::dependencies::sizing_requests::FlowMode::Wrap(main is Y),
    ensures ({
        let cross = wrap_cross_axis(main);
        let flow = crate::dependencies::sizing_requests::target(node, cross is Y, Kind::Flow);
        let share = crate::dependencies::sizing_requests::target(node, main is Y, Kind::EvenShare);
        let reads = crate::dependencies::sizing_requests::inputs(topology, flow);
        &&& reads.len() > 0 && reads[0] == share
        &&& wrap_readers(inputs, node, main, Kind::EvenShare) == seq![(node, cross, Kind::Flow)]
    }),
{
    use crate::dependencies::sizing_requests as requests;
    let rows = requests::wrap_rows(topology, node, main is Y);
    let own = crate::wrap_schedule::own::<I>(crate::wrap_schedule::kernel::Producer::Cross);
    let prefix = seq![requests::wrap_slot(node, main is Y, own, requests::request_turned(topology, own), requests::request_transformed(topology, own))];
    let trailing = crate::wrap_schedule::child_requests(rows, crate::wrap_schedule::kernel::Producer::Cross, rows.len());
    let prefix_and_rows = prefix + trailing.map_values(|req| requests::wrap_slot(node, main is Y, req, requests::request_turned(topology, req), requests::request_transformed(topology, req)));
    assert(prefix_and_rows[0] == prefix[0]);
}

pub(crate) open spec fn changed_on_axis(changes: Xy<bool>, axis: Axis) -> bool {
    if axis is X { changes.x } else { changes.y }
}

/// Direct line-geometry edits can wake a Flow slot without a changed size word.
pub(crate) open spec fn wrap_edit_requests<I>(inputs: ReaderInputs<I>, node: I, change: NodeChange)
    -> Seq<(I, Axis, Kind)>
{
    let style = (inputs.parameters)(node);
    if style.node.disabled {
        Seq::empty()
    } else {
        let own = match line_axis(style.layout.arrangement) {
            Some(axis) => {
                let cross = wrap_cross_axis(axis);
                if changed_on_axis(change.inner, cross) { seq![(node, cross, Kind::Flow)] }
                else { Seq::empty() }
            }
            None => Seq::empty(),
        };
        let parent = if style.item.free_placement {
            Seq::empty()
        } else {
            match inputs.links.parents[node] {
                Some(parent) => match line_axis((inputs.parameters)(parent).layout.arrangement) {
                    Some(axis) => {
                        let cross = wrap_cross_axis(axis);
                        if changed_on_axis(change.margin, cross) { seq![(parent, cross, Kind::Flow)] }
                        else { Seq::empty() }
                    }
                    None => Seq::empty(),
                }
                None => Seq::empty(),
            }
        };
        own + parent
    }
}

}

/// Line spacing and a child's cross margin are direct inputs to the line
/// producer, even when every declared size word compares equal.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires old(source).inputs().links.live.contains(node),
    ensures final(source).inputs() == old(source).inputs(),
        final(source).seeded() == old(source).seeded() + wrap_edit_requests(old(source).inputs(), node, change),
    no_unwind
))]
pub(crate) fn wrap_edit<S: Access + ?Sized>(source: &mut S, node: S::Id, change: NodeChange) {
    let p = source.parameters(node);
    if p.node.disabled { return; }
    let placed = !p.item.free_placement;
    if let Some(axis) = line_axis_of(&p.layout.arrangement) {
        let cross = axis.other();
        if *change.inner.component(cross) { source.enqueue(node, cross, Kind::Flow); }
    }
    if placed {
        if let Some(parent) = source.parent_id(node) {
            if let Some(axis) = line_axis_of(&source.parameters(parent).layout.arrangement) {
                let cross = axis.other();
                if *change.margin.component(cross) { source.enqueue(parent, cross, Kind::Flow); }
            }
        }
    }
}
