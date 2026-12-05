//! Composition of the production grid assignment and its cached side state.
use super::*;
use grid_search::{SpanCursor, CACHED_SPANS};
use vstd::prelude::*;
use crate::cycles::{self, Event, Storage};
use crate::dependencies::{self, Edge, Part, Source};
use crate::replay_view::{self, Replay, ReadWord};
use crate::declarations::{Axis, ChildrenLayout, LayoutParams, MainAxisCellSize};
use crate::prepare_nodes::RecordModel;
use crate::cycles::kernel::Kind as SlotKind;
use crate::dependencies::{rules::Form, sizing_requests as requests};
use crate::node_flags::NodeFlags;

#[path = "../src/grid_state.rs"]
pub(crate) mod state;

verus! {

pub(crate) open spec fn width_mode(layout: ChildrenLayout) -> Option<(Axis, bool)> {
    match layout {
        ChildrenLayout::Grid { columns: MainAxisCellSize::Width(_), main_axis, backfill, .. } => Some((main_axis, backfill)),
        _ => None,
    }
}

/// The actual grid reader follows the sibling links and projects enabled,
/// in-flow child spans in the search's height/width order.
pub(crate) open spec fn width_items<T: RecordModel + ?Sized>(tree: &T, children: Set<T::Id>, axis: Axis)
    -> crate::grid::grid_sparse::GridItems<T::Id>
{
    let order = tree.order();
    Map::new(children, |id: T::Id| {
        let p = tree.layout_params(id);
        ((order.sibling)(id), state::assignment_item(p.node.disabled, p.item.free_placement, p.item.grid_span.x, p.item.grid_span.y, p.item.grid_start.x, p.item.grid_start.y, axis is Y))
    })
}

/// Each child's explicit cell, as the grid reader's `explicit` reports it.
pub(crate) open spec fn width_explicit<T: RecordModel + ?Sized>(tree: &T, children: Set<T::Id>, axis: Axis)
    -> crate::grid::grid_sparse::Explicit<T::Id>
{
    Map::new(children, |id: T::Id| {
        let p = tree.layout_params(id);
        state::explicit_item(p.node.disabled, p.item.free_placement, p.item.grid_span.x, p.item.grid_span.y, p.item.grid_start.x, p.item.grid_start.y, axis is Y)
    })
}

pub(crate) open spec fn width_search_summary<T: RecordModel + ?Sized>(tree: &T, parent: T::Id) -> (u32, bool) {
    let data = tree.layout_record(parent);
    (data.n_placed_children, data.flags.0 & NodeFlags::GRID_SPANS != 0)
}

/// A fresh assignment uses the prepared count and span flag, the main-axis
/// width key's integer column count and the current ordered child links.
pub(crate) open spec fn fresh_width_assignment<T: RecordModel + ?Sized>(tree: &T, parent: T::Id,
    children: Set<T::Id>, remaining: nat, columns: usize,
) -> (grid_search::GridRows, grid_sparse::CellWrites<T::Id>) {
    let (axis, backfill) = width_mode(tree.layout_params(parent).layout.arrangement).unwrap();
    let (count, spans) = width_search_summary(tree, parent);
    grid_search::assignment_result(width_items(tree, children, axis), width_explicit(tree, children, axis), (tree.order().first)(parent),
        remaining, columns, count, spans, backfill)
}

/// Numeric declaration edits preserve Width mode and the ordered child spans
/// read by `inspect`. Equal prepared summaries and columns then give the same
/// fresh assignment on both frames.
pub(crate) proof fn numeric_frame_keeps_width_grid_items<T: RecordModel + ?Sized>(
    previous: &T, current: &T, parent: T::Id, children: Set<T::Id>, remaining: nat, columns: usize,
)
    requires previous.order() == current.order(),
        width_mode(previous.layout_params(parent).layout.arrangement).is_some(),
        !dependencies::registration::sizing_structure_changed(&previous.layout_params(parent), &current.layout_params(parent)),
        forall|id: T::Id| #[trigger] children.contains(id)
            == ((previous.order().live)(id) && (previous.order().parent)(id) == Some(parent)),
        forall|id: T::Id| #[trigger] children.contains(id)
            ==> !dependencies::registration::sizing_structure_changed(&previous.layout_params(id), &current.layout_params(id)),
    ensures
        width_mode(current.layout_params(parent).layout.arrangement) == width_mode(previous.layout_params(parent).layout.arrangement),
        width_items(previous, children, width_mode(previous.layout_params(parent).layout.arrangement).unwrap().0)
            == width_items(current, children, width_mode(current.layout_params(parent).layout.arrangement).unwrap().0),
        width_search_summary(previous, parent) == width_search_summary(current, parent)
            ==> fresh_width_assignment(previous, parent, children, remaining, columns)
                == fresh_width_assignment(current, parent, children, remaining, columns),
{
    let mode = width_mode(previous.layout_params(parent).layout.arrangement);
    assert(mode == width_mode(current.layout_params(parent).layout.arrangement));
    let axis = mode.unwrap().0;
    let old_rows = width_items(previous, children, axis);
    let new_rows = width_items(current, children, axis);
    assert(old_rows =~= new_rows);
    assert(width_explicit(previous, children, axis) =~= width_explicit(current, children, axis));
}

pub(crate) open spec fn declarations_on_axis<I: Copy>(
    topology: requests::Topology<I>, node: I, params: LayoutParams, vertical: bool,
) -> bool {
    forall |kind: SlotKind| (topology.form)(#[trigger] requests::target(node, vertical, kind))
        == match requests::resolved_size(params, vertical, kind) {
            Some(size) => Some(size.dependency_form()),
            None => None,
        }
}



pub struct Span {
    pub height: usize,
    pub width: usize,
}

pub struct Snapshot {
    pub cursor: SpanCursor,
    pub occupied: Seq<u64>,
}

impl Snapshot {
    pub open spec fn equal(self, other:Self, stride:usize)->bool {
        let a=self.cursor; let b=other.cursor;
        &&& a.rows==b.rows && a.first_row==b.first_row && a.forward==b.forward
        &&& forall |i:int,j:int| 0<=i<CACHED_SPANS && 0<=j<CACHED_SPANS ==>
            #[trigger] a.limits[i][j]==#[trigger] b.limits[i][j]
        &&& packed(self.occupied,stride as int)==packed(other.occupied,stride as int)
    }

    pub open spec fn empty(self)->bool {
        self.cursor.rows==0 && self.cursor.first_row==0 && self.cursor.forward==(0usize,0usize)
            && (forall|i:int,j:int| 0<=i<CACHED_SPANS && 0<=j<CACHED_SPANS
                ==> #[trigger] self.cursor.limits[i][j]==(0u16,0u16))
            && self.occupied.len()==0
    }

    pub open spec fn place(self, after:Self, cfg:Layout, item:Span, at:(usize,usize))->bool {
        span_step(self.cursor,self.occupied,after.cursor,after.occupied,
            cfg.columns,cfg.stride,item.height,item.width,cfg.backfill,at)
    }
}

pub struct Layout {
    pub columns: usize,
    pub stride: usize,
    pub backfill: bool,
}

proof fn same_start(a:Snapshot,b:Snapshot,cfg:Layout,item:Span)
    requires a.equal(b,cfg.stride), item.height>0, item.width>0,
    ensures span_start(a.cursor.first_row,a.cursor.forward,a.cursor.limits,item.height,item.width,cfg.backfill)
        == span_start(b.cursor.first_row,b.cursor.forward,b.cursor.limits,item.height,item.width,cfg.backfill),
{
    if cfg.backfill {
        let i=vstd::math::min(item.height as int,CACHED_SPANS as int)-1;
        let j=vstd::math::min(item.width as int,CACHED_SPANS as int)-1;
        assert(a.cursor.limits[i][j]==b.cursor.limits[i][j]);
    }
}

/// One invocation of the verified spanned-grid kernel preserves equality of
/// the logical state. The scratch vector's capacity and prior contents outside
/// its used words never enter the width, first-fit, or cursor decisions.
pub proof fn identical_span_step(a:Snapshot,b:Snapshot,an:Snapshot,bn:Snapshot,
    cfg:Layout,item:Span,u:(usize,usize),v:(usize,usize))
    requires a.equal(b,cfg.stride), item.height>0, item.width>0,
        a.place(an,cfg,item,u), b.place(bn,cfg,item,v),
    ensures u==v, an.equal(bn,cfg.stride),
{
    same_start(a,b,cfg,item);
    let start=span_start(a.cursor.first_row,a.cursor.forward,a.cursor.limits,item.height,item.width,cfg.backfill);
    let board=packed(a.occupied,cfg.stride as int);
    let ar=(u.0-a.cursor.first_row,u.1 as int);
    let br=(v.0-b.cursor.first_row,v.1 as int);
    finish_search(board,cfg.columns as int,item.height as int,item.width as int,start,ar,br);
    assert(ar==br && u==v);
    assert forall|i:int,j:int| 0<=i<CACHED_SPANS && 0<=j<CACHED_SPANS implies
        #[trigger] an.cursor.limits[i][j]==#[trigger] bn.cursor.limits[i][j] by {};
}

pub struct Assignment {
    pub states: Seq<Snapshot>,
    pub cells: Seq<(usize,usize)>,
}

impl Assignment {
    pub open spec fn from(self, layout:Layout, items:Seq<Span>)->bool {
        &&& self.states.len()==items.len()+1 && self.cells.len()==items.len()
        &&& self.states[0].empty()
        &&& forall|i:int| 0<=i<items.len() ==> ({
            let s=#[trigger] items[i];
            &&& s.height>0 && s.width>0
            &&& self.states[i].place(self.states[i+1],layout,s,self.cells[i])
        })
    }
}

pub open spec fn span_heights(items: Seq<Span>, n: nat) -> nat
    decreases n,
{
    if n == 0 { 0 } else { span_heights(items, (n - 1) as nat) + items[n - 1].height as nat }
}

/// The packed cursor grows by at most the height of the current rectangle.
/// Thus the sum checked by preflight also bounds scratch occupancy at every
/// prefix, with the extra row needed for the scanner's cursor arithmetic.
pub proof fn spanned_prefix_fits_budget(run: Assignment, layout: Layout, items: Seq<Span>, n: nat, budget: nat)
    requires
        run.from(layout, items), n <= items.len(), layout.stride > 0,
        span_heights(items, n) <= budget,
        (budget + 1) * layout.stride <= state::MAX_PACKED_WORDS,
        (budget + 1) * layout.stride <= (isize::MAX as int) / 8,
    ensures
        run.states[n as int].cursor.rows <= span_heights(items, n),
        run.states[n as int].occupied.len() <= state::MAX_PACKED_WORDS,
        run.states[n as int].occupied.len() * 8 <= isize::MAX,
        n > 0 ==> (run.states[n - 1].cursor.rows + items[n - 1].height + 1) * layout.stride
            <= (isize::MAX as int) / 8,
    decreases n,
{
    if n > 0 {
        let i = n - 1;
        spanned_prefix_fits_budget(run, layout, items, i as nat, budget);
        let before = run.states[i].cursor;
        let after = run.states[n as int].cursor;
        assert(run.states[i].place(run.states[n as int], layout, items[i], run.cells[i]));
        vstd::arithmetic::mul::lemma_mul_inequality(before.rows + items[i].height + 1, budget as int + 1, layout.stride as int);
        vstd::arithmetic::mul::lemma_mul_inequality(after.rows - after.first_row, budget as int + 1, layout.stride as int);
    }
}

/// All three numerical kernels are driven by enabled, in-flow children in
/// the same document order. Spanned inputs preserve both physical coordinates
/// and the cross-track count across separately allocated scratch storage.
pub proof fn spanned_assignment_is_deterministic(a:Assignment,b:Assignment,layout:Layout,items:Seq<Span>,n:nat)
    requires a.from(layout,items), b.from(layout,items), n<=items.len(),
    ensures a.states[n as int].equal(b.states[n as int],layout.stride),
        a.cells.take(n as int)==b.cells.take(n as int),
    decreases n,
{
    if n==0 {
        assert(a.states[0].occupied =~= b.states[0].occupied);
    } else {
        let i=n-1;
        spanned_assignment_is_deterministic(a,b,layout,items,i as nat);
        let item=items[i];
        identical_span_step(a.states[i],b.states[i],a.states[n as int],b.states[n as int],
            layout,item,a.cells[i],b.cells[i]);
    }
    assert(a.cells.take(n as int) =~= b.cells.take(n as int));
}

/// In backfill mode the cache for a height/width pair is a lower bound
/// on the first free cell. Wider or taller probes use the same bound.
pub open spec fn backfill_limits(snapshot: Snapshot, layout: Layout) -> bool {
    &&& snapshot.cursor.first_row == 0
    &&& forall |h: int, w: int| 1 <= h <= CACHED_SPANS && 1 <= w <= CACHED_SPANS ==> {
        let edge = #[trigger] snapshot.cursor.limits[h - 1][w - 1];
        passed(packed(snapshot.occupied, layout.stride as int), layout.columns as int, h, w,
            (0int, 0int), (edge.0 as int, edge.1 as int))
    }
}

proof fn grow_passed(before_board: Board, after_board: Board, columns: int,
    old_h: int, old_w: int, h: int, w: int, edge: Cell,
)
    requires 1 <= old_h <= h, 1 <= old_w <= w,
        forall |p: Cell| #[trigger] before_board.contains(p) ==> after_board.contains(p),
        passed(before_board, columns, old_h, old_w, (0int, 0int), edge),
    ensures passed(after_board, columns, h, w, (0int, 0int), edge),
{
    assert forall |p: Cell| legal(p, columns, w) && !before(p, (0int, 0int)) && before(p, edge)
        implies !#[trigger] fits(after_board, p, h, w) by {
        assert(legal(p, columns, old_w));
        assert(!fits(before_board, p, old_h, old_w));
        let hit = choose |q: Cell| #[trigger] before_board.contains(q) && covers(p, old_h, old_w, q);
        assert(after_board.contains(hit) && covers(p, h, w, hit));
    }
}

/// Resolve a native packed step from the true backfill origin. The lower
/// bound comes from earlier occupancy, and the newly written rectangle
/// establishes the next bound for its exact span.
pub proof fn packed_backfill_from_origin(before_state: Snapshot, after_state: Snapshot, layout: Layout,
    item: Span, cell: (usize, usize),
)
    requires layout.backfill, 1 <= item.height, 1 <= item.width,
        backfill_limits(before_state, layout),
        before_state.place(after_state, layout, item, cell),
    ensures
        backfill_limits(after_state, layout),
        first_fit(packed(before_state.occupied, layout.stride as int), layout.columns as int,
            item.height as int, item.width as int, (0int, 0int), (cell.0 as int, cell.1 as int)),
{
    let board = packed(before_state.occupied, layout.stride as int);
    let after = packed(after_state.occupied, layout.stride as int);
    let columns = layout.columns as int;
    let h = item.height as int;
    let w = item.width as int;
    let cell = (cell.0 as int, cell.1 as int);
    let ih = vstd::math::min(h, CACHED_SPANS as int);
    let iw = vstd::math::min(w, CACHED_SPANS as int);
    let edge = before_state.cursor.limits[ih - 1][iw - 1];
    let start = (edge.0 as int, edge.1 as int);
    assert(passed(board, columns, ih, iw, (0int, 0int), start));
    grow_passed(board, board, columns, ih, iw, h, w, start);
    assert(first_fit(board, columns, h, w, start, cell));
    assert forall |p: Cell| legal(p, columns, w) && !before(p, (0int, 0int)) && before(p, cell)
        implies !#[trigger] fits(board, p, h, w) by {
        if before(p, start) {
            assert(passed(board, columns, h, w, (0int, 0int), start));
        } else {
            assert(passed(board, columns, h, w, start, cell));
        }
    }
    assert(first_fit(board, columns, h, w, (0int, 0int), cell));
    assert(after_state.cursor.first_row == 0);
    assert forall |p: Cell| #[trigger] place(board, cell, h, w).contains(p) implies p.0 >= 0 by {
        if board.contains(p) {
            assert(p.0 >= 0);
        } else {
            assert(covers(cell, h, w, p));
        }
    }
    suffix_zero(place(board, cell, h, w));
    assert(after == place(board, cell, h, w));
    assert forall |i: int, j: int| 1 <= i <= CACHED_SPANS && 1 <= j <= CACHED_SPANS implies {
        let limits = #[trigger] after_state.cursor.limits[i - 1][j - 1];
        passed(after, columns, i, j, (0int, 0int), (limits.0 as int, limits.1 as int))
    } by {
        let limits = after_state.cursor.limits[i - 1][j - 1];
        let next = (limits.0 as int, limits.1 as int);
        if i == h && j == w {
            assert(!before((cell.0, cell.1 + w), next));
            cache_lower_bound(board, after, columns, h, w, cell, i, j, next);
        } else {
            assert(limits == before_state.cursor.limits[i - 1][j - 1]);
            grow_passed(board, after, columns, i, j, i, j, next);
        }
    }
}

