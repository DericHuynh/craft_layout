# Geometry: shapes and rotation in layout

Design, 2026-11-30. Status: implemented as designed, G1–G6 and the `later` row of §8, concave corners included (2026-12-01); §10 states what each rule covers and why. Companion to [`docs/history/LAYOUT.md`](docs/history/LAYOUT.md)
(the compositional model this extends) and [`ui/COMPOSITOR.md`](ui/COMPOSITOR.md)
(the exactness rules it must keep).

This answers a proposal to make Craft "a geometric layout engine with a
rectangular fast path": rotation that takes part in layout (bounds or
contour), border radius as real boundary geometry, support functions as
the core primitive, shape-aware spacing, anchoring, containment and text
flow. The goals are right. This document says how each fits the engine we
have, which parts change shape to fit, and in what order to build them.

## 1. What the engine already is, and what that implies

Five properties of the layout engine and `craft_ui` decide how geometry can
enter (written for `craft_layout`, the engine before craft_flat; craft_flat
carries the same geometry, in `flat/src/geometry.rs`):

1. **Layout is an attribute grammar** (`docs/history/LAYOUT.md` §2): synthesized
   attributes go up (intrinsic sizes, contributions), inherited ones go
   down (final sizes, shares), chained ones go across siblings (cursors,
   lines). Every arrangement declares its reads; the scheduler derives
   dependency rows from them, and **early cutoff** stops propagation when
   an attribute's value is bit-for-bit unchanged.
2. **Nothing iterates to convergence.** Every kernel is a closed form or a
   finite, verified algorithm (`wrap_lines`, `fill_compaction`,
   `grid_template`). Noncircularity follows from attribute ranks.
3. **Exactness is checked, not hoped for.** Incremental frames equal full
   repaints pixel for pixel (Verus, `ui/proofs/repaint.rs`); composited
   frames equal flat ones; extents and inks must *contain* what they stand
   for (`extent::local`, `draws_within`). Any geometry the paint, hit,
   damage or cull paths read must be conservative where it bounds and
   deterministic where it positions.
4. **One function per shape, shared.** Corner radii already follow this:
   `paint::corner_radii`, `frame::clip_box` (inner radii), `frame::shape_of`
   and `paint::within_corners` are used in lockstep by painting, clipping
   and hit testing (`hit.rs` tests the pixel centre against the painted
   rounded shape, through rotations).
5. **Rotation exists today, as paint.** `Op::Rotate` is a paint-time
   transform: `Place::matrix` carries it, hit testing maps pixels back
   through it, a rotated element's extent is its subtree's extent rotated.
   Layout never sees it (CSS semantics). The compositor refuses to make a
   rotated element an effect layer, so it repaints flat.

So the proposal's architecture — "the engine reasons about geometry
everywhere, rectangles are a special case" — would be a second engine. The
fit is narrower and stronger: **the layout frame of every node stays a
rectangle; geometry enters at exactly two attributes of a node, and
everything else is derived after layout from one resolved shape.**

| Where | Attribute | What geometry does there |
|---|---|---|
| Up | **Footprint** (synthesized): what the node occupies in its parent's frame | box → shape → transform → axis-aligned bounds (or a profile, §5) |
| Down | **Content region** (inherited): the box its children are arranged in | outer box → shape → largest content box the shape allows (§4) |
| After layout | **Resolved geometry** | paint, clip, hit, cull, anchors, concentric radii, contour points (§3) |

With no shape and no layout transform, footprint = box and content region
= padding box: the attributes equal today's values bit for bit, every
existing fast path's applicability predicate still holds, and nothing is
recomputed. That is the "rectangular fast path", as a specialization
(`docs/history/LAYOUT.md` §2.2), not a separate code path.

## 2. Rotation

### 2.1 Visual and layout rotation are different operations

The proposal suggests making `.rotate()` layout-aware by default and
`.visual_rotate()` the decorative variant. Decided (2026-11-30): neither
verb is the default. **Every operation with a visual and a layout form
names which it is, by prefix**, and neither keeps a bare name:

| Visual (paint time, WPF `RenderTransform`) | Layout (a constraint, WPF `LayoutTransform`) |
|---|---|
| `.visual_rotate(deg)` | `.layout_rotate(deg)` |
| `.visual_scale(s)`, `_x`, `_y` | `.layout_scale(s)`, `_x`, `_y` |
| `.visual_skew(..)` (if added) | `.layout_skew(..)` |
| | `.layout_transform(Linear)`, the general form |

Operations with one form keep their plain names: `.translate()` (a layout
transform holds no translation: WPF ignores it there too), `.sticky_*()`
and `.transform_origin()` (read only by the visual transforms). The bare
`rotate` and `scale` are gone from the API (renamed 2026-11-30), so every
call site says which it means.

Why the prefix rather than a default:

- **Animated rotation is the common case in a kit.** Spinners, chevrons
  that turn when a disclosure opens, refresh icons. A layout rotation of a
  square changes its footprint at every angle but multiples of 90°, so a
  spinning icon would relayout its parent every frame. Early cutoff cannot
  save it: the footprint really changes.
- **A rotated label that overlaps its neighbours is the other common
  bug.** A visual default hides it until someone sees the overlap.
- With both named, neither mistake is a default someone falls into.

The two are different types:

- **Visual** transforms are style ops: no effect on layout, animatable,
  composited later (phase B2), and hit testing and paint follow them.
- **Layout** transforms are a linear map (rotation, scale, skew; no
  translation) applied before layout: the node is laid out in its own frame
  and occupies its transformed footprint in its parent's. They are a
  `Constraint` (`docs/history/LAYOUT.md` §2.1, beside `Size`, `Insets`, `Floor`,
  `Flip`), not a style transform, so the transform animator cannot animate
  one by accident; animating it is a deliberate layout animation.

This is WPF's split (§2.6), whose documentation gives the same advice:
`LayoutTransform` "can lead to poor application performance" when a
layout pass is not needed, and a visual-only rotation should use
`RenderTransform`, which "does not invoke the layout system".


### 2.2 Quarter turns are exact and free

`.layout_rotate(deg(90))` (and 180°, 270°: detected exactly, `Turn::Quarter` internally) is a **relabeling of axes**, not
trigonometry:

- the footprint is `(h, w)` (or `(w, h)` for 180°), exactly;
- the node's local X axis reads its parent's Y budget and the reverse: a
  vertical label laid out as horizontal text takes its parent's *height*
  as its wrap width. In the attribute grammar this is the existing
  `OppositeFinal` read with the axes swapped, so `Fill`, wrapping text and
  every arrangement work unchanged inside it;
