//! Incremental repainting equals full repainting.
//!
//! craft_ui paints a frame as a sequence of drawing units in paint order
//! (operations, and glyphs one by one), each with a footprint: a rectangle
//! of device pixels outside which it does not change the canvas. A unit may
//! also have an opaque interior, where it paints one color whatever lies
//! below. An incremental frame keeps the previous frame's pixels outside
//! the damage; each damage rectangle is a pass that clears its rectangle to
//! the background and replays the units it selected. This root proves:
//!
//! - `render_is_shown`: a pixel's color is its stack's: the color of the
//!   last unit painting it opaquely (or the background), with the units
//!   covering it after that painted over it in order.
//! - `incremental_repaint_is_full_repaint`: from a canvas showing the old
//!   frame, passes whose replays have the new frame's stack inside their
//!   rectangles, where every pixel outside them has the same stack in both
//!   frames, yield exactly the canvas a full repaint of the new frame
//!   yields, at every pixel.
//! - `moved_repaint_is_full_repaint`: translation acting on the canvas.
//! - `damaged_row_keeps_the_rest`: a row moved without a canvas move, its
//!   old and new pixels damaged, leaves every other pixel's stack alone.
//!   Before the passes a frame may move pixels: each pixel a move lands on
//!   takes the value the canvas had `(dx, dy)` back, all moves reading the
//!   canvas as it was. Outside the passes, a pixel a move lands on needs, in
//!   the new frame, the old frame's stack one move back with each unit
//!   moved (`corresponds`; `translates` is the renderer's whole-pixel shift
//!   premise, COMPOSITOR.md §2); every other pixel the same stack as before.
//!   Then the canvas equals a full repaint. `solid_backdrop_moves` gives
//!   that premise from what craft_ui checks before moving a run of rows:
//!   one solid opaque color behind them, the rows moved unit for unit, and
//!   nothing else painting where the move reads or lands.
//! - `pass_selection`: a pass may replay any selection of the new frame's
//!   units that keeps every unit meeting its rectangle, starting at the
//!   last unit painting all of the rectangle opaquely.
//! - `diff_agrees`: write the two frames as one sequence of entries, each an
//!   old unit, a new unit, or both. A pixel has the same stack in both
//!   frames when every entry is, at that pixel: matched (the same unit on
//!   both sides), missing it on both sides, hidden by a later matched unit
//!   painting it opaquely, or a pair painting it opaquely in one color.
//!   That is how craft_ui leaves pixels out of the damage: unchanged units,
//!   occlusion by an unchanged opaque fill, and the interior shared by a
//!   resized or moved solid fill.
//! - `element_selection_keeps_damaged_operations` and `pruned_selection`:
//!   selecting whole elements whose drawn rectangle meets a pass, and
//!   skipping subtrees whose extent misses it, keep every unit meeting it.
//!
//! - `diffs_compose` and `prefix_suffix_diff`: per-element diffs concatenate
//!   into the frame's diff, and craft_ui's diff of an element (its common
//!   prefix and suffix matched, the middle paired in order when both sides
//!   have as many units, unpaired otherwise) describes exactly the old and
//!   new segments, with every prefix and suffix entry matched.
//!
//! - `paired_entry_fine`, `unpaired_entry_fine`, `cover_hides`: what the
//!   executable plan (`../src/plan.rs`) guarantees, pixel by pixel, makes
//!   every entry of an element's diff `fine` outside the final damage.
//!
//! `../src/plan.rs` is checked in place: the diff's common ends and the
//! damage of its middle (`left_alone` outside what it pushes; unpaired
//! units wholly pushed), occlusion (a candidate loses only pixels a cover
//! armed after it paints opaquely), and widening (the result covers the
//! input, stays within the canvas, and every rectangle may cut every shape
//! as it does: `plan::safe`, the hypothesis of the renderer premise on
//! clips).
//!
//! `../src/style/attribute.rs` is checked in place: inherited style
//! attributes (layout rules, the inherited text style). `resolve` returns an
//! element's value as its equation defines it and keeps the cache `sound`;
//! `edited` keeps it sound across an edit of one element's inputs, which
//! changes no value outside that element's subtree (`outside`) and none at
//! all when that element's value is unchanged (`cutoff`).
//!
//! `../src/damage.rs` and `../src/damage/partition.rs` are checked in place:
//! the rectangle tests, damage set and subtraction, and the actual cuts
//! used for pixel moves, clip changes and compositing. The latter partition
//! every requested pixel exactly once. `partitioned_composite` derives the
//! effect of the issued passes even for a non-idempotent pixel operation.
//!
//! Every executable function of `damage.rs`, `prune.rs` and `plan.rs` is
//! also `no_unwind`: under the allocation premise carried by
//! `../src/memory.rs`'s `VecMemory` contracts (checked natively by
//! `memory_native.py`), they cannot panic or unwind.
//! The flat child index in `../src/prune.rs` keeps every child whose
//! extent meets the damage's rows. Native tests compare the incremental
//! index in `graph/frame/index.rs` with that verified reference.
//!
//! - `../src/walk.rs`: the frame's three tree walks (emitting passes,
//!   finding covers, collecting shapes to widen around) are `Walk`
//!   implementations driven by the verified `walk`, an explicit
//!   worklist (`no_unwind`, terminating by subtree size), which visits exactly
//!   `pruned` (the hit nodes, in preorder, skipping unhit subtrees).
//!   `pruned_in_order` proves that this is in paint order and keeps every
//!   node whose drawn rectangle meets the query, when each extent `covers`
//!   its drawn rectangle and its children's extents.
//! - `../src/space.rs`: places map content rectangles onto the canvas
//!   exactly, pixel by pixel (`device`, `shifted`, `scrolled`, all bounded
//!   so nothing overflows). `device_includes`, `clipped_child_covered` and
//!   `scroll_moves_content` derive what extents and scrolling rely on.
//! - `../src/invalidation.rs`: `flags_for` gives each class of paint-input
//!   change every frame flag its readers need. Paint inputs are
//!   `graph::inputs::Watched`: written only through setters returning a
//!   `#[must_use]` `Change`, which `Graph::note` turns into those flags.
//! - `../src/wire.rs`: the frame format as a grammar (`frame_ok`), and
//!   `validate`, proven equal to it.
//! - `../src/hit.rs`: hit testing in device pixels, the space painting
//!   uses. `hit` computes `hit_at`; `pruning_is_exact` shows that skipping
//!   subtrees whose extent misses the pixel finds the same element when
//!   extents bound hits (`bounded`, checked every checked frame).
//! - `../src/space.rs` `scroll_px`: a scroll container's device shift stays
//!   within `[0, max]`; painting and hit testing both use it. The logical
//!   offset's clamp is checked by Kani (`graph::kani_proofs`).
//! - `../src/routing.rs`: who hears pointer and key events. Hover
//!   notifications alternate per element over any sequence of moves,
//!   clicks reach exactly the elements pressed and released on, deepest
//!   first, and Tab visits every focusable element once per cycle, which
//!   Shift+Tab retraces.
//! - Compositing (COMPOSITOR.md §12). `../src/layer_change.rs`: `between`
//!   keeps a layer's tiles only from the same layer in the same space,
//!   takes no last-frame or sleeping layer twice, lets go of exactly the
//!   rest, and enters nothing it could have kept or woken.
//!   `layer_change_repaint`: a layer entering or leaving needs the canvas
//!   repainted only where it shows. `sleep_then_wake_is_full_repaint`: a
//!   layer's tiles kept through sleep, with the damage it gathered
//!   meanwhile repainted, are a fresh raster (the pipeline takes a woken
//!   layer's undamaged, previously held pixels as a premise).
//!   `composite_is_flat_at`: opaque scroll layers, their tiles at a
//!   whole-pixel offset, composited over the canvas show the flat frame at
//!   a pixel whose stacks correspond (`composite_ok`).
//!   `incremental_composite`: compositing anew only inside the frame's
//!   composite rectangles, where nothing changed outside them, shows the
//!   flat frame everywhere. Effect layers (alpha, transforms) are not
//!   modelled.
//! - The whole pipeline (`pipeline.rs`, with craft_planes'
//!   `reactive/planes/verus/consistency.rs` included as `reactive`).
//!   `engine_is_ideal`: over any sequence of transactions, craft's run
//!   equals the ideal run, which re-evaluates every reactive value from
//!   scratch, hit-tests with a full search on the UI laid out from those
//!   values, and fully paints every frame. After every transaction the
//!   values the UI reads are the same, every transaction hits the same
//!   element, and every pixel of every frame's screen is the same. It
//!   chains `lemma_from_scratch` (settled values are from scratch),
//!   `scratch_by_inputs` (they depend on the inputs alone), `pruning_is_exact`
//!   and `hit_same` (the pruned hit test), `layer_change_repaint`,
//!   `held_pixel` per retained tile (including fresh tiles from `retile`) and
//!   `incremental_composite`, frame to frame. Its stage premises (`run_ok`)
//!   and what stands behind each:
//!   - every settle keeps craft_planes' invariants and leaves every slot
//!     the UI reads clean: proven of the model (`consistency.rs`), whose
//!     transitions are a model of the code, not the code;
//!   - the engine's hit forest and frame units are the UI's for its
//!     values: style is craft_scene's resolution, compared with a fresh
//!     one by `check_resolved`; layout is craft_flat's incremental solve,
//!     compared with a fresh layout by `check_layout` (both under
//!     `CRAFT_SCENE_STYLE=check`); segments are compared with a fresh paint
//!     by `check_frame`. None is proven. (`attribute::resolve`, verified
//!     here, is the checker's reference.)
//!   - extents bound hits, slop included: `check_frame`;
//!   - each frame's repaint and composite premises: below.
//!
//! Premises checked outside Verus:
//!
//! - The cached segments equal freshly computed ones, every pixel outside
//!   the damage has the same stack in both frames, and every pass holds the
//!   units the selection theorem needs. `WebApp::check_frames` checks each
//!   frame against a fresh full paint (`graph::check_frame`, which compares
//!   stacks in every cell of the units' edges where an unmatched unit
//!   paints), that every extent `covers` (`walk::covers`), and that the
//!   encoded frame is grammatical (`wire::validate`); `tests/repaint.rs`
//!   runs scripted, random and demo edits under it.
//! - `web/craft-headless.js` decodes the grammar: it throws on any frame
//!   `frame_ok` rejects and reads every other command for command as
//!   `wire::commands` does. `tests/wire.mjs` checks this on frames Rust
//!   wrote and corrupted copies of them.
//! - Each renderer paints each unit within its footprint, as `render`
//!   does, paints exactly the claimed color in its opaque interior
//!   (`honest`), and draws the same inside a clip to one pixel-aligned
//!   damage rectangle as without it.
//! - Composited, `check_composite` checks `composite_ok`
//!   wherever a frame repaints the canvas or composites anew: under no
//!   layer the flat frame has the canvas's stack; under a layer, the
//!   layer's stack composited at its offset over its clear color. With
//!   update flashes on, `check_flashes` checks that each changed pixel lies
//!   under a flash. The gallery fuzz runs both (`gallery/tests/fuzz.rs`).
//! - Layers (`PUSH_LAYER`, group opacity) are part of that premise, not of
//!   the model: a layer's members carry opacities that already include its
//!   alpha, so the units, their diff and their damage are what they would
//!   be without it (none is opaque under alpha < 1). The renderer draws the
//!   members at their opacity over the layer's and composites the group at
//!   its alpha, which changes a pixel only as a function of what lies
//!   below it and inside the members' footprints. The grammar (`wire`) is
//!   verified with layers; their placement is tested
//!   (`tests/motion.rs`, `a_fading_dialog_is_one_layer`). `wasm-demo/headless/pixels.html` compares
//!   incremental frames with a forced full repaint in Chromium, pixel for
//!   pixel.
//!
//! Run: `verus --edition 2024 --no-cheating --crate-type lib ui/proofs/repaint.rs`
#![feature(proc_macro_hygiene)]
#![allow(unexpected_cfgs, dead_code, unused_imports)]
extern crate alloc;
use vstd::prelude::*;