/// The native cache starts empty and every accepted bitmap step has the
/// same first-fit specification used by the sparse rectangle search.
pub proof fn packed_backfill_is_absolute_first_fit(run: Assignment, layout: Layout, items: Seq<Span>, n: nat)
    requires layout.backfill, run.from(layout, items), n <= items.len(),
    ensures backfill_limits(run.states[n as int], layout), n > 0 ==> ({
        let i = n - 1;
        first_fit(packed(run.states[i].occupied, layout.stride as int), layout.columns as int,
            items[i].height as int, items[i].width as int, (0int, 0int),
            (run.cells[i].0 as int, run.cells[i].1 as int))
    }),
    decreases n,
{
    if n > 0 {
        let i = n - 1;
        packed_backfill_is_absolute_first_fit(run, layout, items, i as nat);
        packed_backfill_from_origin(run.states[i], run.states[n as int], layout, items[i], run.cells[i]);
    } else {
        assert forall |i: int, j: int| 1 <= i <= CACHED_SPANS && 1 <= j <= CACHED_SPANS implies {
            let edge = #[trigger] run.states[0].cursor.limits[i - 1][j - 1];
            passed(packed(run.states[0].occupied, layout.stride as int), layout.columns as int, i, j,
                (0int, 0int), (edge.0 as int, edge.1 as int))
        } by {
            assert(run.states[0].cursor.limits[i - 1][j - 1] == (0u16, 0u16));
        }
    }
}

