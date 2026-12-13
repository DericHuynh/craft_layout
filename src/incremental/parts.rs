//! The parts of a node's parameters, by owner (`docs/history/LAYOUT.md` §2.5): change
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
use super::inputs::SameInput;
use crate::LayoutParams;

/// A set of parts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Parts(u8);

impl Parts {
    pub(crate) const NONE: Parts = Parts(0);
    /// The node's size on each axis (`LayoutParams::rules`).
    pub(crate) const RULES: Parts = Parts(1);
    /// Its own content (`LayoutParams::measure`).
    pub(crate) const MEASURE: Parts = Parts(1 << 1);
    /// How it arranges its children (`LayoutParams::layout`).
    pub(crate) const LAYOUT: Parts = Parts(1 << 2);
    /// How its parent places it (`LayoutParams::item`).
    pub(crate) const ITEM: Parts = Parts(1 << 3);
    /// What no other part holds: whether it is `disabled`, and its frame
    /// and shape (`LayoutParams::node`).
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
        let LayoutParams { rules, measure, layout, item, node } = old;
        let mut parts = Parts::NONE;
        for (part, same) in [
            (Parts::RULES, rules.same_input(&new.rules)),
            (Parts::MEASURE, measure.same_input(&new.measure)),
            (Parts::LAYOUT, layout.same_input(&new.layout)),
            (Parts::ITEM, item.same_input(&new.item)),
            (Parts::NODE, node.same_input(&new.node)),
        ] {
            if among.has(part) && !same {
                parts = parts.with(part);
            }
        }
        parts
    }

    /// Copies the fields of `part` from `from` into `into`.
    #[cfg(test)]
    pub(crate) fn copy(part: Parts, from: &LayoutParams, into: &mut LayoutParams) {
        if part.has(Parts::RULES) { into.rules = from.rules; }
        if part.has(Parts::MEASURE) { into.measure = from.measure; }
        if part.has(Parts::LAYOUT) { into.layout = from.layout; }
        if part.has(Parts::ITEM) { into.item = from.item; }
        if part.has(Parts::NODE) { into.node = from.node; }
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
            (Parts::RULES, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(3)), Size::Fill), ..base.rules }, ..base }),
            (Parts::RULES, LayoutParams { rules: BoxRules { min: Xy::new(Some(Size::Pixels(Lu::ONE)), None), ..base.rules }, ..base }),
            (Parts::RULES, LayoutParams { rules: BoxRules { max: Xy::new(None, Some(Size::Pixels(Lu::px(9)))), ..base.rules }, ..base }),
            (Parts::RULES, LayoutParams { rules: BoxRules { rule: Xy::new_symm(SizeRule { base: SizeBase::Maximum, ..SizeRule::DEFAULT }), ..base.rules }, ..base }),
            (Parts::RULES, LayoutParams { rules: BoxRules { padding: Xy::new([Lu::ONE, Lu::ZERO], [Lu::ZERO, Lu::ZERO]), ..base.rules }, ..base }),
            (Parts::RULES, LayoutParams { rules: BoxRules { scrolls: Xy::new(true, false), ..base.rules }, ..base }),
            (Parts::MEASURE, LayoutParams { measure: Measure { text: TextContent::Wrapping, ..base.measure }, ..base }),
            (Parts::MEASURE, LayoutParams { measure: Measure { custom: ContentMeasure::Independent, ..base.measure }, ..base }),
            (Parts::MEASURE, LayoutParams { measure: Measure { image: Some(Xy::new(Lu::px(2), Lu::px(2))), ..base.measure }, ..base }),
            (Parts::LAYOUT, LayoutParams { layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: Some(lines) }, ..base.layout }, ..base }),
            (Parts::LAYOUT, LayoutParams { layout: ChildrenParams { grid_rows: Some(GridTracks::new(&[Track::px(Lu::px(4))]).unwrap()), ..base.layout }, ..base }),
            (Parts::LAYOUT, LayoutParams { layout: ChildrenParams { subgrid_rows: true, ..base.layout }, ..base }),
            (Parts::LAYOUT, LayoutParams { layout: ChildrenParams { implicit_tracks: Xy::new(None, Some(Track::px(Lu::px(4)))), ..base.layout }, ..base }),
            (Parts::LAYOUT, LayoutParams { layout: ChildrenParams { track_align: Xy::new(Some(Arrange::Center), None), ..base.layout }, ..base }),
            (Parts::LAYOUT, LayoutParams { layout: ChildrenParams { origin_flipped: Xy::new(true, false), ..base.layout }, ..base }),
            (Parts::LAYOUT, LayoutParams { layout: ChildrenParams { containment: Containment::AvoidCorners, ..base.layout }, ..base }),
            (Parts::LAYOUT, LayoutParams { layout: ChildrenParams { contour_spacing: true, ..base.layout }, ..base }),
            (Parts::ITEM, LayoutParams { item: ItemParams { position: Xy::new(Pos::Center, Pos::Start), ..base.item }, ..base }),
            (Parts::ITEM, LayoutParams { item: ItemParams { anchor: Xy::new(Anchor::End, Anchor::Start), ..base.item }, ..base }),
            (Parts::ITEM, LayoutParams { item: ItemParams { margin: Xy::new([Margin::px(Lu::ONE).unwrap(), Margin::ZERO], [Margin::ZERO; 2]), ..base.item }, ..base }),
            (Parts::ITEM, LayoutParams { item: ItemParams { fill_weight: Factor::whole(2), ..base.item }, ..base }),
            (Parts::ITEM, LayoutParams { item: ItemParams { grid_span: Xy::new(2, 1), ..base.item }, ..base }),
            (Parts::ITEM, LayoutParams { item: ItemParams { grid_start: Xy::new(1, 2), ..base.item }, ..base }),
            (Parts::ITEM, LayoutParams { item: ItemParams { free_placement: true, ..base.item }, ..base }),
            (Parts::ITEM, LayoutParams { item: ItemParams { free_margins: true, ..base.item }, ..base }),
            (Parts::ITEM, LayoutParams { item: ItemParams { window_overflow: Xy::new(WindowOverflow::Clamp, WindowOverflow::Ignore), ..base.item }, ..base }),
            (Parts::NODE, LayoutParams { node: NodeParams { disabled: true, ..base.node }, ..base }),
            (Parts::NODE, LayoutParams { node: NodeParams { turned: true, ..base.node }, ..base }),
            (Parts::NODE, LayoutParams { node: NodeParams { transform: Some(LayoutTransform { linear: Linear { a: Factor::ZERO, b: Factor::ONE, c: -Factor::ONE, d: Factor::ZERO }, fit: Fit::MaxArea }), ..base.node }, ..base }),
            (Parts::NODE, LayoutParams { node: NodeParams { outline: Outline::Capsule, ..base.node }, ..base }),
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
        let unit = LayoutParams { rules: BoxRules { padding: Xy::new([Lu::from_units(1), Lu::ZERO], [Lu::ZERO, Lu::ZERO]), ..base.rules }, ..base };
        assert_eq!(Parts::differing(&base, &unit, Parts::ALL), Parts::RULES);
    }
}