#[path = "../src/memory.rs"]
pub mod memory;

#[path = "../src/damage.rs"]
pub mod damage;
use damage::*;
pub use damage::covered;

#[path = "../src/prune.rs"]
pub mod prune;

#[path = "../src/space.rs"]
pub mod space;

#[path = "../src/walk.rs"]
pub mod walk;

#[path = "../src/invalidation.rs"]
pub mod invalidation;

#[path = "../src/style/attribute.rs"]
pub mod attribute;

#[path = "../src/wire.rs"]
pub mod wire;

#[path = "../src/hit.rs"]
pub mod hit;

#[path = "../src/extent.rs"]
pub mod extent;

#[path = "../src/routing.rs"]
pub mod routing;

#[path = "../src/zorder.rs"]
pub mod zorder;

#[path = "../src/virtual_window.rs"]
pub mod virtual_window;

#[path = "../src/tween.rs"]
pub mod tween;

#[path = "../src/plan.rs"]
pub mod plan;

#[path = "../src/cull.rs"]
pub mod cull;

#[path = "../src/tiles.rs"]
pub mod tiles;

#[path = "../src/layer_routing.rs"]
pub mod layer_routing;

#[path = "../src/layer_change.rs"]
pub mod layer_change;

#[path = "../../reactive/planes/verus/consistency.rs"]
pub mod reactive;

#[path = "pipeline.rs"]
pub mod pipeline;

