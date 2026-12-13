//! Ordered sizing requests shared by native recursion and the spill worklist.
#![allow(unexpected_cfgs)]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
#[cfg(not(verus_keep_ghost))]
use super::{cycle_rules, dependency_rules, wrap_schedule};
#[cfg(verus_keep_ghost)]
use crate::cycles::kernel as cycle_rules;
#[cfg(verus_keep_ghost)]
use crate::wrap_schedule::kernel as wrap_schedule;
#[cfg(verus_keep_ghost)]
use crate::wrap_schedule as wrap_spec;
#[cfg(verus_keep_ghost)]
use super::rules as dependency_rules;
use crate::declarations::{Axis, LayoutParams, Size, X, Y};
use cycle_rules::Kind;
use wrap_schedule::{FlowRequestSchedule, Model as WrapModel, Producer, Request as WrapRequest};
use dependency_rules::{Form, Input};

#[cfg(verus_keep_ghost)]
#[path = "../proofs/sizing_live.rs"]
pub(crate) mod live;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
#[derive(Clone, Copy)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug))]
pub(crate) struct Request<I> {
    pub(crate) node: I,
    pub(crate) vertical: bool,
    pub(crate) kind: Kind,
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns target(node, vertical, kind), no_unwind))]
pub(crate) fn target<I: Copy>(node: I, vertical: bool, kind: Kind) -> Request<I> {
    Request { node, vertical, kind }
}

/// The axis a node reads a neighbour on, given its own: across the edge
/// between a turned node (`LayoutParams::turned`) and its parent the axes
/// swap, so a parent reads a turned child on the child's other axis and a
/// turned child reads its parent on the parent's other axis
/// (`GEOMETRY.md` §2.2). Everywhere else the axis is the same.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns across(vertical, turned), no_unwind))]
pub(crate) fn across(vertical: bool, turned: bool) -> bool {
    vertical != turned
}

impl<I> Request<I> {
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.axis(), no_unwind))]
    pub(crate) fn axis(&self) -> Axis { if self.vertical { Y } else { X } }
}

impl Size {
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.dependency_form(), no_unwind))]
    pub(crate) fn dependency_form(self) -> Form {
        match self {
            Size::Pixels(_) => Form::Constant,
            Size::AspectRatio(_) => Form::Ratio,
            Size::Frac(_) => Form::Fraction,
            Size::Fill => Form::Fill,
            Size::FitContent | Size::MinContent | Size::Automatic => Form::Intrinsic,
        }
    }

    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.is_fill(), no_unwind))]
    pub(crate) fn is_fill(&self) -> bool {
        matches!(self, Size::Fill)
    }
}

#[cfg(not(verus_keep_ghost))]
pub(crate) trait DeclarationModel {
    type Id: Copy;
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) trait DeclarationModel {
    type Id: Copy;
    spec fn layout(&self, node: Self::Id) -> LayoutParams;
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait Declarations: DeclarationModel {
    #[cfg_attr(verus_keep_ghost, verus_spec(params =>
        ensures *params == self.layout(node),
        no_unwind
    ))]
    fn params(&self, node: Self::Id) -> &LayoutParams;

}

#[cfg(verus_keep_ghost)]
verus! {

pub(crate) open spec fn raw_size(params: LayoutParams, vertical: bool, kind: Kind) -> Option<Size> {
    match kind {
        Kind::Min => if vertical { params.rules.min.y } else { params.rules.min.x },
        Kind::Max => if vertical { params.rules.max.y } else { params.rules.max.x },
        Kind::Regular => Some(if vertical { params.rules.size.y } else { params.rules.size.x }),
        _ => None,
    }
}

pub(crate) open spec fn resolved_size(params: LayoutParams, vertical: bool, kind: Kind) -> Option<Size> {
    raw_size(params, vertical, kind)
}

pub(crate) proof fn regular_is_present(
    params: LayoutParams, vertical: bool)
    ensures resolved_size(params, vertical, Kind::Regular).is_some(),
{
}

} // verus!

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(size =>
    ensures size == resolved_size(
        host.layout(slot.node), slot.vertical, slot.kind),
    no_unwind
))]
pub(crate) fn read_declaration<A: Declarations + ?Sized>(host: &A, slot: Request<A::Id>) -> Option<Size> {
    let params = host.params(slot.node);
    let axis = slot.axis();
    let size = match slot.kind {
        Kind::Min => *params.rules.min.component(axis),
        Kind::Max => *params.rules.max.component(axis),
        Kind::Regular => Some(*params.rules.size.component(axis)),
        Kind::Final | Kind::EvenShare | Kind::Flow => return None,
    };
    size
}

// Resolve the presence of both bounds from one parameter read.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(present =>
    ensures present == (
        resolved_size(host.layout(slot.node), slot.vertical, Kind::Regular).is_some(),
        resolved_size(host.layout(slot.node), slot.vertical, Kind::Min).is_some(),
        resolved_size(host.layout(slot.node), slot.vertical, Kind::Max).is_some(),
    ),
    no_unwind
))]
pub(crate) fn final_presence<A: Declarations + ?Sized>(host: &A, slot: Request<A::Id>) -> (bool, bool, bool) {
    let params = host.params(slot.node);
    let axis = slot.axis();
    let minimum = *params.rules.min.component(axis);
    let maximum = *params.rules.max.component(axis);
    (true, minimum.is_some(), maximum.is_some())
}

#[cfg(not(verus_keep_ghost))]
pub(crate) trait RequestView {
    type Id: Copy + Eq;
}

#[cfg(not(verus_keep_ghost))]
pub(crate) trait RequestModel {
    type Id: Copy + Eq;
    type Source: RequestSource<Id = Self::Id> + ?Sized;
}

