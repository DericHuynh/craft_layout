//! The parts of a node's parameters, by owner (`LAYOUT.md` §2.5): change
//! detection works per part.
//!
//! An edit names the parts it changed. The typed setters
//! (`LayoutTree::set_rules`, `set_measure`, `set_layout`, `set_item`) change
//! one part and compare only that one; `update_node_params` compares the
//! record once to find them. The scheduler then checks each rule against the
//! parts it can read: a changed item cannot change the node's declarations,
//! a changed layout cannot change its margins.

#[allow(unused_imports)]
use crate::units::Lu;
use super::inputs::{SameInput, same_implicit, same_rows};
use crate::LayoutParams;

/// A set of parts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Parts(u8);

impl Parts {
    pub(crate) const NONE: Parts = Parts(0);
    /// The node's size on each axis: `size`, `min_size`, `max_size`,
    /// `size_rule`, `padding`, `scrolls`.
    pub(crate) const RULES: Parts = Parts(1);
    /// Its own content: `text`, `content_measure`, `image`.
    pub(crate) const MEASURE: Parts = Parts(1 << 1);
    /// How it arranges its children: `children_layout`, `grid_rows`,
    /// `subgrid_rows`, `implicit_tracks`, `track_align`,
    /// `children_origin_flipped`, `containment`, `contour_spacing`, `children_clearance`.
    pub(crate) const LAYOUT: Parts = Parts(1 << 2);
    /// How its parent places it: `position`, `anchor`, `margin`,
    /// `fill_weight`, `grid_span`, `grid_start`, `free_placement`,
    /// `free_margins`, `window_overflow`.
    pub(crate) const ITEM: Parts = Parts(1 << 3);
    /// What no part holds: whether it is `disabled`, and its frame and
    /// shape (`turned`, `transform`, `outline`).
    pub(crate) const NODE: Parts = Parts(1 << 4);
    pub(crate) const ALL: Parts = Parts(0b1_1111);

    #[inline]
    pub(crate) const fn has(self, part: Parts) -> bool {
        self.0 & part.0 != 0
    }

    #[inline]
    pub(crate) const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub(crate) const fn with(self, part: Parts) -> Parts {
        Parts(self.0 | part.0)
    }

    /// The parts among `among` in which `old` and `new` differ, `Lu` by
    /// bits. The pattern is exhaustive: a new field has to be given an owner.
    pub(crate) fn differing(old: &LayoutParams, new: &LayoutParams, among: Parts) -> Parts {
        let LayoutParams {
            size, min_size, max_size, size_rule, padding, scrolls,
            text, content_measure, image,
            children_layout, grid_rows, subgrid_rows, implicit_tracks, track_align, children_origin_flipped, containment, contour_spacing, children_clearance,
            position, anchor, margin, fill_weight, grid_span, grid_start, free_placement, free_margins, offset, auto_margins, safe, safe_arrange, static_position, window_overflow,
            disabled, turned, transform, outline,
        } = old;
        let mut parts = Parts::NONE;
        if among.has(Parts::RULES)
            && !(size.same_input(&new.size) && min_size.same_input(&new.min_size) && max_size.same_input(&new.max_size)
                && *size_rule == new.size_rule && padding.same_input(&new.padding) && *scrolls == new.scrolls)
        {
            parts = parts.with(Parts::RULES);
        }
        if among.has(Parts::MEASURE)
            && !(*text == new.text && *content_measure == new.content_measure && image.same_input(&new.image))
        {
            parts = parts.with(Parts::MEASURE);
        }
        if among.has(Parts::LAYOUT)
            && !(children_layout.same_input(&new.children_layout) && same_rows(grid_rows, &new.grid_rows) && *subgrid_rows == new.subgrid_rows
                && same_implicit(implicit_tracks, &new.implicit_tracks) && *track_align == new.track_align
                && *children_origin_flipped == new.children_origin_flipped && *containment == new.containment
                && *contour_spacing == new.contour_spacing && children_clearance.same_input(&new.children_clearance))
        {
            parts = parts.with(Parts::LAYOUT);
        }
        if among.has(Parts::ITEM)
            && !(position.same_input(&new.position) && anchor.same_input(&new.anchor) && *margin == new.margin
                && fill_weight.same_input(&new.fill_weight) && *grid_span == new.grid_span && *grid_start == new.grid_start
                && *free_placement == new.free_placement && *free_margins == new.free_margins && offset.same_input(&new.offset) && *auto_margins == new.auto_margins && *safe == new.safe && *safe_arrange == new.safe_arrange && *static_position == new.static_position
                && *window_overflow == new.window_overflow)
        {
            parts = parts.with(Parts::ITEM);
        }
        if among.has(Parts::NODE)
            && !(*disabled == new.disabled && *turned == new.turned && transform.same_input(&new.transform)
                && outline.same_input(&new.outline))
        {
            parts = parts.with(Parts::NODE);
        }
        parts
    }

