//! The cached summary that lets a changed Final skip its child scan.
//!
//! A parent's Final notifies children whose resolved declarations read it
//! through `Input::ParentFinal`, on the same axis or, for a placed item in a
//! width grid, through the grid's main axis. The summary records, per axis,
//! whether any child may do so. These lemmas show that the production
//! classifier flags every such declaration and that the folded summary keeps
//! the scan whenever a single child needs it. Resetting the summary on every
//! edit to a child list is checked by the native regression tests.
use vstd::prelude::*;
use crate::dependencies::rules::{self, Form, Input};

verus! {

/// How `read_size` resolves a declaration. `Auto` has the intrinsic form and
/// becomes `Fill` or `FitContent`. A Fraction or Fill height in a block with an
/// automatic height becomes `FitContent` or is dropped. Otherwise it is kept.
pub open spec fn resolves(own: Form, auto: bool, resolved: Form) -> bool {
    if auto {
        own is Intrinsic && (resolved is Fill || resolved is Intrinsic)
    } else {
        resolved == own || ((own is Fraction || own is Fill) && resolved is Intrinsic)
    }
}

/// Every declaration the scan would queue is flagged by the classifier.
pub proof fn classifier_flags_parent_final_readers(own: Form, auto: bool, resolved: Form, stack_item: bool)
    requires resolves(own, auto, resolved), resolved.input(stack_item) is ParentFinal,
    ensures rules::may_read_parent_final(own, auto),
{}

/// A declaration's flag cannot be cleared by resolution: the classifier is
/// exact for unresolved declarations.
pub proof fn classifier_is_exact_for_own_forms(own: Form, stack_item: bool)
    ensures rules::may_read_parent_final(own, false) == (own is Fraction || own is Fill),
        (own is Fraction || (own is Fill && !stack_item)) ==> own.input(stack_item) is ParentFinal,
{}

/// Per-axis read flags of one child, as `FinalReaders::of_child` computes them.
pub struct ChildReads { pub x: bool, pub y: bool }

pub open spec fn union(kids: Seq<ChildReads>) -> u8
    decreases kids.len(),
{
    if kids.len() == 0 { 0 } else {
        union(kids.drop_last()) | rules::final_reader_bits(kids.last().x, kids.last().y)
    }
}

pub open spec fn reads_axis(c: ChildReads, y: bool) -> bool {
    if y { c.y } else { c.x }
}

proof fn bits_table(x: bool, y: bool)
    ensures rules::final_reader_bits(x, y) == if x && y { 3u8 } else if x { 1u8 } else if y { 2u8 } else { 0u8 },
{
    assert(1u8 | 2u8 == 3u8) by (bit_vector);
    assert(1u8 | 0u8 == 1u8) by (bit_vector);
    assert(0u8 | 2u8 == 2u8) by (bit_vector);
    assert(0u8 | 0u8 == 0u8) by (bit_vector);
}

/// A child's bits share a set bit with the scan mask when it reads an axis the mask covers.
proof fn bits_meet(cx: bool, cy: bool, mx: bool, my: bool)
    requires cx && mx || cy && my,
    ensures rules::final_reader_bits(cx, cy) & rules::final_reader_bits(mx, my) != 0,
{
    bits_table(cx, cy);
    bits_table(mx, my);
    let b = rules::final_reader_bits(cx, cy);
    let m = rules::final_reader_bits(mx, my);
    if cx && mx {
        assert(b & m != 0) by (bit_vector) requires b == 1u8 || b == 3u8, m == 1u8 || m == 3u8;
    } else {
        assert(b & m != 0) by (bit_vector) requires b == 2u8 || b == 3u8, m == 2u8 || m == 3u8;
    }
}

/// Child bits never set the marker, so a summary is known only once computed.
pub proof fn union_below_known(kids: Seq<ChildReads>)
    ensures union(kids) & rules::FINAL_READERS_KNOWN == 0,
    decreases kids.len(),
{
    if kids.len() == 0 {
        assert(0u8 & 0x80u8 == 0) by (bit_vector);
    } else {
        union_below_known(kids.drop_last());
        let a = union(kids.drop_last());
        bits_table(kids.last().x, kids.last().y);
        let b = rules::final_reader_bits(kids.last().x, kids.last().y);
        assert((a | b) & 0x80u8 == 0) by (bit_vector)
            requires a & 0x80u8 == 0, b == 0u8 || b == 1u8 || b == 2u8 || b == 3u8;
    }
}

proof fn union_keeps_child_bits(kids: Seq<ChildReads>, i: int, bit: u8)
    requires 0 <= i < kids.len(), rules::final_reader_bits(kids[i].x, kids[i].y) & bit != 0,
    ensures union(kids) & bit != 0,
    decreases kids.len(),
{
    let a = union(kids.drop_last());
    let b = rules::final_reader_bits(kids.last().x, kids.last().y);
    if i == kids.len() - 1 {
        assert((a | b) & bit != 0) by (bit_vector) requires b & bit != 0;
    } else {
        assert(kids.drop_last()[i] == kids[i]);
        union_keeps_child_bits(kids.drop_last(), i, bit);
        assert((a | b) & bit != 0) by (bit_vector) requires a & bit != 0;
    }
}

/// A computed summary scans whenever some child reads the changed Final on
/// the same axis, or reads a width grid's main axis for its other axis.
pub proof fn cached_summary_keeps_needed_scans(kids: Seq<ChildReads>, i: int, y: bool, grid_main: bool)
    requires 0 <= i < kids.len(), reads_axis(kids[i], y) || (grid_main && reads_axis(kids[i], !y)),
    ensures rules::final_readers_may_read(union(kids) | rules::FINAL_READERS_KNOWN, y, grid_main),
{
    let c = kids[i];
    let mask = rules::final_reader_bits(!y || grid_main, y || grid_main);
    bits_meet(c.x, c.y, !y || grid_main, y || grid_main);
    union_keeps_child_bits(kids, i, mask);
    let u = union(kids);
    assert((u | 0x80u8) & mask != 0) by (bit_vector) requires u & mask != 0;
}

/// A summary that was never computed always scans.
pub proof fn unknown_summary_scans(summary: u8, y: bool, grid_main: bool)
    requires summary & rules::FINAL_READERS_KNOWN == 0,
    ensures rules::final_readers_may_read(summary, y, grid_main),
{}

}