#[cfg(verus_keep_ghost)]
verus! {

pub(crate) struct Child<I> {
    pub node: I,
    pub in_flow: bool,
}

#[verifier::reject_recursive_types(I)]
pub(crate) struct Topology<I> {
    pub form: spec_fn(Request<I>) -> Option<Form>,
    pub stack_parent: spec_fn(Request<I>) -> Option<I>,
    pub parent: spec_fn(I) -> Option<I>,
    pub parent_flow: spec_fn(Request<I>, I) -> bool,
    pub parent_other: spec_fn(Request<I>, I) -> bool,
    pub intrinsic_flow: spec_fn(Request<I>) -> bool,
    pub intrinsic_other: spec_fn(Request<I>) -> bool,
    /// An intrinsic slot whose own content (text, a custom measure) is
    /// measured at the node's Regular on the other axis, not its Final
    /// (`constraint_source`): an item of a wrap whose lines run along the
    /// slot's axis, whose size across is its line's, which its size here
    /// decides (css-flexbox §9.2: measured at its fit-content size).
    pub measure_basis: spec_fn(Request<I>) -> bool,
    pub children: spec_fn(I) -> Seq<Child<I>>,
    pub flow_mode: spec_fn(I) -> FlowMode,
    /// A grid's Final along an axis whose tracks read their items
    /// (`grid_content::content_template`).
    pub content_tracks: spec_fn(Request<I>) -> bool,
    /// The node's frame is its parent's turned a quarter (`across`).
    pub turned: spec_fn(I) -> bool,
    /// The node has a layout transform (`LayoutParams::transform`): its
    /// parent reads its two local Finals, and its Fill and fractions read
    /// both of its parent's.
    pub transformed: spec_fn(I) -> bool,
    /// A sibling's slot this slot follows: where an arrangement chains its
    /// children (`docs/history/LAYOUT.md` §2.2), an item's allocation along the chain's
    /// axis and its Final across it read where the item before it ended.
    /// A grid whose lanes are a template chains its items: each one's lane
    /// is chosen once the one before it is placed.
    pub chain: spec_fn(Request<I>) -> Option<Request<I>>,
    /// The stack parent whose share a flex item takes along the slot's axis
    /// (`SizeBase::Flex`): its Final reads that parent's `EvenShare`, and
    /// the parent's share reads its declarations, not its Final.
    pub flex_parent: spec_fn(Request<I>) -> Option<I>,
    /// Whether the node is a flex item along the slot's axis
    /// (`LayoutParams::flexes_on`): its stack reads its declarations.
    pub flexes: spec_fn(Request<I>) -> bool,
}

pub(crate) trait RequestView {
    type Id: Copy + Eq;
    spec fn topology(&self) -> Topology<Self::Id>;
}

pub(crate) trait RequestModel {
    type Id: Copy + Eq;
    type Source: RequestSource<Id = Self::Id> + ?Sized;
    type Event;
    type Context;
    #[verifier::prophetic]
    spec fn context(&self) -> Self::Context;
    spec fn topology(&self) -> Topology<Self::Id>;
    spec fn projection(&self) -> spec_fn(Request<Self::Id>) -> Self::Event;
    spec fn requests(&self) -> Seq<Self::Event>;
}

fn snapshot<A: RequestModel>(access: &A) -> (initial: Ghost<Seq<A::Event>>)
    ensures initial@ == access.requests(),
    no_unwind
{
    Ghost(access.requests())
}

fn begin_scan() -> (cursor: Ghost<nat>)
    ensures cursor@ == 0,
    no_unwind
{
    Ghost(0nat)
}

fn step_scan(cursor: Ghost<nat>) -> (next: Ghost<nat>)
    ensures next@ == cursor@ + 1,
    no_unwind
{
    Ghost(cursor@ + 1)
}

pub(crate) open spec fn child_at<I>(children: Seq<Child<I>>, index: nat) -> Option<I> {
    if index < children.len() { Some(children[index as int].node) } else { None }
}

pub(crate) open spec fn presence<I: Copy>(topology: Topology<I>, slot: Request<I>) -> (bool, bool, bool) {
    ((topology.form)(target(slot.node, slot.vertical, Kind::Regular)).is_some(),
     (topology.form)(target(slot.node, slot.vertical, Kind::Min)).is_some(),
     (topology.form)(target(slot.node, slot.vertical, Kind::Max)).is_some())
}

pub(crate) open spec fn selected(form: Option<Form>, intrinsic: bool) -> bool {
    form.is_some() && (!intrinsic || form.unwrap().contributes_to_intrinsic())
}

pub(crate) open spec fn declaration_prefix<I: Copy>(
    topology: Topology<I>, slot: Request<I>, intrinsic: bool, count: nat,
) -> Seq<Request<I>>
    decreases count,
{
    if count == 0 {
        Seq::empty()
    } else {
        let kind = cycle_rules::declaration_order(Kind::Regular, Kind::Min, Kind::Max)@[count - 1];
        let declaration = target(slot.node, slot.vertical, kind);
        let prefix = declaration_prefix(topology, slot, intrinsic, (count - 1) as nat);
        if selected((topology.form)(declaration), intrinsic) { prefix.push(declaration) } else { prefix }
    }
}

/// Whether a node's own sizes read its parent: one of its declarations is
/// a Fill or a fraction.
pub(crate) open spec fn local_reads_parent<I: Copy>(topology: Topology<I>, node: I) -> bool {
    exists |vertical: bool, kind: Kind| (kind is Regular || kind is Min || kind is Max)
        && reads_parent_form(#[trigger] (topology.form)(target(node, vertical, kind)))
}

/// A Fill or a fraction: a form that reads the parent.
pub(crate) open spec fn reads_parent_form(form: Option<Form>) -> bool {
    match form { Some(Form::Fill) | Some(Form::Fraction) => true, _ => false }
}

/// What a parent's content size reads of a transformed child: its two local
/// Finals, the footprint's inputs; nothing when its own sizes read the
/// parent (it then counts as no content).
pub(crate) open spec fn transformed_reads<I: Copy>(topology: Topology<I>, child: I) -> Seq<Request<I>> {
    if local_reads_parent(topology, child) { Seq::empty() }
    else { seq![target(child, false, Kind::Final), target(child, true, Kind::Final)] }
}

/// What a parent's content `slot` reads of one child.
pub(crate) open spec fn child_reads<I: Copy>(topology: Topology<I>, slot: Request<I>, child: Child<I>) -> Seq<Request<I>> {
    if !child.in_flow { Seq::empty() }
    else if (topology.transformed)(child.node) { transformed_reads(topology, child.node) }
    else {
        declaration_prefix(topology, target(child.node, across(slot.vertical, (topology.turned)(child.node)), slot.kind), true, 3)
    }
}

pub(crate) open spec fn child_prefix<I: Copy>(topology: Topology<I>, slot: Request<I>, count: nat)
    -> Seq<Request<I>>
    decreases count,
{
    if count == 0 {
        Seq::empty()
    } else {
        let child = (topology.children)(slot.node)[count - 1];
        let prefix = child_prefix(topology, slot, (count - 1) as nat);
        prefix + child_reads(topology, slot, child)
    }
}

/// A content grid's Final also reads what its in-flow children declare on
/// the axis, as an intrinsic size does: and, as one does, its other Final
/// where that one assigns its children's cells (a grid that counts its
/// tracks from its extent: its rows hold the items its columns leave them).
pub(crate) open spec fn content_inputs<I: Copy>(topology: Topology<I>, slot: Request<I>) -> Seq<Request<I>> {
    if (topology.content_tracks)(slot) {
        let children = child_prefix(topology, slot, (topology.children)(slot.node).len());
        if (topology.intrinsic_other)(slot) {
            children.push(target(slot.node, !slot.vertical, Kind::Final))
        } else { children }
    } else { Seq::empty() }
}

pub(crate) open spec fn intrinsic_inputs<I: Copy>(topology: Topology<I>, slot: Request<I>)
    -> Seq<Request<I>>
{
    // Its line words or its children's declarations, then its chain's end.
    let inputs = chained(topology, slot, if (topology.intrinsic_flow)(slot) {
        seq![target(slot.node, slot.vertical, Kind::Flow)]
    } else {
        child_prefix(topology, slot, (topology.children)(slot.node).len())
    });
    if (topology.intrinsic_other)(slot) {
        inputs.push(constraint_source(topology, slot))
    } else { inputs }
}

/// What an intrinsic slot's constraint across reads: the node's other
/// Final, or its other Regular where it is measured before its line is
/// known (`Topology::measure_basis`).
pub(crate) open spec fn constraint_source<I: Copy>(topology: Topology<I>, slot: Request<I>) -> Request<I> {
    target(slot.node, !slot.vertical, if (topology.measure_basis)(slot) { Kind::Regular } else { Kind::Final })
}

/// `base`, then the slot's chain input when it has one.
pub(crate) open spec fn chained<I: Copy>(topology: Topology<I>, slot: Request<I>, base: Seq<Request<I>>) -> Seq<Request<I>> {
    match (topology.chain)(slot) {
        Some(input) => base.push(input),
        None => base,
    }
}

pub(crate) open spec fn parent_inputs<I: Copy>(topology: Topology<I>, slot: Request<I>)
    -> Seq<Request<I>>
{
    let vertical = across(slot.vertical, (topology.turned)(slot.node));
    match (topology.parent)(slot.node) {
        None => Seq::empty(),
        // Its budget is its parent's content box, on both axes.
        Some(parent) if (topology.transformed)(slot.node) =>
            seq![target(parent, false, Kind::Final), target(parent, true, Kind::Final)],
        Some(parent) => if (topology.parent_flow)(slot, parent) {
            seq![target(parent, vertical, Kind::Flow)]
        } else {
            let same = target(parent, vertical, Kind::Final);
            chained(topology, slot, if (topology.parent_other)(slot, parent) {
                seq![same, target(parent, !vertical, Kind::Final)]
            } else { seq![same] })
        },
    }
}

pub(crate) open spec fn wrap_forms<I: Copy>(
    topology: Topology<I>, child: I, main: bool, producer: Producer,
) -> [bool; 3] {
    [
        wrap_declaration(topology, target(child, main, Kind::Regular), producer),
        wrap_declaration(topology, target(child, main, Kind::Min), producer),
        wrap_declaration(topology, target(child, main, Kind::Max), producer),
    ]
}

pub(crate) open spec fn wrap_declaration<I: Copy>(
    topology: Topology<I>, slot: Request<I>, producer: Producer,
) -> bool {
    let vertical = if producer is Share { slot.vertical } else { !slot.vertical };
    let form = (topology.form)(target(slot.node, vertical, slot.kind));
    form.is_some() && if producer is Share {
        form.unwrap().contributes_to_share()
    } else { form.unwrap().contributes_to_intrinsic() }
}

pub(crate) open spec fn wrap_has_fill<I: Copy>(topology: Topology<I>, child: I, main: bool) -> bool {
    ||| (topology.flexes)(target(child, main, Kind::Regular))
    ||| (topology.form)(target(child, main, Kind::Regular)) is Some && (topology.form)(target(child, main, Kind::Regular)).unwrap() is Fill
    ||| (topology.form)(target(child, main, Kind::Min)) is Some && (topology.form)(target(child, main, Kind::Min)).unwrap() is Fill
    ||| (topology.form)(target(child, main, Kind::Max)) is Some && (topology.form)(target(child, main, Kind::Max)).unwrap() is Fill
}

/// A wrap or stack row for a transformed child: its requests are its two
/// local Finals (`wrap_slot`), whichever the producer. Its `has_fill` and
/// flags only steer which requests the schedule makes: the Share lists its
/// declarations 0 and 1, the Cross its main Final and declaration 1.
pub(crate) open spec fn transformed_row<I>(child: Child<I>) -> wrap_spec::Child<I> {
    wrap_spec::Child { id: child.node, in_flow: child.in_flow, has_fill: true, share: [true, true, false], cross: [false, true, false] }
}

pub(crate) open spec fn wrap_rows<I: Copy>(topology: Topology<I>, node: I, main: bool) -> Seq<wrap_spec::Child<I>> {
    (topology.children)(node).map_values(|child: Child<I>| if (topology.transformed)(child.node) { transformed_row(child) } else { wrap_spec::Child {
        id: child.node,
        in_flow: child.in_flow,
        has_fill: wrap_has_fill(topology, child.node, across(main, (topology.turned)(child.node))),
        share: wrap_forms(topology, child.node, across(main, (topology.turned)(child.node)), Producer::Share),
        cross: wrap_forms(topology, child.node, across(main, (topology.turned)(child.node)), Producer::Cross),
    } })
}

pub(crate) open spec fn wrap_inputs<I: Copy>(
    topology: Topology<I>, node: I, main: bool, producer: Producer,
) -> Seq<Request<I>> {
    let rows = wrap_rows(topology, node, main);
    seq![wrap_slot(node, main, wrap_spec::own(producer), request_turned(topology, wrap_spec::own(producer)), request_transformed(topology, wrap_spec::own(producer)))]
        + wrap_spec::child_requests(rows, producer, rows.len()).map_values(
            |request: WrapRequest<I>| wrap_slot(node, main, request, request_turned(topology, request), request_transformed(topology, request)),
        )
}

/// A flex item's Final reads its line's share (`Topology::flex_parent`).
pub(crate) open spec fn flex_input<I: Copy>(topology: Topology<I>, slot: Request<I>) -> Seq<Request<I>> {
    match (topology.flex_parent)(slot) {
        Some(parent) => seq![target(parent, across(slot.vertical, (topology.turned)(slot.node)), Kind::EvenShare)],
        None => Seq::empty(),
    }
}

pub(crate) open spec fn ordered_children<I: Copy>(topology: Topology<I>, slot: Request<I>) -> bool {
    match slot.kind {
        Kind::EvenShare => wrap_spec::distinct(wrap_rows(topology, slot.node, slot.vertical)),
        Kind::Flow => match (topology.flow_mode)(slot.node) {
            FlowMode::Wrap(main) => wrap_spec::distinct(wrap_rows(topology, slot.node, main)),
            FlowMode::Other => true,
        },
        _ => true,
    }
}

/// What a ratio reads of its other axis: that axis's Final, except across
/// a flex line, where it reads the item's basis there (its Regular). An
/// item's contribution to its container transfers its preferred size on
/// the line's axis, not the size the line flexes it to (css-flexbox
/// §9.9.2, css-sizing-4 §5.1); its Final across reads the flexed size
/// (`ratio_final_input`). Reading the flexed size for the contribution
/// would close a cycle through a content-sized container: its size across
/// reads the item's, which reads the line, which reads the container.
pub(crate) open spec fn ratio_source<I: Copy>(topology: Topology<I>, slot: Request<I>) -> Request<I> {
    let basis = target(slot.node, !slot.vertical, Kind::Regular);
    if (topology.flex_parent)(basis) is Some { basis } else { target(slot.node, !slot.vertical, Kind::Final) }
}

/// Whether `slot`'s axis takes its size from a ratio of a flexed axis
/// (`ratio_source`): its Final then reads the other axis's flexed Final.
pub(crate) open spec fn ratio_across_flex<I: Copy>(topology: Topology<I>, slot: Request<I>) -> bool {
    &&& (topology.form)(target(slot.node, slot.vertical, Kind::Regular)) == Some(Form::Ratio)
    &&& (topology.flex_parent)(target(slot.node, !slot.vertical, Kind::Regular)) is Some
}

/// A Final across a flex line from a ratio reads the flexed Final.
pub(crate) open spec fn ratio_final_input<I: Copy>(topology: Topology<I>, slot: Request<I>) -> Seq<Request<I>> {
    if ratio_across_flex(topology, slot) { seq![target(slot.node, !slot.vertical, Kind::Final)] } else { Seq::empty() }
}

pub(crate) open spec fn inputs<I: Copy>(topology: Topology<I>, slot: Request<I>) -> Seq<Request<I>> {
    match slot.kind {
        Kind::Final => chained(topology, slot, declaration_prefix(topology, slot, false, 3) + content_inputs(topology, slot))
            + flex_input(topology, slot) + ratio_final_input(topology, slot),
        Kind::EvenShare => wrap_inputs(topology, slot.node, slot.vertical, Producer::Share),
        Kind::Flow => match (topology.flow_mode)(slot.node) {
            FlowMode::Wrap(main) => wrap_inputs(topology, slot.node, main, Producer::Cross),
            FlowMode::Other => Seq::empty(),
        },
        _ => match (topology.form)(slot) {
            None => Seq::empty(),
            // A transformed node's Fill and fractions read its budget: both
            // of its parent's Finals.
            Some(form) if (topology.transformed)(slot.node) && (form is Fill || form is Fraction) => parent_inputs(topology, slot),
            Some(form) => match form.input_for(if form is Fill { (topology.stack_parent)(slot) } else { None }) {
                Input::None => Seq::empty(),
                Input::OppositeFinal => seq![ratio_source(topology, slot)],
                Input::ParentFinal => parent_inputs(topology, slot),
                Input::ParentShare(parent) => seq![target(parent, across(slot.vertical, (topology.turned)(slot.node)), Kind::EvenShare)],
                Input::IntrinsicChildren => intrinsic_inputs(topology, slot),
            },
        },
    }
}

} // verus!

// Inputs and sibling links stay stable while emission may solve the next slot
// immediately or submit it to the spill worklist.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait RequestSource: RequestView {
    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == (self.topology().form)(slot), no_unwind))]
    fn form(&self, slot: Request<Self::Id>) -> Option<Form>;
    #[cfg_attr(verus_keep_ghost, verus_spec(found => ensures found == presence(self.topology(), slot), no_unwind))]
    fn final_declarations(&self, slot: Request<Self::Id>) -> (bool, bool, bool);
    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == (self.topology().stack_parent)(slot), no_unwind))]
    fn stack_parent(&self, slot: Request<Self::Id>) -> Option<Self::Id>;
    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == (self.topology().parent)(node), no_unwind))]
    fn parent(&self, node: Self::Id) -> Option<Self::Id>;
    /// The stack parent whose share a flex item takes along `slot`'s axis
    /// (`SizeBase::Flex`), if it is one there.
    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == (self.topology().flex_parent)(slot), no_unwind))]
    fn flex_parent(&self, slot: Request<Self::Id>) -> Option<Self::Id>;
    /// Whether the node is a flex item along `slot`'s axis.
    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == (self.topology().flexes)(slot), no_unwind))]
    fn flexes(&self, slot: Request<Self::Id>) -> bool;
    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == (self.topology().parent_flow)(slot, parent), no_unwind))]
    fn parent_uses_flow(&self, slot: Request<Self::Id>, parent: Self::Id) -> bool;
    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == (self.topology().parent_other)(slot, parent), no_unwind))]
    fn parent_uses_other_axis(&self, slot: Request<Self::Id>, parent: Self::Id) -> bool;
    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == (self.topology().intrinsic_flow)(slot), no_unwind))]
    fn intrinsic_uses_flow(&self, slot: Request<Self::Id>) -> bool;
    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == (self.topology().content_tracks)(slot), no_unwind))]
    fn content_tracks(&self, slot: Request<Self::Id>) -> bool;
    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == (self.topology().intrinsic_other)(slot), no_unwind))]
    fn intrinsic_uses_other_axis(&self, slot: Request<Self::Id>) -> bool;
    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == (self.topology().measure_basis)(slot), no_unwind))]
    fn measures_at_basis(&self, slot: Request<Self::Id>) -> bool;
    #[cfg_attr(verus_keep_ghost, verus_spec(first =>
        ensures first == child_at((self.topology().children)(parent), 0),
        no_unwind
    ))]
    fn first_child(&self, parent: Self::Id) -> Option<Self::Id>;
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures forall |index: nat| #[trigger] child_at((self.topology().children)(parent), index) == Some(child)
            ==> result == (child_at((self.topology().children)(parent), index + 1),
                           (self.topology().children)(parent)[index as int].in_flow),
        no_unwind
    ))]
    fn child(&self, parent: Self::Id, child: Self::Id) -> (Option<Self::Id>, bool);
    /// The child after `child`, without its flow flag.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures forall |index: nat| #[trigger] child_at((self.topology().children)(parent), index) == Some(child)
            ==> result == child_at((self.topology().children)(parent), index + 1),
        no_unwind
    ))]
    fn next_child(&self, parent: Self::Id, child: Self::Id) -> Option<Self::Id>;
    #[cfg_attr(verus_keep_ghost, verus_spec(mode => ensures mode == (self.topology().flow_mode)(parent), no_unwind))]
    fn flow_mode(&self, parent: Self::Id) -> FlowMode;
    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == (self.topology().turned)(node), no_unwind))]
    fn turned(&self, node: Self::Id) -> bool;
    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == (self.topology().transformed)(node), no_unwind))]
    fn transformed(&self, node: Self::Id) -> bool;
    /// The sibling's slot `slot` follows (`Topology::chain`).
    #[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == (self.topology().chain)(slot), no_unwind))]
    fn chain(&self, slot: Request<Self::Id>) -> Option<Request<Self::Id>>;
    #[cfg_attr(verus_keep_ghost, verus_spec(row =>
        requires wrap_spec::member(wrap_rows(self.topology(), parent, main), child),
        ensures ({
            let rows = wrap_rows(self.topology(), parent, main);
            row == (wrap_spec::child_at(rows, wrap_spec::index(rows, child) + 1), wrap_spec::current(rows, child).in_flow)
        }),
        no_unwind
    ))]
    fn wrap_child(&self, parent: Self::Id, main: bool, child: Self::Id) -> (Option<Self::Id>, bool);

}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait RequestAccess: RequestModel {
    #[cfg_attr(verus_keep_ghost, verus_spec(source =>
        ensures source.topology() == self.topology(),
        no_unwind
    ))]
    fn source(&self) -> &Self::Source;

    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures final(self).topology() == old(self).topology(),
            final(self).projection() == old(self).projection(),
            final(self).context() == old(self).context(),
            final(self).requests() == old(self).requests().push((old(self).projection())(slot)),
        no_unwind
    ))]
    fn emit(&mut self, slot: Request<Self::Id>);
}

