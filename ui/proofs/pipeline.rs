//! End to end: from input, through the reactive graph, style, layout, hit
//! testing, routing and handlers, painting and compositing, to the screen.
//!
//! The *ideal run* caches nothing. Before each transaction (below) every
//! reactive value is evaluated from scratch over the inputs
//! (`reactive::scratch`); the transaction hit-tests the UI laid out from
//! those values with a full search (`hit::hit_at`, unpruned); the app's
//! `step` routes it (to the hit's path, the pressed path, the focused
//! path, ... by the interaction state) and gives the handlers' writes and
//! the next interaction state; a frame is a full paint of the units built
//! from the values (`render` of `Ui::frame`).
//!
//! A *transaction* is what `events.rs` runs between two settles: one
//! handler call (each is its own root transaction, `rx/element.rs`), or a
//! step of an event's ladder (dismiss, re-hit, press, focus, release,
//! click, default action), or a clock, timer or task step. An input event
//! is a sequence of them; frames come after any number of them
//! (`Run::at`), and with none (animation).
//!
//! The *engine run* is what craft does, described by each stage's contract
//! (`run_ok`); `engine_is_ideal` proves it equals the ideal run. Where each
//! contract is proven or checked is in COMPOSITOR.md §13: the reactive one
//! follows from craft_planes' consistency model, included here; hit
//! testing is verified in place (`hit.rs`) up to the `Hit` trait's
//! implementation (`graph/hit.rs`, `HitSearch`); repaint and composite are this
//! root's theorems up to the premises the frame checker checks. Style and
//! layout are a premise: the engine's hit forest and units are the UI's for
//! its values. No proof covers the running layout engine (craft_flat) or
//! craft_scene's style resolution; the frame checker compares them with
//! fresh ones (`check_layout`, `check_resolved`).
//!
//! The reactive engine is lazy: after a settle, slots nobody read may stay
//! CHECK or DIRTY. The contract is therefore only that every slot the UI
//! reads is clean (`Ui::reads`: the tracked reads of its rules, layout,
//! paint, hit test and handlers; `tracked`: what it computes depends on
//! those alone; `untrack` and in-place rules are outside the model).
//!
//! A frame (`Frame`, `frame_ok`, `frame_shows`) repaints the canvas with
//! passes (`layer_change_repaint`: layers entering or leaving need it
//! repainted only where they show), repaints each layer's tiles with its
//! own passes (`held_pixel`, from `retile`'s coverage and freshness guarantees),
//! and submits composite rectangles in order. From the postcondition of
//! `damage::partition::disjoint`, `partitioned_composite` derives a single
//! composite over the requested union (`incremental_composite`). The
//! screen and the canvas chain from frame to frame (`run_ok`).
//!
//! Outside the model, and so outside the theorem:
//!
//! - Effect layers (group opacity, transforms, solid and split layers):
//!   the composite theorem is for opaque scroll layers at whole-pixel
//!   offsets. Effect layers are covered by `check_composite` and the pixel
//!   comparison in `wasm-demo/headless/pixels.html`, not by a proof.
//! - Previously held pixels outside incoming damage (`LayerRun::before`)
//!   are assumed correct. A woken layer can bring those pixels from sleep
//!   (`sleep_then_wake_is_full_repaint` is not chained here). No correctness
//!   premise applies to new tiles or pixels in the incoming damage.
//! - craft_planes' other models (`dynamic`, `pull`, `settle`) are not
//!   connected to `consistency`; the model's values are integers compared
//!   by `!=`, where the code compares with the value type's `PartialEq`.
//! - `HitSearch`, the real tree's hit search, implements the trusted `Hit`
//!   trait; no `HitForest` is proven for it. Event routing (`step`) is a
//!   parameter: `routing.rs` proves hover, click and Tab order on their own.

use crate::*;
use crate::hit::*;
use crate::reactive::*;