/// Storage-independent grid state. The board uses absolute coordinates
/// even when the executable packed buffer has discarded a prefix.
pub(crate) struct CanonicalGrid {
    pub board: Board,
    pub rows: int,
    pub forward: Cell,
}

pub(crate) open spec fn empty_grid() -> CanonicalGrid {
    CanonicalGrid { board: ISet::empty(), rows: 0, forward: (0, 0) }
}

pub(crate) open spec fn grid_origin(grid: CanonicalGrid, backfill: bool) -> Cell {
    if backfill { (0, 0) } else { grid.forward }
}

pub(crate) open spec fn grid_step(
    grid: CanonicalGrid, columns: int, backfill: bool, height: int, width: int,
) -> (CanonicalGrid, Cell) {
    let origin = grid_origin(grid, backfill);
    let cell = choose |cell: Cell| #[trigger] first_fit(grid.board, columns, height, width, origin, cell);
    (CanonicalGrid {
        board: place(grid.board, cell, height, width),
        rows: vstd::math::max(grid.rows, cell.0 + height),
        forward: if backfill { grid.forward } else { (cell.0, cell.1 + width) },
    }, cell)
}

pub(crate) proof fn canonical_fit(grid: CanonicalGrid, columns: int, backfill: bool,
    h: int, w: int, actual: Cell,
)
    requires first_fit(grid.board, columns, h, w, grid_origin(grid, backfill), actual),
    ensures grid_step(grid, columns, backfill, h, w).1 == actual,
{
    let start = grid_origin(grid, backfill);
    assert(exists |cell: Cell| #[trigger] first_fit(grid.board, columns, h, w, start, cell));
    let chosen = grid_step(grid, columns, backfill, h, w).1;
    finish_search(grid.board, columns, h, w, start, actual, chosen);
}

/// Evaluate the remaining siblings from a witnessed grid prefix. Skipped
/// siblings consume no cell and a span clips to the real track count.
pub(crate) closed spec fn canonical_run<I>(items: grid_sparse::GridItems<I>, next: Option<I>, steps: nat,
    grid: CanonicalGrid, columns: usize, backfill: bool,
) -> (CanonicalGrid, grid_sparse::CellWrites<I>)
    decreases steps,
{
    match next {
        Some(child) if steps > 0 => {
            let item = items[child];
            match item.1 {
                Some((height, width)) => {
                    let step = grid_step(grid, columns as int, backfill,
                        grid_sparse::clamped_height(height), grid_sparse::clamped_width(width as usize, columns));
                    let tail = canonical_run(items, item.0, (steps - 1) as nat, step.0, columns, backfill);
                    (tail.0, seq![(child, (step.1.0 as u128, step.1.1 as usize))] + tail.1)
                }
                None => canonical_run(items, item.0, (steps - 1) as nat, grid, columns, backfill),
            }
        }
        _ => (grid, Seq::empty()),
    }
}

pub(crate) proof fn canonical_run_step<I>(items: grid_sparse::GridItems<I>, child: I, steps: nat,
    grid: CanonicalGrid, columns: usize, backfill: bool,
)
    requires steps > 0,
    ensures ({
        let item = items[child];
        let before = canonical_run(items, Some(child), steps, grid, columns, backfill);
        match item.1 {
            Some((height, width)) => {
                let step = grid_step(grid, columns as int, backfill,
                    grid_sparse::clamped_height(height), grid_sparse::clamped_width(width as usize, columns));
                let tail = canonical_run(items, item.0, (steps - 1) as nat, step.0, columns, backfill);
                before.0 == tail.0 && before.1 == seq![(child, (step.1.0 as u128, step.1.1 as usize))] + tail.1
            }
            None => before == canonical_run(items, item.0, (steps - 1) as nat, grid, columns, backfill),
        }
    }),
{}

pub(crate) proof fn canonical_run_end<I>(items: grid_sparse::GridItems<I>, steps: nat,
    grid: CanonicalGrid, columns: usize, backfill: bool,
)
    ensures canonical_run(items, None, steps, grid, columns, backfill) == (grid, Seq::empty()),
{}

pub(crate) open spec fn packed_represents(snapshot: Snapshot, layout: Layout, grid: CanonicalGrid) -> bool {
    &&& snapshot.cursor.rows == grid.rows
    &&& (snapshot.cursor.forward.0 as int, snapshot.cursor.forward.1 as int) == grid.forward
    &&& snapshot.cursor.first_row <= grid.forward.0
    &&& packed(snapshot.occupied, layout.stride as int) == suffix(grid.board, snapshot.cursor.first_row as int)
    &&& forall |p: Cell| #[trigger] grid.board.contains(p) ==> p.0 >= 0
    &&& layout.backfill ==> backfill_limits(snapshot, layout)
}

pub(crate) proof fn packed_represents_empty(snapshot: Snapshot, layout: Layout)
    requires snapshot.empty(),
    ensures packed_represents(snapshot, layout, empty_grid()),
{
    assert(packed(snapshot.occupied, layout.stride as int) =~= ISet::<Cell>::empty());
    assert(suffix(ISet::<Cell>::empty(), 0) =~= ISet::<Cell>::empty());
    if layout.backfill {
        assert forall |h: int, w: int| 1 <= h <= CACHED_SPANS && 1 <= w <= CACHED_SPANS implies {
            let edge = #[trigger] snapshot.cursor.limits[h - 1][w - 1];
            passed(packed(snapshot.occupied, layout.stride as int), layout.columns as int, h, w,
                (0int, 0int), (edge.0 as int, edge.1 as int))
        } by {
            assert(snapshot.cursor.limits[h - 1][w - 1] == (0u16, 0u16));
        }
    }
}

pub(crate) proof fn packed_advances_absolute(before_state: Snapshot, after_state: Snapshot, layout: Layout,
    grid: CanonicalGrid, item: Span, cell: (usize, usize),
)
    requires 1 <= item.height, 1 <= item.width, packed_represents(before_state, layout, grid),
        before_state.place(after_state, layout, item, cell),
    ensures ({
        let step = grid_step(grid, layout.columns as int, layout.backfill, item.height as int, item.width as int);
        step.1 == (cell.0 as int, cell.1 as int) && packed_represents(after_state, layout, step.0)
    }),
{
    let absolute = (cell.0 as int, cell.1 as int);
    let lower = before_state.cursor.first_row as int;
    let higher = after_state.cursor.first_row as int;
    let cols = layout.columns as int;
    let h = item.height as int;
    let w = item.width as int;
    if layout.backfill {
        packed_backfill_from_origin(before_state, after_state, layout, item, cell);
        suffix_zero(grid.board);
    } else {
        absolute_first_fit(grid.board, lower, cols, h, w, grid.forward, (absolute.0 - lower, absolute.1));
    }
    assert(first_fit(grid.board, cols, h, w, grid_origin(grid, layout.backfill), absolute));
    canonical_fit(grid, cols, layout.backfill, h, w, absolute);
    suffix_after_placement(grid.board, lower, higher, absolute, h, w);
    assert forall |p: Cell| #[trigger] place(grid.board, absolute, h, w).contains(p) implies p.0 >= 0 by {
        if !grid.board.contains(p) {
            assert(covers(absolute, h, w, p));
        }
    }
}