/// `ratio_final_input`, emitted.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures final(access).topology() == old(access).topology(),
        final(access).projection() == old(access).projection(),
        final(access).context() == old(access).context(),
        final(access).requests() == old(access).requests()
            + ratio_final_input(old(access).topology(), slot).map_values(old(access).projection()),
    no_unwind
))]
fn ratio_final_emission<A: RequestAccess>(access: &mut A, slot: Request<A::Id>) {
    if ratio_across_flex_of(access.source(), slot) {
        access.emit(target(slot.node, !slot.vertical, Kind::Final));
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(access.requests() =~= old(access).requests()
            + ratio_final_input(access.topology(), slot).map_values(access.projection()));
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == ratio_source(source.topology(), slot), no_unwind))]
pub(crate) fn ratio_source_of<S: RequestSource + ?Sized>(source: &S, slot: Request<S::Id>) -> Request<S::Id> {
    let basis = target(slot.node, !slot.vertical, Kind::Regular);
    if source.flex_parent(basis).is_some() { basis } else { target(slot.node, !slot.vertical, Kind::Final) }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == ratio_across_flex(source.topology(), slot), no_unwind))]
pub(crate) fn ratio_across_flex_of<S: RequestSource + ?Sized>(source: &S, slot: Request<S::Id>) -> bool {
    matches!(source.form(target(slot.node, slot.vertical, Kind::Regular)), Some(Form::Ratio))
        && source.flex_parent(target(slot.node, !slot.vertical, Kind::Regular)).is_some()
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures final(access).topology() == old(access).topology(),
        final(access).projection() == old(access).projection(),
        final(access).context() == old(access).context(),
        final(access).requests() == old(access).requests()
            + declaration_prefix(old(access).topology(), slot, false, 3).map_values(old(access).projection()),
    no_unwind
))]
fn final_declarations<A: RequestAccess>(access: &mut A, slot: Request<A::Id>) {
    let (regular, minimum, maximum) = access.source().final_declarations(slot);
    if regular { access.emit(target(slot.node, slot.vertical, Kind::Regular)); }
    if minimum { access.emit(target(slot.node, slot.vertical, Kind::Min)); }
    if maximum { access.emit(target(slot.node, slot.vertical, Kind::Max)); }
    #[cfg(verus_keep_ghost)]
    proof! {
        reveal_with_fuel(declaration_prefix, 4);
        assert(access.requests() =~= old(access).requests()
            + declaration_prefix(access.topology(), slot, false, 3).map_values(access.projection()));
    }
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures final(access).topology() == old(access).topology(),
        final(access).projection() == old(access).projection(),
        final(access).context() == old(access).context(),
        final(access).requests() == old(access).requests()
            + declaration_prefix(old(access).topology(), slot, intrinsic, 3).map_values(old(access).projection()),
    no_unwind
))]
fn declarations<A: RequestAccess>(access: &mut A, slot: Request<A::Id>, intrinsic: bool) {
    let mut index = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant access.topology() == old(access).topology(), index <= 3,
            access.projection() == old(access).projection(),
            access.context() == old(access).context(),
            access.requests() == old(access).requests()
                + declaration_prefix(access.topology(), slot, intrinsic, index as nat).map_values(access.projection()),
        decreases 3 - index,
    ))]
    while index < 3 {
        let Some(kind) = cycle_rules::declared_kind(index) else { return; };
        let declaration = target(slot.node, slot.vertical, kind);
        let use_decl = match access.source().form(declaration) {
            Some(form) => !intrinsic || form.contributes_to_intrinsic(),
            None => false,
        };
        if use_decl {
            access.emit(declaration);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            let prefix = declaration_prefix(access.topology(), slot, intrinsic, index as nat);
            let after = declaration_prefix(access.topology(), slot, intrinsic, index as nat + 1);
            assert(after == if use_decl { prefix.push(declaration) } else { prefix });
            assert(access.requests() =~= old(access).requests() + after.map_values(access.projection()));
        }
        index += 1;
    }
}

