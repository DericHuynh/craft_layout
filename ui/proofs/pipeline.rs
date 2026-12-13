//! End to end: from input events, through the reactive graph, style,
//! layout, hit testing, painting and compositing, to the screen.
//!
//! The *ideal run* is what an app shows when nothing is cached: after each
//! event, its reactive values are evaluated from scratch over its inputs
//! (`reactive::scratch`); the event goes to the element a full hit test
//! finds on the UI laid out from those values (`hit::hit_at`, unpruned);
//! the handler writes an input; the screen is a full paint of the frame
//! built from the values (`render` of `Ui::frame`).
//!
//! The *engine run* is what craft does, frame by frame, described by the
//! contract each stage proves elsewhere:
//!
//! - reactive (`reactive`, craft_planes' `verus/consistency.rs`, included
//!   here): after settling, every slot is clean and the invariants `ok`
//!   hold, which every transition keeps (`lemma_write`, `lemma_run`,
//!   `lemma_settle_check`); a handler's write changes one input;
//! - hit testing (`hit.rs`, in this root): the executable `hit` computes
//!   the pruned `hit_at`, which equals the full search where extents bound
//!   hits (`bounded`, checked every checked frame);
//! - style, layout and paint: the engine's hit forest and frame units are
//!   the UI's for its current values (`same_hit`, `units`). That is the
//!   contract of `style/attribute.rs` (an inherited value is its equation;
//!   in this root), of craft_layout's `incremental_matches_full`
//!   (`proofs/view.rs`, its own root: an incremental layout equals a full
//!   one), and of the cached segments equalling fresh ones (checked every
//!   checked frame, `graph::check_frame`). It is a premise here;
//! - repainting and compositing (in this root): each frame's passes start
//!   from the last frame's canvas, layers enter or leave within their
//!   footprints, and the composite premises hold (`frame_ok`: what
//!   `layer_change_repaint` and `composite_is_flat` require).
//!
//! `engine_is_ideal` proves, by induction over any sequence of events,
//! that the engine run is the ideal run: the same reactive values after
//! every event, the same element receiving every event, and the same
//! screen after every frame, at every pixel.

use crate::*;
use crate::hit::*;
use crate::reactive::*;

verus! {

/// A pointer event at a pixel; `kind` says what it is (press, release,
/// move, wheel, ...). Keys go to the focused element (`routing.rs`), which
/// a handler's write changes in the same way.
pub struct Event {
    pub x: int,
    pub y: int,
    pub kind: int,
}

/// An app, as from-scratch functions of its reactive values.
pub struct Ui<F: HitForest> {
    /// The hit forest at the event's pixel of the UI styled and laid out
    /// from these values.
    pub forest: spec_fn(Seq<int>, Event) -> F,
    /// Where a hit test starts.
    pub body: F::Id,
    /// The frame's units in paint order (style, layout, paint).
    pub frame: spec_fn(Seq<int>) -> Seq<Op>,
    /// What the handler of the element hit (if any) writes: an input slot
    /// and its value (a slot that is not an input: no write).
    pub handle: spec_fn(Option<F::Id>, Event) -> (int, int),
}

/// The graph's program (rules, inputs, sources) with input values `vals`.
pub open spec fn with_vals(p: G, vals: Seq<int>) -> G {
    G { vals, ..p }
}

/// Every slot from scratch.
pub open spec fn values(g: G) -> Seq<int> {
    Seq::new(g.vals.len(), |x: int| scratch(g, x))
}

/// A handler's write to the inputs.
pub open spec fn written(p: G, vals: Seq<int>, w: (int, int)) -> Seq<int> {
    if 0 <= w.0 < vals.len() && p.input[w.0] { vals.update(w.0, w.1) } else { vals }
}

/// The two graphs have one program and the same input values.
pub open spec fn same_inputs(a: G, b: G) -> bool {
    &&& a.rule == b.rule && a.input == b.input && a.srcs == b.srcs && a.vals.len() == b.vals.len()
    &&& forall|x: int| 0 <= x < a.vals.len() && #[trigger] a.input[x] ==> a.vals[x] == b.vals[x]
}

/// From-scratch values depend on the program and the inputs alone.
pub proof fn scratch_by_inputs(a: G, b: G, x: int)
    requires same_inputs(a, b), 0 <= x < a.vals.len(),
    ensures scratch(a, x) == scratch(b, x),
    decreases x,
{
    if !a.input[x] {
        assert forall|k: int| 0 <= k < a.srcs[x].len() implies #[trigger] scratch_args(a, x)[k] == scratch_args(b, x)[k] by {
            let s = a.srcs[x][k];
            if 0 <= s < x { scratch_by_inputs(a, b, s); }
        }
        assert(scratch_args(a, x) =~= scratch_args(b, x));
    }
}

