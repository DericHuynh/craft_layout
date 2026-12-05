//! Slot dependency bookkeeping shared by the batch scheduler: which
//! declaration changes affect which sizing slots, and the readers of each slot.

use crate::*;

#[path = "registration_rules.rs"]
mod registration_rules;
mod inputs;
mod parts;
pub(crate) mod readers;
pub(crate) use readers::NodeChange;
pub(crate) use inputs::{SameInput, same_implicit, same_rows};
pub(crate) use parts::Parts;

use crate::Axis::{X, Y};

impl NodeChange {
    /// The sizing inputs an edit changed, given the parts it changed
    /// (`parts` holds every part in which `old` and `new` differ): each
    /// part's fields are compared only when the edit names it. `None`: a
    /// structural change, which requires rebuilding the affected dependencies.
    pub(crate) fn between(old: &LayoutParams, new: &LayoutParams, parts: Parts, track_sizes: bool) -> Option<Self> {
        debug_assert!(Parts::differing(old, new, Parts::ALL) == Parts::differing(old, new, parts), "an unnamed part changed");
        if registration_rules::sizing_structure_changed(old, new) {
            return None;
        }

        let mut change = Self::default();
        if !track_sizes {
            return Some(change);
        }
        // The node's own rules: its declarations and padding.
        if parts.has(Parts::RULES) {
            change.declared = registration_rules::size_declaration_mask::<crate::placement_geometry::RustFloat>(old, new);
            for axis in [X, Y] {
                change.inner[axis] = !old.rules.padding[axis].same_input(&new.rules.padding[axis]);
            }
        }
        // Its item: how its parent places it.
        if parts.has(Parts::ITEM) {
            for axis in [X, Y] {
                change.margin[axis] = !new.item.free_placement && old.item.margin[axis] != new.item.margin[axis];
            }
            change.fill_weight = !new.item.free_placement && !old.item.fill_weight.same_input(&new.item.fill_weight);
        }
        // Its content: its image, and what a custom measure is told (its
        // padding and pixel maxima).
        let max_changed = [X, Y].into_iter().any(|axis|
            registration_rules::declaration_changed(change.declared, slot_index(axis, Kind::Max))
        );
        change.content = registration_rules::content_input_changed(
            parts.has(Parts::MEASURE) && !old.measure.image.same_input(&new.measure.image), new.measure.custom != ContentMeasure::None,
            change.inner.x || change.inner.y, max_changed,
        );
        // Its layout: the gaps its children are sized between.
        if parts.has(Parts::LAYOUT) {
            Self::gaps(&mut change, old, new);
        }
        // A grid's tracks from a template are sized within its pixel bounds
        // on the axis (`solve::sized_tracks`: they stretch to its minimum
        // and stop at its maximum), read from its declarations and not from
        // its slots: a change of either sizes its tracks, and with them its
        // content and its children, as a change of its inner extent does.
        if parts.has(Parts::RULES) {
            for axis in [X, Y] {
                let bounds = registration_rules::declaration_changed(change.declared, slot_index(axis, Kind::Min))
                    || registration_rules::declaration_changed(change.declared, slot_index(axis, Kind::Max));
                if bounds && crate::grid_content::templated(*new, matches!(axis, Y)) {
                    change.inner[axis] = true;
                }
            }
        }
        // A corner-avoiding node's content region along an axis reads more
        // than a box's (`geometry`'s `node_region`, `node_item_region`,
        // `cell_extensions`): its padding on both axes (a corner's clearance
        // is taken at the padding across), its declared bound across (its
        // corners are at most half of it), and, per item or per cell, its
        // gaps on both. None of those reads is a slot's, so a change of any
        // of them moves the region on both axes, as its padding along an
        // axis moves a box's: its children's budgets and its own content
        // size there read it.
        // Its children's own clearance counts toward its corners as its
        // padding does (`LayoutParams::children_clearance`).
        if new.layout.containment.avoids_corners() {
            let bound = parts.has(Parts::RULES) && [X, Y].into_iter().any(|axis|
                !crate::geometry::declared_bound(old, axis).same_input(&crate::geometry::declared_bound(new, axis))
            );
            let clearance = parts.has(Parts::LAYOUT) && !old.layout.clearance.same_input(&new.layout.clearance);
            if bound || clearance || change.inner.x || change.inner.y {
                change.inner = Xy::new_symm(true);
            }
        }
        Some(change)
    }

