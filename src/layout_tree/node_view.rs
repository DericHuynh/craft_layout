//! Borrowed views of a tree's nodes, checked once.
//!
//! [`LayoutTree::view`] checks a [`NodeId`] (its tree, its slot and its
//! incarnation) and returns a [`NodeView`]. While the view exists the tree
//! is borrowed, so no edit can remove or replace the node: reading the
//! view's parameters, context, rectangle and links needs no further checks,
//! and the views of its parent, children and siblings follow the node's
//! links directly. A walk over a tree resolves its starting handle once.

use super::structural_guard::{incarnation, rectangle_available};
use super::{LayoutNode, LayoutTree, NodeKey};
use crate::{LayoutParams, NodeId, TreeError, XyRect};

/// A node of a borrowed [`LayoutTree`], checked when the view was made.
pub struct NodeView<'a, T> {
    tree: &'a LayoutTree<T>,
    key: NodeKey,
    record: &'a LayoutNode,
}

impl<T> Clone for NodeView<'_, T> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for NodeView<'_, T> {}

impl<T> PartialEq for NodeView<'_, T> {
    /// The same node of the same tree.
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        core::ptr::eq(self.tree, other.tree) && self.key == other.key
    }
}

impl<T> Eq for NodeView<'_, T> {}

impl<T> core::fmt::Debug for NodeView<'_, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "NodeView({:?})", self.key)
    }
}

impl<T> LayoutTree<T> {
    /// A view of `node`, or the error a lookup through `node` would report.
    #[inline]
    pub fn view(&self, node: &NodeId) -> Result<NodeView<'_, T>, TreeError> {
        let record = self.resolve_node(node)?;
        Ok(NodeView { tree: self, key: node.key(), record })
    }

    #[inline]
    fn view_of(&self, key: Option<NodeKey>) -> Option<NodeView<'_, T>> {
        let key = key?;
        let record = self.nodes.get(key)?;
        Some(NodeView { tree: self, key, record })
    }
}

impl<'a, T> NodeView<'a, T> {
    /// The node's handle.
    #[inline]
    pub fn id(&self) -> NodeId {
        NodeId::new(&self.tree.owner, self.key, incarnation(self.record.identity))
    }

    /// The node's layout parameters.
    #[inline]
    pub fn params(&self) -> &'a LayoutParams {
        self.tree.params_table.get(self.record.params)
    }

    /// The node's context, if it has one.
    #[inline]
    pub fn context(&self) -> Option<&'a T> {
        let key = self.record.context?;
        self.tree.contexts.as_ref()?.get(key)
    }

    /// The last published rectangle in logical pixels, as
    /// [`LayoutTree::layout`] reports it.
    #[inline]
    pub fn layout(&self) -> Result<XyRect, TreeError> {
        if rectangle_available(self.record.identity, self.record.disabled()) {
            Ok(self.tree.rects.get(self.key.word() as usize).copied().unwrap_or_default())
        } else {
            Err(TreeError::LayoutUnavailable)
        }
    }

    /// The node's parent; `None` for the root.
    #[inline]
    pub fn parent(&self) -> Option<NodeView<'a, T>> {
        self.tree.view_of(self.record.parent)
    }

    /// The node's first child.
    #[inline]
    pub fn first_child(&self) -> Option<NodeView<'a, T>> {
        self.tree.view_of(self.record.first_child)
    }

    /// The node's last child.
    #[inline]
    pub fn last_child(&self) -> Option<NodeView<'a, T>> {
        self.tree.view_of(self.tree.last_of(self.key))
    }

    /// The sibling after the node.
    #[inline]
    pub fn next_sibling(&self) -> Option<NodeView<'a, T>> {
        self.tree.view_of(self.record.next_sibling)
    }

    /// The sibling before the node.
    #[inline]
    pub fn prev_sibling(&self) -> Option<NodeView<'a, T>> {
        self.tree.view_of(self.tree.previous_of(self.key))
    }

    /// The node's children, in order.
    #[inline]
    pub fn children(&self) -> impl Iterator<Item = NodeView<'a, T>> + use<'a, T> {
        let bound = self.tree.nodes.len();
        core::iter::successors(self.first_child(), |child| child.next_sibling()).take(bound)
    }
}

#[cfg(test)]
mod tests {
    use crate::{LayoutParams, LayoutTree, NodeId, Size, TreeError, Xy};
    use alloc::vec::Vec;

