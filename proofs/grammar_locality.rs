//! The layout grammar is local (`docs/history/FRAMEWORK.md` §3.4): every input of every
//! slot (`sizing_requests::inputs`, the instance dependency graph `D(T)`) is
//! an attribute of the slot's own node, of its parent, of one of its
//! children, or the slot its chain follows (the previous sibling's). This is
//! Knuth's local restriction, which `attribute_grammar::Grammar` and the
//! reader search (`ordered_plan::may_read`) rely on: it holds for every
//! document, not only the instances a frame certifies.
use vstd::prelude::*;
use super::dependencies::sizing_requests::{self as sr, Topology, Request, Child, target, inputs, wrap_slot, wrap_rows};
use crate::wrap_schedule as ws;
use crate::wrap_schedule::kernel::{Producer, Request as WrapRequest};
use crate::cycles::kernel::Kind;
use super::dependencies::rules::Input;

verus! {

/// The tree's links agree: each child a node lists names that node as its
/// parent.
pub(crate) open spec fn links_agree<I>(t: Topology<I>) -> bool {
    forall |p: I, i: int| 0 <= i < (t.children)(p).len() ==> (t.parent)(#[trigger] (t.children)(p)[i].node) == Some(p)
}

/// A Fill's stack parent is its parent.
pub(crate) open spec fn stack_parents<I>(t: Topology<I>) -> bool {
    &&& forall |s: Request<I>| #[trigger] (t.stack_parent)(s) is Some ==> (t.parent)(s.node) == (t.stack_parent)(s)
    // A flex item's stack is its parent too.
    &&& forall |s: Request<I>| #[trigger] (t.flex_parent)(s) is Some ==> (t.parent)(s.node) == (t.flex_parent)(s)
}

/// A read the grammar allows (`docs/history/FRAMEWORK.md` §3.4's vocabulary by where it
/// goes): its own node, its parent, a child, or the slot its chain follows.
pub(crate) open spec fn local_read<I>(t: Topology<I>, reader: Request<I>, input: Request<I>) -> bool {
    ||| input.node == reader.node
    ||| (t.parent)(reader.node) == Some(input.node)
    ||| (t.parent)(input.node) == Some(reader.node)
    ||| (t.chain)(reader) == Some(input)
}

pub(crate) open spec fn all_local<I>(t: Topology<I>, reader: Request<I>, s: Seq<Request<I>>) -> bool {
    forall |k: int| 0 <= k < s.len() ==> local_read(t, reader, #[trigger] s[k])
}

proof fn local_concat<I>(t: Topology<I>, reader: Request<I>, a: Seq<Request<I>>, b: Seq<Request<I>>)
    requires all_local(t, reader, a), all_local(t, reader, b),
    ensures all_local(t, reader, a + b),
{
    assert forall |k: int| 0 <= k < (a + b).len() implies local_read(t, reader, #[trigger] (a + b)[k]) by {
        if k < a.len() { assert((a + b)[k] == a[k]); } else { assert((a + b)[k] == b[k - a.len()]); }
    }
}

proof fn local_push<I>(t: Topology<I>, reader: Request<I>, a: Seq<Request<I>>, x: Request<I>)
    requires all_local(t, reader, a), local_read(t, reader, x),
    ensures all_local(t, reader, a.push(x)),
{
    assert forall |k: int| 0 <= k < a.push(x).len() implies local_read(t, reader, #[trigger] a.push(x)[k]) by {
        if k < a.len() { assert(a.push(x)[k] == a[k]); }
    }
}

/// A chained input list stays local: the chain's input is local by name.
proof fn local_chained<I: Copy>(t: Topology<I>, slot: Request<I>, base: Seq<Request<I>>)
    requires all_local(t, slot, base),
    ensures all_local(t, slot, sr::chained(t, slot, base)),
{
    match (t.chain)(slot) {
        Some(input) => local_push(t, slot, base, input),
        None => {}
    }
}

/// Every declaration a prefix lists is on the slot's node.
proof fn declarations_on_node<I: Copy>(t: Topology<I>, slot: Request<I>, intrinsic: bool, count: nat)
    ensures forall |k: int| 0 <= k < sr::declaration_prefix(t, slot, intrinsic, count).len()
        ==> (#[trigger] sr::declaration_prefix(t, slot, intrinsic, count)[k]).node == slot.node,
    decreases count,
{
    if count > 0 {
        declarations_on_node(t, slot, intrinsic, (count - 1) as nat);
    }
}

/// Every request a run of child reads lists is on one of the slot's
/// children.
proof fn child_prefix_on_children<I: Copy>(t: Topology<I>, slot: Request<I>, count: nat)
    requires links_agree(t), count <= (t.children)(slot.node).len(),
    ensures forall |k: int| 0 <= k < sr::child_prefix(t, slot, count).len()
        ==> (t.parent)((#[trigger] sr::child_prefix(t, slot, count)[k]).node) == Some(slot.node),
    decreases count,
{
    if count > 0 {
        let m = (count - 1) as nat;
        child_prefix_on_children(t, slot, m);
        let child = (t.children)(slot.node)[m as int];
        assert((t.parent)(child.node) == Some(slot.node));
        let reads = sr::child_reads(t, slot, child);
        // The child's reads are on the child.
        assert forall |k: int| 0 <= k < reads.len() implies (#[trigger] reads[k]).node == child.node by {
            if child.in_flow && !(t.transformed)(child.node) {
                declarations_on_node(t, target(child.node, sr::across(slot.vertical, (t.turned)(child.node)), slot.kind), true, 3);
            }
        }
        let prefix = sr::child_prefix(t, slot, m);
        assert(sr::child_prefix(t, slot, count) == prefix + reads);
        assert forall |k: int| 0 <= k < (prefix + reads).len()
            implies (t.parent)((#[trigger] (prefix + reads)[k]).node) == Some(slot.node) by {
            if k < prefix.len() { assert((prefix + reads)[k] == prefix[k]); }
            else { assert((prefix + reads)[k] == reads[k - prefix.len()]); }
        }
    }
}

proof fn children_local<I: Copy>(t: Topology<I>, slot: Request<I>)
    requires links_agree(t),
    ensures all_local(t, slot, sr::child_prefix(t, slot, (t.children)(slot.node).len())),
{
    child_prefix_on_children(t, slot, (t.children)(slot.node).len());
}

proof fn own_local<I: Copy>(t: Topology<I>, slot: Request<I>, s: Seq<Request<I>>)
    requires forall |k: int| 0 <= k < s.len() ==> (#[trigger] s[k]).node == slot.node,
    ensures all_local(t, slot, s),
{}

/// The id a child request of a wrap row names.
pub(crate) open spec fn names<I>(request: WrapRequest<I>) -> Option<I> {
    match request {
        WrapRequest::MainFinal(id) | WrapRequest::MainDeclaration(id, _) | WrapRequest::CrossDeclaration(id, _) => Some(id),
        _ => None,
    }
}

/// `request` names one of the first `n` rows' ids.
pub(crate) open spec fn named_by<I>(rows: Seq<ws::Child<I>>, n: nat, request: WrapRequest<I>) -> bool {
    exists |j: int| 0 <= j < n && names(request) == Some(#[trigger] rows[j].id)
}

proof fn declarations_name<I>(id: I, producer: Producer, flags: &[bool; 3], i: nat)
    ensures forall |k: int| 0 <= k < ws::declarations(id, producer, flags, i).len()
        ==> names(#[trigger] ws::declarations(id, producer, flags, i)[k]) == Some(id),
    decreases i,
{
    if i > 0 { declarations_name(id, producer, flags, (i - 1) as nat); }
}

/// Every request of the first `n` rows names one of their ids.
proof fn child_requests_name<I>(rows: Seq<ws::Child<I>>, producer: Producer, n: nat)
    requires n <= rows.len(),
    ensures forall |k: int| 0 <= k < ws::child_requests(rows, producer, n).len()
        ==> #[trigger] named_by(rows, n, ws::child_requests(rows, producer, n)[k]),
    decreases n,
{
    if n > 0 {
        let m = (n - 1) as nat;
        child_requests_name(rows, producer, m);
        let c = rows[m as int];
        let row = ws::row_requests(c, producer);
        declarations_name(c.id, producer, &c.cross, 3);
        declarations_name(c.id, producer, &c.share, 3);
        assert forall |k: int| 0 <= k < row.len() implies names(#[trigger] row[k]) == Some(c.id) by {
            if c.in_flow && producer is Cross {
                let d = ws::declarations(c.id, producer, &c.cross, 3);
                assert(row == seq![WrapRequest::MainFinal(c.id)] + d);
                if k > 0 { assert(row[k] == d[k - 1]); }
            }
        }
        let before = ws::child_requests(rows, producer, m);
        assert(ws::child_requests(rows, producer, n) == before + row);
        assert forall |k: int| 0 <= k < (before + row).len()
            implies #[trigger] named_by(rows, n, (before + row)[k]) by {
            if k < before.len() {
                assert((before + row)[k] == before[k]);
                assert(named_by(rows, m, before[k]));
                let j = choose |j: int| 0 <= j < m && names(before[k]) == Some(#[trigger] rows[j].id);
                assert(0 <= j < n && names((before + row)[k]) == Some(rows[j].id));
            } else {
                assert((before + row)[k] == row[k - before.len()]);
                assert(names(row[k - before.len()]) == Some(rows[m as int].id));
                assert(0 <= m < n && names((before + row)[k]) == Some(rows[m as int].id));
            }
        }
    }
}

/// A wrap's share and flow inputs: its own slot and its children's.
proof fn wrap_local<I: Copy>(t: Topology<I>, slot: Request<I>, main: bool, producer: Producer)
    requires links_agree(t),
    ensures all_local(t, slot, sr::wrap_inputs(t, slot.node, main, producer)),
{
    let node = slot.node;
    let rows = wrap_rows(t, node, main);
    let children = (t.children)(node);
    assert(rows.len() == children.len());
    assert forall |j: int| 0 <= j < rows.len() implies (#[trigger] rows[j]).id == children[j].node by {}
    child_requests_name(rows, producer, rows.len());
    let requests = ws::child_requests(rows, producer, rows.len());
    let mapped = requests.map_values(|request: WrapRequest<I>| wrap_slot(node, main, request, sr::request_turned(t, request), sr::request_transformed(t, request)));
    assert forall |k: int| 0 <= k < mapped.len() implies local_read(t, slot, #[trigger] mapped[k]) by {
        let request = requests[k];
        assert(named_by(rows, rows.len(), request));
        let j = choose |j: int| 0 <= j < rows.len() && names(request) == Some(#[trigger] rows[j].id);
        assert((t.parent)(children[j].node) == Some(node));
        assert(mapped[k].node == rows[j].id);
    }
    let own = wrap_slot(node, main, ws::own(producer), sr::request_turned(t, ws::own::<I>(producer)), sr::request_transformed(t, ws::own::<I>(producer)));
    assert(own.node == node);
    local_concat(t, slot, seq![own], mapped);
}

/// The parent's slots a parent-relative declaration reads.
proof fn parent_local<I: Copy>(t: Topology<I>, slot: Request<I>)
    ensures all_local(t, slot, sr::parent_inputs(t, slot)),
{
    let vertical = sr::across(slot.vertical, (t.turned)(slot.node));
    match (t.parent)(slot.node) {
        None => {}
        Some(parent) => {
            if !(t.transformed)(slot.node) && !(t.parent_flow)(slot, parent) {
                let same = target(parent, vertical, Kind::Final);
                let base = if (t.parent_other)(slot, parent) { seq![same, target(parent, !vertical, Kind::Final)] } else { seq![same] };
                assert(all_local(t, slot, base));
                local_chained(t, slot, base);
            }
        }
    }
}

/// Locality: every input of every slot is local.
pub(crate) proof fn inputs_are_local<I: Copy>(t: Topology<I>, slot: Request<I>)
    requires links_agree(t), stack_parents(t),
    ensures all_local(t, slot, inputs(t, slot)),
{
    match slot.kind {
        Kind::Final => {
            declarations_on_node(t, slot, false, 3);
            own_local(t, slot, sr::declaration_prefix(t, slot, false, 3));
            let content = sr::content_inputs(t, slot);
            if (t.content_tracks)(slot) {
                children_local(t, slot);
                let children = sr::child_prefix(t, slot, (t.children)(slot.node).len());
                if (t.intrinsic_other)(slot) { local_push(t, slot, children, target(slot.node, !slot.vertical, Kind::Final)); }
            }
            local_concat(t, slot, sr::declaration_prefix(t, slot, false, 3), content);
            local_chained(t, slot, sr::declaration_prefix(t, slot, false, 3) + content);
            // A flex item's line share, at its parent.
            let chained_base = sr::chained(t, slot, sr::declaration_prefix(t, slot, false, 3) + content);
            if let Some(parent) = (t.flex_parent)(slot) {
                assert((t.parent)(slot.node) == Some(parent));
                let share = target(parent, sr::across(slot.vertical, (t.turned)(slot.node)), Kind::EvenShare);
                assert(sr::flex_input(t, slot) == seq![share]);
                assert(local_read(t, slot, share));
                local_push(t, slot, chained_base, share);
                assert(chained_base.push(share) =~= chained_base + sr::flex_input(t, slot));
            } else {
                assert(chained_base + sr::flex_input(t, slot) =~= chained_base);
            }
        }
        Kind::EvenShare => wrap_local(t, slot, slot.vertical, Producer::Share),
        Kind::Flow => match (t.flow_mode)(slot.node) {
            sr::FlowMode::Wrap(main) => wrap_local(t, slot, main, Producer::Cross),
            sr::FlowMode::Other => {}
        },
        _ => match (t.form)(slot) {
            None => {}
            Some(form) => {
                if (t.transformed)(slot.node) && (form is Fill || form is Fraction) {
                    parent_local(t, slot);
                } else {
                    match form.input_for(if form is Fill { (t.stack_parent)(slot) } else { None }) {
                        Input::None => {}
                        Input::OppositeFinal => {}
                        Input::ParentFinal => parent_local(t, slot),
                        Input::ParentShare(parent) => {
                            assert((t.stack_parent)(slot) == Some(parent));
                        }
                        Input::IntrinsicChildren => {
                            let base = if (t.intrinsic_flow)(slot) {
                                seq![target(slot.node, slot.vertical, Kind::Flow)]
                            } else {
                                children_local(t, slot);
                                sr::child_prefix(t, slot, (t.children)(slot.node).len())
                            };
                            assert(all_local(t, slot, base));
                            local_chained(t, slot, base);
                            let chained = sr::chained(t, slot, base);
                            if (t.intrinsic_other)(slot) { local_push(t, slot, chained, target(slot.node, !slot.vertical, Kind::Final)); }
                        }
                    }
                }
            }
        },
    }
}


/// A chain follows a sibling: the slot it reads is on a node with the same
/// parent (`Topology::chain`).
pub(crate) open spec fn chains_siblings<I>(t: Topology<I>) -> bool {
    forall |s: Request<I>| #[trigger] (t.chain)(s) is Some ==> (t.parent)((t.chain)(s)->Some_0.node) == (t.parent)(s.node)
}

/// `n` lies in `b`'s subtree, within `steps` parents.
pub(crate) open spec fn within<I>(t: Topology<I>, n: I, b: I, steps: nat) -> bool
    decreases steps,
{
    n == b || (steps > 0 && match (t.parent)(n) {
        Some(p) => within(t, p, b, (steps - 1) as nat),
        None => false,
    })
}

/// Inside a subtree, everything below an element of it is in it too.
proof fn within_child<I>(t: Topology<I>, c: I, n: I, b: I, steps: nat)
    requires (t.parent)(c) == Some(n), within(t, n, b, steps),
    ensures within(t, c, b, steps + 1),
{
    if c != b {
        assert(within(t, n, b, ((steps + 1) - 1) as nat));
    }
}

/// Reads into a subtree (`docs/history/FRAMEWORK.md` §12.2): a slot outside `b`'s subtree
/// that reads a slot inside it reads one of `b`'s own slots, and is `b`'s
/// parent's (reading its child) or a sibling's that chains to `b`. So `b`
/// is a relayout boundary, its subtree's layout a closed region
/// (`attribute_grammar::closed_regions_keep_edits`), as soon as neither its
/// parent's slots nor its siblings' chains read `b`'s slots.
pub(crate) proof fn reads_into_subtrees<I: Copy>(t: Topology<I>, slot: Request<I>, b: I, steps: nat, k: int)
    requires
        links_agree(t), stack_parents(t), chains_siblings(t),
        0 <= k < inputs(t, slot).len(),
        within(t, inputs(t, slot)[k].node, b, steps),
        forall |s: nat| !within(t, slot.node, b, s),
    ensures
        inputs(t, slot)[k].node == b,
        (t.parent)(b) == Some(slot.node) || ((t.chain)(slot) == Some(inputs(t, slot)[k]) && (t.parent)(slot.node) == (t.parent)(b)),
{
    inputs_are_local(t, slot);
    let input = inputs(t, slot)[k];
    assert(local_read(t, slot, input));
    if input.node == slot.node {
        assert(within(t, slot.node, b, steps));
    } else if (t.parent)(slot.node) == Some(input.node) {
        within_child(t, slot.node, input.node, b, steps);
    } else if (t.parent)(input.node) == Some(slot.node) {
        if input.node != b {
            assert(within(t, slot.node, b, (steps - 1) as nat));
        }
    } else {
        assert((t.chain)(slot) == Some(input));
        assert((t.parent)(input.node) == (t.parent)(slot.node));
        if input.node != b {
            let p = (t.parent)(input.node)->Some_0;
            assert(within(t, p, b, (steps - 1) as nat));
            within_child(t, slot.node, p, b, (steps - 1) as nat);
        }
    }
}

/// The relayout-boundary test (`layout_tree/batch/boundary.rs`): no slot of
/// `b`'s parent, and no slot of a sibling of `b`, has an input on `b`.
pub(crate) open spec fn boundary_test<I: Copy>(t: Topology<I>, b: I) -> bool {
    forall |slot: Request<I>, k: int|
        ((t.parent)(b) == Some(slot.node) || (slot.node != b && (t.parent)(slot.node) == (t.parent)(b)))
        && 0 <= k < inputs(t, slot).len()
        ==> (#[trigger] inputs(t, slot)[k]).node != b
}

/// The test is enough: for a node with a parent (the engine counts the root
/// a boundary outright), when it holds no slot outside `b`'s subtree reads a
/// slot inside it, so `b`'s subtree is a closed region of the layout
/// grammar (`attribute_grammar::closed`) and an edit inside it changes no
/// layout outside it (`attribute_grammar::closed_regions_keep_edits`).
pub(crate) proof fn boundary_test_closes<I: Copy>(t: Topology<I>, b: I, slot: Request<I>, steps: nat, k: int)
    requires
        links_agree(t), stack_parents(t), chains_siblings(t),
        boundary_test(t, b),
        (t.parent)(b) is Some,
        0 <= k < inputs(t, slot).len(),
        forall |s: nat| !within(t, slot.node, b, s),
    ensures !within(t, inputs(t, slot)[k].node, b, steps),
{
    if within(t, inputs(t, slot)[k].node, b, steps) {
        reads_into_subtrees(t, slot, b, steps, k);
        assert(!within(t, slot.node, b, 0));
        assert(slot.node != b);
        // Its parent's slot, or a sibling's: the test rules both out.
        assert((inputs(t, slot)[k]).node != b);
    }
}

} // verus!