pub(crate) open spec fn packed_layout(shape: state::PackedShape, backfill: bool) -> Layout {
    Layout { columns: shape.columns, stride: shape.stride, backfill }
}

pub(crate) fn start_canonical_grid() -> (model: Ghost<CanonicalGrid>)
    ensures model@ == empty_grid(),
    no_unwind
{
    Ghost(empty_grid())
}

pub(crate) fn save_packed(cursor: &SpanCursor, words: &Vec<u64>) -> (model: Ghost<Snapshot>)
    ensures model@ == (Snapshot { cursor: *cursor, occupied: words@ }),
    no_unwind
{
    Ghost(Snapshot { cursor: *cursor, occupied: words@ })
}

pub(crate) fn grow_canonical_grid(model: Ghost<CanonicalGrid>, before: Ghost<Snapshot>, after: Ghost<Snapshot>,
    shape: state::PackedShape, backfill: bool, height: u16, width: u16, cell: (usize, usize),
) -> (next: Ghost<CanonicalGrid>)
    requires packed_represents(before@, packed_layout(shape, backfill), model@),
        shape.columns > 0,
        before@.place(after@, packed_layout(shape, backfill), Span {
            height: grid_sparse::clamped_height(height) as usize,
            width: grid_sparse::clamped_width(width as usize, shape.columns) as usize,
        }, cell),
    ensures ({
        let step = grid_step(model@, shape.columns as int, backfill, grid_sparse::clamped_height(height),
            grid_sparse::clamped_width(width as usize, shape.columns));
        &&& step.1 == (cell.0 as int, cell.1 as int)
        &&& next@ == step.0
        &&& packed_represents(after@, packed_layout(shape, backfill), next@)
    }),
    no_unwind
{
    let ghost item = Span {
        height: grid_sparse::clamped_height(height) as usize,
        width: grid_sparse::clamped_width(width as usize, shape.columns) as usize,
    };
    proof {
        packed_advances_absolute(before@, after@, packed_layout(shape, backfill), model@, item, cell);
    }
    Ghost(grid_step(model@, shape.columns as int, backfill, item.height as int, item.width as int).0)
}

