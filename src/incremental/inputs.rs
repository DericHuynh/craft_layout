use crate::{Factor, Lu};
use crate::{Anchor, BoxRules, ChildrenLayout, ChildrenParams, ItemParams, LayoutParams, MainAxisCellSize, Measure, NodeParams, Pos, Size, Xy};

/// Cache keys must preserve the sign of zero. For example, an aspect-ratio
/// height divides by its declaration, so changing +0 to -0 can switch bounds.
pub(crate) trait SameInput {
    fn same_input(&self, other: &Self) -> bool;
}

impl SameInput for Lu {
    fn same_input(&self, other: &Self) -> bool {
        self.to_bits() == other.to_bits()
    }
}

impl SameInput for Factor {
    fn same_input(&self, other: &Self) -> bool {
        self.to_bits() == other.to_bits()
    }
}


impl SameInput for [Lu; 2] {
    fn same_input(&self, other: &Self) -> bool {
        self.map(Lu::to_bits) == other.map(Lu::to_bits)
    }
}

impl SameInput for [Lu; 4] {
    fn same_input(&self, other: &Self) -> bool {
        self.iter().zip(other).all(|(a, b)| a.to_bits() == b.to_bits())
    }
}

impl SameInput for crate::Outline {
    fn same_input(&self, other: &Self) -> bool {
        use crate::Outline::*;
        match (self, other) {
            (Rect, Rect) | (Capsule, Capsule) | (Ellipse, Ellipse) => true,
            (Rounded(a), Rounded(b)) => a.same_input(b),
            (Superellipse(a, n), Superellipse(b, m)) => a.same_input(b) && n.same_input(m),
            _ => false,
        }
    }
}

impl SameInput for crate::LayoutTransform {
    fn same_input(&self, other: &Self) -> bool {
        let (a, b) = (self.linear, other.linear);
        a.a.same_input(&b.a) && a.b.same_input(&b.b) && a.c.same_input(&b.c) && a.d.same_input(&b.d) && self.fit == other.fit
    }
}

impl<T: SameInput> SameInput for Xy<T> {
    fn same_input(&self, other: &Self) -> bool {
        self.x.same_input(&other.x) && self.y.same_input(&other.y)
    }
}

impl<T: SameInput> SameInput for Option<T> {
    fn same_input(&self, other: &Self) -> bool {
        match (self, other) {
            (Some(a), Some(b)) => a.same_input(b),
            (None, None) => true,
            _ => false,
        }
    }
}

impl SameInput for Size {
    fn same_input(&self, other: &Self) -> bool {
        super::registration_rules::same_size::<crate::placement_geometry::RustFloat>(Some(*self), Some(*other))
    }
}

impl SameInput for Pos {
    fn same_input(&self, other: &Self) -> bool {
        use Pos::*;
        match (self, other) {
            (Pixels(a), Pixels(b)) | (PixelsFromEnd(a), PixelsFromEnd(b)) => a.same_input(b),
            (Frac(a), Frac(b)) => a.same_input(b),
            (Start, Start) | (Center, Center) | (End, End) => true,
            _ => false,
        }
    }
}

impl SameInput for Anchor {
    fn same_input(&self, other: &Self) -> bool {
        use Anchor::*;
        match (self, other) {
            (Frac(a), Frac(b)) => a.same_input(b),
            (Start, Start) | (Center, Center) | (End, End) => true,
            _ => false,
        }
    }
}

impl SameInput for MainAxisCellSize {
    fn same_input(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Count(a), Self::Count(b)) => a == b,
            (Self::Width(a), Self::Width(b)) | (Self::FitWidth(a), Self::FitWidth(b)) => a.same_input(b),
            (Self::Tracks(a), Self::Tracks(b)) => a.same_tracks(b),
            (Self::Subgrid, Self::Subgrid) => true,
            _ => false,
        }
    }
}

impl SameInput for ChildrenLayout {
    fn same_input(&self, other: &Self) -> bool {
        use ChildrenLayout::*;
        match (self, other) {
            (Free, Free) => true,
            (Sequence { axis, arrange, spacing, lines },
             Sequence { axis: other_axis, arrange: other_arrange, spacing: other_spacing, lines: other_lines }) =>
                axis == other_axis && arrange == other_arrange && spacing.same_input(other_spacing)
                    && match (lines, other_lines) {
                        (None, None) => true,
                        (Some(a), Some(b)) => {
                            // Exhaustive: a new field has to be compared.
                            let crate::declarations::Lines { gap, balance, last_line, align, stretch } = *a;
                            gap.same_input(&b.gap) && balance == b.balance && last_line == b.last_line
                                && align == b.align && stretch == b.stretch
                        }
                        _ => false,
                    },
            (Grid { columns, spacing_x, spacing_y, main_axis, backfill, lanes },
             Grid { columns: other_columns, spacing_x: other_x, spacing_y: other_y, main_axis: other_axis, backfill: other_backfill, lanes: other_lanes }) =>
                main_axis == other_axis && backfill == other_backfill && lanes == other_lanes && columns.same_input(other_columns)
                    && spacing_x.same_input(other_x) && spacing_y.same_input(other_y),
            _ => false,
        }
    }
}