/// Whether any of `node`'s declarations is a Fill or a fraction
/// (`local_reads_parent`).
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(reads =>
    ensures reads == local_reads_parent(source.topology(), node),
    no_unwind
))]
fn reads_parent<S: RequestSource + ?Sized>(source: &S, node: S::Id) -> bool {
    let found = reads_parent_at(source, target(node, false, Kind::Regular))
        || reads_parent_at(source, target(node, false, Kind::Min))
        || reads_parent_at(source, target(node, false, Kind::Max))
        || reads_parent_at(source, target(node, true, Kind::Regular))
        || reads_parent_at(source, target(node, true, Kind::Min))
        || reads_parent_at(source, target(node, true, Kind::Max));
    #[cfg(verus_keep_ghost)]
    proof! {
        let topology = source.topology();
        if local_reads_parent(topology, node) {
            let (v, k) = choose |v: bool, k: Kind| (k is Regular || k is Min || k is Max)
                && reads_parent_form(#[trigger] (topology.form)(target(node, v, k)));
            assert(reads_parent_form((topology.form)(target(node, v, k))));
        }
        if found {
            assert(local_reads_parent(topology, node)) by {
                if reads_parent_form((topology.form)(target(node, false, Kind::Regular))) {
                    assert(reads_parent_form((topology.form)(target(node, false, Kind::Regular))));
                }
            }
        }
    }
    found
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(reads =>
    ensures reads == reads_parent_form((source.topology().form)(slot)),
    no_unwind
))]
fn reads_parent_at<S: RequestSource + ?Sized>(source: &S, slot: Request<S::Id>) -> bool {
    matches!(source.form(slot), Some(Form::Fill | Form::Fraction))
}