    /// Copies the fields of `part` from `from` into `into`.
    #[cfg(test)]
    pub(crate) fn copy(part: Parts, from: &LayoutParams, into: &mut LayoutParams) {
        if part.has(Parts::RULES) {
            into.size = from.size;
            into.min_size = from.min_size;
            into.max_size = from.max_size;
            into.size_rule = from.size_rule;
            into.padding = from.padding;
            into.scrolls = from.scrolls;
        }
        if part.has(Parts::MEASURE) {
            into.text = from.text;
            into.content_measure = from.content_measure;
            into.image = from.image;
        }
        if part.has(Parts::LAYOUT) {
            into.children_layout = from.children_layout;
            into.grid_rows = from.grid_rows;
            into.subgrid_rows = from.subgrid_rows;
            into.implicit_tracks = from.implicit_tracks;
            into.track_align = from.track_align;
            into.children_origin_flipped = from.children_origin_flipped;
            into.containment = from.containment;
            into.contour_spacing = from.contour_spacing;
            into.children_clearance = from.children_clearance;
        }
        if part.has(Parts::ITEM) {
            into.position = from.position;
            into.anchor = from.anchor;
            into.margin = from.margin;
            into.fill_weight = from.fill_weight;
            into.grid_span = from.grid_span;
            into.grid_start = from.grid_start;
            into.free_placement = from.free_placement;
            into.free_margins = from.free_margins;
            into.offset = from.offset;
            into.auto_margins = from.auto_margins;
            into.safe = from.safe;
            into.safe_arrange = from.safe_arrange;
            into.static_position = from.static_position;
            into.window_overflow = from.window_overflow;
        }
        if part.has(Parts::NODE) {
            into.disabled = from.disabled;
            into.turned = from.turned;
            into.transform = from.transform;
            into.outline = from.outline;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;

    /// Each field belongs to one part: changing it alone is reported as
    /// that part, and copying that part carries it over.
    #[test]
    fn every_field_has_one_owner() {
        let base = LayoutParams::DEFAULT;
        let lines = Lines::new(Lu::ONE);
        let edits: [(Parts, LayoutParams); 30] = [
            (Parts::RULES, LayoutParams { size: Xy::new(Size::Pixels(Lu::px(3)), Size::Fill), ..base }),
            (Parts::RULES, LayoutParams { min_size: Xy::new(Some(Size::Pixels(Lu::ONE)), None), ..base }),
            (Parts::RULES, LayoutParams { max_size: Xy::new(None, Some(Size::Pixels(Lu::px(9)))), ..base }),
            (Parts::RULES, LayoutParams { size_rule: Xy::new_symm(SizeRule { base: SizeBase::Maximum, ..SizeRule::DEFAULT }), ..base }),
            (Parts::RULES, LayoutParams { padding: Xy::new([Lu::ONE, Lu::ZERO], [Lu::ZERO, Lu::ZERO]), ..base }),
            (Parts::RULES, LayoutParams { scrolls: Xy::new(true, false), ..base }),
            (Parts::MEASURE, LayoutParams { text: TextContent::Wrapping, ..base }),
            (Parts::MEASURE, LayoutParams { content_measure: ContentMeasure::Independent, ..base }),
            (Parts::MEASURE, LayoutParams { image: Some(Xy::new(Lu::px(2), Lu::px(2))), ..base }),
            (Parts::LAYOUT, LayoutParams { children_layout: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: Some(lines) }, ..base }),
            (Parts::LAYOUT, LayoutParams { grid_rows: Some(GridTracks::new(&[Track::px(Lu::px(4))]).unwrap()), ..base }),
            (Parts::LAYOUT, LayoutParams { subgrid_rows: true, ..base }),
            (Parts::LAYOUT, LayoutParams { implicit_tracks: Xy::new(None, Some(Track::px(Lu::px(4)))), ..base }),
            (Parts::LAYOUT, LayoutParams { track_align: Xy::new(Some(Arrange::Center), None), ..base }),
            (Parts::LAYOUT, LayoutParams { children_origin_flipped: Xy::new(true, false), ..base }),
            (Parts::LAYOUT, LayoutParams { containment: Containment::AvoidCorners, ..base }),
            (Parts::LAYOUT, LayoutParams { contour_spacing: true, ..base }),
            (Parts::ITEM, LayoutParams { position: Xy::new(Pos::Center, Pos::Start), ..base }),
            (Parts::ITEM, LayoutParams { anchor: Xy::new(Anchor::End, Anchor::Start), ..base }),
            (Parts::ITEM, LayoutParams { margin: Xy::new([Margin::px(Lu::ONE).unwrap(), Margin::ZERO], [Margin::ZERO; 2]), ..base }),
            (Parts::ITEM, LayoutParams { fill_weight: Lu::px(2), ..base }),
            (Parts::ITEM, LayoutParams { grid_span: Xy::new(2, 1), ..base }),
            (Parts::ITEM, LayoutParams { grid_start: Xy::new(1, 2), ..base }),
            (Parts::ITEM, LayoutParams { free_placement: true, ..base }),
            (Parts::ITEM, LayoutParams { free_margins: true, ..base }),
            (Parts::ITEM, LayoutParams { window_overflow: Xy::new(WindowOverflow::Clamp, WindowOverflow::Ignore), ..base }),
            (Parts::NODE, LayoutParams { disabled: true, ..base }),
            (Parts::NODE, LayoutParams { turned: true, ..base }),
            (Parts::NODE, LayoutParams { transform: Some(LayoutTransform { linear: Linear { a: Lu::ZERO, b: Lu::ONE, c: -Lu::ONE, d: Lu::ZERO }, fit: Fit::MaxArea }), ..base }),
            (Parts::NODE, LayoutParams { outline: Outline::Capsule, ..base }),
        ];
        assert!(Parts::differing(&base, &base, Parts::ALL).is_empty() && base.same_input(&base));
        for (owner, edited) in edits {
            assert_eq!(Parts::differing(&base, &edited, Parts::ALL), owner, "{edited:?}");
            assert!(Parts::differing(&base, &edited, Parts(Parts::ALL.0 & !owner.0)).is_empty());
            assert!(!base.same_input(&edited));
            let mut copied = base;
            Parts::copy(owner, &edited, &mut copied);
            assert!(copied.same_input(&edited), "copying {owner:?} carries {edited:?}");
        }
        // The least length is a difference.
        let unit = LayoutParams { padding: Xy::new([Lu::from_units(1), Lu::ZERO], [Lu::ZERO, Lu::ZERO]), ..base };
        assert_eq!(Parts::differing(&base, &unit, Parts::ALL), Parts::RULES);
    }
}