- positions map by an exact integer-free swap and sign change, so painting
  stays pixel-exact (no resampling, no float trig), and hit testing maps
  back exactly.

This covers most of the proposal's motivating cases (rotated labels, chart
axes, vertical navigation) with no new numerics. Verification: the turned
node's attributes are the unturned node's under an axis permutation; one
lemma per phase that the permutation commutes with the arrangement's reads.

### 2.3 Arbitrary angles: WPF's maximal-area rule

For a turn that is not a quarter turn (or any skew), the two axes couple:
the local width depends on both of the parent's budgets. WPF resolves it
with a closed form, not a solver, and the engine adopts it. Each direction
is a separate attribute, so nothing is circular:

- **Up (intrinsic).** The node's local content size, measured
  unconstrained, is mapped through the linear part and its axis-aligned
  bounds are the contribution (§2.4 makes them a shape's, not just a
  box's). WPF measures an unconstrained element the same way (an infinite
  budget maps to an infinite local budget).
- **Down (final).** Given the parent's final budget `(W, H)`, the local
  size is the **largest-area rectangle whose transformed bounds fit**:
  WPF's `FindMaximalAreaLocalSpaceRect`. For a linear map `[a c; b d]`
  with all four entries nonzero the optimum lies halfway to each
  constraint line's intercept,

      w = ½ · min(|H / b|, |W / a|),   h = ½ · min(|W / c|, |H / d|),

  scaled up when the two constraints cross, and the axis-aligned cases
  (`b = c = 0` or `a = d = 0`, which include quarter turns) reduce to
  division. A singular map gives zero. The node is laid out once in that
  local size; its footprint is the bounds of what it then occupies. Local
  `min`/`max`/fixed sizes apply in local space, after the mapping, as in
  WPF.
- **Arrange.** WPF applies the same rule again to the arranged slot ("in
  effect `Stretch` under a `LayoutTransform`") but never below the local
  size measure chose, and clips when that overflows. The engine's final
  size is already the arranged size, so one application suffices.
- **One unbounded axis.** When only one budget is finite (a turned node in
  a content-sized row), WPF assumes a square budget. The engine instead
  takes the unbounded axis from the intrinsic attribute: the local size is
  the largest that fits the finite budget at the content's own aspect,
  which does not depend on an arbitrary square.

The maximal-area choice is a policy, `Fit::MaxArea`, the default.
`Fit::Scale` is the other closed form, for content with a fixed aspect
`r = w / h` (its `AspectRatio` declaration): the largest box of that aspect
whose footprint fits, `w = min(W / (|a| + |c|/r), H / (|b| + |d|/r))`,
`h = w / r`. As the budget changes the content scales uniformly. (The first
sketch, keeping the intrinsic size and scaling the drawing by
`s = min(W / w', H / h', 1)`, does not fit the attribute grammar: `s`
depends on the parent's final box, which a content-sized wrap's cross size
and a content-sized grid track themselves depend on, so the parent's reads
would cycle. The aspect box reads exactly what a transformed `Fill` reads.)
`Fit::Reflow` picks among text's finite break widths the widest
whose footprint fits (built: `geometry::reflow_width`, measured by the host,
below).

Determinism needs one rule WPF also follows: the transformed bounds are
computed from unrounded values and stored once
(`LayoutTransformData.TransformedUnroundedDS`), and rounding happens after.

### 2.4 Footprints must be exact where they decide and safe where they bound

Trigonometry in `f32` is deterministic in `libm` (no_std) but not exact.
Two rules keep the engine's guarantees:

1. **Layout positions are deterministic.** The footprint is computed by one
   function, once, and every reader (layout, paint, hit, extents) reads the
   stored value. Never recomputed per consumer.
2. **Bounds are conservative.** The footprint is rounded *outward* to the
   layout's float grid (and the device extent outward to whole pixels), so
   the stored box always contains the true rotated shape. The containment
   lemma is proved with an interval bound on the trig error; the shape
   itself is never claimed exact.
3. **Symmetry is computed, not approximated.** A circle's footprint ignores
   θ; a square's footprint at a quarter turn takes §2.2's path. Otherwise
   float noise in `cos θ` would change the footprint's last bit, defeat
   early cutoff, and relayout the parent for a value that is mathematically
   unchanged. With these, the proposal's §7 table holds by construction:
   the footprint attribute is unchanged, so the scheduler stops there.

### 2.5 Nested and inverse transforms

Layout inside a turned node runs in its own frame, as layout inside any
node does: nested turns compose for free. What is missing is public, not
structural: `local_to_global` / `global_to_local` built from the same
`Place` maps paint and hit testing use (one function, as with shapes), so
pointer handling, dragging and resizing of rotated elements read the same
geometry the frame painted.

### 2.6 What WPF does, and where the engine differs

From `FrameworkElement.cs` (dotnet/wpf) and its documentation:

| | WPF | This engine |
|---|---|---|
| Two transforms | `RenderTransform` (after layout, no layout effect) and `LayoutTransform` (before layout, `AffectsMeasure`) | `.visual_rotate()`/`.visual_scale()`/`.translate()` (visual) and `.layout_rotate()`/`.layout_scale()`/`.layout_transform()` (constraint) |
| Translation in the layout transform | ignored: the bounds' top-left is moved back to the slot (`SetLayoutOffset` appends a translate of minus the bounds' origin) | not representable: the constraint holds a linear map only |
| Measure under the transform | budget mapped by `FindMaximalAreaLocalSpaceRect`; one measure; desired size = bounds of the local desired size | the same rule as the final attribute; the intrinsic attribute is the unconstrained measure (§2.3) |
| Footprint | the axis-aligned bounds of the local rectangle | the bounds of the local *shape* (support function, §3): a rounded rectangle or a circle reserves less |
| Width, Height, Min, Max | local space, applied after the mapping | the same |
| Alignment | of the transformed bounds in the slot | the same, by the `Overlay` and item alignment rules |
| Layout clip | built in slot space, mapped to local by the inverse | clip regions are resolved geometry (§3), mapped the same way |
| Composition order | mirror (right to left), layout transform, bounds compensation, render transform; the layout offset outside | mirror (`Flip`), layout transform, compensation, visual transform about its origin; the place's shift outside |
| Change propagation | any change re-measures (`AffectsMeasure`) | the footprint is an attribute: unchanged bits stop propagation (§7) |
| Rounding | layout rounding after the transformed bounds | outward to the float grid for bounds, once (§2.4) |

