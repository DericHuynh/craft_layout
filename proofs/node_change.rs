// This harness is compiled as a child of the batch scheduler's incremental
// module by same_input.py. Bits is the field-by-field oracle generated from rustdoc.
use super::*;
use crate::same_input_proof::Bits;

/// The rule a layout sizes its children by: an edit that changes it
/// re-registers the node. A template or subgrid grid has none here, since
/// every edit of one re-registers it.
#[derive(PartialEq)]
enum ChildRules {
    Free,
    Stack(Axis),
    /// Its axis, and whether its lines are balanced (which moves the breaks).
    Wrap(Axis, bool),
    /// Its main axis, backfill, lanes and column count.
    CountGrid(Axis, bool, bool, u32),
    /// Its main axis, backfill, lanes, and whether its tracks fit the width.
    WidthGrid(Axis, bool, bool, bool),
}

fn child_rules(layout: ChildrenLayout) -> Option<ChildRules> {
    Some(match layout {
        ChildrenLayout::Free => ChildRules::Free,
        ChildrenLayout::Sequence { axis, lines: None, .. } => ChildRules::Stack(axis),
        ChildrenLayout::Sequence { axis, lines: Some(lines), .. } => ChildRules::Wrap(axis, lines.balance),
        ChildrenLayout::Grid { main_axis, backfill, lanes, columns, .. } => match columns {
            MainAxisCellSize::Count(n) => ChildRules::CountGrid(main_axis, backfill, lanes, n),
            MainAxisCellSize::Width(_) => ChildRules::WidthGrid(main_axis, backfill, lanes, false),
            MainAxisCellSize::FitWidth(_) => ChildRules::WidthGrid(main_axis, backfill, lanes, true),
            MainAxisCellSize::Tracks(_) | MainAxisCellSize::Subgrid => return None,
        },
    })
}

fn size_rules(p: &LayoutParams, axis: Axis) -> [Option<std::mem::Discriminant<Size>>; 3] {
    [Some(p.size[axis]), p.min_size[axis], p.max_size[axis]]
        .map(|s| s.map(|value| std::mem::discriminant(&value)))
}

fn same_rules(a: &LayoutParams, b: &LayoutParams) -> bool {
    a.disabled == b.disabled
        && a.free_placement == b.free_placement
        && a.grid_span == b.grid_span
        && a.grid_start == b.grid_start
        && a.text == b.text
        && a.content_measure == b.content_measure
        && a.image.is_some() == b.image.is_some()
        && matches!((child_rules(a.children_layout), child_rules(b.children_layout)), (Some(x), Some(y)) if x == y)
        // How each axis combines its declarations.
        && [X, Y].into_iter().all(|axis| {
            a.size_rule[axis].base == b.size_rule[axis].base && a.size_rule[axis].fill_unit == b.size_rule[axis].fill_unit
        })
        && size_rules(a, X) == size_rules(b, X)
        && size_rules(a, Y) == size_rules(b, Y)
}

// On a fixed rule, these are the direct layout inputs to each axis's inner
// size. A width or spacing edit to a grid can change the opposite track count.
fn track_inputs(layout: ChildrenLayout, axis: Axis) -> [u64; 3] {
    match layout {
        ChildrenLayout::Free => [0; 3],
        ChildrenLayout::Sequence { axis: main, spacing, lines: None, .. } => [if axis == main { spacing.to_bits() } else { 0 }, 0, 0],
        ChildrenLayout::Sequence { axis: main, spacing, lines: Some(crate::declarations::Lines { gap: line_spacing, .. }), .. } =>
            [if axis == main { spacing } else { line_spacing }.to_bits(), 0, 0],
        ChildrenLayout::Grid { columns, spacing_x, spacing_y, .. } => [
            match columns {
                MainAxisCellSize::Count(n) => u64::from(n),
                MainAxisCellSize::Width(w) | MainAxisCellSize::FitWidth(w) => w.to_bits(),
                // Never reported: `same_rules` is false for these.
                MainAxisCellSize::Tracks(_) | MainAxisCellSize::Subgrid => 0,
            },
            spacing_x.to_bits(),
            spacing_y.to_bits(),
        ],
    }
}

/// A node's declared upper bound along `axis`, as bits: its finite pixel
/// size, raised by a finite pixel minimum, when its base is its size and it
/// has no other minimum; infinite otherwise. A corner-avoiding node's
/// content region across `axis` reads it.
fn bound(p: &LayoutParams, axis: Axis) -> u64 {
    let unbounded = Lu::INFINITY.to_bits();
    let Size::Pixels(size) = p.size[axis] else { return unbounded };
    if !size.is_finite() || p.size_rule[axis].base != SizeBase::Regular {
        return unbounded;
    }
    match p.min_size[axis] {
        None => size.to_bits(),
        Some(Size::Pixels(min)) if min.is_finite() => size.max(min).to_bits(),
        _ => unbounded,
    }
}

/// Whether a grid's tracks along `axis` come from a template or implicit
/// tracks (`grid_content::templated`): they are sized within its pixel
/// bounds there.
fn templated(p: &LayoutParams, axis: Axis) -> bool {
    match p.children_layout {
        ChildrenLayout::Grid { columns, main_axis, .. } => {
            if main_axis == axis {
                matches!(columns, MainAxisCellSize::Tracks(_))
            } else {
                p.grid_rows.is_some() || p.implicit_tracks[axis].is_some()
            }
        }
        _ => false,
    }
}