pub proof fn values_by_inputs(a: G, b: G)
    requires same_inputs(a, b),
    ensures values(a) == values(b),
{
    assert forall|x: int| 0 <= x < a.vals.len() implies #[trigger] values(a)[x] == values(b)[x] by {
        scratch_by_inputs(a, b, x);
    }
    assert(values(a) =~= values(b));
}

/// The element an event hits in the ideal run, given the inputs before it:
/// a full hit test of the UI laid out from scratch.
pub open spec fn ideal_hit<F: HitForest>(p: G, ui: Ui<F>, inputs: Seq<int>, e: Event) -> Option<F::Id> {
    hit_at((ui.forest)(values(with_vals(p, inputs)), e), ui.body, false)
}

/// The ideal run's input values after the first `t` events.
pub open spec fn ideal_inputs<F: HitForest>(p: G, ui: Ui<F>, es: Seq<Event>, t: int) -> Seq<int>
    decreases t,
{
    if t <= 0 {
        p.vals
    } else {
        let before = ideal_inputs(p, ui, es, t - 1);
        written(p, before, (ui.handle)(ideal_hit(p, ui, before, es[t - 1]), es[t - 1]))
    }
}

/// The ideal run's values after the first `t` events.
pub open spec fn ideal_values<F: HitForest>(p: G, ui: Ui<F>, es: Seq<Event>, t: int) -> Seq<int> {
    values(with_vals(p, ideal_inputs(p, ui, es, t)))
}

/// The element event `t` goes to in the ideal run.
pub open spec fn ideal_target<F: HitForest>(p: G, ui: Ui<F>, es: Seq<Event>, t: int) -> Option<F::Id> {
    ideal_hit(p, ui, ideal_inputs(p, ui, es, t), es[t])
}

/// One frame of the engine: the units of the last frame and this one
/// (layers' units included), what layers took out of the canvas then and
/// now, where layers came or went, the passes, the layers composited, and
/// the canvas before and after the passes and the screen.
pub struct Frame {
    pub old: Seq<Op>,
    pub new: Seq<Op>,
    pub out_old: spec_fn(Op) -> bool,
    pub out_new: spec_fn(Op) -> bool,
    pub foot: IRect,
    pub passes: Seq<Pass>,
    pub layers: Seq<Shown>,
    pub before: spec_fn(int, int) -> int,
    pub canvas: spec_fn(int, int) -> int,
    pub screen: spec_fn(int, int) -> int,
}