verus! {

/// One transaction: a pointer position (when it has one), what it is, and
/// which step of its event it is.
pub struct Event {
    pub x: int,
    pub y: int,
    pub kind: int,
    pub phase: int,
}

/// An app, as from-scratch functions of its reactive values; `S` is its
/// interaction state outside the graph (focus, pressed path, hover, drag,
/// open dismissable layers).
#[verifier::reject_recursive_types(S)]
pub struct Ui<F: HitForest, S> {
    /// The hit forest at the transaction's pixel of the UI styled and laid
    /// out from these values.
    pub forest: spec_fn(Seq<int>, Event) -> F,
    /// Where a hit test starts.
    pub body: F::Id,
    /// The frame's units in paint order (style, layout, paint).
    pub frame: spec_fn(Seq<int>) -> Seq<Op>,
    /// Routing and handlers: given the interaction state, the transaction,
    /// what its pixel hits and the values they read, the writes the
    /// handlers make, in order (to input slots; others are no write), and
    /// the next interaction state.
    pub step: spec_fn(S, Event, Option<F::Id>, Seq<int>) -> (Seq<(int, int)>, S),
    pub start: S,
    /// The slots read, given the values: which ones depends on what was
    /// read before (dynamic dependencies).
    pub reads: spec_fn(Seq<int>, int) -> bool,
}

/// `b` has `a`'s values wherever the UI reads `a`.
pub open spec fn agree<F: HitForest, S>(ui: Ui<F, S>, a: Seq<int>, b: Seq<int>) -> bool {
    a.len() == b.len() && forall|x: int| #[trigger] (ui.reads)(a, x) ==> a[x] == b[x]
}

/// The UI reads slots that exist, and what it computes from values depends
/// on what it reads alone (craft_planes tracks every read).
pub open spec fn tracked<F: HitForest, S>(ui: Ui<F, S>) -> bool {
    &&& forall|a: Seq<int>, x: int| #[trigger] (ui.reads)(a, x) ==> 0 <= x < a.len()
    &&& forall|a: Seq<int>, b: Seq<int>| #[trigger] agree(ui, a, b) ==> {
        &&& forall|x: int| #[trigger] (ui.reads)(a, x) == (ui.reads)(b, x)
        &&& (ui.frame)(a) == (ui.frame)(b)
        &&& forall|e: Event| #[trigger] (ui.forest)(a, e) == (ui.forest)(b, e)
        &&& forall|s: S, e: Event, h: Option<F::Id>| #[trigger] (ui.step)(s, e, h, a) == (ui.step)(s, e, h, b)
    }
}

/// The graph's program (rules, inputs, sources, ranks) with values `vals`.
pub open spec fn with_vals(p: G, vals: Seq<int>) -> G {
    G { vals, ..p }
}

/// Every slot from scratch.
pub open spec fn values(g: G) -> Seq<int> {
    Seq::new(g.vals.len(), |x: int| scratch(g, x))
}

/// One write to the inputs.
pub open spec fn write_one(p: G, vals: Seq<int>, w: (int, int)) -> Seq<int> {
    if 0 <= w.0 < vals.len() && p.input[w.0] { vals.update(w.0, w.1) } else { vals }
}

/// Handlers' writes to the inputs, in order (the last write to a slot wins).
pub open spec fn written(p: G, vals: Seq<int>, ws: Seq<(int, int)>) -> Seq<int>
    decreases ws.len(),
{
    if ws.len() == 0 { vals } else { write_one(p, written(p, vals, ws.drop_last()), ws.last()) }
}

/// Writes keep the length, and two value sequences agreeing on inputs agree
/// on them after the same writes.
pub proof fn written_by_inputs(p: G, a: Seq<int>, b: Seq<int>, ws: Seq<(int, int)>)
    requires
        a.len() == b.len(), p.input.len() == a.len(),
        forall|x: int| 0 <= x < a.len() && #[trigger] p.input[x] ==> a[x] == b[x],
    ensures
        written(p, a, ws).len() == a.len(),
        written(p, b, ws).len() == b.len(),
        forall|x: int| 0 <= x < a.len() && #[trigger] p.input[x] ==> written(p, a, ws)[x] == written(p, b, ws)[x],
    decreases ws.len(),
{
    if ws.len() > 0 {
        written_by_inputs(p, a, b, ws.drop_last());
        let ra = written(p, a, ws.drop_last());
        let rb = written(p, b, ws.drop_last());
        assert forall|x: int| 0 <= x < a.len() && #[trigger] p.input[x] implies write_one(p, ra, ws.last())[x] == write_one(p, rb, ws.last())[x] by {
            assert(ra[x] == rb[x]);
        }
    }
}

/// The two graphs have one program and the same input values.
pub open spec fn same_inputs(a: G, b: G) -> bool {
    &&& a.rule == b.rule && a.input == b.input && a.srcs == b.srcs && a.rank == b.rank && a.vals.len() == b.vals.len()
    &&& forall|x: int| 0 <= x < a.vals.len() && #[trigger] a.input[x] ==> a.vals[x] == b.vals[x]
}