UWP and WinUI dropped `LayoutTransform` (the Community Toolkit's
`LayoutTransformControl` restores it), which suggests apps need it rarely
but reach for a wrapper when they do. Here it is one constraint, with no
wrapper element.

## 3. Resolved geometry (no layout change)

The cheapest, highest-value part of both proposals needs no layout change
at all. Today a node's shape is "its rectangle and four radii", rebuilt by
each consumer from the style. Make it one resolved value per node, computed
after layout, stored with the segment:

```rust
enum Shape {
    Rect,
    Rounded([CornerRadius; 4]),   // per corner, already clamped (corner_radii)
    Capsule,                      // radius = min(w, h) / 2, resolved from size
    Ellipse,
    // later: Superellipse(radii, exponent), bevelled corners (convex)
}

struct ResolvedShape { frame: Rect, shape: Shape, transform: Option<Mat> }

impl ResolvedShape {
    fn bounds(&self) -> Rect;                       // outward-rounded
    fn contains(&self, p: Point) -> bool;           // exact, see below
    fn support(&self, d: Vec2) -> f32;              // convex shapes
    fn boundary(&self, d: Vec2) -> Point;           // the support point
    fn inset(&self, by: Insets) -> ResolvedShape;   // clip box, inner radii
}
```

Every consumer reads it: paint (the quad's radii), clip (`inset` by the
border: today's `clip_box`), hit (`contains`), cull (opaque interiors from
the same radii), the compositor's solid and interior tests, accessibility
bounds.

- **Point containment in `f64`.** The test is done in `f64` from the
  `f32` inputs, where the differences and squares of canvas-range
  coordinates are exact, so it is the shape's test rather than an `f32`
  rounding of it (`shape::Shape::contains`). Painting is not claimed equal
  to it pixel for pixel: the renderer draws the same shape antialiased, in
  `f32` on the GPU, so the two share one shape (and one radius function),
  which is what keeps them in agreement.
- **Support functions** for the convex shapes are closed forms. For a
  rounded rectangle with per-corner radii, `h(d) = max_i (c_i · d + r_i‖d‖)`
  over the four corner centres `c_i`: exact for unequal radii (the
  proposal's formula is the equal-radius case). Under a transform,
  `h_{AS+t}(d) = h_S(Aᵀd) + t·d`. A superellipse's support is its dual norm,
  `(|a d_x|^q + |b d_y|^q)^{1/q}` with `q = n/(n−1)`. Nonconvex corners
  (CSS `corner-shape` below zero: scoops, notches) are the convex curve of
  `−K` mirrored about the box's corner; whatever reads a support reads
  their hull, whose corners are bevels (as built, 2026-12-01).
- **Custom hit shapes.** `hit_shape(Shape)` separates the touch target from
  the painted shape (a 44 px target around a 24 px circular button). The
  extent must hold it, as it holds bounds today (`hit::bounded`).

### 3.1 Concentric radii

`.radius(Radius::Concentric)` resolves, per corner, from the parent's
resolved inner radius `R` (after its border: `clip_box` computes it
already) and the child's insets from that corner `(dx, dy)`:

    r = max(0, R − max(dx, dy))

When `dx = dy = p` this is the proposal's `R − p`, exactly concentric. When
they differ, the child's corner circle is centred `|dx − dy|` from the
parent's and has radius `R − max(dx, dy)`, so it still lies inside the
parent's corner (`|dx − dy| + R − max(dx, dy) ≤ R`): never exactly
concentric, never crossing.

It reads only final positions, so it is a paint-time value: changing the
parent's radius or padding repaints the child, and relayouts nothing.

### 3.2 Contour anchors

An anchor target can name a point of the target's geometry rather than its
bounding box:

- `Anchor::Local(Corner::TopRight)`: the frame corner, mapped through the
  target's transform chain (the `Place` maps).
- `Anchor::Contour(Direction::BottomRight)`: `boundary(d)`, the support
  point; for a rounded corner `c_i + r_i · d̂`.

Whether the anchored element inherits the rotation is not a flag: it is
where it lives. An `Overlay` item of the rotated element (`.overlay(badge,
|at| ..)`) is in its frame and turns with it; a portal popover anchored
with `anchored(&target, Anchor::Contour(..))` is in the overlay layer and
stays upright.

## 4. Containment: content inside a shape

`Containment::AvoidCorners` keeps a node's children inside its shape. The
danger the proposal names is real: when the radius depends on the node's
size (a capsule, a circle) and the size depends on the content, the content
region depends on itself. The engine avoids the cycle with **closed-form
pairs per shape family**, never a fixed point:

- `contain(content) -> outer`: the smallest outer box of this shape whose
  content region holds `content` (synthesized: intrinsic size);
- `region(outer) -> content box`: the content region of an outer box
  (inherited: the children's frame).

Each pair carries one proof obligation, `region(contain(c)) ⊇ c`, plus
monotonicity, so content sizing and final layout agree.

| Shape | `region(outer)` inset per side | `contain(c)` along an axis |
|---|---|---|
| Rounded, radii `rᵢ` | `max(p, k·ρ)`, `ρ` the larger of the side's corners, each at most `E/2` (a corner is drawn at most half the shorter side, `paint::corner_radii`) | the least `E` with `E − insets(E) ≥ c` |
| Capsule | `max(p, k·E/2)` | `max(c + 2p, c/(1 − k))` when the padding is even |
| Ellipse (circle) | `max(p, k·E/2)`: the inscribed box at `1/√2` of each axis | `max(c + 2p, √2·c)` likewise |

As built (2026-12-01), each corner's inset reads one more value: an upper
bound on the box's other extent from its declarations alone
(`geometry::declared_bound`: its `Pixels` size, or its `Pixels` minimum if
larger, when nothing else can grow it; infinite otherwise), which bounds
the corner's radius (`min(r, E/2, B/2)`; a capsule's `min(E, B)/2`). A
bound is a parameter, not a slot, so nothing new is read and no cycle can
form; a larger bound only makes a larger corner, which asks more. The
verified finisher caps a corner-avoiding node's Final at its bound
(`capped_extent`; such nodes leave the direct-Final, local-stack and
wrapped-fill shortcuts), so the box is never larger than the bound its
children read: by construction, given that the native `min` is the
integer minimum of layout units (`Lu::min`, verified in `src/units.rs`). The cap never binds for a
declared size, which `tests/declared_bound.rs` checks over the golden
corpus. Each
axis then takes, at each corner, its padding, or the curve's clearance at
the other axis's padding when that is past the diagonal, or the diagonal
(`corner_reach`). The content corner is on the curve whichever way: on the
diagonal, or at the clearance of the side whose padding is deeper. So a
fixed-height pill (`h = 32`, 6 px above and below) needs `r − √(r² − (r −
p)²) ≈ 3.5` at its ends, not `k·w/2`; a pill content-sized both ways has no
bound and keeps the table's rule. Concave corners take the diagonal (their
clearance can grow faster than the box, so `contain` stays a monotone
search), at `2^(−1/m)` of the radius (`1/√2` a scoop, all of it a notch).
`contain` is the least `f32` whose region holds `c`, by bisection: each
side's inset grows at most half as fast as the box.