/// A parent's content reads of a transformed child (`transformed_reads`).
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures final(access).topology() == old(access).topology(),
        final(access).projection() == old(access).projection(),
        final(access).context() == old(access).context(),
        final(access).requests() == old(access).requests()
            + transformed_reads(old(access).topology(), child).map_values(old(access).projection()),
    no_unwind
))]
fn transformed_declarations<A: RequestAccess>(access: &mut A, child: A::Id) {
    if !reads_parent(access.source(), child) {
        access.emit(target(child, false, Kind::Final));
        access.emit(target(child, true, Kind::Final));
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(access.requests() =~= old(access).requests()
            + transformed_reads(access.topology(), child).map_values(access.projection()));
    }
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures final(access).topology() == old(access).topology(),
        final(access).projection() == old(access).projection(),
        final(access).context() == old(access).context(),
        final(access).requests() == old(access).requests()
            + child_prefix(old(access).topology(), slot, (old(access).topology().children)(slot.node).len()).map_values(old(access).projection()),
    no_unwind
))]
fn child_declarations<A: RequestAccess>(access: &mut A, slot: Request<A::Id>) {
    let mut next = access.source().first_child(slot.node);
    #[cfg(verus_keep_ghost)]
    let mut seen = begin_scan();
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant access.topology() == old(access).topology(),
            access.projection() == old(access).projection(),
            access.context() == old(access).context(),
            seen@ <= (access.topology().children)(slot.node).len(),
            next == child_at((access.topology().children)(slot.node), seen@),
            access.requests() == old(access).requests()
                + child_prefix(access.topology(), slot, seen@).map_values(access.projection()),
        ensures seen@ == (access.topology().children)(slot.node).len(),
        decreases (access.topology().children)(slot.node).len() - seen@,
    ))]
    while let Some(child) = next {
        let (following, in_flow) = access.source().child(slot.node, child);
        next = following;
        if in_flow {
            if access.source().transformed(child) {
                transformed_declarations(access, child);
            } else {
                let vertical = across(slot.vertical, access.source().turned(child));
                declarations(access, target(child, vertical, slot.kind), true);
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(access.requests() =~= old(access).requests()
                + child_prefix(access.topology(), slot, seen@ + 1).map_values(access.projection()));
        }
        #[cfg(verus_keep_ghost)]
        {
            seen = step_scan(seen);
        }
    }
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures final(access).topology() == old(access).topology(),
        final(access).projection() == old(access).projection(),
        final(access).context() == old(access).context(),
        final(access).requests() == old(access).requests()
            + intrinsic_inputs(old(access).topology(), slot).map_values(old(access).projection()),
    no_unwind
))]
fn intrinsic<A: RequestAccess>(access: &mut A, slot: Request<A::Id>) {
    if access.source().intrinsic_uses_flow(slot) {
        access.emit(target(slot.node, slot.vertical, Kind::Flow));
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(access.requests() =~= old(access).requests()
                + seq![target(slot.node, slot.vertical, Kind::Flow)].map_values(access.projection()));
        }
    } else {
        child_declarations(access, slot);
    }
    if let Some(input) = access.source().chain(slot) {
        access.emit(input);
    }
    if access.source().intrinsic_uses_other_axis(slot) {
        let kind = if access.source().measures_at_basis(slot) { Kind::Regular } else { Kind::Final };
        access.emit(target(slot.node, !slot.vertical, kind));
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(access.requests() =~= old(access).requests()
            + intrinsic_inputs(access.topology(), slot).map_values(access.projection()));
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures final(access).topology() == old(access).topology(),
        final(access).projection() == old(access).projection(),
        final(access).context() == old(access).context(),
        final(access).requests() == old(access).requests()
            + parent_inputs(old(access).topology(), slot).map_values(old(access).projection()),
    no_unwind
))]
fn parent<A: RequestAccess>(access: &mut A, slot: Request<A::Id>) {
    let vertical = across(slot.vertical, access.source().turned(slot.node));
    if let Some(parent) = access.source().parent(slot.node) {
        if access.source().transformed(slot.node) {
            access.emit(target(parent, false, Kind::Final));
            access.emit(target(parent, true, Kind::Final));
        } else if access.source().parent_uses_flow(slot, parent) {
            access.emit(target(parent, vertical, Kind::Flow));
        } else {
            access.emit(target(parent, vertical, Kind::Final));
            if access.source().parent_uses_other_axis(slot, parent) {
                access.emit(target(parent, !vertical, Kind::Final));
            }
            if let Some(input) = access.source().chain(slot) {
                access.emit(input);
            }
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(access.requests() =~= old(access).requests()
            + parent_inputs(access.topology(), slot).map_values(access.projection()));
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) enum FlowMode {
    Wrap(bool),
    Other,
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns wrap_slot(parent, main, request, turned, transformed), no_unwind))]
pub(crate) fn wrap_slot<I: Copy>(parent: I, main: bool, request: WrapRequest<I>, turned: bool, transformed: bool) -> Request<I> {
    // A child's slots on the child's axis: the other one when it is turned
    // (`turned` is the child's, for a child request). A transformed child's
    // requests are its two local Finals (`transformed_row`): its main Final
    // and declaration 0 its x, declaration 1 its y.
    let child_main = across(main, turned);
    match request {
        WrapRequest::MainFinal(child) if transformed => target(child, false, Kind::Final),
        WrapRequest::MainDeclaration(child, index) if transformed => target(child, index == 1, Kind::Final),
        WrapRequest::CrossDeclaration(child, index) if transformed => target(child, index == 1, Kind::Final),
        WrapRequest::ParentMainFinal => target(parent, main, Kind::Final),
        WrapRequest::ParentShare => target(parent, main, Kind::EvenShare),
        WrapRequest::MainFinal(child) => target(child, child_main, Kind::Final),
        WrapRequest::MainDeclaration(child, index) => {
            let kind = match cycle_rules::declared_kind(index) { Some(kind) => kind, None => Kind::Regular };
            target(child, child_main, kind)
        }
        WrapRequest::CrossDeclaration(child, index) => {
            let kind = match cycle_rules::declared_kind(index) { Some(kind) => kind, None => Kind::Regular };
            target(child, !child_main, kind)
        }
    }
}