/// What the repaint and compositor theorems ask of a frame, given that its
/// canvas started as the last frame's canvas units painted.
pub open spec fn frame_ok(apply: Apply, f: Frame, bg: int) -> bool {
    &&& all_honest(apply, f.old)
    &&& all_honest(apply, f.new)
    &&& forall|i: int| 0 <= i < f.passes.len() ==> all_honest(apply, #[trigger] f.passes[i].ops)
    &&& forall|i: int| 0 <= i < f.layers.len() ==> all_honest(apply, #[trigger] f.layers[i].ops)
    &&& forall|i: int, x: int, y: int| 0 <= i < f.old.len() && (f.out_old)(f.old[i]) && #[trigger] contains(f.old[i].footprint, x, y) ==> contains(f.foot, x, y)
    &&& forall|i: int, x: int, y: int| 0 <= i < f.new.len() && (f.out_new)(f.new[i]) && #[trigger] contains(f.new[i].footprint, x, y) ==> contains(f.foot, x, y)
    &&& forall|x: int, y: int| !damaged(f.passes, x, y) ==> !#[trigger] contains(f.foot, x, y) && stack(f.old, x, y) == stack(f.new, x, y)
    &&& forall|i: int, x: int, y: int|
        0 <= i < f.passes.len() && #[trigger] contains(f.passes[i].rect, x, y) ==> stack(f.passes[i].ops, x, y) == stack(f.new.filter(on_canvas(f.out_new)), x, y)
    &&& forall|x: int, y: int| #[trigger] top(f.layers, x, y) == -1 ==> stack(f.new, x, y) == stack(f.new.filter(on_canvas(f.out_new)), x, y)
    &&& forall|x: int, y: int| #[trigger] top(f.layers, x, y) >= 0 ==>
        stack(f.new, x, y) == stack_from(Stack { base: Some(f.layers[top(f.layers, x, y)].clear), over: Seq::empty() }, f.layers[top(f.layers, x, y)].ops, x, y)
    // The canvas after the passes, and the screen: the layers over it.
    &&& forall|x: int, y: int| #[trigger] (f.canvas)(x, y) == repainted(apply, f.before, f.passes, bg, x, y)
    &&& forall|x: int, y: int| #[trigger] (f.screen)(x, y) == composite(apply, f.canvas, f.layers, x, y)
}

/// A frame whose canvas started as its last units' canvas painted ends
/// with its canvas showing its canvas units, and the screen its units.
pub proof fn frame_shows(apply: Apply, f: Frame, bg: int)
    requires
        frame_ok(apply, f, bg),
        forall|x: int, y: int| #[trigger] (f.before)(x, y) == render(apply, f.old.filter(on_canvas(f.out_old)), bg, x, y),
    ensures
        forall|x: int, y: int| #[trigger] (f.canvas)(x, y) == render(apply, f.new.filter(on_canvas(f.out_new)), bg, x, y),
        forall|x: int, y: int| #[trigger] (f.screen)(x, y) == render(apply, f.new, bg, x, y),
{
    layer_change_repaint(apply, f.before, f.old, f.new, f.out_old, f.out_new, f.foot, f.passes, bg);
    assert forall|x: int, y: int| #[trigger] (f.canvas)(x, y) == render(apply, f.new.filter(on_canvas(f.out_new)), bg, x, y) by {
        assert((f.canvas)(x, y) == repainted(apply, f.before, f.passes, bg, x, y));
    }
    composited_frame_is_flat(apply, f.before, f.old, f.new, f.out_old, f.out_new, f.foot, f.passes, f.new, f.layers, f.canvas, bg);
    assert forall|x: int, y: int| #[trigger] (f.screen)(x, y) == render(apply, f.new, bg, x, y) by {
        assert((f.screen)(x, y) == composite(apply, f.canvas, f.layers, x, y));
    }
}

/// The engine run over events `es`: the graph after each event settles
/// (`gs[0]` before any), the hit forest and target of each event, and each
/// frame (`frames[t]` after `t` events).
pub struct Run<F: HitForest> {
    pub gs: Seq<G>,
    pub forests: Seq<F>,
    pub targets: Seq<Option<F::Id>>,
    pub frames: Seq<Frame>,
}