with `k = 1 − 1/√2`, so a content corner inset `k·ρ` from a corner of
radius `ρ` lies on its arc. Every rule reads only the box's extent along the
same axis, which every reader of a node's padding reads already: no new
inputs. The insets grow with slope at most `k < 1`, so `E − insets(E)` is
increasing and `contain` is its one fixed point, found in closed form among
the linear pieces. (Implemented, 2026-12-01. A capsule's exact inset along
its long axis, `r − √(r² − (r − p)²)` with `r` half its short side, reads
the other axis, so the corner rule's `k·E/2` stands in for it: content is
inside, with more room than needed along the long axis. A circle sized by
its content takes the ellipse rule, `√2` along each axis, rather than
`√(w² + h²)`, which couples the axes.)

v1 applies the inset to the whole content box (correct for every
arrangement, sometimes more than needed: a child in the middle of the top
edge never meets a corner). Per-item avoidance for sequences is built
(`Containment::AvoidCornersPerItem`): the first and last items take the full
insets, and every other one, a gap past the first and before the last, only
the clearance a gap past the main-axis inset each corner asks. It reads the
cross extent and the main axis's declared bound, as the insets do, not the
main extent: that would cycle through a content-sized list's height, which
reads its rows' heights, which read their widths. Negative spacing, or an
in-flow child with a negative margin along the sequence (which can pull a
middle item out of the band), gives the full insets; an overflowing
sequence is outside the guarantee (§10).

Grids take it cell by cell, soundly rather than as "only corner cells"
(an edge cell beside a narrow corner cell can still reach the curve): the
tracks keep the whole-box insets, as `AvoidCorners` lays them, so the
grid's own sizing is unchanged, and an item on a side's first track (or
last, where that axis's track count is exact: equal tracks) reaches past
its cell toward that side by the whole-box inset less what the side's two
corners ask at its least depth across. That depth is the inset across plus
the gaps before its cell, or after it where the grid's declarations fix the
count across (`Count` columns, a template); elsewhere the item is taken to
be at the far end. It is the middle-item inset with a gap per corner, so
the same lemmas cover it, and it reads nothing new: the item's cell and
track count along its axis are what its extent reads already. So in a grid
of `Count` columns, the top and bottom rows' inner cells reach out, and the
left and right columns' only with a row template (their row count is the
grid's layout's otherwise). Grids in lanes, flipped grids, and axes whose
tracks their items or a parent grid size keep their cells.

Shapes without a pair cannot be given `AvoidCorners`: the typed API
requires `Shape: Contain`, so an unsupported combination does not compile.

## 5. Contour spacing

`Sequence` gains a spacing policy, `Spacing::Contour`: the gap is measured
between the children's shapes along the sequence axis instead of between
their footprint boxes.

- It is a **chained attribute** (`docs/history/LAYOUT.md` §2.2 `Chain`): the previous
  child's far-side profile (its shape dilated by the gap, which for a
  rounded rectangle is the same rounded rectangle with `r + gap`: still
  convex), stored per child, so placement can stop and resume.
- Placing the next child is a 1-D query: the least shift along the axis
  such that its near-side profile does not cross the stored one. For
  convex shapes the profiles are piecewise lines and arcs, and the
  minimum is attained at a breakpoint of either profile: finite and exact
  up to the outward rounding of §2.4.
- Obligation: no two children's shapes come closer than the gap (soundness,
  with rounding outward); optimality is a test, not a proof.
- Convex shapes only; nonconvex shapes fall back to footprint spacing.
- A negative gap is an overlap: the previous shape is eroded by it (its
  box shrunk and its radii less it, none below zero), so neighbouring
  shapes reach into each other by at most the gap's size, as a facepile's
  avatars do.
- Only neighbours' shapes are compared, so each child also keeps the boxes'
  gap past the furthest end of the boxes before its previous sibling (a
  small child nestled into a large one's curve can end before it; the next
  must clear the large one too). A child never lands after where box
  spacing would put it.

This is a policy of one arrangement, not global behaviour, exactly as the
proposal's caveat asks.

As built (2026-12-01): the previous shape dilated by the gap is a rounded
rectangle with its radii grown by the gap (a corner disk of radius `r`
dilates to one of `r + d`), so the child may start at `max R(y) − L(y)` over
the shared cross range, `R` the dilated far-side profile and `L` the child's
near-side one. `R` is concave and `L` convex, so the maximum is at an end of
the range, a profile breakpoint, or where two arcs meet on the line of their
centres: all closed forms. Ellipses (not lines and arcs) and mirrored
sequences keep box spacing. A content-sized sequence measures the contour
advances where sizing knows what placement will (every in-flow child's
extents fixed by its declarations, at the start across, not reframed; a
forward sequence): it simulates placement's walk on their parameters
(`geometry::contour_saving`) and counts its gaps less what that saves, so it
ends at its last shape (to 2⁻¹⁰ px a child, for placement's absolute
rounding). Its children's parameters are data its stack rows read already;
an edit to one rebuilds. Anywhere else it keeps the boxes' gaps, which hold
the children.

## 6. Text that follows a shape

`Containment::FollowShape` gives each line its own width: the interval the
shape allows at that line's height. Line *i*'s height depends on the lines
before it, so line widths are a chained attribute of the breaker. This
extends `Breaker` with a width function instead of one width; `wrap_lines`
keeps its spec with per-line widths, and `wrap_balance` does not apply.
The text measure (host side, `TextSystem`) must accept the width function.
Last, because it changes the text measure interface.