#[kani::proof]
#[kani::unwind(16)]
fn reports_all_numeric_inputs() {
    let old: LayoutParams = kani::any();
    let new: LayoutParams = kani::any();
    let tracking: bool = kani::any();
    let rules_unchanged = same_rules(&old, &new);
    // The edit's parts, as the tree computes them for an untyped edit.
    let parts = Parts::differing(&old, &new, Parts::ALL);
    let report = NodeChange::between(&old, &new, parts, tracking);
    assert_eq!(report.is_some(), rules_unchanged);
    let Some(change) = report else { return };
    if !tracking {
        assert_eq!(change, NodeChange::default());
        return;
    }

    // What moves a node's inner extent on each axis: its padding there, its
    // layout's gaps and counts, and a templated grid's pixel bounds.
    let own = [X, Y].map(|axis| {
        !old.padding[axis].matches_bits(&new.padding[axis])
            || track_inputs(old.children_layout, axis) != track_inputs(new.children_layout, axis)
            || (templated(&new, axis)
                && (!old.min_size[axis].matches_bits(&new.min_size[axis])
                    || !old.max_size[axis].matches_bits(&new.max_size[axis])))
    });
    // A corner-avoiding node's region on each axis reads all of that on
    // both, and its declared bounds.
    let shaped = new.containment.avoids_corners()
        && (own[0] || own[1] || bound(&old, X) != bound(&new, X) || bound(&old, Y) != bound(&new, Y));
    let mut changed_maximum = false;
    let mut changed_padding = false;
    for axis in [X, Y] {
        let declarations = [
            (Kind::Regular, old.size[axis].matches_bits(&new.size[axis])),
            (
                Kind::Min,
                old.min_size[axis].matches_bits(&new.min_size[axis]),
            ),
            (
                Kind::Max,
                old.max_size[axis].matches_bits(&new.max_size[axis]),
            ),
        ];
        for (kind, same) in declarations {
            let queued =
                registration_rules::declaration_changed(change.declared, slot_index(axis, kind));
            assert_eq!(queued, !same);
        }
        let padding = !old.padding[axis].matches_bits(&new.padding[axis]);
        changed_padding |= padding;
        changed_maximum |= !old.max_size[axis].matches_bits(&new.max_size[axis]);
        assert_eq!(change.inner[axis], own[if axis == X { 0 } else { 1 }] || shaped);
        assert_eq!(
            change.margin[axis],
            !new.free_placement && !old.margin[axis].matches_bits(&new.margin[axis])
        );
    }
    assert_eq!(
        change.fill_weight,
        !new.free_placement && !old.fill_weight.matches_bits(&new.fill_weight)
    );
    let host_constraints_changed =
        new.content_measure != ContentMeasure::None && (changed_padding || changed_maximum);
    assert_eq!(
        change.content,
        !old.image.matches_bits(&new.image) || host_constraints_changed
    );
}

/// Every field the finishers read (`sizing_finish::FinishFields`), but its
/// position and its children's origin: a position is read only by a
/// contour-spaced parent's saving, and an edit of any child of such a
/// parent recaptures the graph (`layout_tree.rs`); an origin flip is read
/// only where contour spacing or per-cell insets are, which recapture it
/// (`NodeChange::recaptures`). `free_margins` is read by no finisher.
fn same_sizing_reads(a: &LayoutParams, b: &LayoutParams) -> bool {
    a.size.matches_bits(&b.size)
        && a.min_size.matches_bits(&b.min_size)
        && a.max_size.matches_bits(&b.max_size)
        && a.padding.matches_bits(&b.padding)
        && a.margin.matches_bits(&b.margin)
        && a.children_layout.matches_bits(&b.children_layout)
        && a.free_placement == b.free_placement
        && a.grid_rows.matches_bits(&b.grid_rows)
        && a.subgrid_rows == b.subgrid_rows
        && a.implicit_tracks.matches_bits(&b.implicit_tracks)
        && a.scrolls.matches_bits(&b.scrolls)
        && a.grid_span.matches_bits(&b.grid_span)
        && a.turned == b.turned
        && a.transform.matches_bits(&b.transform)
        && a.outline.matches_bits(&b.outline)
        && a.containment.matches_bits(&b.containment)
        && a.contour_spacing == b.contour_spacing
        && a.children_clearance.matches_bits(&b.children_clearance)
        && a.fill_weight.matches_bits(&b.fill_weight)
        && a.size_rule.matches_bits(&b.size_rule)
        && a.text.matches_bits(&b.text)
        && a.content_measure.matches_bits(&b.content_measure)
        && a.image.matches_bits(&b.image)
}

/// Edit seeding misses no read entirely: an edit the batch neither
/// recaptures nor rebuilds as structural, and that it takes as placement
/// alone or reports no sizing change for, changes no field a finisher
/// reads. (Which slots a reported change seeds is `readers::edited`'s,
/// verified in `proofs/view.rs`.)
#[kani::proof]
#[kani::unwind(16)]
fn every_sizing_read_is_noticed() {
    let old: LayoutParams = kani::any();
    let new: LayoutParams = kani::any();
    // A free node's margins only move it.
    let free = old.free_placement && new.free_placement;
    let parts = Parts::differing(&old, &new, Parts::ALL);
    if parts.is_empty() || NodeChange::recaptures(&old, &new, parts) {
        return;
    }
    if super::placement_only(old, new) {
        let held = LayoutParams { margin: if free { old.margin } else { new.margin }, ..new };
        assert!(same_sizing_reads(&old, &held), "a placement edit changes a sizing read");
        return;
    }
    let Some(change) = NodeChange::between(&old, &new, parts, true) else { return };
    if change == NodeChange::default() {
        let held = LayoutParams { margin: if new.free_placement { old.margin } else { new.margin }, fill_weight: if new.free_placement { old.fill_weight } else { new.fill_weight }, ..new };
        assert!(same_sizing_reads(&old, &held), "an unreported edit changes a sizing read");
    }
}
