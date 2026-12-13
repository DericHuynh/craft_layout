//! Relayout boundaries (`docs/history/FRAMEWORK.md` §12.2), derived from the reads the
//! grammar declares rather than declared by the app.
//!
//! A node is a boundary when no slot of its parent and no slot of a sibling
//! reads any of its slots: `grammar_locality::boundary_test`, which
//! `boundary_test_closes` proves enough for the sizing grammar. Then nothing outside its subtree reads into it
//! (`proofs/grammar_locality.rs`, `reads_into_subtrees`: a read into a
//! subtree from outside reads its root, from the root's parent or a sibling
//! chained to it), its subtree's layout is a closed region, and an edit
//! inside it changes no layout outside it
//! (`attribute_grammar::closed_regions_keep_edits`).
//!
//! Placement is not in the sizing grammar: a sequence places its children
//! by their sizes. So under a parent that arranges its children (anything
//! but `Free`), a node is a boundary only if its own size reads nothing in
//! its subtree either (Flutter's condition): then an edit inside it leaves
//! its size, and so every placement outside it, as it was.
//!
//! The test enumerates the readers' inputs with the same request rules the
//! scheduler captures (`sizing_requests::request_inputs`), over every slot a
//! node has: the four declaration slots on both axes, and the share and flow
//! slots of a wrapping container (`Host::root_extra`), both axes for flow.
//! Listing more slots than a node uses only lists more reads, so the test
//! may miss a boundary, never invent one.

#[allow(unused_imports)]
use alloc::vec::Vec;
use crate::Kernel;

use super::{BatchLayoutError, Frame, Host, Kind, Node, NodeKey, Requests, sizing_requests};

/// The slots every node has, on each axis.
const DECLARED: [Kind; 4] = [Kind::Regular, Kind::Final, Kind::Min, Kind::Max];

impl Frame {
    /// Whether `row` is a relayout boundary. The root is one.
    pub(super) fn relayout_boundary<A: Kernel<NodeId = NodeKey>>(&mut self, source: &mut A, row: usize) -> Result<bool, BatchLayoutError> {
        let Some(parent) = self.nodes.get(row).copied().flatten().and_then(Node::parent) else { return Ok(true) };
        let host = Host::new(source, &self.nodes, &self.params, &mut self.records, &mut self.data, self.root);
        let mut inputs = Vec::new();
        // Its own size, where its parent places by sizes.
        let placed = !matches!(host.node_layout_params(parent).layout.arrangement, crate::ChildrenLayout::Free);
        if placed && sized_by_subtree(&host, &self.nodes, row, &mut inputs)? {
            return Ok(false);
        }
        // Its parent, then its siblings.
        let mut reader = Some(parent);
        let mut sibling = Kernel::first_child(&host, parent);
        while let Some(at) = reader {
            if at != row && reads(&host, at, row, &mut inputs)? {
                return Ok(false);
            }
            reader = sibling;
            sibling = sibling.and_then(|s| Kernel::next_sibling(&host, s));
        }
        Ok(true)
    }
}

/// Whether some slot of `row` reads a slot of one of its children: its
/// size may follow its subtree.
fn sized_by_subtree<A: Kernel<NodeId = NodeKey>>(host: &Host<'_, A>, nodes: &[Option<Node>], row: usize, inputs: &mut Vec<sizing_requests::Request<usize>>) -> Result<bool, BatchLayoutError> {
    let mut found = false;
    each_input(host, row, inputs, |input| {
        found |= nodes.get(input.node).copied().flatten().and_then(Node::parent) == Some(row);
    })?;
    Ok(found)
}

/// Every input of every slot `reader` has (see the module note).
fn each_input<A: Kernel<NodeId = NodeKey>>(host: &Host<'_, A>, reader: usize, inputs: &mut Vec<sizing_requests::Request<usize>>, mut visit: impl FnMut(sizing_requests::Request<usize>)) -> Result<(), BatchLayoutError> {
    let mut slots = Vec::new();
    for kind in DECLARED {
        slots.extend([false, true].map(|vertical| sizing_requests::target(reader, vertical, kind)));
    }
    if let Some(wrap) = crate::arrangement::wrap(&host.node_layout_params(reader).layout.arrangement) {
        slots.push(sizing_requests::target(reader, wrap.axis == crate::Axis::Y, Kind::EvenShare));
        slots.extend([false, true].map(|vertical| sizing_requests::target(reader, vertical, Kind::Flow)));
    }
    for slot in slots {
        inputs.clear();
        let listed = sizing_requests::request_inputs(Requests { host, inputs, failed: false }, slot);
        if listed.failed {
            return Err(BatchLayoutError::Capacity);
        }
        for &input in inputs.iter() {
            visit(input);
        }
    }
    Ok(())
}

/// Whether some slot of `reader` reads a slot of `row`.
fn reads<A: Kernel<NodeId = NodeKey>>(host: &Host<'_, A>, reader: usize, row: usize, inputs: &mut Vec<sizing_requests::Request<usize>>) -> Result<bool, BatchLayoutError> {
    let mut found = false;
    each_input(host, reader, inputs, |input| found |= input.node == row)?;
    Ok(found)
}