/// From-scratch values depend on the program and the inputs alone.
pub proof fn scratch_by_inputs(a: G, b: G, x: int)
    requires same_inputs(a, b), a.rank.len() == a.vals.len(), 0 <= x < a.vals.len(),
    ensures scratch(a, x) == scratch(b, x),
    decreases (if 0 <= x < a.rank.len() { a.rank[x] } else { 0 }),
{
    if !a.input[x] {
        assert forall|k: int| 0 <= k < a.srcs[x].len() implies #[trigger] scratch_args(a, x)[k] == scratch_args(b, x)[k] by {
            let s = a.srcs[x][k];
            if 0 <= x < a.rank.len() && 0 <= s < a.rank.len() && a.rank[s] < a.rank[x] {
                scratch_by_inputs(a, b, s);
            }
        }
        assert(scratch_args(a, x) =~= scratch_args(b, x));
    }
}

pub proof fn values_by_inputs(a: G, b: G)
    requires same_inputs(a, b), a.rank.len() == a.vals.len(),
    ensures values(a) == values(b),
{
    assert forall|x: int| 0 <= x < a.vals.len() implies #[trigger] values(a)[x] == values(b)[x] by {
        scratch_by_inputs(a, b, x);
    }
    assert(values(a) =~= values(b));
}

/// The ideal run before transaction `t`: its inputs and interaction state.
pub open spec fn ideal<F: HitForest, S>(p: G, ui: Ui<F, S>, es: Seq<Event>, t: int) -> (Seq<int>, S)
    decreases t,
{
    if t <= 0 {
        (p.vals, ui.start)
    } else {
        let (ins, st) = ideal(p, ui, es, t - 1);
        let v = values(with_vals(p, ins));
        let (ws, next) = (ui.step)(st, es[t - 1], hit_at((ui.forest)(v, es[t - 1]), ui.body, false), v);
        (written(p, ins, ws), next)
    }
}

/// The ideal run's values before transaction `t` (after the first `t`).
pub open spec fn ideal_values<F: HitForest, S>(p: G, ui: Ui<F, S>, es: Seq<Event>, t: int) -> Seq<int> {
    values(with_vals(p, ideal(p, ui, es, t).0))
}

/// What transaction `t`'s pixel hits in the ideal run.
pub open spec fn ideal_target<F: HitForest, S>(p: G, ui: Ui<F, S>, es: Seq<Event>, t: int) -> Option<F::Id> {
    hit_at((ui.forest)(ideal_values(p, ui, es, t), es[t]), ui.body, false)
}

proof fn ideal_len<F: HitForest, S>(p: G, ui: Ui<F, S>, es: Seq<Event>, t: int)
    requires p.input.len() == p.vals.len(),
    ensures ideal(p, ui, es, t).0.len() == p.vals.len(),
    decreases t,
{
    if t > 0 {
        ideal_len(p, ui, es, t - 1);
        let (ins, st) = ideal(p, ui, es, t - 1);
        let v = values(with_vals(p, ins));
        written_by_inputs(p, ins, ins, (ui.step)(st, es[t - 1], hit_at((ui.forest)(v, es[t - 1]), ui.body, false), v).0);
    }
}

/// One sparse layer cache. `held_before` and `dirty` enter `retile`,
/// `held` and `raster` come out. `passes` follow clipping to the cache and
/// any required widening. A new layer starts with no held tiles.
pub struct LayerRun {
    pub before: spec_fn(int, int) -> int,
    pub old: Seq<Op>,
    pub held_before: Seq<(i32, i32)>,
    pub dirty: Seq<IRect>,
    pub ahead: IRect,
    pub held: Seq<(i32, i32)>,
    pub raster: Seq<IRect>,
    pub passes: Seq<Pass>,
}

/// One frame of the engine: the flat units of the last frame and this one
/// (layers' units included, in canvas space), which units layers took out
/// of the canvas then and now, where layers came or went, the canvas
/// passes, the layers composited and how their tiles were repainted, the
/// canvas before and after the passes; whether the frame composites, the
/// rectangles it composites anew, and the screen before and after.
pub struct Frame {
    pub old: Seq<Op>,
    pub new: Seq<Op>,
    pub out_old: spec_fn(Op) -> bool,
    pub out_new: spec_fn(Op) -> bool,
    pub foot: IRect,
    pub passes: Seq<Pass>,
    pub layers: Seq<Shown>,
    pub runs: Seq<LayerRun>,
    pub before: spec_fn(int, int) -> int,
    pub canvas: spec_fn(int, int) -> int,
    pub composited: bool,
    /// Requests after clipping, joining and widening, before `disjoint`.
    pub requests: Seq<IRect>,
    /// The actual submitted rectangles returned by `disjoint`.
    pub rects: Seq<IRect>,
    pub shown_before: spec_fn(int, int) -> int,
    pub screen: spec_fn(int, int) -> int,
}