As built (2026-12-01): the breaker is the host's (`ui/src/text.rs`), and
its per-line rule is a kernel, `ui/src/text/shaped_lines.rs` (verified
with Verus while it was craft_layout's; the proof is in git history): greedy breaking with a limit per row. A line's
row is its band of the content box, one line height tall, and its span is
the interval the outline allows over the whole band (`geometry::band_span`:
a convex shape's left edge is a convex function of height and its right
edge a concave one, so each is furthest in at an end of the band). Rows
the shape leaves no room on are skipped, and so is a row too narrow for the
next word when a later row holds it (the kernel finds the first such row,
up to the first full-width one), so words split only where no row would
hold them; lines past the shape take the content box's width.
`Containment::FollowShapeCenter` (`follow_shape_center`) starts the block on
the row that keeps every line on the shape's rows with the most even room
above and below, as a round sticker sets its words; a later start never
moves a line up, so a block too long for the shape starts at the top and
runs past it either way, unless it is cut: under `text_ellipsis` the lines
on the shape's rows show, the last ending in an ellipsis. The element's box must be definite on the block axis:
with a content-sized height, the shape would depend on the lines being laid
out in it, so the engine measures such text with box-wide lines, as before.

## 7. Invalidation

Most of the proposal's §7 tables follow from the attribute split and early
cutoff without special cases:

| Change | Recomputed |
|---|---|
| Visual rotation, radius without containment, colour | paint only (resolved geometry) |
| Concentric child's parent radius or padding | the child's paint |
| Quarter turn of a square, any turn of a circle | footprint only, unchanged bits: cutoff |
| Turn of a non-square | footprint, then the parent's arrangement |
| Turn of a whole container | its footprint; nothing inside (its own frame) |
| Radius with `AvoidCorners` | content region, then the children it moves |
| Contour-spaced sibling's turn | the chain from that child on |

The two places this needs care are the ones §2.4 names: stable float
footprints (symmetry by formula) and storing each derived value once.

## 8. Plan

| Phase | What | Layout change | Proof work |
|---|---|---|---|
| G1 | `ResolvedShape` shared by paint, clip, hit, cull; exact point containment; concentric radii; contour and local anchors; custom hit shapes; `local_to_global` | none | concentric containment (`|dx − dy| + R − max(dx, dy) ≤ R`); tested by sampling |
| G2 | `.layout_rotate` by quarter turns | axis permutation constraint | permutation commutes with each arrangement's reads |
| G3 | `.layout_transform` (rotation, scale, skew): footprint by support function; `Fit::MaxArea` (WPF's rule) and `Fit::Scale` | footprint and local-budget attributes | footprint contains the transformed shape (interval bound); the maximal-area rectangle's bounds fit the budget |
| G4 | `Containment::AvoidCorners` with closed-form pairs | content-region attribute | `region(contain(c)) ⊇ c`, monotone |
| G5 | `Spacing::Contour` for `Sequence` | chained profile | no two shapes closer than the gap |
| G6 | `FollowShape` text | per-line widths in the breaker | `wrap_lines` with a width function |
| later | `Fit::Reflow` for turned text; per-item corner avoidance; superellipse paint; concave corners; exact insets; contour-tight sizes (all done, 2026-12-01) | reflow width (host); item extents; corner exponent; declared bounds; contour saving | per-item band; profile endpoints; drawn radius bound; corner family; contour floor |

G1 is worth doing on its own: it removes the per-consumer shape code the
proposal criticises, and it is what every later phase reads.

### Progress (2026-11-30)

G1, in part:

- **Done.** `ui/src/shape.rs`: `Shape` (a box and its radii through
  `paint::corner_radii`) with `contains` and `within_corners` in `f64`
  (hit testing's `paint::within_corners` now calls it), `support`,
  `boundary`, and `concentric`.
- **Done.** Concentric corners: `CornerRadius::Concentric`,
  `.rounded_concentric()`, `Style::concentric` (per corner). The graph
  resolves them after each layout, outer elements first, from the nearest
  rounded ancestor's border box (`Graph::resolve_concentric`), stores them
  physically, and `frame::sided` hands them to every reader (paint, clip,
  hit, outline). Tests: `ui/tests/concentric.rs` (padding and radius
  changes followed, right to left, every frame against a full repaint).
- **Done.** Outline anchors: `Placement::Outline{TopLeft, TopRight,
  BottomRight, BottomLeft}` centre an anchored overlay on its trigger's
  outline (`Shape::boundary`), the gap moving it along the normal.
- **Done.** Own frames: `Graph::window_map` maps an element's own frame
  to the window through its transforms and the scrolls and rotations
  around it, in `bounds`'s order; `ElementRef::to_window` and
  `from_window` expose it (and `Harness::element` reaches an element as an
  app holds it). Outline anchors use it, so they follow a rotated
  trigger's corner, not its bounding box's. Test:
  `own_frames_map_to_the_window_through_rotations`.
- **Done.** Hit slop: `.hit_slop(px)` grows the area that takes pointer
  events past the painted shape (rounded corners grow with it), in whole
  device pixels; the extent grows by the same amount, so `hit::bounded`
  still holds. Test: `ui/tests/hit_slop.rs`.
- **Not needed.** The quad encoder and the cull already read
  `paint::corner_radii`, the function `Shape` is built from, so they share
  the shape without a type change.

G1 is complete.

### Progress (2026-12-01): G2

G2 is complete: `.layout_rotate(Turn::Quarter | Half | ThreeQuarters)`.

- **Engine.** `LayoutParams::turned` (an odd quarter turn) swaps axes on
  the one edge between a node and its parent: `sizing_requests::across(vertical, turned)`.
  The verified request dispatcher, the finishers (`sizing_finish::parent_slot`,
  child rows in `intrinsic.rs`), `sizing_child::axis_of`, the locality and
  liveness lemmas, and `ordered_plan` all read it, so a turned child is
  measured, shared and filled on its parent's other axis. `view.rs` is
  2142 verified in both configurations and `robust_order.rs` is 493 verified.
- **Placement** (`place.rs`, unverified glue): a turned node's slot is its
  size swapped. Its own box is centred in that slot, with insets
  `dx = (h − w)/2`, `dy = (w − h)/2`, and its children are arranged inside
  its own box. The published rect is that own box.
- **Fast paths step aside.** They read a child on its parent's axis, so
  none of them applies to a turned node: the prepare shortcuts
  (`prepare_leaf::cross_regular`, `prepare_nodes`, `prepare_pair`,
  `prepare_ratio_stack`, `prepare_fill_stack`), the `sizing_fill` fast
  paths, and the batch `direct_size` Fill shortcuts. A tree-wide
  `any_turned` flag, which is set once and stays set, also turns off the
  warm sweep, the retained stack placements and the prepared wrap
  placement. Turning a node is a graph change.
- **UI.** `Style::layout_turn` lowers to `turned` for odd quarters.
  `frame::rotation_of` applies the layout turn about the box's centre and
  then the visual rotation, as WPF applies `LayoutTransform` before
  `RenderTransform`. `Mat::rotation` is exact for quarter turns, so a
  turned box lands exactly on its slot.
- **Tests.** `tests/turned.rs` covers the slot, a Fill on the other axis,
  content-sized parents, children in the own box, and warm against fresh.
  `ui/tests/layout_rotate.rs` checks bounds, a child's corner, hits inside
  the slot and outside the own box, and turning live against a fresh mount
  with every frame checked against a full repaint.

Not done: the one-child `Turn` arrangement form from the Arrangement driver
order (`turned` stays a per-node parameter until that driver exists), and
narrowing `any_turned` to the turned subtree's ancestors if large trees with
one turned label show the fast-path loss.

### Progress (2026-12-01): concave corners, exact insets, contour-tight sizes

The rest of the later row, and two fixes found on the way.

- **Concave corners** (`.scoop()`, `.notch()`, `.corner_shape(K)` with
  `K < 0`; CSS `corner-shape`). The exponent `n = 2^K` below 1 is the
  convex curve of `m = 1/n` mirrored about the box's corner, 0 a notch.
  `Shape::contains` tests it, supports and anchors read the hull (bevels),
  paint samples it (`superellipse_points`, the canvas's `roundedRect`), and
  the GPU shader covers it, carried as `−m` since an unused slot's zero
  reads as round. A concave corner's offset is no concave corner of the
  offset box, so the shader strokes its border by distance to the middle
  path, as the canvas does. Layout: footprints hold the hull, insets take
  the diagonal, text that follows the shape and middle items read its
  clearance, contour spacing keeps the box. The CPU and GPU culls keep the
  cross clear of the corner squares, which a concave corner leaves whole.
- **Exact insets.** §4's rule as built: each axis reads the other's
  declared bound. Middle items read the same, which fixed a cycle in the
  first per-item design (a content-sized list's middle rows read the list's
  height; the cut fell back to the full insets, sized, then placed at the
  narrower ones). The dispatcher's other-Final read for middle items is
  gone.
- **Grids, cell by cell** (§4): an item on an edge track reaches past
  its cell toward the edge as far as the corners allow at its least depth
  across (`geometry::cell_extensions`), in sizing (`sizing_finish::extended`,
  verified) and placement (`GridTarget::extend_cell`) alike.
  `proofs/geometry.rs`: a track's item lies its gaps past the inset
  (`grid_item_depth`), and its extension keeps it at or past the relieved
  inset (`cell_extension_keeps_relief`). Tests: a 3×3 grid (edge cells
  reach out, the centre keeps its cell, a row template relieves the side
  columns), 400 random grids with every item inside the rounded box (over
  a thousand items, more than a hundred widened; a mutation overstating the
  depth fails it), and a UI tile grid.
- **The declared bound, enforced**: a corner-avoiding node's Final is
  capped at it in the verified finisher (§4), with the native `min`
  the integer minimum of layout units (`Lu::min`, verified in `src/units.rs`).
- **Contour spacing**: non-neighbours now keep the gap (a fix: a child was
  compared with its previous sibling only, and could overlap the one
  before), and content-sized sequences measure contour advances where
  sizing knows them (§5).
- **Proofs.** `proofs/geometry.rs` (96): for any corner family whose cut
  is symmetric and downward closed and leaves its clearance and diagonal
  points whole (round corners, scoops and notches are such families, with
  their square roots rounded as the code rounds them), the corner rule
  leaves the content corner whole; what a
  corner asks grows with its radius, so insets at upper bounds are safe;
  middle items a gap past the end items' inset are whole, and their inset
  grows with the radius (by the family's scale); contour spacing never
  places a child after box spacing. `proofs/view.rs` 2168 in both
  configurations: the shape model's functions read whole parameters
  (`region_value(params, ..)`, `contour_saving_value(params, axis,
  children)`), the matching premises compare whole parameters, and the
  intrinsic locality theorem reads the in-flow children's parameters
  (`flow_params_local`).
- **Tests.** `tests/geometry.rs`: content boxes inside the outline with
  random bounds (concave corners included), the pill and scoop values,
  middle items with independent bounds for sizing and placement (mutations
  that shrink a clearance or deepen a band fail them). `tests/declared_bound.rs`:
  the bound holds over the golden corpus and the cases it does not
  generate. `tests/contained.rs`: a content-sized list's middle rows, a
  pill hugging its label. `tests/contour.rs`: non-neighbours, a hugging
  row, warm against fresh for child and structural edits. UI:
  `corner_shape.rs` (scoop and notch hits, a scooped card's content),
  `contour_spacing.rs` (a hugging avatar row), the parity scene's concave
  row (99.60% within 12 levels).

### Progress (2026-12-01): the later row

Three of the four items were built first; nonconvex shapes were then
added (above).

- **Superellipse paint.** `.corner_shape(K)` (CSS `corner-shape:
  superellipse(K)`, exponent `n = 2^K`, `K ≥ 0` so the shape stays convex)
  and `.squircle()`. One exponent travels with the radii everywhere the
  shape is read: `Shape` (hit testing, its support by the dual norm, its
  boundary point), paint (`PaintOp::Quad`/`PushClip`), the SVG path, the
  headless Canvas 2D renderer (`roundedRect` with `n` in
  `ui/web/craft-headless.js`), the GPU shader (`shape_cover` uses the
  `n`-norm's excess over its gradient, exact for a circle) and the wire
  format (one float after the radii; its grammar, `ui/src/wire.rs`, is
  verified with the rest of `ui/proofs/repaint.rs`, 418 items). Layout reads
  `Outline::Superellipse`: its footprint by the dual norm, its corner insets
  `k_n = 1 − 2^(−1/n)`, and its edge profile for text that follows it;
  contour spacing keeps the box position (the box holds it). The GPU's
  fully-covered interiors assume a corner holds its circle, true for
  `n ≥ 2`; below, only the cross clear of the corner squares is kept
  (`tests/cull.rs` caught it). On the way, layout's radius rule became the
  renderer's (`paint::corner_radii`: each at most half the shorter side),
  so layout and paint share one shape, as §1 asks.
- **`Fit::Reflow`.** A transformed text's `Fill` width is the host's
  `reflow_width`: the widest width whose footprint, with the text's height
  there, fits. Greedy line counts only fall as the width grows, so on each
  step of the height the footprint fits up to a closed-form bound; steps
  are taken from one line down, each step's narrowest width by bisection
  over the `f32` values. The finisher reads it through
  `FinishAccess::reflow_width` (the host measures; the locality theorem
  takes its equality across runs as a premise, as it does the measurement
  oracle's).
- **Per-item corner avoidance** (`.avoid_corners_by_item()`,
  `Containment::AvoidCornersPerItem`). A sequence's first and last items
  take the full insets; every other item starts at least a gap after the
  first and ends a gap before the last, so across it needs only what the
  outline's edge reaches over the band between them
  (`geometry::item_insets`, `band_span` along the main axis). A middle
  item's cross extent first read its parent's other Final; that cycled
  for content-sized lists and was replaced by the declared bound (above).
  Placement gives middle items their own cross padding. A position-exact
  rule, insetting each item by what its own band needs, would cycle too:
  an item's width would depend on its height through wrapping text.
- **Proofs.** `proofs/geometry.rs` (77): the drawn radius bound, middle
  items lie in the band, a convex edge profile is extreme at a band's ends
  (what `band_span` and `item_insets` evaluate). `proofs/view.rs` 2163 in
  both configurations.
- **Tests.** Numeric: superellipse outlines join every footprint, inset,
  band and containment check; reflow against brute force on greedy texts;
  middle items inside the outline. Engine: `tests/transformed.rs` reflow,
  `tests/contained.rs` per-item. UI: `ui/tests/corner_shape.rs` (hits on a
  squircle's fuller corners), reflowed rotated text, a rounded list's rows,
  and the GPU/canvas parity scene with a squircle tile.

### Progress (2026-12-01): G6

G6 is complete: `.follow_shape()` (`Containment::FollowShape`).

- **Kernel** (`src/shaped_lines.rs`, `proofs/shaped_lines.rs`, 6 verified):
  each line is non-empty and within the text, follows the one before,
  fits its own row's limit unless it is a lone glyph that does not, and a
  non-empty text's lines start at its first glyph; the loop terminates.
- **Geometry** (`geometry::band_span`): tested over 20,000 random outlines
  and bands: the span is inside the outline at every height of the band
  and reaches its edge at an end of it.
- **UI.** `Line` carries its shaped row (row, offset, width);
  `TextBlock::shaped_lines` breaks each paragraph through the kernel on the
  rows `shaped_rows` gives; painting and the text ink read the rows. Unit
  tests: lines in a circle fit their rows and every placed glyph lies
  inside it; on full-width rows the kernel breaks exactly as the greedy
  breaker does. `ui/tests/follow_shape.rs` checks every frame against a
  full repaint.

### Progress (2026-12-01): G5

G5 is complete: `.contour_spacing()` on a sequence
(`LayoutParams::contour_spacing`).

- **Numerics** (`geometry::contour_start`): the closed form above, in
  `f64`, rounded up (later is safe), never past the box position nor before
  the previous child's start.
- **Proofs** (`proofs/geometry.rs`, 74 verified): a point within `d` of a
  corner disk of radius `r` is within `r + d` of its centre (so the dilated
  shape holds every point nearer than the gap), and the profile step: a
  child starting at or after `R(y) − L(y)` everywhere lies beside the
  dilated shape. `tests/geometry.rs` samples 3,000 random pairs of
  rectangles, rounded rectangles and capsules: at the returned start the
  shapes keep the gap, and half a pixel earlier they would not.
- **Engine.** The verified sequence placement (`placement_modes::stack`)
  keeps the previous child's outline and box and moves each child back to
  its contour start; its batch, paired-leaf, pair and packed-leaf shortcuts
  and the prepared and retained stack placements step aside. A node's
  outline change rebuilds. `proofs/view.rs` 2162 in both configurations.
- **Tests.** `tests/contour.rs` (a small circle nestles into a big one's
  curve, the next follows, warm against fresh) and
  `ui/tests/contour_spacing.rs`.

### Progress (2026-12-01): G4

G4 is complete: `.avoid_corners()` (`LayoutParams::containment`), and the
kit's panels (`Surface`: dialogs, sheets, toasts, popovers, hover cards)
do it by default (decision 3).

- **Numerics** (`src/geometry.rs`): `insets`, `region` (rounded down) and
  `contain` (rounded up), the rules of §4's table.
- **Proofs** (`proofs/geometry.rs`, 66 verified): a content corner inset
  `i` with `2(ρ − i)² ≤ ρ²` lies inside the arc, and every content point
  beyond it; an ellipse's inscribed box's corners lie inside it; a drawn
  radius is at most `min(r, E/2)` along either axis; the region grows with
  the box when the insets grow more slowly, so the extents that hold `c`
  are those at or above `contain(c)`, which therefore holds `c` and grows
  with it. `tests/geometry.rs` checks the `f32` rounding over 20,000 random
  outlines: `region(contain(c)) ≥ c`, `contain` is least and monotone, and
  the content box's corners lie inside the outline with the radii it is
  drawn with.
- **Engine.** Every reader of a node's padding is one of two forms, now
  `content_extent` (region) and `inherent_outer` (contain), in the
  verified finishers and their exec twins (`content_of`, `outer_of`); for a
  node that does not avoid its corners each is exactly the expression it
  replaced. The equal-input predicates include the outline and
  containment. Placement insets the frame by `insets`. Prepared shortcuts
  and batch fast paths that read a parent's padding step aside for it.
  `proofs/view.rs` is 2162 verified in both configurations.
- **Tests.** `tests/contained.rs` (a rounded card's `Fill` child, a
  content-sized card, an ellipse's inscribed box, warm against fresh) and
  `ui/tests/avoid_corners.rs` (every frame against a full repaint).

### Progress (2026-12-01): G3

G3 is complete: `.layout_rotate(deg)` at any angle, `.layout_scale(..)`,
`.layout_skew(..)`, `.layout_transform(Linear)` and `.layout_fit(Fit)`.

- **Numerics** (`src/geometry.rs`). `footprint` is the support function of
  the outline (`Rect`, `Rounded`, `Capsule`, `Ellipse`) through the map,
  evaluated in `f64` from the `f32` inputs (every term non-negative, a
  rectangle's sum exact by two-sum) and rounded up to `f32`. Unequal corner
  radii are read as the least after CSS's scale-down: a larger shape.
  `max_area` offers the candidates the maximum can be at (each constraint
  line's midpoint, their intersection, the box vertices) and rounds down;
  `aspect_area` is `Fit::Scale`'s closed form. `fit_budget` checks the
  chosen box's footprint against the budget at run time, so it is verified
  to return a box that fits, or the empty box.
- **Proofs.** `proofs/geometry.rs` (52 verified, integer model, valid for
  rationals by homogeneity): every point of a rectangle, rounded rectangle
  (Cauchy–Schwarz on the arcs) and ellipse maps within its support; a box
  inside both midpoints' halves fits; the scaled box's bounds scale; the
  midpoint attains the area bound `4AC·wh ≤ W²`; the aspect box fits; and
  G1's concentric containment. `tests/geometry.rs` checks the `f32`
  rounding (20,000 random outlines and maps hold every sampled boundary
  point; the maximal box fits and no box on a grid of the feasible region
  beats it; the aspect box fits and touches).
- **Engine.** `LayoutParams::transform` and `outline`. The parent reads a
  transformed child only through its two local Finals: an inflexible item of
  its footprint, never a share. A content-sized parent counts it only when
  its own sizes do not read the parent (`local_reads_parent`), which would
  cycle. Its `Fill` and fractions read both of the parent's Finals and take
  `fit_budget` of the parent's content box less its margins (not its cell
  or line). The verified dispatcher lists these reads (`transformed_reads`,
  `child_reads`, and `transformed_row`, whose requests `wrap_slot` maps to
  the two Finals); the finishers, the intrinsic rows, `sizing_child`'s
  `seen_word` and every locality lemma read them (`finals_agree`). The
  abstract footprint is a `ShapeModel` trait function, as `FrameWords`'s
  arithmetic is. Placement gives it a slot of its footprint and centres its
  own box there; grid tracks and wrap lines see the footprint. The fast
  paths step aside (`LayoutParams::reframed`). `proofs/view.rs` is 2159
  verified in both configurations.
- **UI.** The layout ops compose into one `Linear` (`Style::layout_linear`).
  Lowering picks the exact path for quarter turns (`turned`), paint only for
  maps that keep axes and lengths (a half turn, a mirror), and a layout
  transform otherwise, its outline the element's rounded corners. Paint
  applies the map about the box's centre, then the visual rotation.
- **Tests.** `tests/transformed.rs` (rows, `Fill` and `Fit::Scale`,
  content-sized parents, wraps, grid tracks, warm against fresh) and
  `ui/tests/layout_rotate.rs` (footprints, hits on the rotated shape, scale,
  scale fit, every frame against a full repaint).
- **G2 fix found on the way.** A wrap line read a turned child's axis
  twice (`flow.rs`), and wrap placement read its declarations on the
  parent's axis; `tests/turned.rs` covers it now.

## 9. Decisions (2026-11-30)

1. **Naming.** Every operation with both forms is prefixed, `visual_` or
   `layout_` (`.visual_rotate()`, `.layout_rotate()`, `.visual_scale()`,
   `.layout_scale()`); no bare name (§2.1). Done for the existing visual
   transforms.
2. **Filling under an arbitrary layout rotation.** WPF's maximal-area rule
   is the default `Fit` (§2.3), with `Fit::Scale` for fixed-aspect content.
3. **`AvoidCorners` for kit components.** A look-level default in the
   kit's cards (where content touches corners), not an engine default, so
   low-level containers keep rectangular semantics.
4. **Scope (2026-12-01).** §10 is the design, accepted by the project's
   owner: shapes content-sized on both axes keep §4's closed-form pairs,
   grid relief uses only track counts the declarations fix, contour spacing
   keeps box gaps where sizing cannot know placement, and overflowing
   content is outside containment. Closing them would need the fixed points
   or cycles §4 rules out.
5. **Field trial (2026-12-01).** Real designs built on these features led to
   `follow_shape_center`, words kept whole on narrow rows, `text_ellipsis`
   ending shaped text inside its shape, negative contour gaps as overlap,
   and documentation (not a rule change) steering padded rows and images to
   `overflow_hidden`, pills to fixed heights and round content to
   `aspect_square`.

## 10. Scope as built (2026-12-01)

What each rule covers, and where a rule keeps a simpler form, the design
reason for it. None of these is pending work; each is the behaviour the
sections above specify, accepted as the design (§9, decision 4).

- **Content-sized capsules and circles** keep §4's closed-form pairs (the
  table's `max(p, k·E/2)` rows). The two-axis rule applies wherever a
  node's declarations bound its other axis (a fixed-height pill, a
  fixed-size card); a shape content-sized on both axes would need the fixed
  point §4 rules out: an exact pill's width reads its height, which reads
  its content, which can read its width. The pair is sound and least for
  its rule.
- **Contour spacing** keeps the boxes' gaps in a sequence's content size
  where sizing cannot know what placement will (a child whose extents its
  layout decides, a child aligned other than at the start, a mirrored
  sequence): §5's obligation is that no two shapes come closer than the
  gap, and "optimality is a test, not a proof". The boxes' gaps hold the
  children in every case, since contour spacing never places a child later
  than box spacing would. Nonconvex shapes keep box spacing, as §5 says
  ("convex shapes only").
- **Per-item avoidance** (sequences and grids) keeps content inside the
  shape when it lies inside its box. Content that overflows its box is
  outside every containment rule, since it leaves the box; in an
  overflowing sequence or grid, an item near the far end can also meet
  that end's corners, because the band it is relieved by assumes the far
  end is where the box puts it. A sibling with a negative margin along a
  sequence, which can pull a middle item out of its band, turns the relief
  off (`sizing_finish::pulled`); an item's own negative margins place it
  outside its frame by its own request, as they do under `AvoidCorners`.
- **Grid relief** from a side across an item needs the tracks beyond the
  item there; where the grid's declarations fix their count (`Count`
  columns, a template) it uses it, and elsewhere it takes the far end as
  adjacent, since that count is the grid's layout's and reading it would
  cycle through the items' sizes. Grids in lanes, flipped grids, and axes
  whose tracks their items or a parent grid size keep their cells.
- **Floats.** Every float fact the engine's proofs use rests on native
  checks of the production arithmetic (`proofs/README.md`); the cap at the
  declared bound is no larger than it because `min` is the
  integer minimum of layout units (`Lu::min`, verified in `src/units.rs`). That the cap
  never changes a value is a test (`tests/declared_bound.rs`), not a claim
  the guarantee needs.
