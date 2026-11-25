//! Slot dependency bookkeeping shared by the batch scheduler: which
//! declaration changes affect which sizing slots, and the readers of each slot.

use crate::*;

#[path = "registration_rules.rs"]
mod registration_rules;
mod inputs;
pub(crate) mod readers;
pub(crate) use readers::NodeChange;
pub(crate) use inputs::SameInput;
mod block_width;
pub(crate) use block_width::{accepts_declarations as accepts_block_declarations, width as resolve_block_width};

use crate::Axis::{X, Y};

impl NodeChange {
    /// A structural change requires rebuilding the affected dependencies.
    pub(crate) fn between(old: &LayoutParams, new: &LayoutParams, track_sizes: bool) -> Option<Self> {
        if registration_rules::sizing_structure_changed(old, new) {
            return None;
        }

        let mut change = Self::default();
        if !track_sizes {
            return Some(change);
        }
        change.declared = registration_rules::size_declaration_mask::<crate::placement_geometry::RustFloat>(old, new);
        for axis in [X, Y] {
            change.inner[axis] = !old.padding[axis].same_input(&new.padding[axis]);
            change.margin[axis] = !new.free_placement && old.margin[axis] != new.margin[axis];
        }
        change.fill_weight = !new.free_placement && !old.fill_weight.same_input(&new.fill_weight);
        let max_changed = [X, Y].into_iter().any(|axis|
            registration_rules::declaration_changed(change.declared, slot_index(axis, Kind::Max))
        );
        change.content = registration_rules::content_input_changed(
            !old.image.same_input(&new.image), new.content_measure != ContentMeasure::None,
            change.inner.x || change.inner.y, max_changed,
        );
        match (old.children_layout, new.children_layout) {
            (ChildrenLayout::Stack { spacing: a, .. }, ChildrenLayout::Stack { axis, spacing: b, .. }) if !a.same_input(&b) => {
                change.inner[axis] = true;
            }
            (ChildrenLayout::Wrap { spacing: a, line_spacing: line_a, .. }, ChildrenLayout::Wrap { axis, spacing: b, line_spacing: line_b, .. }) => {
                change.inner[axis] |= !a.same_input(&b);
                change.inner[axis.other()] |= !line_a.same_input(&line_b);
            }
            (a @ ChildrenLayout::Grid { .. }, b @ ChildrenLayout::Grid { .. }) if !a.same_input(&b) => {
                change.inner = Xy::new_symm(true);
            }
            _ => {}
        }
        Some(change)
    }
}