pub enum Run {
    Direct { cursors:Seq<(usize,usize)> },
    Spanned { steps:Assignment },
}

/// Width derived by the runtime is stored verbatim. The same word, converted
/// to usize, drives the otherwise independent integer placement kernel.
pub struct Producer {
    pub key: crate::units::Word,
    pub binary32_to_columns: spec_fn(crate::units::Word)->usize,
    pub encode: spec_fn(usize)->crate::units::Word,
    pub vertical: bool,
    pub items: Seq<Span>,
    pub layout: Layout,
}

impl Producer {
    pub open spec fn has_spans(self)->bool {
        exists|i:int| 0<=i<self.items.len() && ((#[trigger] self.items[i]).height>1
            || self.items[i].width>1)
    }

    pub open spec fn path(self)->state::AssignmentPath {
        state::assignment_path(self.layout.columns,self.items.len() as usize,self.has_spans())
    }

    pub open spec fn clipped_spans(self)->Seq<Span> {
        Seq::new(self.items.len(), |i:int| {
            let span=self.items[i];
            Span { height:span.height,
                width:vstd::math::min(span.width as int,self.layout.columns as int) as usize }
        })
    }

    pub open spec fn direct_next(self, prior:(usize,usize), item:Span)->(usize,usize) {
        if self.path() is OneRow {
            (vstd::math::max(prior.0 as int,item.height as int) as usize,
                (prior.1+item.width) as usize)
        } else if prior.1+1==self.layout.columns {
            ((prior.0+1) as usize,0)
        } else { (prior.0,(prior.1+1) as usize) }
    }

    pub open spec fn observes(self,run:Run)->bool {
        &&& self.layout.columns==(self.binary32_to_columns)(self.key)
        &&& self.layout.columns>0
        &&& self.items.len()<=usize::MAX
        &&& match run {
            Run::Spanned { steps } => self.path() is Search && steps.from(self.layout,self.clipped_spans()),
            Run::Direct { cursors } => {
                &&& !(self.path() is Search)
                &&& cursors.len()==self.items.len()+1
                &&& cursors[0]==(0usize,0usize)
                &&& forall|i:int| 0<=i<self.items.len() ==> cursors[i+1]
                    == self.direct_next(cursors[i],#[trigger] self.items[i])
            },
        }
    }

    pub open spec fn cell(self,run:Run,i:int)->[crate::units::Word;2] {
        let (row,col)=match run {
            Run::Direct { cursors } => {
                let p=cursors[i];
                if self.path() is OneRow { (0usize,p.1) } else { p }
            },
            Run::Spanned { steps } => steps.cells[i],
        };
        state::physical_pair((self.encode)(col),(self.encode)(row),self.vertical)
    }

    pub open spec fn lines(self,run:Run)->(crate::units::Word,crate::units::Word) {
        let rows=match run {
            Run::Direct { cursors } => {
                let end=cursors.last();
                if self.path() is Sequential && end.1!=0 { (end.0+1) as usize } else { end.0 }
            },
            Run::Spanned { steps } => steps.states.last().cursor.rows,
        };
        let physical=state::physical_pair(self.key,(self.encode)(rows),self.vertical);
        (physical[0],physical[1])
    }
}

proof fn direct_prefix(p:Producer,a:Seq<(usize,usize)>,b:Seq<(usize,usize)>,n:nat)
    requires p.observes(Run::Direct {cursors:a}), p.observes(Run::Direct {cursors:b}),
        n<=p.items.len(),
    ensures a[n as int]==b[n as int],
    decreases n,
{
    if n>0 {
        let i=n-1;
        direct_prefix(p,a,b,i as nat);
        assert(a[i+1]==p.direct_next(a[i],p.items[i]));
        assert(b[i+1]==p.direct_next(b[i],p.items[i]));
    }
}

/// Two replays of a grid producer compute the same count words and cell words
/// from the same resolved width, span sequence, axes and immutable local rule.
/// The trace effects are identified by the verified production cursor steps.
pub proof fn initialized_grid_has_unique_words(p:Producer,a:Run,b:Run)
    requires p.observes(a), p.observes(b),
    ensures p.lines(a)==p.lines(b),
        forall|i:int| 0<=i<p.items.len() ==> #[trigger] p.cell(a,i)==#[trigger] p.cell(b,i),
{
    match a {
        Run::Spanned {steps} => {
            let right=b->Spanned_steps;
            let n=p.items.len();
            spanned_assignment_is_deterministic(steps,right,p.layout,p.clipped_spans(),n);
            assert(steps.cells.take(n as int) =~= steps.cells);
            assert(right.cells.take(n as int) =~= right.cells);
        },
        Run::Direct {cursors} => {
            let right=b->Direct_cursors;
            direct_prefix(p,cursors,right,p.items.len());
            assert forall|i:int| 0<=i<p.items.len() implies #[trigger] p.cell(a,i)==#[trigger] p.cell(b,i) by {
                direct_prefix(p,cursors,right,i as nat);
            }
        },
    }
}

pub open spec fn main_word(words:(crate::units::Word,crate::units::Word), vertical:bool)->crate::units::Word {
    if vertical {words.1} else {words.0}
}


/// A numeric frame with the same ordered items and discrete grid key
/// can use the prior run as its current assignment. The cached and fresh
/// assignments publish identical physical words.
pub proof fn retained_numeric_assignment(p: Producer, q: Producer, cached: Run)
    requires
        p.observes(cached),
        state::reuse_width_cells(Some(p.key), q.key),
        p.items == q.items, p.vertical == q.vertical,
        p.binary32_to_columns == q.binary32_to_columns, p.encode == q.encode,
        q.layout.columns == (q.binary32_to_columns)(q.key),
        p.layout.backfill == q.layout.backfill,
        p.layout.stride == q.layout.stride,
    ensures q.observes(cached), q.lines(cached) == p.lines(cached),
        forall |i: int| 0 <= i < p.items.len() ==> #[trigger] q.cell(cached, i) == p.cell(cached, i),
{
    assert(p.key == q.key);
    assert(p.layout == q.layout);
    assert(p == q);
}


/// Cross-axis fractional and Fill readers wait for the width-derived counts.
/// A parent estimating its own cross intrinsic size reads the same producer.
/// Both traverse the exact reverse registration edge when the words change.
pub proof fn width_grid_side_readers_receive_notifications(reader:Part,in_flow:bool,
    self_cross:bool)
    requires reader is Declared,
    ensures ({
        let edge=Edge { source:if self_cross {Source::SameNode} else {Source::Parent},
            same_axis:false, in_flow, stack_axis:false, child_has_fill:false,
            grid_main:true, intrinsic_other:false };
        let form=reader->Declared_0;
        &&& dependencies::full_read(reader,Part::Final,edge) == dependencies::notifies(Part::Final,reader,edge)
        &&& dependencies::notifies(Part::Final,reader,edge)
            == if self_cross { form is Intrinsic || form is Ratio } else { in_flow && (form is Fraction || form is Fill) }
    }),
{
    let edge=Edge { source:if self_cross {Source::SameNode} else {Source::Parent},
        same_axis:false, in_flow, stack_axis:false, child_has_fill:false,
        grid_main:true, intrinsic_other:false };
    dependencies::every_read_and_only_reads_are_notified(reader,Part::Final,edge);
    dependencies::declaration_sources(reader->Declared_0,false);
}

/// The width-grid side effect fires after its main Final. In an isolated
/// sizing region, that slot has the same value after the ordered cyclic
/// replay, even if the cross intrinsic calculation read provisional data.
/// Equal regenerated inputs produce exact cell and track words from fresh
/// search scratch. Only the arithmetic decoding of the producer's rule is
/// factored out as a deterministic function of its completed slot bits.
pub proof fn cyclic_width_grid_reemits_full_assignment(r:Replay, main_final:int,
    shape:spec_fn(Seq<crate::units::Word>)->Producer, a:Run,b:Run)
    requires
        r.closed(), r.inside(main_final),
        shape(r.full_sizing()[main_final]).observes(a),
        shape(r.rebuilt_sizing()[main_final]).observes(b),
    ensures ({
        let full=shape(r.full_sizing()[main_final]);
        let regional=shape(r.rebuilt_sizing()[main_final]);
        &&& full.lines(a)==regional.lines(b)
        &&& forall|i:int| 0<=i<full.items.len() ==> #[trigger] full.cell(a,i)==#[trigger] regional.cell(b,i)
    }),
{
    replay_view::rebuilt_producers_match_the_document(r,main_final);
    initialized_grid_has_unique_words(shape(r.full_sizing()[main_final]),a,b);
}

/// Grid's main Final produces its ordinary scalar, physical X/Y track counts,
/// and the two physical coordinates of each enabled in-flow child in order.
/// These are logical addresses. The runtime keeps the counts in the grid
/// slots and the incoming cell words on each child, with no bundle allocation.
pub enum GridWord {
    MainSize,
    Tracks { y:bool },
    Cell { child:int, y:bool },
}

impl GridWord {
    pub open spec fn offset(self)->int {
        match self {
            Self::MainSize => 0,
            Self::Tracks { y } => if y {2} else {1},
            Self::Cell { child, y } => 3+2*child+if y {1int} else {0int},
        }
    }
    pub open spec fn at(self, producer:int)->ReadWord {
        ReadWord { producer, word:self.offset() }
    }
    pub open spec fn valid(self, items:nat)->bool {
        match self { Self::Cell {child,..} => 0<=child<items, _ => true }
    }
}

pub open spec fn bundle(size:crate::units::Word, p:Producer, run:Run)->Seq<crate::units::Word> {
    let lines=p.lines(run);
    Seq::new(3+2*p.items.len(), |i:int| {
        if i==0 { size }
        else if i==1 { lines.0 }
        else if i==2 { lines.1 }
        else { p.cell(run,(i-3)/2)[(i-3)%2] }
    })
}

/// Sizing can read the track on either physical axis. Placement reads both
/// tracks plus its assigned cell. A freely placed child uses none of these.
pub open spec fn placement_reads(producer:int, in_flow_index:Option<int>)->Seq<ReadWord> {
    match in_flow_index {
        None => Seq::empty(),
        Some(child) => seq![
            GridWord::Tracks {y:false}.at(producer), GridWord::Tracks {y:true}.at(producer),
            GridWord::Cell {child,y:false}.at(producer), GridWord::Cell {child,y:true}.at(producer),
        ],
    }
}

pub proof fn physical_side_reads_use_their_own_words(size:crate::units::Word,p:Producer,run:Run,child:int)
    requires p.observes(run), 0<=child<p.items.len(),
    ensures ({
        let data=bundle(size,p,run);
        &&& data[GridWord::MainSize.offset()]==size
        &&& data[GridWord::Tracks {y:false}.offset()]==p.lines(run).0
        &&& data[GridWord::Tracks {y:true}.offset()]==p.lines(run).1
        &&& data[GridWord::Cell {child,y:false}.offset()]==p.cell(run,child)[0]
        &&& data[GridWord::Cell {child,y:true}.offset()]==p.cell(run,child)[1]
    }),
{
    use vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse;
    lemma_fundamental_div_mod_converse(2*child,2,child,0);
    lemma_fundamental_div_mod_converse(2*child+1,2,child,1);
}

proof fn equivalent_runs_publish_equal_bundles(size:crate::units::Word,p:Producer,a:Run,b:Run)
    requires p.observes(a), p.observes(b),
    ensures bundle(size,p,a)==bundle(size,p,b),
{
    initialized_grid_has_unique_words(p,a,b);
    assert(bundle(size,p,a) =~= bundle(size,p,b)) by {
        assert forall|i:int| 0<=i<3+2*p.items.len() implies
            bundle(size,p,a)[i]==bundle(size,p,b)[i] by {
            if i>=3 { assert(p.cell(a,(i-3)/2)==p.cell(b,(i-3)/2)); }
        }
    }
}

/// Bind the width Final's evaluator to the grid kernel. The scalar resolver
/// includes the declared bounds. The rule's count and position conversions
/// use the same resolved scalar, padding and spacing as the runtime.
pub struct WidthGrid {
    pub final_slot:int,
    pub resolve:spec_fn(Seq<Seq<crate::units::Word>>)->crate::units::Word,
    pub describe:spec_fn(crate::units::Word)->Producer,
}

impl WidthGrid {
    pub open spec fn finish(self,args:Seq<Seq<crate::units::Word>>)->Seq<crate::units::Word> {
        let size=(self.resolve)(args);
        let shape=(self.describe)(size);
        let run=choose |run:Run| shape.observes(run);
        bundle(size,shape,run)
    }