    /// Whether an edit makes the batch capture its dependency graph again
    /// (`batch.rs::parameters_changed`) rather than seed its slots:
    ///
    /// - turning or transforming a node, or changing its outline: its edges
    ///   change, and its footprint, content region and contour-spaced
    ///   siblings read its outline;
    /// - its containment or contour spacing, and an origin flip where
    ///   contour spacing or per-cell insets read it (both are taken from the
    ///   start, `geometry::contour_saving`, `LayoutParams::per_cell_grid`);
    /// - whether it scrolls: it decides whether an automatic minimum is a
    ///   floor (`sizing_finish::automatic_floor_at`), which its Final and its
    ///   stack parent's share read from its parameters;
    /// - a grid's row template, implicit tracks, subgrid rows or track
    ///   alignment: what its items read of its tracks;
    /// - a finite pixel size appearing or going: such declarations are
    ///   prepared constants, so their incoming requests change.
    pub(crate) fn recaptures(old: &LayoutParams, new: &LayoutParams, parts: Parts) -> bool {
        parts.has(Parts::NODE) && (old.node.turned != new.node.turned || !old.node.transform.same_input(&new.node.transform) || !old.node.outline.same_input(&new.node.outline))
            || parts.has(Parts::LAYOUT) && (old.layout.containment != new.layout.containment || old.layout.contour_spacing != new.layout.contour_spacing)
            || parts.has(Parts::LAYOUT) && old.layout.origin_flipped != new.layout.origin_flipped
                && (new.layout.contour_spacing || new.layout.containment.avoids_corners())
            || parts.has(Parts::RULES) && old.rules.scrolls != new.rules.scrolls
            || parts.has(Parts::LAYOUT)
                && !(same_rows(&old.layout.grid_rows, &new.layout.grid_rows)
                    && old.layout.subgrid_rows == new.layout.subgrid_rows
                    && same_implicit(&old.layout.implicit_tracks, &new.layout.implicit_tracks)
                    && old.layout.track_align == new.layout.track_align)
            || parts.has(Parts::RULES) && [X, Y].into_iter().any(|axis| {
                matches!(old.rules.size[axis], Size::Pixels(value) if value.is_finite())
                    != matches!(new.rules.size[axis], Size::Pixels(value) if value.is_finite())
            })
    }

    /// The gaps of `new`'s layout that differ from `old`'s, by the axis
    /// they lie along.
    fn gaps(change: &mut Self, old: &LayoutParams, new: &LayoutParams) {
        match (old.layout.arrangement, new.layout.arrangement) {
            (ChildrenLayout::Sequence { spacing: a, lines: None, .. }, ChildrenLayout::Sequence { axis, spacing: b, lines: None, .. }) if !a.same_input(&b) => {
                change.inner[axis] = true;
            }
            (ChildrenLayout::Sequence { spacing: a, lines: Some(crate::declarations::Lines { gap: line_a, .. }), .. }, ChildrenLayout::Sequence { axis, spacing: b, lines: Some(crate::declarations::Lines { gap: line_b, .. }), .. }) => {
                change.inner[axis] |= !a.same_input(&b);
                change.inner[axis.other()] |= !line_a.same_input(&line_b);
            }
            (a @ ChildrenLayout::Grid { .. }, b @ ChildrenLayout::Grid { .. }) if !a.same_input(&b) => {
                change.inner = Xy::new_symm(true);
            }
            _ => {}
        }
    }
}

/// Whether an edit changes only how a node is placed, never how anything is
/// sized: its position, anchor, children's origin, window overflow, free
/// margins, relative offset, and its margins while it is free-placed.
pub(crate) fn placement_only(old: LayoutParams, new: LayoutParams) -> bool {
    // A free node's margins only move it: they never size it.
    let free = old.item.free_placement && new.item.free_placement;
    old.same_input(&LayoutParams {
        layout: ChildrenParams { origin_flipped: old.layout.origin_flipped, safe_arrange: old.layout.safe_arrange, ..new.layout },
        item: ItemParams { position: old.item.position, anchor: old.item.anchor, window_overflow: old.item.window_overflow, free_margins: old.item.free_margins, offset: old.item.offset, auto_margins: old.item.auto_margins, safe: old.item.safe, static_position: old.item.static_position, margin: if free { old.item.margin } else { new.item.margin }, ..new.item },
        ..new
    })
}