verus! {

/// A drawing unit: its footprint, its opaque interior and that interior's
/// color, the drawn rectangle of the element holding it, and what it
/// paints, abstractly: two units with the same `paint` paint the same way.
pub struct Op {
    pub footprint: IRect,
    pub opaque: IRect,
    pub color: int,
    pub drawn: IRect,
    pub paint: int,
}

/// How units paint: `apply(paint, below, x, y)` is the color unit `paint`
/// leaves at `(x, y)` over `below`. Every theorem holds for every such
/// function, so blending, antialiasing and text all fit.
pub type Apply = spec_fn(int, int, int, int) -> int;

/// The color of pixel `(x, y)` after painting `ops` in order over `bg`. A
/// unit changes only the pixels of its footprint.
pub open spec fn render(apply: Apply, ops: Seq<Op>, bg: int, x: int, y: int) -> int
    decreases ops.len()
{
    if ops.len() == 0 {
        bg
    } else {
        let below = render(apply, ops.drop_last(), bg, x, y);
        if contains(ops.last().footprint, x, y) { apply(ops.last().paint, below, x, y) } else { below }
    }
}

/// The renderer premise for opaque interiors: there, the unit paints its
/// color whatever lies below.
pub open spec fn honest(apply: Apply, op: Op) -> bool {
    forall|below: int, x: int, y: int| contains(op.opaque, x, y) ==> #[trigger] apply(op.paint, below, x, y) == op.color
}

pub open spec fn all_honest(apply: Apply, ops: Seq<Op>) -> bool {
    forall|i: int| 0 <= i < ops.len() ==> honest(apply, #[trigger] ops[i])
}

/// What shows at a pixel: the base color (`None`: the background) and the
/// units covering the pixel painted over it, in order.
pub struct Stack {
    pub base: Option<int>,
    pub over: Seq<Op>,
}

pub open spec fn step(s: Stack, op: Op, x: int, y: int) -> Stack {
    if !contains(op.footprint, x, y) {
        s
    } else if contains(op.opaque, x, y) {
        Stack { base: Some(op.color), over: Seq::empty() }
    } else {
        Stack { base: s.base, over: s.over.push(op) }
    }
}

/// The stack of pixel `(x, y)` after `ops`.
pub open spec fn stack(ops: Seq<Op>, x: int, y: int) -> Stack
    decreases ops.len()
{
    if ops.len() == 0 { Stack { base: None, over: Seq::empty() } } else { step(stack(ops.drop_last(), x, y), ops.last(), x, y) }
}

pub open spec fn paint_over(apply: Apply, over: Seq<Op>, from: int, x: int, y: int) -> int
    decreases over.len()
{
    if over.len() == 0 { from } else { apply(over.last().paint, paint_over(apply, over.drop_last(), from, x, y), x, y) }
}

/// The color a stack shows.
pub open spec fn shown(apply: Apply, s: Stack, bg: int, x: int, y: int) -> int {
    paint_over(apply, s.over, match s.base { Some(c) => c, None => bg }, x, y)
}

/// A pixel's color is its stack's.
pub proof fn render_is_shown(apply: Apply, ops: Seq<Op>, bg: int, x: int, y: int)
    requires all_honest(apply, ops),
    ensures render(apply, ops, bg, x, y) == shown(apply, stack(ops, x, y), bg, x, y),
    decreases ops.len(),
{
    if ops.len() > 0 {
        let rest = ops.drop_last();
        assert forall|i: int| 0 <= i < rest.len() implies honest(apply, #[trigger] rest[i]) by {
            assert(rest[i] == ops[i]);
        }
        render_is_shown(apply, rest, bg, x, y);
        let op = ops.last();
        assert(honest(apply, ops[ops.len() - 1]));
        let s = stack(rest, x, y);
        if contains(op.footprint, x, y) && contains(op.opaque, x, y) {
            assert(apply(op.paint, render(apply, rest, bg, x, y), x, y) == op.color);
        } else if contains(op.footprint, x, y) {
            assert(s.over.push(op).drop_last() =~= s.over);
        }
    }
}

// Passes.

/// A damage rectangle and the units its pass replays.
pub struct Pass {
    pub rect: IRect,
    pub ops: Seq<Op>,
}

/// The canvas after the passes, from `prev`: each pass repaints its
/// rectangle with its units over the background; later passes win.
pub open spec fn repainted(apply: Apply, prev: spec_fn(int, int) -> int, passes: Seq<Pass>, bg: int, x: int, y: int) -> int
    decreases passes.len()
{
    if passes.len() == 0 {
        prev(x, y)
    } else if contains(passes.last().rect, x, y) {
        render(apply, passes.last().ops, bg, x, y)
    } else {
        repainted(apply, prev, passes.drop_last(), bg, x, y)
    }
}

/// Some pass repaints pixel `(x, y)`.
pub open spec fn damaged(passes: Seq<Pass>, x: int, y: int) -> bool {
    exists|i: int| 0 <= i < passes.len() && #[trigger] contains(passes[i].rect, x, y)
}

proof fn passes_pixel(apply: Apply, prev: spec_fn(int, int) -> int, old: Seq<Op>, new: Seq<Op>, passes: Seq<Pass>, bg: int, x: int, y: int)
    requires
        all_honest(apply, old),
        all_honest(apply, new),
        forall|i: int| 0 <= i < passes.len() ==> all_honest(apply, #[trigger] passes[i].ops),
        !damaged(passes, x, y) ==> prev(x, y) == render(apply, old, bg, x, y)
            && stack(old, x, y) == stack(new, x, y),
        forall|i: int| 0 <= i < passes.len() && #[trigger] contains(passes[i].rect, x, y) ==> stack(passes[i].ops, x, y) == stack(new, x, y),
    ensures repainted(apply, prev, passes, bg, x, y) == render(apply, new, bg, x, y),
    decreases passes.len(),
{
    render_is_shown(apply, new, bg, x, y);
    if passes.len() == 0 {
        assert(!damaged(passes, x, y));
        render_is_shown(apply, old, bg, x, y);
    } else if contains(passes.last().rect, x, y) {
        let i = passes.len() - 1;
        assert(contains(passes[i].rect, x, y));
        assert(all_honest(apply, passes[i].ops));
        render_is_shown(apply, passes[i].ops, bg, x, y);
    } else {
        let rest = passes.drop_last();
        assert forall|i: int| 0 <= i < rest.len() implies all_honest(apply, #[trigger] rest[i].ops) by {
            assert(rest[i] == passes[i]);
        }
        assert forall|i: int| 0 <= i < rest.len() && #[trigger] contains(rest[i].rect, x, y) implies stack(rest[i].ops, x, y) == stack(new, x, y) by {
            assert(rest[i] == passes[i]);
        }
        if damaged(passes, x, y) {
            let i = choose|i: int| 0 <= i < passes.len() && #[trigger] contains(passes[i].rect, x, y);
            assert(i < passes.len() - 1);
            assert(contains(rest[i].rect, x, y));
            assert(damaged(rest, x, y));
        }
        passes_pixel(apply, prev, old, new, rest, bg, x, y);
    }
}

/// The main theorem. The canvas shows the old frame; outside the passes'
/// rectangles, every pixel has the same stack in both frames; inside each,
/// the pass's replay has the new frame's stack. Then every pixel equals a
/// full repaint of the new frame.
pub proof fn incremental_repaint_is_full_repaint(
    apply: Apply,
    prev: spec_fn(int, int) -> int,
    old: Seq<Op>,
    new: Seq<Op>,
    passes: Seq<Pass>,
    bg: int,
)
    requires
        all_honest(apply, old),
        all_honest(apply, new),
        forall|i: int| 0 <= i < passes.len() ==> all_honest(apply, #[trigger] passes[i].ops),
        forall|x: int, y: int| #[trigger] prev(x, y) == render(apply, old, bg, x, y),
        forall|x: int, y: int| !damaged(passes, x, y) ==> #[trigger] stack(old, x, y) == stack(new, x, y),
        forall|i: int, x: int, y: int|
            0 <= i < passes.len() && #[trigger] contains(passes[i].rect, x, y) ==> stack(passes[i].ops, x, y) == stack(new, x, y),
    ensures forall|x: int, y: int| #[trigger] repainted(apply, prev, passes, bg, x, y) == render(apply, new, bg, x, y),
{
    assert forall|x: int, y: int| #[trigger] repainted(apply, prev, passes, bg, x, y) == render(apply, new, bg, x, y) by {
        assert(prev(x, y) == render(apply, old, bg, x, y));
        assert(!damaged(passes, x, y) ==> stack(old, x, y) == stack(new, x, y));
        passes_pixel(apply, prev, old, new, passes, bg, x, y);
    }
}

// Pixel moves: translation acting on the canvas.

/// Unit `b` is unit `a` moved by `(dx, dy)` whole device pixels: at every
/// pixel it covers, paints opaquely and paints exactly what `a` does one
/// move back, whatever lies below. This is the renderer premise of
/// COMPOSITOR.md §2 (`PaintOp::Shift`: a pixel's value depends only on its
/// place relative to the operation), stated for one pair of units.
pub open spec fn translates(apply: Apply, a: Op, b: Op, dx: int, dy: int) -> bool {
    &&& b.color == a.color
    &&& forall|x: int, y: int| #[trigger] contains(b.footprint, x, y) == contains(a.footprint, x - dx, y - dy)
    &&& forall|x: int, y: int| #[trigger] contains(b.opaque, x, y) == contains(a.opaque, x - dx, y - dy)
    &&& forall|p: int, x: int, y: int| #[trigger] apply(b.paint, p, x, y) == apply(a.paint, p, x - dx, y - dy)
}

/// Stack `b` at `(x, y)` shows what stack `a` shows at `(x - dx, y - dy)`,
/// unit by unit: the same base, and each covering unit painting at `(x, y)`
/// as its partner does one move back.
pub open spec fn corresponds(apply: Apply, a: Stack, b: Stack, dx: int, dy: int, x: int, y: int) -> bool {
    &&& a.base == b.base
    &&& a.over.len() == b.over.len()
    &&& forall|i: int, p: int| 0 <= i < a.over.len() ==> #[trigger] apply(b.over[i].paint, p, x, y) == apply(a.over[i].paint, p, x - dx, y - dy)
}

proof fn paint_over_corresponds(apply: Apply, a: Seq<Op>, b: Seq<Op>, from: int, dx: int, dy: int, x: int, y: int)
    requires
        a.len() == b.len(),
        forall|i: int, p: int| 0 <= i < a.len() ==> #[trigger] apply(b[i].paint, p, x, y) == apply(a[i].paint, p, x - dx, y - dy),
    ensures paint_over(apply, b, from, x, y) == paint_over(apply, a, from, x - dx, y - dy),
    decreases a.len(),
{
    if a.len() > 0 {
        let (ra, rb) = (a.drop_last(), b.drop_last());
        assert forall|i: int, p: int| 0 <= i < ra.len() implies #[trigger] apply(rb[i].paint, p, x, y) == apply(ra[i].paint, p, x - dx, y - dy) by {
            assert(ra[i] == a[i] && rb[i] == b[i]);
        }
        paint_over_corresponds(apply, ra, rb, from, dx, dy, x, y);
        let below = paint_over(apply, ra, from, x - dx, y - dy);
        assert(apply(b[b.len() - 1].paint, below, x, y) == apply(a[a.len() - 1].paint, below, x - dx, y - dy));
    }
}

/// Corresponding stacks show the same color, the second one move on.
pub proof fn corresponding_stacks_show_alike(apply: Apply, a: Stack, b: Stack, bg: int, dx: int, dy: int, x: int, y: int)
    requires corresponds(apply, a, b, dx, dy, x, y),
    ensures shown(apply, b, bg, x, y) == shown(apply, a, bg, x - dx, y - dy),
{
    let from = match a.base { Some(c) => c, None => bg };
    paint_over_corresponds(apply, a.over, b.over, from, dx, dy, x, y);
}

/// A copy of the canvas's pixels: those that `src` held land `(dx, dy)` on.
pub struct Move {
    pub dst: IRect,
    pub dx: int,
    pub dy: int,
}

/// The move a pixel takes its value from, if any (a later one wins).
pub open spec fn move_at(moves: Seq<Move>, x: int, y: int) -> Option<Move>
    decreases moves.len()
{
    if moves.len() == 0 {
        None
    } else if contains(moves.last().dst, x, y) {
        Some(moves.last())
    } else {
        move_at(moves.drop_last(), x, y)
    }
}

/// The canvas after the moves, from `prev`: every move reads `prev`, so
/// they apply at once (the renderer copies through a texture of its own).
pub open spec fn moved(prev: spec_fn(int, int) -> int, moves: Seq<Move>, x: int, y: int) -> int {
    match move_at(moves, x, y) {
        Some(m) => prev(x - m.dx, y - m.dy),
        None => prev(x, y),
    }
}

/// The moved canvas as a canvas.
pub open spec fn moved_canvas(prev: spec_fn(int, int) -> int, moves: Seq<Move>) -> spec_fn(int, int) -> int {
    |x: int, y: int| moved(prev, moves, x, y)
}

/// The passes over any canvas showing the new frame wherever they do not
/// repaint yield a full repaint of the new frame.
proof fn passes_over(apply: Apply, base: spec_fn(int, int) -> int, new: Seq<Op>, passes: Seq<Pass>, bg: int, x: int, y: int)
    requires
        all_honest(apply, new),
        forall|i: int| 0 <= i < passes.len() ==> all_honest(apply, #[trigger] passes[i].ops),
        !damaged(passes, x, y) ==> base(x, y) == render(apply, new, bg, x, y),
        forall|i: int| 0 <= i < passes.len() && #[trigger] contains(passes[i].rect, x, y) ==> stack(passes[i].ops, x, y) == stack(new, x, y),
    ensures repainted(apply, base, passes, bg, x, y) == render(apply, new, bg, x, y),
    decreases passes.len(),
{
    render_is_shown(apply, new, bg, x, y);
    if passes.len() == 0 {
        assert(!damaged(passes, x, y));
    } else if contains(passes.last().rect, x, y) {
        let i = passes.len() - 1;
        assert(contains(passes[i].rect, x, y));
        assert(all_honest(apply, passes[i].ops));
        render_is_shown(apply, passes[i].ops, bg, x, y);
    } else {
        let rest = passes.drop_last();
        assert forall|i: int| 0 <= i < rest.len() implies all_honest(apply, #[trigger] rest[i].ops) by {
            assert(rest[i] == passes[i]);
        }
        assert forall|i: int| 0 <= i < rest.len() && #[trigger] contains(rest[i].rect, x, y) implies stack(rest[i].ops, x, y) == stack(new, x, y) by {
            assert(rest[i] == passes[i]);
        }
        if damaged(passes, x, y) {
            let i = choose|i: int| 0 <= i < passes.len() && #[trigger] contains(passes[i].rect, x, y);
            assert(i < passes.len() - 1);
            assert(contains(rest[i].rect, x, y));
            assert(damaged(rest, x, y));
        }
        passes_over(apply, base, new, rest, bg, x, y);
    }
}

/// Moves, then passes. The canvas shows the old frame. Outside the passes'
/// rectangles, a pixel no move lands on has the same stack in both frames,
/// and a pixel move `m` lands on has, in the new frame, the stack the old
/// frame has one move back, unit for unit moved by `m`
/// (`corresponds`). Inside each pass's rectangle its replay has the new
/// frame's stack. Then every pixel equals a full repaint of the new frame.
///
/// With no moves this is `incremental_repaint_is_full_repaint`; a move
/// takes pixels out of the damage that a translation of what they show
/// would otherwise put in it.
pub proof fn moved_repaint_is_full_repaint(
    apply: Apply,
    prev: spec_fn(int, int) -> int,
    old: Seq<Op>,
    new: Seq<Op>,
    moves: Seq<Move>,
    passes: Seq<Pass>,
    bg: int,
)
    requires
        all_honest(apply, old),
        all_honest(apply, new),
        forall|i: int| 0 <= i < passes.len() ==> all_honest(apply, #[trigger] passes[i].ops),
        forall|x: int, y: int| #[trigger] prev(x, y) == render(apply, old, bg, x, y),
        forall|x: int, y: int| !damaged(passes, x, y) && #[trigger] move_at(moves, x, y).is_none() ==> stack(old, x, y) == stack(new, x, y),
        forall|x: int, y: int| !damaged(passes, x, y) && #[trigger] move_at(moves, x, y).is_some() ==> {
            let m = move_at(moves, x, y).unwrap();
            corresponds(apply, stack(old, x - m.dx, y - m.dy), stack(new, x, y), m.dx, m.dy, x, y)
        },
        forall|i: int, x: int, y: int|
            0 <= i < passes.len() && #[trigger] contains(passes[i].rect, x, y) ==> stack(passes[i].ops, x, y) == stack(new, x, y),
    ensures forall|x: int, y: int| #[trigger] repainted(apply, moved_canvas(prev, moves), passes, bg, x, y) == render(apply, new, bg, x, y),
{
    let base = moved_canvas(prev, moves);
    assert forall|x: int, y: int| #[trigger] repainted(apply, base, passes, bg, x, y) == render(apply, new, bg, x, y) by {
        if !damaged(passes, x, y) {
            render_is_shown(apply, new, bg, x, y);
            match move_at(moves, x, y) {
                Some(m) => {
                    assert(prev(x - m.dx, y - m.dy) == render(apply, old, bg, x - m.dx, y - m.dy));
                    render_is_shown(apply, old, bg, x - m.dx, y - m.dy);
                    corresponding_stacks_show_alike(apply, stack(old, x - m.dx, y - m.dy), stack(new, x, y), bg, m.dx, m.dy, x, y);
                }
                None => {
                    assert(prev(x, y) == render(apply, old, bg, x, y));
                    render_is_shown(apply, old, bg, x, y);
                }
            }
        }
        passes_over(apply, base, new, passes, bg, x, y);
    }
}