// Whether the child a wrap request names is turned (false for the
// parent's own requests).
#[cfg(verus_keep_ghost)]
verus! {
pub(crate) open spec fn request_turned<I>(topology: Topology<I>, request: WrapRequest<I>) -> bool {
    match request {
        WrapRequest::MainFinal(child) | WrapRequest::MainDeclaration(child, _) | WrapRequest::CrossDeclaration(child, _) =>
            (topology.turned)(child),
        _ => false,
    }
}

pub(crate) open spec fn request_transformed<I>(topology: Topology<I>, request: WrapRequest<I>) -> bool {
    match request {
        WrapRequest::MainFinal(child) | WrapRequest::MainDeclaration(child, _) | WrapRequest::CrossDeclaration(child, _) =>
            (topology.transformed)(child),
        _ => false,
    }
}
}





#[cfg_attr(verus_keep_ghost, verus_verify)]
struct WrapBinding<A: RequestAccess> {
    access: A,
    parent: A::Id,
    main: bool,
}

#[cfg(not(verus_keep_ghost))]
impl<A: RequestAccess> WrapModel for WrapBinding<A> {
    type Id = A::Id;
}

#[cfg(verus_keep_ghost)]
verus! {
impl<A: RequestAccess> WrapModel for WrapBinding<A> {
    type Id = A::Id;

    type Event = A::Event;
    type Scope = (Topology<A::Id>, A::Context, A::Id, bool, spec_fn(Request<A::Id>) -> A::Event);

    closed spec fn children(&self) -> Seq<wrap_spec::Child<A::Id>> { wrap_rows(self.access.topology(), self.parent, self.main) }
    #[verifier::prophetic]
    closed spec fn scope(&self) -> Self::Scope {
        (self.access.topology(), self.access.context(), self.parent, self.main, self.access.projection())
    }
    closed spec fn project(&self) -> spec_fn(WrapRequest<A::Id>) -> Self::Event {
        let node = self.parent;
        let main = self.main;
        let project = self.access.projection();
        let topology = self.access.topology();
        |request: WrapRequest<A::Id>| project(wrap_slot(node, main, request, request_turned(topology, request), request_transformed(topology, request)))
    }
    closed spec fn requests(&self) -> Seq<Self::Event> { self.access.requests() }
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<A: RequestAccess> FlowRequestSchedule for WrapBinding<A> {
    #[inline(always)]
    fn first(&self) -> Option<Self::Id> {
        let first = self.access.source().first_child(self.parent);
        #[cfg(verus_keep_ghost)]
        proof! {
            let rows = (self.access.topology().children)(self.parent);
            assert(self.children().len() == rows.len());
            if rows.len() > 0 { assert(self.children()[0].id == rows[0].node); }
        }
        first
    }

    #[inline(always)]
    fn row(&self, child: Self::Id) -> (Option<Self::Id>, bool) {
        self.access.source().wrap_child(self.parent, self.main, child)
    }

    #[inline(always)]
    fn fills(&self, child: Self::Id) -> bool {
        // A transformed child's row steers its requests (`transformed_row`).
        if self.access.source().transformed(child) { return true; }
        // A turned child is read on its other axis (`across`).
        let main = across(self.main, self.access.source().turned(child));
        // A flex item's declarations, never its Final, feed the share.
        self.access.source().flexes(target(child, main, Kind::Regular))
            || matches!(self.access.source().form(target(child, main, Kind::Regular)), Some(Form::Fill))
            || matches!(self.access.source().form(target(child, main, Kind::Min)), Some(Form::Fill))
            || matches!(self.access.source().form(target(child, main, Kind::Max)), Some(Form::Fill))
    }

    #[inline(always)]
    fn declaration(&self, child: Self::Id, producer: Producer, index: usize) -> bool {
        let kind = match cycle_rules::declared_kind(index) { Some(kind) => kind, None => return false };
        if self.access.source().transformed(child) {
            return match producer { Producer::Share => index < 2, Producer::Cross => index == 1 };
        }
        let main = across(self.main, self.access.source().turned(child));
        let vertical = match producer { Producer::Share => main, Producer::Cross => !main };
        let needed = match self.access.source().form(target(child, vertical, kind)) {
            Some(form) => match producer {
                Producer::Share => form.contributes_to_share(),
                Producer::Cross => form.contributes_to_intrinsic(),
            },
            None => false,
        };
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(kind == if index == 0 { Kind::Regular } else if index == 1 { Kind::Min } else { Kind::Max });
            assert(needed == wrap_declaration(self.access.topology(), target(child, main, kind), producer));
        }
        needed
    }

    #[inline(always)]
    fn request(&mut self, request: WrapRequest<Self::Id>) {
        let (turned, transformed) = match request {
            WrapRequest::MainFinal(child) | WrapRequest::MainDeclaration(child, _) | WrapRequest::CrossDeclaration(child, _) =>
                (self.access.source().turned(child), self.access.source().transformed(child)),
            _ => (false, false),
        };
        self.access.emit(wrap_slot(self.parent, self.main, request, turned, transformed));
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires wrap_spec::distinct(wrap_rows(access.topology(), node, main)),
    ensures result.topology() == access.topology(), result.projection() == access.projection(),
        result.context() == access.context(),
        result.requests() == access.requests()
            + wrap_inputs(access.topology(), node, main, producer).map_values(access.projection()),
    no_unwind
))]
fn wrap<A: RequestAccess>(access: A, node: A::Id, main: bool, producer: Producer) -> A {
    let mut binding = WrapBinding { access, parent: node, main };
    wrap_schedule::request_flow_inputs(&mut binding, producer);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(binding.access.requests() =~= access.requests()
            + wrap_inputs(access.topology(), node, main, producer).map_values(access.projection()));
    }
    binding.access
}