/// Each stage's contract, at every step.
pub open spec fn run_ok<F: HitForest>(apply: Apply, p: G, ui: Ui<F>, es: Seq<Event>, r: Run<F>, bg: int) -> bool {
    let n = es.len() as int;
    &&& r.gs.len() == n + 1 && r.forests.len() == n && r.targets.len() == n && r.frames.len() == n + 1
    // Reactive: settled (every slot clean, the invariants kept), one
    // program; it starts from the app's inputs, and each event changes
    // just what its handler writes.
    &&& forall|t: int| 0 <= t <= n ==> ok(#[trigger] r.gs[t]) && (forall|x: int| 0 <= x < r.gs[t].vals.len() ==> #[trigger] r.gs[t].marks[x] == clean())
    &&& forall|t: int| 0 <= t <= n ==> same_inputs(#[trigger] r.gs[t], with_vals(p, r.gs[t].vals))
    &&& r.gs[0].vals.len() == p.vals.len() && same_inputs(r.gs[0], p)
    &&& forall|t: int| 0 <= t < n ==> same_inputs(#[trigger] r.gs[t + 1], with_vals(p, written(p, r.gs[t].vals, (ui.handle)(r.targets[t], es[t]))))
    // Hit testing: the pruned search on the engine's forest, which is the
    // UI's for the engine's values, with extents bounding hits.
    &&& forall|t: int| 0 <= t < n ==> #[trigger] r.targets[t] == hit_at(r.forests[t], ui.body, true) && bounded(r.forests[t]) && same_hit(r.forests[t], (ui.forest)(r.gs[t].vals, es[t]))
    // Painting: each frame's units are the UI's for the engine's values;
    // each frame starts from the last one's units, layers and canvas.
    &&& forall|t: int| 0 <= t <= n ==> (#[trigger] r.frames[t]).new == (ui.frame)(r.gs[t].vals) && frame_ok(apply, r.frames[t], bg)
    &&& r.frames[0].old == Seq::<Op>::empty() && forall|x: int, y: int| #[trigger] (r.frames[0].before)(x, y) == bg
    &&& forall|t: int| 0 < t <= n ==> (#[trigger] r.frames[t]).old == r.frames[t - 1].new && r.frames[t].out_old == r.frames[t - 1].out_new
    &&& forall|t: int, x: int, y: int| 0 < t <= n ==> #[trigger] (r.frames[t].before)(x, y) == (r.frames[t - 1].canvas)(x, y)
}

/// The engine run is the ideal run: after every event, the same values;
/// every event reaches the same element; after every frame, the same
/// screen at every pixel.
pub proof fn engine_is_ideal<F: HitForest>(apply: Apply, p: G, ui: Ui<F>, es: Seq<Event>, r: Run<F>, bg: int)
    requires run_ok(apply, p, ui, es, r, bg),
    ensures
        forall|t: int| 0 <= t <= es.len() ==> #[trigger] r.gs[t].vals == ideal_values(p, ui, es, t),
        forall|t: int| 0 <= t < es.len() ==> #[trigger] r.targets[t] == ideal_target(p, ui, es, t),
        forall|t: int, x: int, y: int| 0 <= t <= es.len() ==> #[trigger] (r.frames[t].screen)(x, y) == render(apply, (ui.frame)(ideal_values(p, ui, es, t)), bg, x, y),
{
    let n = es.len() as int;
    engine_steps(apply, p, ui, es, r, bg, n);
    assert forall|t: int, x: int, y: int| 0 <= t <= n implies #[trigger] (r.frames[t].screen)(x, y) == render(apply, (ui.frame)(ideal_values(p, ui, es, t)), bg, x, y) by {
        assert(r.gs[t].vals == ideal_values(p, ui, es, t));
        assert(r.frames[t].new == (ui.frame)(r.gs[t].vals));
        assert((r.frames[t].screen)(x, y) == render(apply, r.frames[t].new, bg, x, y));
    }
}

/// Step `k`'s inputs are the ideal run's, given that the event before
/// reached the ideal target from the ideal inputs.
proof fn step_inputs<F: HitForest>(apply: Apply, p: G, ui: Ui<F>, es: Seq<Event>, r: Run<F>, bg: int, k: int)
    requires
        run_ok(apply, p, ui, es, r, bg), 0 <= k <= es.len(),
        k > 0 ==> same_inputs(r.gs[k - 1], with_vals(p, ideal_inputs(p, ui, es, k - 1))),
        k > 0 ==> r.targets[k - 1] == ideal_target(p, ui, es, k - 1),
    ensures same_inputs(r.gs[k], with_vals(p, ideal_inputs(p, ui, es, k))),
{
    let g = r.gs[k];
    if k == 0 {
        assert(ideal_inputs(p, ui, es, 0) == p.vals);
        assert(same_inputs(g, p));
    } else {
        let t = k - 1;
        let gt = r.gs[t];
        let ideal = ideal_inputs(p, ui, es, t);
        // The event before reached the ideal target, so its handler wrote
        // what the ideal run's did.
        let w = (ui.handle)(r.targets[t], es[t]);
        assert(ideal_inputs(p, ui, es, k) == written(p, ideal, w));
        assert(r.gs[t + 1] == g);
        assert(same_inputs(g, with_vals(p, written(p, gt.vals, w))));
        assert forall|x: int| 0 <= x < g.vals.len() && #[trigger] g.input[x] implies g.vals[x] == written(p, ideal, w)[x] by {
            assert(gt.input[x]);
            assert(gt.vals[x] == ideal[x]);
        }
    }
}

/// Settled, step `k`'s values are from scratch (craft_planes'
/// consistency), so they are the ideal run's; its event goes where the
/// ideal run's does.
proof fn step_values<F: HitForest>(apply: Apply, p: G, ui: Ui<F>, es: Seq<Event>, r: Run<F>, bg: int, k: int)
    requires
        run_ok(apply, p, ui, es, r, bg), 0 <= k <= es.len(),
        same_inputs(r.gs[k], with_vals(p, ideal_inputs(p, ui, es, k))),
    ensures
        r.gs[k].vals == ideal_values(p, ui, es, k),
        k < es.len() ==> r.targets[k] == ideal_target(p, ui, es, k),
{
    let g = r.gs[k];
    assert(ok(g));
    assert forall|x: int| 0 <= x < g.vals.len() implies #[trigger] g.vals[x] == values(g)[x] by {
        assert(g.marks[x] == clean());
        lemma_from_scratch(g, x);
    }
    assert(g.vals =~= values(g));
    values_by_inputs(g, with_vals(p, ideal_inputs(p, ui, es, k)));
    if k < es.len() {
        // The pruned search is the full one, on a forest that hits as the
        // UI's for the same values.
        let f = r.forests[k];
        assert(r.targets[k] == hit_at(f, ui.body, true));
        pruning_is_exact(f, ui.body);
        hit_same(f, (ui.forest)(g.vals, es[k]), ui.body, false);
    }
}

/// Step `k`'s canvas and screen, given the last frame's canvas.
proof fn step_frame<F: HitForest>(apply: Apply, p: G, ui: Ui<F>, es: Seq<Event>, r: Run<F>, bg: int, k: int)
    requires
        run_ok(apply, p, ui, es, r, bg), 0 <= k <= es.len(),
        k > 0 ==> forall|x: int, y: int| #[trigger] (r.frames[k - 1].canvas)(x, y) == render(apply, r.frames[k - 1].new.filter(on_canvas(r.frames[k - 1].out_new)), bg, x, y),
    ensures
        forall|x: int, y: int| #[trigger] (r.frames[k].canvas)(x, y) == render(apply, r.frames[k].new.filter(on_canvas(r.frames[k].out_new)), bg, x, y),
        forall|x: int, y: int| #[trigger] (r.frames[k].screen)(x, y) == render(apply, r.frames[k].new, bg, x, y),
{
    let f = r.frames[k];
    assert(frame_ok(apply, f, bg));
    assert forall|x: int, y: int| #[trigger] (f.before)(x, y) == render(apply, f.old.filter(on_canvas(f.out_old)), bg, x, y) by {
        if k == 0 {
            assert(f.old.filter(on_canvas(f.out_old)) =~= Seq::<Op>::empty());
        } else {
            assert((f.before)(x, y) == (r.frames[k - 1].canvas)(x, y));
        }
    }
    frame_shows(apply, f, bg);
}

/// Through step `k`: the engine's inputs, values and targets are the ideal
/// run's, and each frame's canvas shows its canvas units and its screen
/// its units.
proof fn engine_steps<F: HitForest>(apply: Apply, p: G, ui: Ui<F>, es: Seq<Event>, r: Run<F>, bg: int, k: int)
    requires run_ok(apply, p, ui, es, r, bg), 0 <= k <= es.len(),
    ensures
        forall|t: int| 0 <= t <= k ==> same_inputs(#[trigger] r.gs[t], with_vals(p, ideal_inputs(p, ui, es, t))),
        forall|t: int| 0 <= t <= k ==> #[trigger] r.gs[t].vals == ideal_values(p, ui, es, t),
        forall|t: int| 0 <= t <= k && t < es.len() ==> #[trigger] r.targets[t] == ideal_target(p, ui, es, t),
        forall|t: int, x: int, y: int| 0 <= t <= k ==> #[trigger] (r.frames[t].canvas)(x, y) == render(apply, r.frames[t].new.filter(on_canvas(r.frames[t].out_new)), bg, x, y),
        forall|t: int, x: int, y: int| 0 <= t <= k ==> #[trigger] (r.frames[t].screen)(x, y) == render(apply, r.frames[t].new, bg, x, y),
    decreases k,
{
    if k > 0 {
        engine_steps(apply, p, ui, es, r, bg, k - 1);
        assert(same_inputs(r.gs[k - 1], with_vals(p, ideal_inputs(p, ui, es, k - 1))));
        assert(r.targets[k - 1] == ideal_target(p, ui, es, k - 1));
    }
    step_inputs(apply, p, ui, es, r, bg, k);
    step_values(apply, p, ui, es, r, bg, k);
    step_frame(apply, p, ui, es, r, bg, k);
}

} // verus!