    #[test]
    fn views_agree_with_handle_lookups() {
        let mut tree: LayoutTree<u32> = LayoutTree::new();
        let root = tree.root();
        let params = LayoutParams { size: Xy::new(Size::Pixels(10.0), Size::Pixels(20.0)), ..LayoutParams::DEFAULT };
        let a = tree.add_node_with_context(&root, params, 1).unwrap();
        let b = tree.add_node(&root, params).unwrap();
        let c = tree.add_node_with_context(&a, params, 3).unwrap();
        tree.solve_layout(Xy::new(100.0, 100.0)).unwrap();

        for id in [root, NodeId::from(a), NodeId::from(b), NodeId::from(c)] {
            let view = tree.view(&id).unwrap();
            assert_eq!(view.id(), id);
            assert_eq!(view.context(), tree.context(&id).unwrap());
            assert_eq!(view.layout(), tree.layout(&id));
            assert_eq!(view.params(), tree.params(&id).unwrap());
            assert_eq!(view.parent().map(|p| p.id()), tree.parent(&id).unwrap());
            let children: Vec<NodeId> = view.children().map(|child| child.id()).collect();
            let expected: Vec<NodeId> = tree.children(&id).unwrap().map(NodeId::from).collect();
            assert_eq!(children, expected);
            assert_eq!(view.first_child().map(|v| v.id()), tree.first_child(&id).unwrap().map(NodeId::from));
            assert_eq!(view.next_sibling().map(|v| v.id()), tree.next_sibling(&id).unwrap().map(NodeId::from));
        }
        assert_eq!(tree.view(&NodeId::from(a)).unwrap(), tree.view(&NodeId::from(a)).unwrap());
        assert_ne!(tree.view(&NodeId::from(a)).unwrap(), tree.view(&NodeId::from(b)).unwrap());

        let stale = NodeId::from(c);
        tree.remove(&c).unwrap();
        assert_eq!(tree.view(&stale).err(), Some(TreeError::StaleNode));
    }
}

#[cfg(test)]
mod link_tests {
    use crate::{Destination, LayoutParams, LayoutTree, NodeId};
    use alloc::vec::Vec;

    /// Previous siblings and last children decode from the first-child
    /// encoding exactly as the child lists say, through adds, moves and
    /// removals.
    #[test]
    fn previous_and_last_match_the_child_lists() {
        let mut tree: LayoutTree = LayoutTree::new();
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut nodes: Vec<NodeId> = alloc::vec![tree.root()];
        let mut peak = 0;
        for _ in 0..3000 {
            let pick = |nodes: &Vec<NodeId>, r: u64| nodes[(r as usize) % nodes.len()];
            match next() % 10 {
                0..=5 => {
                    let parent = pick(&nodes, next());
                    if let Ok(child) = tree.add_node(&parent, LayoutParams::DEFAULT) {
                        nodes.push(child.into());
                    }
                }
                6..=8 => {
                    let node = pick(&nodes, next());
                    let target = pick(&nodes, next());
                    if let Some(child) = tree.children(&tree.parent(&node).ok().flatten().unwrap_or(tree.root())).ok()
                        .and_then(|mut children| children.find(|c| NodeId::from(*c) == node))
                    {
                        if next() % 2 == 0 {
                            let _ = tree.move_node(&child, Destination::LastChildOf(&target));
                        } else if let Some(before) = tree.children(&target).ok().and_then(|mut c| c.next()) {
                            let _ = tree.move_node(&child, Destination::Before(&before));
                        }
                    }
                }
                _ => {
                    let node = pick(&nodes, next());
                    if let Ok(Some(parent)) = tree.parent(&node)
                        && let Some(child) = tree.children(&parent).ok().and_then(|mut c| c.find(|c| NodeId::from(*c) == node))
                    {
                        tree.remove(&child).unwrap();
                    }
                }
            }
            nodes.retain(|node| tree.params(node).is_ok());
            if next() % 7 == 0 {
                let _ = tree.solve_layout(crate::Xy::new(100.0, 100.0));
            }
            for node in &nodes {
                let children: Vec<NodeId> = tree.children(node).unwrap().map(NodeId::from).collect();
                assert_eq!(tree.last_child(node).unwrap().map(NodeId::from), children.last().copied());
                assert_eq!(tree.first_child(node).unwrap().map(NodeId::from), children.first().copied());
                for (i, child) in children.iter().enumerate() {
                    let previous = tree.prev_sibling(child).unwrap().map(NodeId::from);
                    assert_eq!(previous, i.checked_sub(1).map(|i| children[i]));
                    assert_eq!(tree.parent(child).unwrap(), Some(*node));
                }
            }
            peak = peak.max(nodes.len());
        }
        assert!(peak > 100, "the tree stayed small: {peak}");
    }
}