/// The canvas's units this frame.
pub open spec fn root(f: Frame) -> Seq<Op> { f.new.filter(on_canvas(f.out_new)) }

/// The cache and renderer contracts at a layer boundary. Only a pixel of
/// an existing tile outside the incoming damage needs a correct old value.
/// Clipping, joining and widening must keep the requested raster on held
/// tiles. The visible port, offset into layer space, fits in `ahead`.
pub open spec fn layer_ok(apply: Apply, l: Shown, run: LayerRun) -> bool {
    &&& all_honest(apply, run.old)
    &&& forall|i: int| 0 <= i < run.passes.len() ==> all_honest(apply, #[trigger] run.passes[i].ops)
    &&& forall|u: int, v: int| #[trigger] tiles::held(run.held_before, u, v) && !covered(run.dirty, u, v) ==> {
        &&& (run.before)(u, v) == render(apply, run.old, l.clear, u, v)
        &&& stack(run.old, u, v) == stack(l.ops, u, v)
    }
    // Executable postconditions of tiles::retile.
    &&& tiles::fresh_or_true(run.held, run.raster, run.held_before, run.dirty)
    &&& tiles::ahead_held(run.held, run.ahead)
    &&& forall|x: int, y: int| #[trigger] contains(l.port, x, y) ==> {
        let (u, v) = (x - l.dx, y - l.dy);
        0 <= u < tiles::REACH && 0 <= v < tiles::REACH && contains(run.ahead, u, v)
    }
    &&& forall|u: int, v: int| #[trigger] tiles::held(run.held, u, v) && covered(run.raster, u, v) ==> damaged(run.passes, u, v)
    &&& forall|i: int, u: int, v: int| 0 <= i < run.passes.len() && #[trigger] contains(run.passes[i].rect, u, v)
        && tiles::held(run.held, u, v) ==> stack(run.passes[i].ops, u, v) == stack(l.ops, u, v)
    &&& forall|u: int, v: int| #[trigger] tiles::held(run.held, u, v)
        ==> (l.tiles)(u, v) == repainted(apply, run.before, run.passes, l.clear, u, v)
}

/// Every held pixel is a fresh render. If no pass touches it, retile
/// proves it belonged to a previous tile outside the incoming damage.
/// Otherwise the last covering pass overwrites any prior contents.
pub proof fn held_pixel(apply: Apply, l: Shown, run: LayerRun, u: int, v: int)
    requires layer_ok(apply, l, run), all_honest(apply, l.ops), tiles::held(run.held, u, v),
    ensures (l.tiles)(u, v) == render(apply, l.ops, l.clear, u, v),
{
    if !damaged(run.passes, u, v) {
        assert(!covered(run.raster, u, v));
        let i = choose|i: int| 0 <= i < run.held.len() && #[trigger] tiles::in_tile(run.held[i], u, v);
        let t = run.held[i];
        assert(tiles::has(run.held_before, t) && !covered(run.dirty, u, v));
        let j = choose|j: int| 0 <= j < run.held_before.len() && #[trigger] run.held_before[j] == t;
        assert(tiles::in_tile(run.held_before[j], u, v));
        assert(tiles::held(run.held_before, u, v));
    }
    passes_pixel(apply, run.before, run.old, l.ops, run.passes, l.clear, u, v);
}