#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires ordered_children(access.topology(), slot),
    ensures result.topology() == access.topology(), result.projection() == access.projection(),
        result.context() == access.context(),
        result.requests() == access.requests() + inputs(access.topology(), slot).map_values(access.projection()),
    no_unwind
))]
pub(crate) fn request_inputs<A: RequestAccess>(mut access: A, slot: Request<A::Id>) -> A {
    #[cfg(verus_keep_ghost)]
    let initial = snapshot(&access);
    match slot.kind {
        Kind::Final => {
            final_declarations(&mut access, slot);
            #[cfg(verus_keep_ghost)]
            let declared = snapshot(&access);
            if access.source().content_tracks(slot) {
                child_declarations(&mut access, slot);
                if access.source().intrinsic_uses_other_axis(slot) {
                    access.emit(target(slot.node, !slot.vertical, Kind::Final));
                }
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                let content = content_inputs(access.topology(), slot);
                let children = child_prefix(access.topology(), slot, (access.topology().children)(slot.node).len());
                if !(access.topology().content_tracks)(slot) {
                    assert(access.requests() =~= declared@ + Seq::empty());
                } else if (access.topology().intrinsic_other)(slot) {
                    let other = target(slot.node, !slot.vertical, Kind::Final);
                    assert(children.push(other).map_values(access.projection())
                        =~= children.map_values(access.projection()).push((access.projection())(other)));
                    assert(access.requests() =~= declared@ + content.map_values(access.projection()));
                }
            }
            if let Some(input) = access.source().chain(slot) {
                access.emit(input);
            }
            // A flex item's Final takes its share of its line.
            if let Some(parent) = access.source().flex_parent(slot) {
                access.emit(target(parent, across(slot.vertical, access.source().turned(slot.node)), Kind::EvenShare));
            }
            ratio_final_emission(&mut access, slot);
        }
        Kind::EvenShare => access = wrap(access, slot.node, slot.vertical, Producer::Share),
        Kind::Flow => match access.source().flow_mode(slot.node) {
            FlowMode::Wrap(main) => access = wrap(access, slot.node, main, Producer::Cross),
            FlowMode::Other => {}
        },
        _ => {
            if let Some(form) = access.source().form(slot) {
                let stack = if matches!(form, Form::Fill) { access.source().stack_parent(slot) } else { None };
                if matches!(form, Form::Fill | Form::Fraction) && access.source().transformed(slot.node) {
                    parent(&mut access, slot);
                } else {
                match form.input_for(stack) {
                    Input::None => {}
                    Input::OppositeFinal => access.emit(ratio_source_of(access.source(), slot)),
                    Input::ParentFinal => parent(&mut access, slot),
                    Input::ParentShare(parent) => access.emit(target(parent, across(slot.vertical, access.source().turned(slot.node)), Kind::EvenShare)),
                    Input::IntrinsicChildren => intrinsic(&mut access, slot),
                }
                }
            }
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(access.requests() =~= initial@ + inputs(access.topology(), slot).map_values(access.projection())); }
    access
}