    pub open spec fn installed(self,r:Replay)->bool {
        forall |args:Seq<Seq<crate::units::Word>>| #[trigger] (r.eval)(self.final_slot,args)==self.finish(args)
    }
}

pub proof fn observed_grid_finishes_with_the_producer_words(grid:WidthGrid,args:Seq<Seq<crate::units::Word>>,run:Run)
    requires (grid.describe)((grid.resolve)(args)).observes(run),
    ensures grid.finish(args)==bundle((grid.resolve)(args),(grid.describe)((grid.resolve)(args)),run),
{
    let size=(grid.resolve)(args);
    let shape=(grid.describe)(size);
    let selected=choose |candidate:Run| shape.observes(candidate);
    assert(shape.observes(selected));
    equivalent_runs_publish_equal_bundles(size,shape,run,selected);
}

pub open spec fn finish_args(events:Seq<Event>,at:int,initial:Storage,eval:cycles::Compute)->Seq<Seq<crate::units::Word>> {
    cycles::arguments(events[at].inputs(),cycles::replay(events.take(at),initial,eval))
}

pub open spec fn observes_finish(r:Replay,grid:WidthGrid,events:Seq<Event>,at:int,run:Run)->bool {
    &&& grid.installed(r)
    &&& 0<=at<events.len()
    &&& events[at] is Finish && events[at].target()==grid.final_slot
    &&& forall|i:int| at<i<events.len() ==> (#[trigger] events[i]).target()!=grid.final_slot
    &&& (grid.describe)((grid.resolve)(finish_args(events,at,r.initial,r.eval))).observes(run)
}

proof fn last_finish_publishes_the_grid(r:Replay,grid:WidthGrid,events:Seq<Event>,initial:Storage,at:int,run:Run)
    requires grid.installed(r), 0<=at<events.len(),
        events[at] is Finish, events[at].target()==grid.final_slot,
        forall|i:int| at<i<events.len() ==> (#[trigger] events[i]).target()!=grid.final_slot,
        (grid.describe)((grid.resolve)(finish_args(events,at,initial,r.eval))).observes(run),
    ensures ({
        let args=finish_args(events,at,initial,r.eval);
        let size=(grid.resolve)(args);
        cycles::replay(events,initial,r.eval)[grid.final_slot]==bundle(size,(grid.describe)(size),run)
    }),
    decreases events.len(),
{
    let before=events.drop_last();
    if at<events.len()-1 {
        assert(before.take(at) =~= events.take(at));
        assert(before[at]==events[at]);
        assert forall|i:int| at<i<before.len() implies (#[trigger] before[i]).target()!=grid.final_slot by {
            assert(before[i]==events[i]);
        }
        last_finish_publishes_the_grid(r,grid,before,initial,at,run);
        assert(events.last()==events[events.len()-1]);
    } else {
        assert(events.take(at) =~= before);
        observed_grid_finishes_with_the_producer_words(grid,finish_args(events,at,initial,r.eval),run);
    }
}

/// The typed producer value and the grid's observed physical writes agree.
/// This starts from an observed complete kernel run, then connects it to the
/// exact words read by the inherited frame for this child.
pub proof fn replay_places_the_cells_published_by_the_grid(r:Replay,grid:WidthGrid,
    at:int,run:Run,child:int)
    requires
        r.closed(), r.inside(grid.final_slot), grid.installed(r),
        0<=at<r.full_events().len(), r.full_events()[at] is Finish,
        r.full_events()[at].target()==grid.final_slot,
        forall|i:int| at<i<r.full_events().len() ==> (#[trigger] r.full_events()[i]).target()!=grid.final_slot,
        (grid.describe)((grid.resolve)(finish_args(r.full_events(),at,r.initial,r.eval))).observes(run),
        0<=child<(grid.describe)((grid.resolve)(finish_args(r.full_events(),at,r.initial,r.eval))).items.len(),
    ensures ({
        let args=finish_args(r.full_events(),at,r.initial,r.eval);
        let p=(grid.describe)((grid.resolve)(args));
        let reads=placement_reads(grid.final_slot,Some(child));
        let regional=r.rebuilt_sizing();
        &&& regional[reads[0].producer][reads[0].word]==p.lines(run).0
        &&& regional[reads[1].producer][reads[1].word]==p.lines(run).1
        &&& regional[reads[2].producer][reads[2].word]==p.cell(run,child)[0]
        &&& regional[reads[3].producer][reads[3].word]==p.cell(run,child)[1]
    }),
{
    last_finish_publishes_the_grid(r,grid,r.full_events(),r.initial,at,run);
    replay_view::rebuilt_producers_match_the_document(r,grid.final_slot);
    let size=(grid.resolve)(finish_args(r.full_events(),at,r.initial,r.eval));
    physical_side_reads_use_their_own_words(size,(grid.describe)(size),run,child);
}




}