/// What the repaint and compositor theorems ask of a frame, given that its
/// canvas started as the last frame's canvas units painted and the screen
/// as the last flat frame.
pub open spec fn frame_ok(apply: Apply, f: Frame, bg: int) -> bool {
    &&& all_honest(apply, f.old)
    &&& all_honest(apply, f.new)
    &&& forall|i: int| 0 <= i < f.passes.len() ==> all_honest(apply, #[trigger] f.passes[i].ops)
    &&& forall|i: int| 0 <= i < f.layers.len() ==> all_honest(apply, #[trigger] f.layers[i].ops)
    // Layers entering or leaving, and the canvas passes
    // (`layer_change_repaint`).
    &&& forall|i: int, x: int, y: int| 0 <= i < f.old.len() && (f.out_old)(f.old[i]) && #[trigger] contains(f.old[i].footprint, x, y) ==> contains(f.foot, x, y)
    &&& forall|i: int, x: int, y: int| 0 <= i < f.new.len() && (f.out_new)(f.new[i]) && #[trigger] contains(f.new[i].footprint, x, y) ==> contains(f.foot, x, y)
    &&& forall|x: int, y: int| !damaged(f.passes, x, y) ==> !#[trigger] contains(f.foot, x, y) && stack(f.old, x, y) == stack(f.new, x, y)
    &&& forall|i: int, x: int, y: int|
        0 <= i < f.passes.len() && #[trigger] contains(f.passes[i].rect, x, y) ==> stack(f.passes[i].ops, x, y) == stack(root(f), x, y)
    &&& forall|x: int, y: int| #[trigger] (f.canvas)(x, y) == repainted(apply, f.before, f.passes, bg, x, y)
    // Each layer's tiles.
    &&& f.runs.len() == f.layers.len()
    &&& forall|i: int| 0 <= i < f.layers.len() ==> layer_ok(apply, #[trigger] f.layers[i], f.runs[i])
    // The screen: composited anew within `rects` (`incremental_composite`;
    // `check_composite`), or, with no layers, the canvas itself.
    &&& f.composited ==> {
        &&& partition::partitions(f.requests, f.rects)
        &&& forall|x: int, y: int| #[trigger] (f.screen)(x, y) == submit(
            f.rects, x, y, (f.shown_before)(x, y), |_prior: int| composite(apply, f.canvas, f.layers, x, y))
        &&& forall|x: int, y: int| #[trigger] covered(f.requests, x, y) ==> composite_ok(apply, f.new, root(f), f.layers, x, y)
        &&& forall|x: int, y: int| !#[trigger] covered(f.requests, x, y) ==> stack(f.old, x, y) == stack(f.new, x, y)
    }
    &&& !f.composited ==> {
        &&& f.layers.len() == 0
        &&& forall|x: int, y: int| #[trigger] (f.screen)(x, y) == (f.canvas)(x, y)
        &&& forall|x: int, y: int| #[trigger] stack(f.new, x, y) == stack(root(f), x, y)
    }
}

/// A frame from a canvas showing the last canvas units and a screen
/// showing the last flat frame ends with its canvas showing its canvas
/// units and the screen its flat frame.
pub proof fn frame_shows(apply: Apply, f: Frame, bg: int)
    requires
        frame_ok(apply, f, bg),
        forall|x: int, y: int| #[trigger] (f.before)(x, y) == render(apply, f.old.filter(on_canvas(f.out_old)), bg, x, y),
        forall|x: int, y: int| #[trigger] (f.shown_before)(x, y) == render(apply, f.old, bg, x, y),
    ensures
        forall|x: int, y: int| #[trigger] (f.canvas)(x, y) == render(apply, root(f), bg, x, y),
        forall|x: int, y: int| #[trigger] (f.screen)(x, y) == render(apply, f.new, bg, x, y),
{
    layer_change_repaint(apply, f.before, f.old, f.new, f.out_old, f.out_new, f.foot, f.passes, bg);
    assert forall|x: int, y: int| #[trigger] (f.canvas)(x, y) == render(apply, root(f), bg, x, y) by {
        assert((f.canvas)(x, y) == repainted(apply, f.before, f.passes, bg, x, y));
    }
    honest_filter(apply, f.new, on_canvas(f.out_new));
    // Every sampled pixel lies in the prefetch region, hence in a held tile.
    assert forall|i: int, x: int, y: int| 0 <= i < f.layers.len() && #[trigger] contains(f.layers[i].port, x, y) implies {
        let l = f.layers[i];
        let (u, v) = (x - l.dx, y - l.dy);
        (l.tiles)(u, v) == render(apply, l.ops, l.clear, u, v)
    } by {
        let (l, run) = (f.layers[i], f.runs[i]);
        assert(layer_ok(apply, l, run));
        let (u, v) = (x - l.dx, y - l.dy);
        assert(contains(run.ahead, u, v));
        assert(tiles::held(run.held, u, v));
        held_pixel(apply, l, run, u, v);
    }
    assert(tiles_true(apply, f.layers));
    if f.composited {
        assert forall|x: int, y: int| #[trigger] (f.screen)(x, y) ==
            if covered(f.requests, x, y) { composite(apply, f.canvas, f.layers, x, y) }
            else { (f.shown_before)(x, y) } by {
            partitioned_composite(f.requests, f.rects, x, y, (f.shown_before)(x, y),
                |_prior: int| composite(apply, f.canvas, f.layers, x, y));
        }
        incremental_composite(apply, f.old, f.new, root(f), f.canvas, f.layers, f.requests, f.shown_before, f.screen, bg);
    } else {
        assert forall|x: int, y: int| #[trigger] (f.screen)(x, y) == render(apply, f.new, bg, x, y) by {
            assert((f.screen)(x, y) == (f.canvas)(x, y));
            render_is_shown(apply, f.new, bg, x, y);
            render_is_shown(apply, root(f), bg, x, y);
            assert(stack(f.new, x, y) == stack(root(f), x, y));
        }
    }
}