/// The stack after `ops` from stack `s`.
pub open spec fn stack_from(s: Stack, ops: Seq<Op>, x: int, y: int) -> Stack
    decreases ops.len()
{
    if ops.len() == 0 { s } else { step(stack_from(s, ops.drop_last(), x, y), ops.last(), x, y) }
}

proof fn stack_concat(a: Seq<Op>, b: Seq<Op>, x: int, y: int)
    ensures stack(a + b, x, y) == stack_from(stack(a, x, y), b, x, y),
    decreases b.len(),
{
    if b.len() == 0 {
        assert(a + b =~= a);
    } else {
        stack_concat(a, b.drop_last(), x, y);
        assert((a + b).drop_last() =~= a + b.drop_last());
        assert((a + b).last() == b.last());
    }
}

/// Units missing a pixel leave its stack alone.
proof fn stack_from_missing(s: Stack, ops: Seq<Op>, x: int, y: int)
    requires forall|i: int| 0 <= i < ops.len() ==> !contains(#[trigger] ops[i].footprint, x, y),
    ensures stack_from(s, ops, x, y) == s,
    decreases ops.len(),
{
    if ops.len() > 0 {
        let rest = ops.drop_last();
        assert forall|i: int| 0 <= i < rest.len() implies !contains(#[trigger] rest[i].footprint, x, y) by { assert(rest[i] == ops[i]); }
        stack_from_missing(s, rest, x, y);
        assert(!contains(ops[ops.len() - 1].footprint, x, y));
    }
}

/// The damage-only form of a move (`slide`, or a row queued): a row's
/// units change, from `row_old` to `row_new` (moved, or anything else),
/// and the damage covers every pixel either set of units touches. Then a
/// pixel outside the damage has the same stack in both frames: the
/// premise `incremental_repaint_is_full_repaint` asks of it, with no
/// canvas move.
pub proof fn damaged_row_keeps_the_rest(pre: Seq<Op>, row_old: Seq<Op>, row_new: Seq<Op>, post: Seq<Op>, passes: Seq<Pass>, x: int, y: int)
    requires
        forall|i: int| 0 <= i < row_old.len() && #[trigger] contains(row_old[i].footprint, x, y) ==> damaged(passes, x, y),
        forall|i: int| 0 <= i < row_new.len() && #[trigger] contains(row_new[i].footprint, x, y) ==> damaged(passes, x, y),
        !damaged(passes, x, y),
    ensures stack(pre + row_old + post, x, y) == stack(pre + row_new + post, x, y),
{
    stack_concat(pre + row_old, post, x, y);
    stack_concat(pre + row_new, post, x, y);
    stack_concat(pre, row_old, x, y);
    stack_concat(pre, row_new, x, y);
    stack_from_missing(stack(pre, x, y), row_old, x, y);
    stack_from_missing(stack(pre, x, y), row_new, x, y);
}

/// Units moved one for one, from corresponding stacks, keep them
/// corresponding.
proof fn moved_units_correspond(apply: Apply, sa: Stack, sb: Stack, a: Seq<Op>, b: Seq<Op>, dx: int, dy: int, x: int, y: int)
    requires
        corresponds(apply, sa, sb, dx, dy, x, y),
        a.len() == b.len(),
        forall|i: int| 0 <= i < a.len() ==> translates(apply, #[trigger] a[i], b[i], dx, dy),
    ensures corresponds(apply, stack_from(sa, a, x - dx, y - dy), stack_from(sb, b, x, y), dx, dy, x, y),
    decreases a.len(),
{
    if a.len() > 0 {
        let (ra, rb) = (a.drop_last(), b.drop_last());
        assert forall|i: int| 0 <= i < ra.len() implies translates(apply, #[trigger] ra[i], rb[i], dx, dy) by {
            assert(ra[i] == a[i] && rb[i] == b[i]);
        }
        moved_units_correspond(apply, sa, sb, ra, rb, dx, dy, x, y);
        let (u, v) = (a[a.len() - 1], b[b.len() - 1]);
        assert(translates(apply, u, v, dx, dy));
        assert(contains(v.footprint, x, y) == contains(u.footprint, x - dx, y - dy));
        assert(contains(v.opaque, x, y) == contains(u.opaque, x - dx, y - dy));
        let (pa, pb) = (stack_from(sa, ra, x - dx, y - dy), stack_from(sb, rb, x, y));
        if contains(v.footprint, x, y) && !contains(v.opaque, x, y) {
            let (na, nb) = (pa.over.push(u), pb.over.push(v));
            assert forall|i: int, p: int| 0 <= i < na.len() implies #[trigger] apply(nb[i].paint, p, x, y) == apply(na[i].paint, p, x - dx, y - dy) by {
                if i < pa.over.len() {
                    assert(na[i] == pa.over[i] && nb[i] == pb.over[i]);
                } else {
                    assert(na[i] == u && nb[i] == v);
                    assert(apply(v.paint, p, x, y) == apply(u.paint, p, x - dx, y - dy));
                }
            }
        }
    }
}

/// Where a move may take pixels out of the damage. Both frames are a
/// background part, the moved units and a foreground part: the old frame
/// `pre ++ s ++ post`, the new one `pre2 ++ s2 ++ post2`, each unit of `s2`
/// its partner in `s` moved by `(dx, dy)`. At `(x, y)` in the new frame and
/// one move back in the old, the background parts end in the same solid
/// opaque color with nothing over it, and the foreground parts paint
/// nothing. Then the stacks correspond. This is what craft_ui checks before
/// it moves a run of rows (`Graph::move_run`): the solid color behind their
/// parent's children (`frame::BackdropWalk`), the moved rows and nothing
/// painted after them, nor any other child, where the move lands or reads.
pub proof fn solid_backdrop_moves(
    apply: Apply,
    pre: Seq<Op>, s: Seq<Op>, post: Seq<Op>,
    pre2: Seq<Op>, s2: Seq<Op>, post2: Seq<Op>,
    color: int, dx: int, dy: int, x: int, y: int,
)
    requires
        stack(pre, x - dx, y - dy) == (Stack { base: Some(color), over: Seq::empty() }),
        stack(pre2, x, y) == (Stack { base: Some(color), over: Seq::empty() }),
        s.len() == s2.len(),
        forall|i: int| 0 <= i < s.len() ==> translates(apply, #[trigger] s[i], s2[i], dx, dy),
        forall|i: int| 0 <= i < post.len() ==> !contains(#[trigger] post[i].footprint, x - dx, y - dy),
        forall|i: int| 0 <= i < post2.len() ==> !contains(#[trigger] post2[i].footprint, x, y),
    ensures corresponds(apply, stack(pre + s + post, x - dx, y - dy), stack(pre2 + s2 + post2, x, y), dx, dy, x, y),
{
    let base = Stack { base: Some(color), over: Seq::empty() };
    moved_units_correspond(apply, base, base, s, s2, dx, dy, x, y);
    stack_concat(pre, s, x - dx, y - dy);
    stack_concat(pre2, s2, x, y);
    stack_concat(pre + s, post, x - dx, y - dy);
    stack_concat(pre2 + s2, post2, x, y);
    stack_from_missing(stack(pre + s, x - dx, y - dy), post, x - dx, y - dy);
    stack_from_missing(stack(pre2 + s2, x, y), post2, x, y);
}

// Selecting a pass's units.

proof fn filter_unfold(s: Seq<Op>, p: spec_fn(Op) -> bool)
    requires s.len() > 0,
    ensures s.filter(p) == (if p(s.last()) { s.drop_last().filter(p).push(s.last()) } else { s.drop_last().filter(p) }),
{
    reveal_with_fuel(Seq::filter, 1);
}

/// Filtering by `a` first loses nothing that `b` keeps, when `b` implies `a`.
pub proof fn filter_implied(s: Seq<Op>, a: spec_fn(Op) -> bool, b: spec_fn(Op) -> bool)
    requires forall|e: Op| #[trigger] b(e) ==> a(e),
    ensures s.filter(a).filter(b) == s.filter(b),
    decreases s.len(),
{
    if s.len() == 0 {
        assert(s.filter(a) =~= s);
        assert(s.filter(b) =~= s);
        assert(s.filter(a).filter(b) =~= s);
    } else {
        let rest = s.drop_last();
        filter_implied(rest, a, b);
        filter_unfold(s, a);
        filter_unfold(s, b);
        if a(s.last()) {
            let fa = rest.filter(a).push(s.last());
            assert(fa.drop_last() =~= rest.filter(a));
            assert(fa.last() == s.last());
            filter_unfold(fa, b);
        }
    }
}

pub open spec fn covers(x: int, y: int) -> spec_fn(Op) -> bool {
    |op: Op| contains(op.footprint, x, y)
}

/// A stack depends only on the units covering its pixel.
pub proof fn stack_covering(ops: Seq<Op>, x: int, y: int)
    ensures stack(ops, x, y) == stack(ops.filter(covers(x, y)), x, y),
    decreases ops.len(),
{
    if ops.len() == 0 {
        assert(ops.filter(covers(x, y)) =~= ops);
    } else {
        let rest = ops.drop_last();
        stack_covering(rest, x, y);
        filter_unfold(ops, covers(x, y));
        if contains(ops.last().footprint, x, y) {
            let kept = rest.filter(covers(x, y)).push(ops.last());
            assert(kept.drop_last() =~= rest.filter(covers(x, y)));
            assert(kept.last() == ops.last());
        }
    }
}

/// After a unit painting the pixel opaquely, nothing before it shows.
pub proof fn stack_restarts(s1: Seq<Op>, s2: Seq<Op>, x: int, y: int)
    requires s2.len() > 0, contains(s2[0].footprint, x, y), contains(s2[0].opaque, x, y),
    ensures stack(s1 + s2, x, y) == stack(s2, x, y),
    decreases s2.len(),
{
    if s2.len() == 1 {
        assert((s1 + s2).drop_last() =~= s1);
        assert((s1 + s2).last() == s2[0]);
        assert(s2.drop_last() =~= Seq::<Op>::empty());
    } else {
        let head = s2.drop_last();
        assert(head[0] == s2[0]);
        stack_restarts(s1, head, x, y);
        assert((s1 + s2).drop_last() =~= s1 + head);
        assert((s1 + s2).last() == s2.last());
    }
}

/// A pass may replay the new frame's units from `start` on, selected by
/// `sel`, when `sel` keeps every unit meeting its rectangle `r` and the unit
/// at `start` (if any before it are skipped) paints all of `r` opaquely.
/// Inside `r`, the replay has the new frame's stack.
pub proof fn pass_selection(new: Seq<Op>, start: int, sel: spec_fn(Op) -> bool, r: IRect, x: int, y: int)
    requires
        0 <= start <= new.len(),
        contains(r, x, y),
        forall|op: Op| #[trigger] meets(op.footprint, r) ==> sel(op),
        start == 0 || (start < new.len() && includes(new[start].footprint, r) && includes(new[start].opaque, r)),
    ensures stack(new.subrange(start, new.len() as int).filter(sel), x, y) == stack(new, x, y),
{
    let tail = new.subrange(start, new.len() as int);
    assert forall|op: Op| #[trigger] covers(x, y)(op) implies sel(op) by {
        assert(contains(op.footprint, x, y) && contains(r, x, y));
        assert(meets(op.footprint, r));
    }
    filter_implied(tail, sel, covers(x, y));
    stack_covering(tail.filter(sel), x, y);
    stack_covering(tail, x, y);
    if start > 0 {
        let head = new.subrange(0, start);
        assert(new =~= head + tail);
        assert(tail[0] == new[start]);
        assert(contains(new[start].footprint, x, y));
        assert(contains(new[start].opaque, x, y));
        stack_restarts(head, tail, x, y);
    } else {
        assert(tail =~= new);
    }
}

/// craft_ui selects whole elements: every unit of an element whose drawn
/// rectangle meets the pass. That keeps every unit meeting it when each
/// footprint lies in its element's drawn rectangle.
pub open spec fn element_selected(r: IRect) -> spec_fn(Op) -> bool {
    |op: Op| meets(op.drawn, r)
}

pub proof fn element_selection_keeps_damaged_operations(r: IRect, op: Op)
    requires includes(op.drawn, op.footprint), meets(op.footprint, r),
    ensures element_selected(r)(op),
{
    let (x, y) = choose|x: int, y: int| #[trigger] contains(op.footprint, x, y) && contains(r, x, y);
    assert(contains(op.drawn, x, y));
}

/// Pruning: when every unit of a subtree has its drawn rectangle inside the
/// subtree's extent, and the extent misses the pass, the subtree
/// contributes nothing to the selection, so skipping it is exact.
pub proof fn pruned_selection(ops: Seq<Op>, extent: IRect, r: IRect)
    requires
        forall|j: int| 0 <= j < ops.len() ==> includes(extent, #[trigger] ops[j].drawn),
        !meets(extent, r),
    ensures ops.filter(element_selected(r)) =~= Seq::<Op>::empty(),
    decreases ops.len(),
{
    if ops.len() > 0 {
        let rest = ops.drop_last();
        assert forall|j: int| 0 <= j < rest.len() implies includes(extent, #[trigger] rest[j].drawn) by {
            assert(rest[j] == ops[j]);
        }
        pruned_selection(rest, extent, r);
        filter_unfold(ops, element_selected(r));
        let last = ops[ops.len() - 1];
        if meets(last.drawn, r) {
            let (x, y) = choose|x: int, y: int| #[trigger] contains(last.drawn, x, y) && contains(r, x, y);
            assert(includes(extent, last.drawn));
            assert(contains(extent, x, y));
        }
    }
}

// Diffs: what stays out of the damage.

/// One step of the diff between two frames: an old unit, a new unit, or
/// both.
pub struct Entry {
    pub old: Option<Op>,
    pub new: Option<Op>,
}

/// The old frame a diff describes.
pub open spec fn olds(e: Seq<Entry>) -> Seq<Op>
    decreases e.len()
{
    if e.len() == 0 {
        Seq::empty()
    } else {
        match e.last().old {
            Some(op) => olds(e.drop_last()).push(op),
            None => olds(e.drop_last()),
        }
    }
}

/// The new frame a diff describes.
pub open spec fn news(e: Seq<Entry>) -> Seq<Op>
    decreases e.len()
{
    if e.len() == 0 {
        Seq::empty()
    } else {
        match e.last().new {
            Some(op) => news(e.drop_last()).push(op),
            None => news(e.drop_last()),
        }
    }
}

/// The same unit on both sides.
pub open spec fn matched(e: Entry) -> bool {
    e.old is Some && e.new == e.old
}

pub open spec fn paints_opaquely(op: Op, x: int, y: int) -> bool {
    contains(op.footprint, x, y) && contains(op.opaque, x, y)
}

pub open spec fn misses(side: Option<Op>, x: int, y: int) -> bool {
    match side {
        Some(op) => !contains(op.footprint, x, y),
        None => true,
    }
}

/// A matched entry at `k` or later paints the pixel opaquely.
pub open spec fn hidden_after(e: Seq<Entry>, k: int, x: int, y: int) -> bool {
    exists|j: int| k <= j < e.len() && matched(#[trigger] e[j]) && paints_opaquely(e[j].old->Some_0, x, y)
}

/// Entry `i` leaves pixel `(x, y)` alone: matched, missing it on both
/// sides, hidden by a later matched opaque unit, or a pair painting it
/// opaquely in one color.
pub open spec fn fine(e: Seq<Entry>, i: int, x: int, y: int) -> bool {
    matched(e[i])
        || (misses(e[i].old, x, y) && misses(e[i].new, x, y))
        || hidden_after(e, i + 1, x, y)
        || (e[i].old is Some && e[i].new is Some && paints_opaquely(e[i].old->Some_0, x, y)
            && paints_opaquely(e[i].new->Some_0, x, y) && e[i].old->Some_0.color == e[i].new->Some_0.color)
}

proof fn olds_step(e: Seq<Entry>, k: int, x: int, y: int)
    requires 0 < k <= e.len(),
    ensures
        stack(olds(e.subrange(0, k)), x, y) == (match e[k - 1].old {
            Some(op) => step(stack(olds(e.subrange(0, k - 1)), x, y), op, x, y),
            None => stack(olds(e.subrange(0, k - 1)), x, y),
        }),
        stack(news(e.subrange(0, k)), x, y) == (match e[k - 1].new {
            Some(op) => step(stack(news(e.subrange(0, k - 1)), x, y), op, x, y),
            None => stack(news(e.subrange(0, k - 1)), x, y),
        }),
{
    let cur = e.subrange(0, k);
    assert(cur.drop_last() =~= e.subrange(0, k - 1));
    assert(cur.last() == e[k - 1]);
    if let Some(op) = e[k - 1].old {
        let s = olds(e.subrange(0, k - 1));
        assert(s.push(op).drop_last() =~= s);
    }
    if let Some(op) = e[k - 1].new {
        let s = news(e.subrange(0, k - 1));
        assert(s.push(op).drop_last() =~= s);
    }
}

proof fn diff_prefix(e: Seq<Entry>, k: int, x: int, y: int)
    requires
        0 <= k <= e.len(),
        forall|i: int| 0 <= i < e.len() ==> fine(e, i, x, y),
    ensures
        stack(olds(e.subrange(0, k)), x, y) == stack(news(e.subrange(0, k)), x, y) || hidden_after(e, k, x, y),
    decreases k,
{
    if k == 0 {
        assert(e.subrange(0, 0) =~= Seq::<Entry>::empty());
    } else {
        diff_prefix(e, k - 1, x, y);
        olds_step(e, k, x, y);
        let entry = e[k - 1];
        assert(fine(e, k - 1, x, y));
        let (a, b) = (stack(olds(e.subrange(0, k - 1)), x, y), stack(news(e.subrange(0, k - 1)), x, y));
        if matched(entry) {
            if a != b {
                // Pending: a matched opaque unit at k - 1 or later.
                let j = choose|j: int| k - 1 <= j < e.len() && matched(#[trigger] e[j]) && paints_opaquely(e[j].old->Some_0, x, y);
                if j >= k {
                    assert(hidden_after(e, k, x, y));
                }
            }
        } else if misses(entry.old, x, y) && misses(entry.new, x, y) {
            if a != b {
                let j = choose|j: int| k - 1 <= j < e.len() && matched(#[trigger] e[j]) && paints_opaquely(e[j].old->Some_0, x, y);
                assert(j != k - 1);
                assert(hidden_after(e, k, x, y));
            }
        } else if hidden_after(e, k, x, y) {
        } else {
            assert(entry.old is Some && entry.new is Some);
        }
    }
}

/// The old and new sides of concatenated diffs are the concatenations.
pub proof fn sides_concat(e1: Seq<Entry>, e2: Seq<Entry>)
    ensures olds(e1 + e2) == olds(e1) + olds(e2), news(e1 + e2) == news(e1) + news(e2),
    decreases e2.len(),
{
    if e2.len() == 0 {
        assert(e1 + e2 =~= e1);
        assert(olds(e1) + olds(e2) =~= olds(e1));
        assert(news(e1) + news(e2) =~= news(e1));
    } else {
        let rest = e2.drop_last();
        sides_concat(e1, rest);
        assert((e1 + e2).drop_last() =~= e1 + rest);
        assert((e1 + e2).last() == e2.last());
        if let Some(op) = e2.last().old {
            assert(olds(e1) + olds(rest).push(op) =~= (olds(e1) + olds(rest)).push(op));
        }
        if let Some(op) = e2.last().new {
            assert(news(e1) + news(rest).push(op) =~= (news(e1) + news(rest)).push(op));
        }
    }
}

/// A frame of elements in paint order, each contributing its block.
pub open spec fn flatten<T>(blocks: Seq<Seq<T>>) -> Seq<T>
    decreases blocks.len()
{
    if blocks.len() == 0 { Seq::empty() } else { flatten(blocks.drop_last()) + blocks.last() }
}

/// Per-element diffs compose: the frame's diff, written element by element,
/// describes the frames assembled from the elements' old and new segments.
/// (An element that is new, gone or moved in paint order has a block of
/// unpaired entries.) Whether a pixel is left alone is then a question about
/// each entry of the frame's diff, where a unit may be hidden by any later
/// element's matched opaque unit (`diff_agrees`).
pub proof fn diffs_compose(blocks: Seq<Seq<Entry>>)
    ensures
        olds(flatten(blocks)) == flatten(blocks.map_values(|b: Seq<Entry>| olds(b))),
        news(flatten(blocks)) == flatten(blocks.map_values(|b: Seq<Entry>| news(b))),
    decreases blocks.len(),
{
    if blocks.len() > 0 {
        let rest = blocks.drop_last();
        diffs_compose(rest);
        sides_concat(flatten(rest), blocks.last());
        assert(blocks.map_values(|b: Seq<Entry>| olds(b)).drop_last() =~= rest.map_values(|b: Seq<Entry>| olds(b)));
        assert(blocks.map_values(|b: Seq<Entry>| news(b)).drop_last() =~= rest.map_values(|b: Seq<Entry>| news(b)));
    } else {
        assert(flatten(blocks) =~= Seq::<Entry>::empty());
        assert(flatten(blocks.map_values(|b: Seq<Entry>| olds(b))) =~= Seq::<Op>::empty());
        assert(flatten(blocks.map_values(|b: Seq<Entry>| news(b))) =~= Seq::<Op>::empty());
    }
}

/// Entries with the same unit on both sides.
pub open spec fn same_entries(s: Seq<Op>) -> Seq<Entry> {
    s.map_values(|op: Op| Entry { old: Some(op), new: Some(op) })
}

/// Entries pairing `a` and `b` in order (as many on each side).
pub open spec fn paired_entries(a: Seq<Op>, b: Seq<Op>) -> Seq<Entry> {
    Seq::new(a.len(), |k: int| Entry { old: Some(a[k]), new: Some(b[k]) })
}

pub open spec fn old_only(s: Seq<Op>) -> Seq<Entry> {
    s.map_values(|op: Op| Entry { old: Some(op), new: None })
}

pub open spec fn new_only(s: Seq<Op>) -> Seq<Entry> {
    s.map_values(|op: Op| Entry { old: None, new: Some(op) })
}

proof fn sides_of_pairs(a: Seq<Op>, b: Seq<Op>)
    requires a.len() == b.len(),
    ensures olds(paired_entries(a, b)) == a, news(paired_entries(a, b)) == b,
    decreases a.len(),
{
    if a.len() == 0 {
        assert(paired_entries(a, b) =~= Seq::<Entry>::empty());
        assert(a =~= Seq::<Op>::empty());
        assert(b =~= Seq::<Op>::empty());
    } else {
        let (ra, rb) = (a.drop_last(), b.drop_last());
        sides_of_pairs(ra, rb);
        assert(paired_entries(a, b).drop_last() =~= paired_entries(ra, rb));
        assert(paired_entries(a, b).last() == Entry { old: Some(a.last()), new: Some(b.last()) });
        assert(ra.push(a.last()) =~= a);
        assert(rb.push(b.last()) =~= b);
    }
}

proof fn sides_of_singles(s: Seq<Op>)
    ensures
        olds(old_only(s)) == s,
        news(old_only(s)) == Seq::<Op>::empty(),
        olds(new_only(s)) == Seq::<Op>::empty(),
        news(new_only(s)) == s,
        olds(same_entries(s)) == s,
        news(same_entries(s)) == s,
    decreases s.len(),
{
    if s.len() == 0 {
        assert(s =~= Seq::<Op>::empty());
        assert(old_only(s) =~= Seq::<Entry>::empty());
        assert(new_only(s) =~= Seq::<Entry>::empty());
        assert(same_entries(s) =~= Seq::<Entry>::empty());
    } else {
        let rest = s.drop_last();
        sides_of_singles(rest);
        assert(old_only(s).drop_last() =~= old_only(rest));
        assert(new_only(s).drop_last() =~= new_only(rest));
        assert(same_entries(s).drop_last() =~= same_entries(rest));
        assert(rest.push(s.last()) =~= s);
    }
}

/// Give the middle a name so the index triggers on the assembled diff
/// remain valid SMT patterns (a conditional cannot appear in a trigger).
pub open spec fn middle_entries(a: Seq<Op>, b: Seq<Op>) -> Seq<Entry> {
    if a.len() == b.len() { paired_entries(a, b) } else { old_only(a) + new_only(b) }
}

/// craft_ui's diff of one element: segments `p + a + q` and `p + b + q` (a
/// common prefix `p` and suffix `q`), the middles paired in order when as
/// long, unpaired otherwise. It describes exactly the two segments, and
/// every prefix and suffix entry is matched, so only the middle entries
/// need damage, a cover, or the pair rule.
pub proof fn prefix_suffix_diff(p: Seq<Op>, a: Seq<Op>, b: Seq<Op>, q: Seq<Op>)
    ensures ({
        let middle = middle_entries(a, b);
        let e = same_entries(p) + middle + same_entries(q);
        &&& olds(e) == p + a + q
        &&& news(e) == p + b + q
        &&& forall|i: int| 0 <= i < p.len() ==> matched(#[trigger] e[i])
        &&& forall|i: int| e.len() - q.len() <= i < e.len() ==> matched(#[trigger] e[i])
    }),
{
    let middle = middle_entries(a, b);
    sides_of_singles(p);
    sides_of_singles(q);
    sides_of_singles(a);
    sides_of_singles(b);
    if a.len() == b.len() {
        sides_of_pairs(a, b);
    } else {
        sides_concat(old_only(a), new_only(b));
        assert(a + Seq::<Op>::empty() =~= a);
        assert(Seq::<Op>::empty() + b =~= b);
    }
    sides_concat(same_entries(p), middle);
    sides_concat(same_entries(p) + middle, same_entries(q));
    let e = same_entries(p) + middle + same_entries(q);
    assert forall|i: int| 0 <= i < p.len() implies matched(#[trigger] e[i]) by {
        assert(e[i] == same_entries(p)[i]);
    }
    assert forall|i: int| e.len() - q.len() <= i < e.len() implies matched(#[trigger] e[i]) by {
        assert(e[i] == same_entries(q)[i - (e.len() - q.len())]);
    }
}

// The executable plan (`../src/plan.rs`) and the diff's entries.

/// A model unit with the footprint, opaque interior and color of a plan's
/// side.
pub open spec fn side_of(op: Op, side: plan::Side) -> bool {
    op.footprint == side.footprint && op.opaque == side.opaque && op.color == side.color as int
}

/// A paired middle entry, diffed by `plan::pair_damage` into `out` from
/// `from` (`same` only when its sides are the same unit), leaves a pixel
/// outside the final damage `d` alone, given that every pixel the diff
/// pushed is either still covered by `d` or hidden by a later matched
/// opaque unit (what `plan::occlude` and `add_damage` provide).
pub proof fn paired_entry_fine(
    e: Seq<Entry>, i: int, oa: Op, ob: Op, a: plan::Side, b: plan::Side, same: bool,
    out: Seq<IRect>, from: int, d: Seq<IRect>, x: int, y: int,
)
    requires
        0 <= i < e.len(),
        e[i].old == Some(oa), e[i].new == Some(ob), side_of(oa, a), side_of(ob, b),
        same ==> oa == ob,
        plan::left_alone(a, b, same, out, from),
        plan::pushed(out, from, x, y) ==> hidden_after(e, i + 1, x, y) || covered(d, x, y),
        !covered(d, x, y),
    ensures fine(e, i, x, y),
{
    if contains(a.footprint, x, y) || contains(b.footprint, x, y) {
        if !plan::pushed(out, from, x, y) {
            assert(same || plan::paired_opaquely(a, b, x, y));
        }
    }
}

/// The same for an unpaired entry, whose sides `plan::cover_all` damaged.
pub proof fn unpaired_entry_fine(e: Seq<Entry>, i: int, side: Option<Op>, other: Option<Op>, s: plan::Side, out: Seq<IRect>, from: int, d: Seq<IRect>, x: int, y: int)
    requires
        0 <= i < e.len(),
        (e[i].old == side && e[i].new == other) || (e[i].new == side && e[i].old == other),
        other is None,
        side is Some && side_of(side->Some_0, s),
        contains(s.footprint, x, y) ==> plan::pushed(out, from, x, y),
        plan::pushed(out, from, x, y) ==> hidden_after(e, i + 1, x, y) || covered(d, x, y),
        !covered(d, x, y),
    ensures fine(e, i, x, y),
{
}

/// A cover `plan::occlude` trims by is the opaque unit of a matched entry
/// after entry `i`: a pixel it hides is hidden in the model.
pub proof fn cover_hides(e: Seq<Entry>, i: int, j: int, cover: plan::Cover, x: int, y: int)
    requires
        i < j < e.len(), matched(e[j]),
        e[j].old->Some_0.footprint == cover.footprint, e[j].old->Some_0.opaque == cover.opaque,
        contains(cover.opaque, x, y), contains(cover.footprint, x, y),
    ensures hidden_after(e, i + 1, x, y),
{
    assert(matched(e[j]) && paints_opaquely(e[j].old->Some_0, x, y));
}

// Places (`../src/space.rs`) and extents.

/// Under one place, a content rectangle holding another holds it on the
/// canvas too.
pub proof fn device_includes(a: IRect, b: IRect, dx: int, dy: int, clip: IRect, da: IRect, db: IRect)
    requires
        includes(a, b),
        forall|x: int, y: int| #[trigger] contains(da, x, y) == space::on_canvas(a, dx, dy, clip, x, y),
        forall|x: int, y: int| #[trigger] contains(db, x, y) == space::on_canvas(b, dx, dy, clip, x, y),
    ensures includes(da, db),
{
    assert forall|x: int, y: int| #[trigger] contains(db, x, y) implies contains(da, x, y) by {
        assert(contains(b, x - dx, y - dy));
    }
}

/// Under a clipping element, whatever its children paint lies within the
/// element's device extent, when the extent holds its bounds: the
/// children's clip is the bounds on the canvas.
pub proof fn clipped_child_covered(
    bounds: IRect, extent: IRect, dx: int, dy: int, clip: IRect, child_clip: IRect, painted: IRect, device_extent: IRect,
)
    requires
        includes(extent, bounds),
        forall|x: int, y: int| #[trigger] contains(child_clip, x, y) == space::on_canvas(bounds, dx, dy, clip, x, y),
        includes(child_clip, painted),
        forall|x: int, y: int| #[trigger] contains(device_extent, x, y) == space::on_canvas(extent, dx, dy, clip, x, y),
    ensures includes(device_extent, painted),
{
    assert forall|x: int, y: int| #[trigger] contains(painted, x, y) implies contains(device_extent, x, y) by {
        assert(contains(child_clip, x, y));
        assert(contains(bounds, x - dx, y - dy));
    }
}

/// Scrolling by `(sx, sy)` moves every content pixel by `(-sx, -sy)` on
/// the canvas, under the same clip: content segments need no recompute.
pub proof fn scroll_moves_content(r: IRect, dx: int, dy: int, sx: int, sy: int, clip: IRect, x: int, y: int)
    ensures space::on_canvas(r, dx - sx, dy - sy, clip, x, y) == (contains(r, (x + sx) - dx, (y + sy) - dy) && contains(clip, x, y)),
{
}

// Compositing: layers entering, leaving, sleeping and waking.

/// Units `keep` drops that all miss a pixel leave its stack alone.
pub proof fn stack_filter_missing(ops: Seq<Op>, keep: spec_fn(Op) -> bool, x: int, y: int)
    requires forall|i: int| 0 <= i < ops.len() && !keep(#[trigger] ops[i]) ==> !contains(ops[i].footprint, x, y),
    ensures stack(ops.filter(keep), x, y) == stack(ops, x, y),
    decreases ops.len(),
{
    if ops.len() == 0 {
        assert(ops.filter(keep) =~= ops);
    } else {
        let rest = ops.drop_last();
        assert forall|i: int| 0 <= i < rest.len() && !keep(#[trigger] rest[i]) implies !contains(rest[i].footprint, x, y) by {
            assert(rest[i] == ops[i]);
        }
        stack_filter_missing(rest, keep, x, y);
        filter_unfold(ops, keep);
        let last = ops.last();
        assert(last == ops[ops.len() - 1]);
        if keep(last) {
            let kept = rest.filter(keep).push(last);
            assert(kept.drop_last() =~= rest.filter(keep));
            assert(kept.last() == last);
        } else {
            assert(!contains(last.footprint, x, y));
        }
    }
}

/// Honest units stay so, filtered.
pub proof fn honest_filter(apply: Apply, ops: Seq<Op>, keep: spec_fn(Op) -> bool)
    requires all_honest(apply, ops),
    ensures all_honest(apply, ops.filter(keep)),
    decreases ops.len(),
{
    if ops.len() > 0 {
        let rest = ops.drop_last();
        assert forall|i: int| 0 <= i < rest.len() implies honest(apply, #[trigger] rest[i]) by { assert(rest[i] == ops[i]); }
        honest_filter(apply, rest, keep);
        filter_unfold(ops, keep);
        assert(honest(apply, ops[ops.len() - 1]));
        if keep(ops.last()) {
            let f = rest.filter(keep).push(ops.last());
            assert forall|i: int| 0 <= i < f.len() implies honest(apply, #[trigger] f[i]) by {
                if i < f.len() - 1 { assert(f[i] == rest.filter(keep)[i]); }
            }
        }
    }
}

/// The canvas's units: a frame's units less those a layer paints.
pub open spec fn on_canvas(layered: spec_fn(Op) -> bool) -> spec_fn(Op) -> bool {
    |op: Op| !layered(op)
}

/// A layer entering or leaving (`update_layers`): before the frame the
/// canvas showed `old` less the units layered then (`out_old`), after it
/// `new` less those layered now (`out_new`). A unit that a layer takes or
/// gives back paints only within `foot`, where the layer shows. When the
/// damage holds `foot` and every other pixel where the frame changed, and
/// each pass replays the canvas's new stack, the canvas equals a full
/// repaint of what it now paints. So promotion and demotion repaint only
/// where the layer shows (COMPOSITOR.md §1).
pub proof fn layer_change_repaint(
    apply: Apply,
    prev: spec_fn(int, int) -> int,
    old: Seq<Op>,
    new: Seq<Op>,
    out_old: spec_fn(Op) -> bool,
    out_new: spec_fn(Op) -> bool,
    foot: IRect,
    passes: Seq<Pass>,
    bg: int,
)
    requires
        all_honest(apply, old),
        all_honest(apply, new),
        forall|i: int| 0 <= i < passes.len() ==> all_honest(apply, #[trigger] passes[i].ops),
        forall|x: int, y: int| #[trigger] prev(x, y) == render(apply, old.filter(on_canvas(out_old)), bg, x, y),
        forall|i: int, x: int, y: int| 0 <= i < old.len() && out_old(old[i]) && #[trigger] contains(old[i].footprint, x, y) ==> contains(foot, x, y),
        forall|i: int, x: int, y: int| 0 <= i < new.len() && out_new(new[i]) && #[trigger] contains(new[i].footprint, x, y) ==> contains(foot, x, y),
        forall|x: int, y: int| !damaged(passes, x, y) ==> !#[trigger] contains(foot, x, y) && stack(old, x, y) == stack(new, x, y),
        forall|i: int, x: int, y: int|
            0 <= i < passes.len() && #[trigger] contains(passes[i].rect, x, y) ==> stack(passes[i].ops, x, y) == stack(new.filter(on_canvas(out_new)), x, y),
    ensures forall|x: int, y: int| #[trigger] repainted(apply, prev, passes, bg, x, y) == render(apply, new.filter(on_canvas(out_new)), bg, x, y),
{
    let o = old.filter(on_canvas(out_old));
    let n = new.filter(on_canvas(out_new));
    honest_filter(apply, old, on_canvas(out_old));
    honest_filter(apply, new, on_canvas(out_new));
    assert forall|x: int, y: int| !damaged(passes, x, y) implies #[trigger] stack(o, x, y) == stack(n, x, y) by {
        assert(!contains(foot, x, y));
        assert forall|i: int| 0 <= i < old.len() && !on_canvas(out_old)(#[trigger] old[i]) implies !contains(old[i].footprint, x, y) by {}
        assert forall|i: int| 0 <= i < new.len() && !on_canvas(out_new)(#[trigger] new[i]) implies !contains(new[i].footprint, x, y) by {}
        stack_filter_missing(old, on_canvas(out_old), x, y);
        stack_filter_missing(new, on_canvas(out_new), x, y);
    }
    incremental_repaint_is_full_repaint(apply, prev, o, n, passes, bg);
}

/// Stacks unchanged at a pixel from frame `a` on stay so through frame
/// `b` while no frame between damages it.
proof fn unchanged_through(frames: Seq<Seq<Op>>, gathered: Seq<Seq<IRect>>, a: int, b: int, x: int, y: int)
    requires
        0 <= a <= b < frames.len(),
        gathered.len() + 1 == frames.len(),
        forall|t: int| 0 <= t < gathered.len() ==> (stack(#[trigger] frames[t], x, y) != stack(frames[t + 1], x, y) ==> exists|r: int| 0 <= r < gathered[t].len() && #[trigger] contains(gathered[t][r], x, y)),
        forall|t: int, r: int| a <= t < b && 0 <= r < gathered[t].len() ==> !#[trigger] contains(gathered[t][r], x, y),
    ensures stack(frames[a], x, y) == stack(frames[b], x, y),
    decreases b - a,
{
    if a < b {
        unchanged_through(frames, gathered, a, b - 1, x, y);
        if stack(frames[b - 1], x, y) != stack(frames[b], x, y) {
            let r = choose|r: int| 0 <= r < gathered[b - 1].len() && #[trigger] contains(gathered[b - 1][r], x, y);
            assert(!contains(gathered[b - 1][r], x, y));
        }
    }
}

/// Damage gathered at some frame `t` holds the pixel.
pub open spec fn gathered_at(gathered: Seq<Seq<IRect>>, x: int, y: int) -> bool {
    exists|t: int, r: int| 0 <= t < gathered.len() && 0 <= r < gathered[t].len() && #[trigger] contains(gathered[t][r], x, y)
}

/// A scroll layer sleeps with its tiles (`Compositor::dormant`) and wakes
/// with them (`layer_change::Source::Woken { tiles: true }`). Its tiles
/// show `frames[0]`, what it painted as it fell asleep. While it sleeps,
/// its content goes through `frames`, and each change's damage is gathered
/// in its space (`add_dormant_damage`): wherever frame `t` and `t + 1`
/// differ, `gathered[t]` holds the pixel. Waking, it replays passes
/// holding all that was gathered, each with the last frame's stack. Then
/// every tile pixel is what a fresh raster of the last frame paints.
pub proof fn sleep_then_wake_is_full_repaint(
    apply: Apply,
    tiles: spec_fn(int, int) -> int,
    frames: Seq<Seq<Op>>,
    gathered: Seq<Seq<IRect>>,
    passes: Seq<Pass>,
    clear: int,
)
    requires
        frames.len() > 0,
        gathered.len() + 1 == frames.len(),
        forall|t: int| 0 <= t < frames.len() ==> all_honest(apply, #[trigger] frames[t]),
        forall|i: int| 0 <= i < passes.len() ==> all_honest(apply, #[trigger] passes[i].ops),
        forall|x: int, y: int| #[trigger] tiles(x, y) == render(apply, frames[0], clear, x, y),
        forall|t: int, x: int, y: int| 0 <= t < gathered.len() && #[trigger] stack(frames[t], x, y) != stack(frames[t + 1], x, y)
            ==> exists|r: int| 0 <= r < gathered[t].len() && #[trigger] contains(gathered[t][r], x, y),
        forall|x: int, y: int| #[trigger] gathered_at(gathered, x, y) ==> damaged(passes, x, y),
        forall|i: int, x: int, y: int|
            0 <= i < passes.len() && #[trigger] contains(passes[i].rect, x, y) ==> stack(passes[i].ops, x, y) == stack(frames.last(), x, y),
    ensures forall|x: int, y: int| #[trigger] repainted(apply, tiles, passes, clear, x, y) == render(apply, frames.last(), clear, x, y),
{
    let last = frames.len() - 1;
    assert forall|x: int, y: int| !damaged(passes, x, y) implies #[trigger] stack(frames[0], x, y) == stack(frames[last], x, y) by {
        assert forall|t: int, r: int| 0 <= t < last && 0 <= r < gathered[t].len() implies !#[trigger] contains(gathered[t][r], x, y) by {
            if contains(gathered[t][r], x, y) { assert(gathered_at(gathered, x, y)); }
        }
        assert forall|t: int| 0 <= t < gathered.len() && stack(#[trigger] frames[t], x, y) != stack(frames[t + 1], x, y)
            implies exists|r: int| 0 <= r < gathered[t].len() && #[trigger] contains(gathered[t][r], x, y) by {}
        unchanged_through(frames, gathered, 0, last, x, y);
    }
    assert(frames.last() == frames[last]);
    incremental_repaint_is_full_repaint(apply, tiles, frames[0], frames[last], passes, clear);
}

/// The stack after `ops` over an opaque clear color, against the stack
/// after `ops` alone: the same units over it, and the clear color where
/// none paints opaquely.
proof fn stack_over_clear(c: int, ops: Seq<Op>, x: int, y: int)
    ensures
        stack_from(Stack { base: Some(c), over: Seq::empty() }, ops, x, y).over == stack(ops, x, y).over,
        stack_from(Stack { base: Some(c), over: Seq::empty() }, ops, x, y).base == (match stack(ops, x, y).base { Some(b) => Some(b), None => Some(c) }),
    decreases ops.len(),
{
    if ops.len() > 0 {
        stack_over_clear(c, ops.drop_last(), x, y);
    }
}

/// An opaque scroll layer as composited: where it shows (its scrollport
/// clipped to the canvas and layer bounds), its units in paint order, the
/// color its tiles clear to (`LayerFrame::clear`), where its space's origin
/// lies on the canvas (`LayerFrame::offset`, whole device pixels), and its
/// tiles' pixels, in its own space.
pub struct Shown {
    pub port: IRect,
    pub ops: Seq<Op>,
    pub clear: int,
    pub dx: int,
    pub dy: int,
    pub tiles: spec_fn(int, int) -> int,
}

/// What compositing gives: the canvas, with each layer in order copied
/// over it within its port, at its offset (`Composite::Blend` at full
/// alpha over opaque tiles copies).
pub open spec fn composite(apply: Apply, canvas: spec_fn(int, int) -> int, layers: Seq<Shown>, x: int, y: int) -> int
    decreases layers.len()
{
    if layers.len() == 0 {
        canvas(x, y)
    } else if contains(layers.last().port, x, y) {
        (layers.last().tiles)(x - layers.last().dx, y - layers.last().dy)
    } else {
        composite(apply, canvas, layers.drop_last(), x, y)
    }
}

/// The last layer showing at a pixel, or -1.
pub open spec fn top(layers: Seq<Shown>, x: int, y: int) -> int
    decreases layers.len()
{
    if layers.len() == 0 { -1 } else if contains(layers.last().port, x, y) { layers.len() - 1 } else { top(layers.drop_last(), x, y) }
}

proof fn composite_at_top(apply: Apply, canvas: spec_fn(int, int) -> int, layers: Seq<Shown>, x: int, y: int)
    ensures
        -1 <= top(layers, x, y) < layers.len(),
        top(layers, x, y) >= 0 ==> contains(layers[top(layers, x, y)].port, x, y),
        top(layers, x, y) == -1 ==> composite(apply, canvas, layers, x, y) == canvas(x, y),
        top(layers, x, y) >= 0 ==> composite(apply, canvas, layers, x, y)
            == (layers[top(layers, x, y)].tiles)(x - layers[top(layers, x, y)].dx, y - layers[top(layers, x, y)].dy),
    decreases layers.len(),
{
    if layers.len() > 0 && !contains(layers.last().port, x, y) {
        let rest = layers.drop_last();
        composite_at_top(apply, canvas, rest, x, y);
        if top(rest, x, y) >= 0 { assert(rest[top(rest, x, y)] == layers[top(rest, x, y)]); }
    }
}

/// A layer's stack at canvas pixel `(x, y)`: its units' over its clear
/// color, at the pixel in its own space.
pub open spec fn layer_stack(l: Shown, x: int, y: int) -> Stack {
    stack_from(Stack { base: Some(l.clear), over: Seq::empty() }, l.ops, x - l.dx, y - l.dy)
}

/// Only pixels sampled inside the layer's visible port must show its
/// units. Evicted tiles have no contents to reason about.
pub open spec fn tiles_true(apply: Apply, layers: Seq<Shown>) -> bool {
    forall|i: int, x: int, y: int| 0 <= i < layers.len() && #[trigger] contains(layers[i].port, x, y) ==> {
        let l = layers[i];
        let (u, v) = (x - l.dx, y - l.dy);
        (l.tiles)(u, v) == render(apply, l.ops, l.clear, u, v)
    }
}

/// What `check_composite` checks at a pixel: under no layer the flat frame
/// has the canvas's stack; under layer `i`, the last to show there, the
/// flat frame shows what the layer shows one offset back, unit by unit
/// (`composites`: the flat unit is the layer's moved by its offset).
pub open spec fn composite_ok(apply: Apply, flat: Seq<Op>, root: Seq<Op>, layers: Seq<Shown>, x: int, y: int) -> bool {
    &&& top(layers, x, y) == -1 ==> stack(flat, x, y) == stack(root, x, y)
    &&& top(layers, x, y) >= 0 ==> corresponds(apply, layer_stack(layers[top(layers, x, y)], x, y), stack(flat, x, y),
            layers[top(layers, x, y)].dx, layers[top(layers, x, y)].dy, x, y)
}

/// Composited scroll layers show the flat frame at a pixel where
/// `composite_ok` holds (COMPOSITOR.md §2): the canvas shows its own units
/// `root` and each layer's tiles its units.
pub proof fn composite_is_flat_at(apply: Apply, flat: Seq<Op>, root: Seq<Op>, canvas: spec_fn(int, int) -> int, layers: Seq<Shown>, bg: int, x: int, y: int)
    requires
        all_honest(apply, flat),
        all_honest(apply, root),
        forall|i: int| 0 <= i < layers.len() ==> all_honest(apply, #[trigger] layers[i].ops),
        canvas(x, y) == render(apply, root, bg, x, y),
        tiles_true(apply, layers),
        composite_ok(apply, flat, root, layers, x, y),
    ensures composite(apply, canvas, layers, x, y) == render(apply, flat, bg, x, y),
{
    composite_at_top(apply, canvas, layers, x, y);
    render_is_shown(apply, flat, bg, x, y);
    let t = top(layers, x, y);
    if t == -1 {
        render_is_shown(apply, root, bg, x, y);
    } else {
        let l = layers[t];
        let (u, v) = (x - l.dx, y - l.dy);
        assert(all_honest(apply, l.ops));
        assert(contains(layers[t].port, x, y));
        assert((l.tiles)(u, v) == render(apply, l.ops, l.clear, u, v));
        render_is_shown(apply, l.ops, l.clear, u, v);
        stack_over_clear(l.clear, l.ops, u, v);
        let a = layer_stack(l, x, y);
        let b = stack(flat, x, y);
        assert(corresponds(apply, a, b, l.dx, l.dy, x, y));
        assert(shown(apply, stack(l.ops, u, v), l.clear, u, v) == paint_over(apply, a.over, a.base.unwrap(), u, v));
        paint_over_corresponds(apply, a.over, b.over, a.base.unwrap(), l.dx, l.dy, x, y);
    }
}

/// Apply a pixel operation once for every submitted rectangle containing
/// the pixel. The operation may depend on the destination color (e.g.
/// source-over blending). No idempotence assumption.
pub open spec fn submit(rects: Seq<IRect>, x: int, y: int, before: int, op: spec_fn(int) -> int) -> int
    decreases rects.len(),
{
    if rects.len() == 0 {
        before
    } else {
        let prior = submit(rects.drop_last(), x, y, before, op);
        if contains(rects.last(), x, y) { op(prior) } else { prior }
    }
}

proof fn submit_once(rects: Seq<IRect>, x: int, y: int, before: int, op: spec_fn(int) -> int)
    requires partition::visits(rects, x, y) <= 1,
    ensures submit(rects, x, y, before, op) ==
        if partition::visits(rects, x, y) == 1 { op(before) } else { before },
    decreases rects.len(),
{
    if rects.len() > 0 {
        submit_once(rects.drop_last(), x, y, before, op);
    }
}

/// From the postcondition of the executable `disjoint`: submitting each
/// rectangle in turn has the effect of applying `op` once to the requested
/// union. Neither missed pixels nor a double blend on overlapping requests.
pub proof fn partitioned_composite(
    requests: Seq<IRect>, rects: Seq<IRect>, x: int, y: int, before: int, op: spec_fn(int) -> int,
)
    requires partition::partitions(requests, rects),
    ensures submit(rects, x, y, before, op) ==
        if covered(requests, x, y) { op(before) } else { before },
{
    submit_once(rects, x, y, before, op);
}

/// The screen composited anew only within `rects` (`Frame::composite`),
/// keeping its pixels elsewhere. From a screen showing the last flat frame
/// `old`, where the flat frame is unchanged outside `rects` and
/// `composite_ok` holds inside them, the screen shows the new flat frame
/// at every pixel.
pub proof fn incremental_composite(
    apply: Apply,
    old: Seq<Op>,
    flat: Seq<Op>,
    root: Seq<Op>,
    canvas: spec_fn(int, int) -> int,
    layers: Seq<Shown>,
    rects: Seq<IRect>,
    prev: spec_fn(int, int) -> int,
    screen: spec_fn(int, int) -> int,
    bg: int,
)
    requires
        all_honest(apply, old),
        all_honest(apply, flat),
        all_honest(apply, root),
        forall|i: int| 0 <= i < layers.len() ==> all_honest(apply, #[trigger] layers[i].ops),
        forall|x: int, y: int| #[trigger] prev(x, y) == render(apply, old, bg, x, y),
        forall|x: int, y: int| #[trigger] canvas(x, y) == render(apply, root, bg, x, y),
        tiles_true(apply, layers),
        forall|x: int, y: int| #[trigger] screen(x, y) == if covered(rects, x, y) { composite(apply, canvas, layers, x, y) } else { prev(x, y) },
        forall|x: int, y: int| #[trigger] covered(rects, x, y) ==> composite_ok(apply, flat, root, layers, x, y),
        forall|x: int, y: int| !#[trigger] covered(rects, x, y) ==> stack(old, x, y) == stack(flat, x, y),
    ensures forall|x: int, y: int| #[trigger] screen(x, y) == render(apply, flat, bg, x, y),
{
    assert forall|x: int, y: int| #[trigger] screen(x, y) == render(apply, flat, bg, x, y) by {
        if covered(rects, x, y) {
            composite_is_flat_at(apply, flat, root, canvas, layers, bg, x, y);
        } else {
            render_is_shown(apply, old, bg, x, y);
            render_is_shown(apply, flat, bg, x, y);
        }
    }
}

/// Every entry leaves the pixel alone: it has the same stack in both
/// frames.
pub proof fn diff_agrees(e: Seq<Entry>, x: int, y: int)
    requires forall|i: int| 0 <= i < e.len() ==> fine(e, i, x, y),
    ensures stack(olds(e), x, y) == stack(news(e), x, y),
{
    diff_prefix(e, e.len() as int, x, y);
    assert(e.subrange(0, e.len() as int) =~= e);
}

} // verus!