/// Two implicit track lists (`LayoutParams::implicit_tracks`) are the same
/// input when each axis has none on both or the same track (`Lu` by bits).
pub(crate) fn same_implicit(a: &crate::Xy<Option<crate::Track>>, b: &crate::Xy<Option<crate::Track>>) -> bool {
    let same = |a: &Option<crate::Track>, b: &Option<crate::Track>| match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.same_track(b),
        _ => false,
    };
    same(&a.x, &b.x) && same(&a.y, &b.y)
}

/// Two row templates (`LayoutParams::grid_rows`) are the same input when both
/// are none or their tracks are (`Lu` by bits).
pub(crate) fn same_rows(a: &Option<crate::GridTracks>, b: &Option<crate::GridTracks>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.same_tracks(b),
        _ => false,
    }
}

impl crate::GridTracks {
    /// The same tracks, `Lu` by bits.
    pub(crate) fn same_tracks(&self, other: &Self) -> bool {
        self.len == other.len && self.shrink == other.shrink
            && self.tracks.iter().zip(&other.tracks).all(|(x, y)| x.same_track(y))
    }
}

impl crate::Track {
    /// The same bounds, `Lu` by bits.
    fn same_track(&self, other: &Self) -> bool {
        use crate::{TrackMax, TrackMin};
        let min = match (self.min, other.min) {
            (TrackMin::Px(a), TrackMin::Px(b)) => a.same_input(&b),
            (TrackMin::Percent(a), TrackMin::Percent(b)) => a.same_input(&b),
            (a, b) => core::mem::discriminant(&a) == core::mem::discriminant(&b),
        };
        let max = match (self.max, other.max) {
            (TrackMax::Px(a), TrackMax::Px(b)) | (TrackMax::FitContent(a), TrackMax::FitContent(b)) => a.same_input(&b),
            (TrackMax::Fr(a), TrackMax::Fr(b)) | (TrackMax::Percent(a), TrackMax::Percent(b))
            | (TrackMax::FitContentPercent(a), TrackMax::FitContentPercent(b)) => a.same_input(&b),
            (a, b) => core::mem::discriminant(&a) == core::mem::discriminant(&b),
        };
        min && max
    }
}

impl SameInput for BoxRules {
    /// Sizes first: interning compares many unequal records, which mostly
    /// differ in their sizes.
    fn same_input(&self, other: &Self) -> bool {
        let BoxRules { size, min, max, rule, padding, scrolls } = self;
        size.same_input(&other.size) && min.same_input(&other.min) && max.same_input(&other.max)
            && padding.same_input(&other.padding) && *rule == other.rule && *scrolls == other.scrolls
    }
}

impl SameInput for Measure {
    fn same_input(&self, other: &Self) -> bool {
        let Measure { text, image, custom } = self;
        *text == other.text && *custom == other.custom && image.same_input(&other.image)
    }
}

impl SameInput for ChildrenParams {
    fn same_input(&self, other: &Self) -> bool {
        let ChildrenParams {
            arrangement, grid_rows, subgrid_rows, implicit_tracks, track_align, origin_flipped, containment, contour_spacing, clearance,
            safe_arrange,
        } = self;
        arrangement.same_input(&other.arrangement) && same_rows(grid_rows, &other.grid_rows) && *subgrid_rows == other.subgrid_rows
            && same_implicit(implicit_tracks, &other.implicit_tracks) && *track_align == other.track_align
            && *origin_flipped == other.origin_flipped && *containment == other.containment
            && *contour_spacing == other.contour_spacing && clearance.same_input(&other.clearance) && *safe_arrange == other.safe_arrange
    }
}

impl SameInput for ItemParams {
    fn same_input(&self, other: &Self) -> bool {
        let ItemParams {
            position, anchor, margin, fill_weight, grid_span, grid_start, free_placement, free_margins, offset, auto_margins, safe,
            static_position, window_overflow,
        } = self;
        *margin == other.margin && position.same_input(&other.position) && anchor.same_input(&other.anchor)
            && fill_weight.same_input(&other.fill_weight) && *grid_span == other.grid_span && *grid_start == other.grid_start
            && *free_placement == other.free_placement && *free_margins == other.free_margins && offset.same_input(&other.offset)
            && *auto_margins == other.auto_margins && *safe == other.safe && *static_position == other.static_position
            && *window_overflow == other.window_overflow
    }
}

impl SameInput for NodeParams {
    fn same_input(&self, other: &Self) -> bool {
        let NodeParams { disabled, turned, transform, outline } = self;
        *disabled == other.disabled && *turned == other.turned && transform.same_input(&other.transform)
            && outline.same_input(&other.outline)
    }
}

impl SameInput for LayoutParams {
    /// Part by part, `Lu` by bits; the rules (sizes) first. `Parts::differing`
    /// says in which parts two records differ; this is whether they do at all.
    fn same_input(&self, other: &Self) -> bool {
        let LayoutParams { rules, measure, layout, item, node } = self;
        rules.same_input(&other.rules) && item.same_input(&other.item) && layout.same_input(&other.layout)
            && measure.same_input(&other.measure) && node.same_input(&other.node)
    }
}