/// The engine run over transactions `es`: the graph after each settles
/// (`gs[0]` before any) and the interaction state, each transaction's hit
/// forest, whether its hit test pruned by extents, and what it hit; and
/// the frames, `frames[k]` drawn after the first `at[k]` transactions.
#[verifier::reject_recursive_types(S)]
pub struct Run<F: HitForest, S> {
    pub gs: Seq<G>,
    pub states: Seq<S>,
    pub forests: Seq<F>,
    pub prunes: Seq<bool>,
    pub targets: Seq<Option<F::Id>>,
    pub frames: Seq<Frame>,
    pub at: Seq<int>,
}

/// Each stage's contract.
pub open spec fn run_ok<F: HitForest, S>(apply: Apply, p: G, ui: Ui<F, S>, es: Seq<Event>, r: Run<F, S>, bg: int) -> bool {
    let n = es.len() as int;
    &&& tracked(ui)
    &&& r.gs.len() == n + 1 && r.states.len() == n + 1 && r.forests.len() == n && r.prunes.len() == n && r.targets.len() == n
    &&& r.frames.len() == r.at.len()
    &&& forall|k: int| 0 <= k < r.at.len() ==> 0 <= #[trigger] r.at[k] <= n
    // Reactive: the invariants craft_planes' transitions keep, one program;
    // every slot the UI reads clean (lazy: others may be stale).
    &&& forall|t: int| 0 <= t <= n ==> ok(#[trigger] r.gs[t]) && same_inputs(r.gs[t], with_vals(p, r.gs[t].vals))
    &&& forall|t: int, x: int| 0 <= t <= n && #[trigger] (ui.reads)(r.gs[t].vals, x) ==> r.gs[t].marks[x] == clean()
    &&& r.gs[0].vals.len() == p.vals.len() && same_inputs(r.gs[0], p) && r.states[0] == ui.start
    // Hit testing: the executable search on the engine's forest, pruned
    // only when extents are current (`extents_epoch == geometry_epoch`)
    // and then bounding hits; the forest hits as the UI's for the values.
    &&& forall|t: int| 0 <= t < n ==> #[trigger] r.targets[t] == hit_at(r.forests[t], ui.body, r.prunes[t])
        && (r.prunes[t] ==> bounded(r.forests[t])) && same_hit(r.forests[t], (ui.forest)(r.gs[t].vals, es[t]))
    // Routing and handlers: the transaction's writes, then a settle.
    &&& forall|t: int| 0 <= t < n ==> same_inputs(#[trigger] r.gs[t + 1], with_vals(p, written(p, r.gs[t].vals, (ui.step)(r.states[t], es[t], r.targets[t], r.gs[t].vals).0)))
        && r.states[t + 1] == (ui.step)(r.states[t], es[t], r.targets[t], r.gs[t].vals).1
    // Painting: each frame's units are the UI's for the values then; each
    // frame starts from the last one's units, layers and canvas.
    &&& forall|k: int| 0 <= k < r.at.len() ==> (#[trigger] r.frames[k]).new == (ui.frame)(r.gs[r.at[k]].vals) && frame_ok(apply, r.frames[k], bg)
    &&& r.at.len() > 0 ==> r.frames[0].old == Seq::<Op>::empty()
        && (forall|x: int, y: int| #[trigger] (r.frames[0].before)(x, y) == bg)
        && (forall|x: int, y: int| #[trigger] (r.frames[0].shown_before)(x, y) == bg)
    &&& forall|k: int| 0 < k < r.at.len() ==> (#[trigger] r.frames[k]).old == r.frames[k - 1].new && r.frames[k].out_old == r.frames[k - 1].out_new
    &&& forall|k: int, x: int, y: int| 0 < k < r.at.len() ==> #[trigger] (r.frames[k].before)(x, y) == (r.frames[k - 1].canvas)(x, y)
    &&& forall|k: int, x: int, y: int| 0 < k < r.at.len() ==> #[trigger] (r.frames[k].shown_before)(x, y) == (r.frames[k - 1].screen)(x, y)
}

/// The engine's values agree with the ideal ones wherever the UI reads.
/// Read slots are clean, so from scratch (craft_planes' consistency), over
/// the same inputs as the ideal run's.
proof fn reads_ideal<F: HitForest, S>(apply: Apply, p: G, ui: Ui<F, S>, es: Seq<Event>, r: Run<F, S>, bg: int, t: int)
    requires
        run_ok(apply, p, ui, es, r, bg), 0 <= t <= es.len(),
        same_inputs(r.gs[t], with_vals(p, ideal(p, ui, es, t).0)),
    ensures agree(ui, r.gs[t].vals, ideal_values(p, ui, es, t)),
{
    let g = r.gs[t];
    assert(ok(g));
    values_by_inputs(g, with_vals(p, ideal(p, ui, es, t).0));
    assert forall|x: int| #[trigger] (ui.reads)(g.vals, x) implies g.vals[x] == ideal_values(p, ui, es, t)[x] by {
        assert(0 <= x < g.vals.len());
        assert(g.marks[x] == clean());
        lemma_from_scratch(g, x);
    }
}

/// Transaction `t` from equal states: the same target, the same writes,
/// the same next state; so the next inputs are the ideal ones.
proof fn step_ideal<F: HitForest, S>(apply: Apply, p: G, ui: Ui<F, S>, es: Seq<Event>, r: Run<F, S>, bg: int, t: int)
    requires
        run_ok(apply, p, ui, es, r, bg), 0 <= t < es.len(),
        same_inputs(r.gs[t], with_vals(p, ideal(p, ui, es, t).0)),
        r.states[t] == ideal(p, ui, es, t).1,
    ensures
        r.targets[t] == ideal_target(p, ui, es, t),
        same_inputs(r.gs[t + 1], with_vals(p, ideal(p, ui, es, t + 1).0)),
        r.states[t + 1] == ideal(p, ui, es, t + 1).1,
{
    assert(ok(r.gs[0]));
    assert(p.input.len() == p.vals.len());
    ideal_len(p, ui, es, t);
    reads_ideal(apply, p, ui, es, r, bg, t);
    let g = r.gs[t];
    let v = ideal_values(p, ui, es, t);
    let e = es[t];
    assert(agree(ui, g.vals, v));
    assert((ui.forest)(g.vals, e) == (ui.forest)(v, e));
    // The pruned search is the full one; the forest hits as the UI's.
    let f = r.forests[t];
    assert(r.targets[t] == hit_at(f, ui.body, r.prunes[t]));
    if r.prunes[t] { pruning_is_exact(f, ui.body); }
    hit_same(f, (ui.forest)(g.vals, e), ui.body, false);
    let h = r.targets[t];
    assert((ui.step)(r.states[t], e, h, g.vals) == (ui.step)(r.states[t], e, h, v));
    let ws = (ui.step)(r.states[t], e, h, v).0;
    let ins = ideal(p, ui, es, t).0;
    assert(ideal(p, ui, es, t + 1) == (written(p, ins, ws), (ui.step)(r.states[t], e, h, v).1));
    let g1 = r.gs[t + 1];
    assert(same_inputs(g1, with_vals(p, written(p, g.vals, ws))));
    written_by_inputs(p, g.vals, ins, ws);
    assert forall|x: int| 0 <= x < g1.vals.len() && #[trigger] g1.input[x] implies g1.vals[x] == written(p, ins, ws)[x] by {
        assert(p.input[x]);
    }
}

/// Through transaction `k`: the engine's inputs and interaction state are
/// the ideal run's, so are its targets, and its values wherever read.
proof fn engine_steps<F: HitForest, S>(apply: Apply, p: G, ui: Ui<F, S>, es: Seq<Event>, r: Run<F, S>, bg: int, k: int)
    requires run_ok(apply, p, ui, es, r, bg), 0 <= k <= es.len(),
    ensures
        forall|t: int| 0 <= t <= k ==> same_inputs(#[trigger] r.gs[t], with_vals(p, ideal(p, ui, es, t).0)) && r.states[t] == ideal(p, ui, es, t).1,
        forall|t: int| 0 <= t < k ==> #[trigger] r.targets[t] == ideal_target(p, ui, es, t),
    decreases k,
{
    if k == 0 {
        assert(ideal(p, ui, es, 0) == (p.vals, ui.start));
    } else {
        engine_steps(apply, p, ui, es, r, bg, k - 1);
        assert(same_inputs(r.gs[k - 1], with_vals(p, ideal(p, ui, es, k - 1).0)));
        step_ideal(apply, p, ui, es, r, bg, k - 1);
    }
}

/// Frames through `k`: each canvas shows its canvas units, each screen its
/// units.
proof fn engine_frames<F: HitForest, S>(apply: Apply, p: G, ui: Ui<F, S>, es: Seq<Event>, r: Run<F, S>, bg: int, k: int)
    requires run_ok(apply, p, ui, es, r, bg), 0 <= k < r.at.len(),
    ensures
        forall|x: int, y: int| #[trigger] (r.frames[k].canvas)(x, y) == render(apply, root(r.frames[k]), bg, x, y),
        forall|x: int, y: int| #[trigger] (r.frames[k].screen)(x, y) == render(apply, r.frames[k].new, bg, x, y),
    decreases k,
{
    if k > 0 { engine_frames(apply, p, ui, es, r, bg, k - 1); }
    let f = r.frames[k];
    assert(frame_ok(apply, f, bg));
    assert forall|x: int, y: int| #[trigger] (f.before)(x, y) == render(apply, f.old.filter(on_canvas(f.out_old)), bg, x, y) by {
        if k == 0 {
            assert(f.old.filter(on_canvas(f.out_old)) =~= Seq::<Op>::empty());
        } else {
            assert((f.before)(x, y) == (r.frames[k - 1].canvas)(x, y));
        }
    }
    assert forall|x: int, y: int| #[trigger] (f.shown_before)(x, y) == render(apply, f.old, bg, x, y) by {
        if k > 0 { assert((f.shown_before)(x, y) == (r.frames[k - 1].screen)(x, y)); }
    }
    frame_shows(apply, f, bg);
}

/// The engine run is the ideal run: every transaction hits the same
/// element and leaves the same inputs and interaction state, the values
/// the UI reads are the ideal ones, and every frame's screen is, at every
/// pixel, a full paint of the ideal values' frame.
pub proof fn engine_is_ideal<F: HitForest, S>(apply: Apply, p: G, ui: Ui<F, S>, es: Seq<Event>, r: Run<F, S>, bg: int)
    requires run_ok(apply, p, ui, es, r, bg),
    ensures
        forall|t: int| 0 <= t <= es.len() ==> agree(ui, #[trigger] r.gs[t].vals, ideal_values(p, ui, es, t)) && r.states[t] == ideal(p, ui, es, t).1,
        forall|t: int| 0 <= t < es.len() ==> #[trigger] r.targets[t] == ideal_target(p, ui, es, t),
        forall|k: int, x: int, y: int| 0 <= k < r.at.len() ==> #[trigger] (r.frames[k].screen)(x, y) == render(apply, (ui.frame)(ideal_values(p, ui, es, r.at[k])), bg, x, y),
{
    let n = es.len() as int;
    engine_steps(apply, p, ui, es, r, bg, n);
    assert forall|t: int| 0 <= t <= n implies agree(ui, #[trigger] r.gs[t].vals, ideal_values(p, ui, es, t)) && r.states[t] == ideal(p, ui, es, t).1 by {
        reads_ideal(apply, p, ui, es, r, bg, t);
    }
    assert forall|k: int, x: int, y: int| 0 <= k < r.at.len() implies #[trigger] (r.frames[k].screen)(x, y) == render(apply, (ui.frame)(ideal_values(p, ui, es, r.at[k])), bg, x, y) by {
        engine_frames(apply, p, ui, es, r, bg, k);
        let t = r.at[k];
        reads_ideal(apply, p, ui, es, r, bg, t);
        assert(agree(ui, r.gs[t].vals, ideal_values(p, ui, es, t)));
        assert((ui.frame)(r.gs[t].vals) == (ui.frame)(ideal_values(p, ui, es, t)));
    }
}

} // verus!
