# Compositing

craft_ui paints into one canvas and repaints only the damage. On a phone a
frame's cost is the pixels the GPU shades, so a scroll or an animation that
damages most of the screen costs most of a full repaint. Measured on the
gallery at the artifact's phone size (980 × 1894 at 2.25, 9.4 Mpx), with
`gpu/examples/frame_timing.rs`:

| frame                      | engine CPU | GPU     | canvas damage | shaded fragments |
|----------------------------|-----------:|--------:|--------------:|-----------------:|
| scroll, flat               | 0.13 ms    | 1.07 ms | 7.2 Mpx       | 24.8 Mpx         |
| scroll, composited         | 0.01 ms    | 0.20 ms | 0             | 0 (+1.5 tiles)   |
| dialog opening, flat       | 0.29 ms    | 1.12 ms | 9.4 Mpx       | 24.0 Mpx         |
| dialog opening, composited | 0.08 ms    | 0.29 ms | 1.5 Mpx       | 2.1 Mpx          |

(Desktop GPU, `gpu/examples/frame_timing.rs`; the phone's GPU time scales
with the fragments.) The composited dialog's damage is its first frame
(the layers' content) and its last (the settled frame, painted flat).

The fix is Chromium's: composite. Parts of the page that move as a whole
paint once into layers kept between frames, and a frame moves the layers
instead of repainting what is in them.

## 1. Model

- **Layers.** The root layer is the canvas. Each scroll layer holds its
  container's children in the container's layout frame. Its layout origin
  still places the descendants. The compositor adds the container's shift
  and any enclosing layer's translation to place the tiles on screen.
  Moving a framed container by a whole device pixel preserves its cached
  content. When transforms require window coordinates, the layout frame
  starts at the window origin.
- **Damage per layer.** Each dirty element's damage goes to the layer it
  paints in (`Graph::context_at` returns it). Occlusion, widening and the
  passes run per layer through the same walks, scoped by `frame::WalkScope`:
  a scroll layer's walk starts at its container but paints only its children;
  every walk cuts composited containers' children out.
- **Tiles.** A layer is kept as tiles of `TILE` (256) device pixels. The
  engine decides which tiles exist: those meeting the scrollport plus half a
  scrollport ahead on each scrolling axis; tiles another half further out are
  kept, the rest evicted. A new tile is damaged whole. During reflow on
  a renderer with exact clips, a resized scrollport only retains visible
  tiles. Eviction ensures the next scroll repaints prefetched rows with
  their new widths. Headless Canvas 2D retains the usual margin because a
  different backing edge can change Chromium's antialiasing inside the
  viewport.
- **Composite.** The layer's offset includes its scroll translation.
  The compositor redraws the scrollport when a layer moves, and otherwise
  redraws the affected parts of the layer and the canvas beneath it.
  When only the clip changes on a stationary scroll layer with the same
  tiles, the compositor redraws the two exposed strips or sets of strips
  and any content changes within the new clip. If the layer becomes flat
  in the same frame, the new owner also repaints the current scrollport.
- **Translated overlays.** Overlap layers whose parent moved can retain
  their raster origin and apply the whole-pixel delta during compositing.
  The current layout origin still places the children. A layer whose new
  ink would require a negative tile coordinate resets its origin and
  acquires fresh tiles. Settled overlays keep their direct rim pass.
  Solid layers have no tile damage, so the compositor compares the last
  color and rectangle explicitly.
- **Scrolling** a composited container notes no damage: the next frame
  composites the layer at its new offset, rastering only tiles coming into
  view.
- **Effect layers.** An element whose style changes only in opacity or
  translation (`Graph::note_fading`) composites for as long as it keeps
  changing (and three frames more): it and its subtree paint without its
  opacity and translation (`Node::effect_root`), into a transparent layer
  the compositor draws at that opacity, moved by that translation in whole
  device pixels. A dialog's panel and backdrop are such layers while they
  enter (the kit's dialog now slides by `translate_y`, not by its `top`,
  which relaid it out every frame). An effect layer must be shown, not
  rotated or sticky, under no translucent group or scroll container, and
  nothing painted after it may meet it (`frame::OrderWalk`, which also puts
  the layers in paint order). A layer that is one square box of one color
  with whole-pixel edges (a backdrop) has no tiles: it composites as that
  color (`LayerFrame::solid`).
- **The root layer** is a texture of its own when compositing is on: each
  frame the renderer draws the canvas's passes into it, then composites the
  root and every layer in order within `Frame::composite` (where the canvas
  changed or a layer moved, faded, came or went).
- **Promotion and demotion** damage only where the layer shows (no full
  repaint): `update_layers` runs before the dirty elements paint.

## 2. Exactness

A composited frame equals the flat frame pixel for pixel, except while an
effect layer moves (its opacity applies to the layer as a whole and its
translation is rounded to whole pixels, as Chromium composites); once it
settles it paints flat and the frame is exact again. For scroll layers that
holds because a container composites only when it can (`Graph::eligible`):

- its content overflows, nothing around it rotates or is a translucent
  group, and its corners are square;
- the clips around it are rectangles where its scrollport is
  (`interior ⊇ clip`);
- the flat frame shows one solid opaque color behind its children in the
  scrollport, and nothing painted after them reaches into it
  (`frame::BackdropWalk`). That color is the layer's backdrop: tiles clear
  to it, so the layer is opaque and compositing copies it;
- it does not overlap a sibling layer.

And because the renderer moves whole pixels exactly:

- Scenes carry scroll offsets as `PaintOp::Shift { x, y }` (whole device
  pixels) instead of translated coordinates. The GPU shader takes the shift
  off the pixel's position before mapping it into the operation's space
  (`pos - shift`, exact in f32), for instances and clips alike. So a pixel's
  value depends only on its place relative to the operation, whatever the
  shift, and a layer rastered at one shift and moved by another gives the
  flat frame's pixels. (Translating in logical pixels, `(y - 24) * 2.25`
  versus `y * 2.25 - 54`, rounded differently and left ±1 on 634 glyph edge
  pixels.)
- Under a transform the shift goes into the transform, as before.
- The frame checker and `Harness::paint` use `Scene::resolved` to fold shifts
  back into coordinates. The headless Canvas 2D wire sends the shift as
  a separate command (§9).

`gpu/tests/composite.rs` checks composited scrolling against an independent
full repaint at three sizes and scales, every frame; that a pure scroll
repaints no canvas; and that a dialog's entrance composites, repaints none
of the page under it, and settles to exactly the flat frame. Flat full
paints (`Harness::paint`, the frame checker) clear the effect marks while
they paint. `gpu/tests/tiling_probe.rs` checks that the renderer
gives the same pixels whatever the pass and target split.

## 3. Using it

Interactive web apps require WebGPU. Import `runWebGPU` from
`web/craft-canvas.js` and call `await runWebGPU(canvas, bindings)` with the
wasm-bindgen module namespace. This initializes the module and reports
startup errors on the page. If the module is already initialized, use
`await run(canvas, k, { gpu: { attach, frame } })` with its exports `k`
and the `craft_gpu_attach` and `craft_gpu_frame` bindings. Attachment
failure stops startup. There is no interactive fallback.

The WebGPU binding enables compositing when it attaches. It takes
`WebApp::frame_passes` directly from Rust. `gpu/src/composite.rs` keeps
the root and layer tiles in separate textures and combines them in one
render pass. Other hosts supporting `Frame::layers` can enable the same
engine behavior with `craft_ui::debug::set_compositing(true)`.

Only automated tests and headless tools import the Canvas 2D renderer
from `web/craft-headless.js` (§9).

## 4. Progress

| phase | what | state |
|---|---|---|
| A | Scroll layers: per-layer damage, tiles, composite, exact shifts | **done** |
| B | Effect layers: elements animating opacity or translation composited while they move, demoted (repainted flat) when they settle; root layer in its own texture; incremental promotion; solid-color layers; the dialog slides by transform | **done** |
| B2 | Scale and rotation animations (composited with filtering); sheets slide by transform; batching tile rasters into one submission | **done** (2026-12-01): sheets slide by a translation of the panel (`a_sliding_sheet_composites_and_settles_exact`); tile rasters share one submission (§5); scale and rotation are composited through a layer transform (§8). A layout rotation (`layout_linear`, which turns a box in its parent's layout) still paints flat |
| C | Overlap layers: content painted after a layer that overlaps it gets a layer of its own (Chromium's layerization), instead of the container staying flat | **done** (2026-12-01) for top-level scroll containers: see §7. Not yet: a nested container (one inside another scroll layer) covered by later content still stays flat, and so does one covered by a translucent group or a transformed element |
| D | Headless Canvas 2D with offscreen layers | **done** (2026-12-01, §9 and §F below). A scroll frame of the gallery's Controls page in headless Chromium's 2D canvas: 69 ms flat, 8.9 ms composited. Its reference is a composited full repaint, which every frame equals; flat 2D frames can differ in antialiasing (§9) |
| E | Verus: layer damage routing and tile coverage (the composite shows only rastered tiles, every damaged one rastered) | **done** (2026-12-01): tile coverage (`src/tiles.rs`, `retile`, §6) and damage routing (`src/layer_routing.rs`, §10), both in `proofs/repaint.rs` (447 verified) |
| F | Wire to the browser WebGPU host (`gpu/src/web.rs`): **done**; measure on the phone | |

## 5. Culling and submission (2026-11-30)

- **Culling** (`src/cull.rs`, verified in `proofs/repaint.rs`): per pass and
  target, each GPU instance keeps only disjoint pieces of its pixels where
  it can still change the result; a pixel goes when the instance leaves it
  alone (a border's hole) or a later instance writes it opaquely.
  `culled_paints_the_same` proves the culled painting equals the unculled
  one for any drawing functions honoring the declarations. The encoder
  (`gpu/src/encode.rs`, `cull_frame`) declares opaque rectangles for opaque
  fills (a cross clear of the corners plus a diagonal inset rectangle, whole
  pixels, within the clips' full region) and zero rectangles for borders;
  those declarations are the shader premises `gpu/tests/cull.rs` tests by
  drawing random scenes and the gallery culled and unculled and comparing
  every pixel. Shaded pixels per damaged pixel on a scroll: 3.45× → 1.25×
  at the phone size; 1.34× at 1280×820 and 700×900 at 1.5, where card
  edges on whole pixels keep a safety pixel (an exact-interior shader
  change would remove it; not done).
- **Unblended interiors**: an opaque fill's pixels inside its opaque
  rectangles draw with blending off (same value at alpha 1 and coverage 1),
  so tiled GPUs can drop hidden fragments and skip reading the target.
- **One submission per frame**: `Renderer::record` takes jobs (the canvas,
  each tile), encodes them, uploads them once through a `StagingBelt` into
  shared buffers bound with dynamic offsets, and records every pass into one
  encoder; the compositor records its composite into the same encoder.

## 6. Structure (2026-12-01)

The compositor's code is split so each rule lives in one place:

- **Kinds as data.** `Layer` holds what every layer has (element, id,
  tiles, damage, offset, clip, opacity, place); `LayerKind::Scroll`
  (backdrop, parent layer, scroll axes) and `LayerKind::Effect` (bounds,
  solid color, provisional) hold the rest. Each rule that differs by kind is
  one exhaustive `match`: `clear`, `bounds`, `parent`, `footprint`
  (where it shows on the canvas), `ahead` (how far beyond its view it
  rasters), `settled`, `can_sleep`. A new kind (overlap layers, phase C;
  scaled or rotated ones, B2) is a new variant, and the compiler names every
  rule it needs.
- **State in one struct.** `Compositor` (a field of `Graph`) holds the
  layers, the sleeping (dormant) scroll layers, retired ids, where each
  layer showed last frame, the canvas's composite damage and the fading
  elements; it answers `effect_roots`, `scroll_containers`, `scroll_of`,
  `effect_of` and `needs_frames`.
- **Choosing.** `choose_scrolls` (outer containers first, `eligible` each)
  is shared by `update_layers` and `backdrops_changed`; it gives no ids, so
  asking again costs none. `effect_candidates` and `eligible` walk an
  element's ancestors with one fold, `place_through`, each saying per
  ancestor whether it refuses, passes its children's place on, or starts a
  layer there.
- **What changed.** `LayerChange::between(prev, dormant, next)` is pure: for
  each chosen layer, whether it is kept (and keeps its tiles, when its space
  is the same), woken from sleep, or entered, and which of the last frame's
  layers go. It is generic over `Matching`, so its unit tests use plain
  values. `update_layers` applies it: ids, tiles moved (not copied) from
  the last frame, sleeping, retiring, canvas damage and effect-root marks.
- **How it composites.** `LayerFrame::composite` is one of
  `Composite::Blend { alpha }`, `Composite::Solid { color, rect, alpha }`
  or `Composite::Split { interior, rim, rim_passes }` (a settled effect
  layer); the renderer (`gpu/src/composite.rs`) matches on it.
- **Tiles.** `tiles::retile` keeps a layer's tiles each frame: tiles meeting
  `keep` stay, the rest are evicted; damage meeting no held tile goes; tiles
  meeting `ahead` not held yet are added and damaged whole (for each row, a
  bitmap of the columns already held). Verified: every pixel of a held tile is in this
  frame's damage or was held and undamaged before (`fresh_or_true`), every
  pixel of `ahead` is held (`ahead_held`), and only kept or wanted tiles are
  held.

## 7. Overlap layers (2026-12-01)

A top-level scroll container used to stay flat whenever anything painted
after its children reached into its scrollport (a floating button, a
popover, a toast), so scrolling it repainted the canvas. Now:

- `frame::BackdropWalk` names those elements: the outermost ones painted
  after the children whose own operations reach into the port.
- If the backdrop is otherwise one opaque color, they are asked to
  composite as **overlap layers**: effect layers that do not fade
  (`EffectLayer::overlap`). They must be at opacity 1 with no transform,
  shown, not sticky, under no translucent group, rotation or scroll
  container, clipped by rectangles alone, and nothing painted after them
  may meet them: the effect layers' tests (`effect_candidates`, with
  `frame::OrderWalk` ordering them with the fading ones in paint order).
- With them hidden from the backdrop walk, the container composites
  (`choose_layers`: the choice with more scroll layers wins). Last frame's
  overlap layers are tried first, so a steady scene walks once; an overlap
  layer stays only while it meets a scroll layer's scrollport.
- Exactness: an overlap layer is at opacity 1 where it was laid out, so it
  composites settled (`Composite::Split`): its tiles are copied only where
  its root paints opaquely, and its operations are drawn straight onto the
  canvas over the rest. The frame equals the flat frame pixel for pixel.
  It has no solid-color shortcut (a translucent color blended by the
  compositor would round differently).
- Effect layers now take their bounds from their root's ink after each
  frame's recompute (`settle_bounds`; before, only a layer chosen on its
  root's mount frame did). A layer whose content grew in the frame (a
  right-anchored button whose label got longer) reached past its old
  bounds, and those pixels showed what lay below. The overlap test found
  this; an open dialog whose content grows had the same defect.
- The re-choice after the recompute (`backdrops_changed`) compares overlap
  layers too, so they are found in the first painted frame.

Test: `gpu/tests/composite.rs`, `a_button_over_a_scrolling_list_gets_a_layer_of_its_own`.
A list scrolls under a floating button whose label changes on some steps.
Both composite, scrolling repaints no canvas, and every frame matches a
full repaint. `a_sleeping_scroll_layer_keeps_up_with_changes` now covers
the page with a translucent group (which cannot be an overlap layer) and
asserts that the page's layer sleeps.

## 8. Scale and rotation (2026-12-01)

An element whose scale or rotation changes (with its opacity or
translation, or alone) composites as an effect layer, like a fade or a
slide:

- `Graph::set_style` takes a change of only opacity, translation, scale and
  rotation as an effect change. An effect root paints its subtree without
  its own transform (`frame::local_transform_of`; `frame::rotation_of` and
  `frame::rotates` leave out a composited root's rotation).
- The layer carries a `LayerTransform`: a 2×2 matrix (scale, then rotation,
  as it paints flat) about its transform origin in layer space (through its
  ancestors' transforms). A layer point `p` lands at
  `origin + M (p - origin)` plus the offset. `Layer::to_canvas` and
  `from_canvas` map rectangles both ways (the whole pixels covering the
  corners); where it shows, which tiles it needs, its footprint and where
  its own damage lands on the canvas all go through them. A transform
  change is a move (the layer composites again where it shows and showed),
  never a raster: the tiles hold the subtree untransformed.
- `Composite::Blend { alpha, transform }`. The renderer draws a transformed
  tile as a quad whose corners go through the matrix (the vertex shader
  gets where the tile's corner lands and the matrix), with texel
  coordinates interpolated across it, and the fragment shader samples
  bilinearly between the four nearest texels, clamped to the tile. A tile
  that is only moved still copies texels exactly.
- Exactness: while it moves, the frame is near the flat frame (filtered
  edges and text), as Chromium composites a transform animation. A layer
  with no transform left settles (`Layer::settled`): exact again.
- Not composited: a scale that is not positive, and a layout rotation.
- While it moves, hit testing reads its layout without its transform (as it
  already did for a composited translation): the frames are brief.

Tests: `gpu/tests/composite.rs`. In
`a_zooming_card_composites_scaled_and_settles_exact` a card zooms from
0.9 to 1. In `a_turning_card_composites_rotated_and_settles_exact` a card
turns from 12° to 0°. In both, no frame after the first repaints the
canvas. Each frame differs from a full repaint on about 6–7k pixels, at
most a few of them by more than 96 levels. The settled frame matches a full
repaint exactly.

## 9. Headless Canvas 2D (2026-12-01)

For tests that exercise the DOM host, import `run` from
`web/craft-canvas.js` and `createCanvasRenderer` from
`web/craft-headless.js`. Use `await run(canvas, k, { headless: createCanvasRenderer })`
for flat frames. Add `composite: true` to those options to exercise layer
replay. The factory then calls `craft_compositing(true)`. Headless tools
can also use `drawFrame` and `drawLayers` directly from the same test module.

- **Shifts on the wire.** Scroll offsets travel as `SHIFT x y` (whole
  device pixels; `crate::wire::SHIFT`, in the verified grammar) instead of
  being folded into logical coordinates (`Scene::resolved`, still used by
  the frame checker). The host adds the shift to every device transform it
  sets (`put`), so content moves by whole pixels as a composited layer
  moves it. `wasm-demo/headless/pixels.html` compares incremental and
  full flat frames pixel by pixel.
- **The layer stream.** With compositing on, `WebApp::frame` returns the
  root's passes (possibly none) and `craft_layers_len`/`craft_layers_ptr`
  give the layers (`web::encode_layers`): per layer its id, clear color,
  offset, clip, composite (blend with an optional transform, one color, or
  settled), evicted and held tiles, its raster frame and, when settled, its
  rim frame; then retired ids and the composite rectangles. Every embedded
  frame keeps the frame grammar (`tests/canvas_layers.rs`).
- **The host** (`drawLayers`) keeps the root in a canvas of its own.
  Untransformed rectangular grids of up to 128 tiles and 16 per axis
  share a backing canvas. Raster passes paint directly into it. When
  the grid changes, the host copies retained pixels into their new
  positions and Rust provides damage for new tiles. Sparse, oversized,
  transformed and settled layers keep separate tile canvases. Their
  raster passes use temporary surfaces sized to the damage. A browser
  can snapshot an entire source canvas for a small `drawImage` copy,
  so the host keeps small scratch canvases separate from large ones.
- **Submission.** Each raster pass keeps its own clip. Final composition
  uses the union of the disjoint device rectangles for the root and the
  intersection of that union with each layer clip. A surface is submitted
  at most once per layer. Untransformed tiles outside the repaint are
  skipped. Settled rims still paint in order. The browser test
  `node gallery/canvas_layers_check.mjs` exercises these paths with
  Playwright and Chromium.
- **Clips that cut shapes.** Chromium's 2D canvas antialiases a shape its
  clip cuts differently from the whole shape, so the host turns on
  `craft_ui::debug::set_clips_cut`. Layer damage is then widened as the canvas's
  is (`Graph::widened`), composite rectangles are widened against settled
  layers' shapes, and a settled layer is replayed over whole rectangles,
  with no opaque-interior split. The GPU renderer clips exactly and does
  none of this.
- **Exactness.** Compare each incremental frame to a composited full
  repaint of the same state at the same time. Run
  `node gallery/composite_check.mjs` from `ui/` to drive
  `gallery/headless/composite-check.html`. It reports differing channels
  for that comparison and for a flat repaint across ten scroll steps.
  Chromium's 2D rasterizer rounds device
  coordinates in float32 after the translation, so the same shape at
  another whole-pixel offset can antialias differently. A progress bar's
  rounded end at y = 2.25 × 516.888916 = 1163.00006 sits exactly half a
  float32 unit off: it rounds to 1163 in a tile but stays 242.00006 when
  drawn 921 pixels higher, and its cap differs by up to 52 levels. In
  all, about 1.5% of channels differ (most by 1, on shadows and curves).
  The flat 2D frame itself changes this way as content scrolls by whole
  pixels; the GPU renderer avoids it by subtracting shifts in exact
  arithmetic (§2). So the reference for the 2D host is the composited full
  repaint, not the flat frame (as for the GPU renderer, a full repaint of
  the same layers): every incremental frame equals it. Scrolled content is rastered once in its layer and
  moved by whole pixels, so it also keeps its pixels as it scrolls, which
  the flat 2D frame does not.
- **Timing caveat.** The 69 → 8.9 ms figure forces each frame's raster
  (`getImageData`). Without that, headless Chromium without a GPU shows
  the opposite on the phone bench (composited scroll frames cost about
  10 ms of main-thread time against 3 ms flat, fast scrolls 24 against
  43 fps): a flat canvas's raster is deferred off the main thread, while
  drawing tile canvases into the page canvas rasters them at once, here
  in software. See §F for the historical phone measurements.

## 10. Damage routing (2026-12-01)

`src/layer_routing.rs`, verified in `proofs/repaint.rs`. An element's
path from the body is a sequence of marks (composited scroll container,
composited effect root). `owner` gives the layer the element paints in:
the innermost effect root on the path (the element included) or the
innermost container strictly above it, whichever is deeper; otherwise the
canvas. `Graph::context_at`, which sends every change's damage to a layer,
takes its layer from `owner`. The walks that paint a layer decide what to
skip through the same kernel's `opens`, `cuts` and `hides`
(`frame::WalkScope`). `damage_goes_where_it_paints` proves that a layer's
walk paints an element exactly when that layer owns it. So each element
paints in exactly one layer, and its damage goes to that layer, whatever
the nesting: scroll layers inside scroll layers, an effect root that is
also a scroll container.

## 11. Pixel moves (2026-12-12)

Compositing keeps a scroll container's content apart so that scrolling
moves it instead of repainting it. Rows that move inside a list (a row
inserted above them, a row above them growing) got no such treatment:
flat, the engine kept their paint records (../docs/history/FAMILIES_UI.md §4.4) but
repainted their pixels; composited, it re-rastered every tile the layer
holds ahead of the view, two to three times the flat cost. Pixel moves give
translation the same standing on the canvas as in paint: a frame may copy
pixels before its passes.

**The construct.** A frame is `Frame { moves, damage, passes }`. Each
`PixelMove { src, by }` copies the pixels `src` holds to `src + by`; every
move reads the canvas as the last frame left it, and destinations are
disjoint. Then the passes repaint the damage as before. `proofs/repaint.rs`
proves, for every painting function the renderer may have:

- `moved_repaint_is_full_repaint`: if outside the damage each pixel a move
  lands on has, in the new frame, the old frame's stack one move back with
  each unit moved (`corresponds`), and every other pixel the same stack as
  before, the canvas equals a full repaint. A unit moved by whole device
  pixels paints each pixel as the unit did one move back (`translates`):
  the renderer premise of §2, which `PaintOp::Shift` gives the GPU.
- `solid_backdrop_moves`: that premise holds where both frames are a
  background part ending in one solid opaque color, the moved units, and a
  foreground part painting nothing there.

The engine checks exactly the second theorem's premises before moving
(`Graph::move_pixels`): the solid opaque color behind the children where
the move reads and lands, and nothing painted after them there
(`BackdropWalk`, as for a scroll layer's backdrop); the moved rows changed
in nothing but their offset (`Elements::take_moves`); every other child's
ink `x` and `x + by` cut from the destination (whatever the damage will
not repaint of it lies in `x`); both ends inside the clips' interiors. The
damage noted so far moves with the pixels it lies in (translation acts on
the damage as on the canvas). `WebApp::check_frames` checks the first
theorem's premise on every frame, pixel cell by pixel cell, comparing each
unit with its partner by what it draws before its shift, its shift moved
by the move, and its clips (moved with it, or leaving both pixels alone).

**Where.** Two places move pixels, both flat (compositing off):

- a run of rows shifted at once (`shift_run`): the destination is their old
  ink moved, inside their parent's clip; what it leaves (the strip they
  uncover or move into, and the rows that changed) is damaged;
- a scroll container scrolled (`move_scrolled`): its whole scrollport
  moves; only what comes into view is damaged (the blit scroll of a flat
  browser, kept exact).

A scroll container's offset limit changing without its content moving (its
content grew at offset 0) no longer repaints its scrollport: paint reads
the scroll only as its device shift (`scroll_shift`), which did not change.

**Renderers.** `craft_ui_gpu` copies through a scratch texture
(`Renderer::move_pixels`), sources first, in the frame's submission. The
headless Canvas 2D wire carries scroll shifts (§9) but has no command
for copying existing pixels (`Frame::moves`). Leave `debug::set_pixel_moves`
off for that renderer. It defaults to off and is disabled during compositing.
`gpu/tests/pixel_moves.rs` compares moved frames with a full repaint pixel
for pixel on a GPU; `tests/pixel_moves.rs` runs the inbox under the frame
checker at three scales.

**Measured** (the inbox, 1280 × 800 at scale 1, pixels repainted per
frame; `tests/pixel_moves.rs`):

| frame (three rounds) | before | moves off | moves on |
|---|---:|---:|---:|
| a row's preview grows, rows below shift | 659k–756k | 375k–494k | 155k–251k |
| a row inserted at the top | 661k–756k | 661k–756k | 135k–285k |
| the list scrolled 120 px | 659k–756k | 659k–756k | 127k–129k |
| star, mark 10%, select, remove | unchanged | unchanged | unchanged |

"Before" is the parent commit; "moves off" has only the scroll-limit fix
(the grown row's frame no longer repaints the scrollport). At scale 2
the insert goes from 2.64M–3.02M to 0.54M–1.14M px, the scroll from
2.64M–3.02M to 0.51M. What stays repainted is the row that changed and the
strip the move uncovers.

At fractional scales rows' edges fall between pixels and the damage widens
around them to the canvas (`Graph::widened`), moves or not: the next thing
to fix for phones.

## 12. Lifecycle proofs (2026-12-13)

Layers enter, leave, sleep and wake with the canvas equal to a full
repaint, proven in `proofs/repaint.rs`:

- **Bookkeeping.** `src/layer_change.rs` (`between`, verified in place;
  `Layer::key` gives it each layer's identity, space and whether it may
  sleep): a chosen layer keeps tiles only from a last-frame or sleeping
  layer that is the same layer in the same space; no layer is taken twice;
  `gone` is exactly the last frame's layers not kept, ascending; nothing
  enters while a layer it could have kept or woken was left.
- **Enter and leave.** `layer_change_repaint`: the canvas's units are the
  frame's less those layered; units a layer takes or gives back paint only
  within its footprint. With the damage holding the footprint (as
  `update_layers` adds it) and every other change, the canvas equals a full
  repaint of what it now paints.
- **Sleep and wake.** `sleep_then_wake_is_full_repaint`: tiles kept from
  the frame a layer fell asleep, through any frames whose changes are
  gathered as damage in its space (`add_dormant_damage`), and repainted
  there on waking, equal a fresh raster.
- **Composite.** `composite_is_flat_at`: a layer's tiles sit at a
  whole-pixel offset (`Shown::dx`, `dy`) inside its port; where no layer
  shows, the flat frame has the canvas's stack; where a scroll layer is
  the last to show, its stack moved by the offset over its clear color
  (`composite_ok`). Then the composite is the flat frame there.
  `incremental_composite`: a frame composites anew only inside its
  composite rectangles and leaves the screen as it was elsewhere; when no
  flat stack changed outside them, the screen is the new flat frame.
  Effect layers (alpha, transforms, solid and split layers) are not in
  the model.

Checked at runtime, every composited checked frame (`check_composite`):
the composite premise wherever the frame repaints the canvas or composites
anew, with clips around a layer (which it leaves out) required to leave
the pixel whole. Moving effect layers are exempt, as §2 says (their
opacity and translation are not the flat frame's until they settle).
Planting a wrong clear color fails the composited gallery fuzz at its
first frame.

## 13. The whole pipeline (2026-12-13)

`proofs/pipeline.rs`, in the same verification root, with craft_planes'
`reactive/planes/verus/consistency.rs` included as `reactive`.

An app is modelled by from-scratch functions of its reactive values: the
hit forest at a transaction's pixel (style and layout from the values),
the frame's units in paint order, the slots the UI reads, and `step`:
routing and handlers, from the interaction state (focus, pressed path,
hover), the transaction and its hit to the writes and the next state. A
*transaction* is what `events.rs` runs between two settles (one handler
call, or one step of an event's ladder); frames come after any number of
them. The **ideal run** re-evaluates every value from scratch before each
transaction, hit-tests with a full, unpruned search, and fully paints
every frame. The **engine run** is a sequence of settled graphs, states,
hit forests, targets and frames, each stage bound by its contract
(`run_ok`). Where each contract stands:

| Stage | Premise in `run_ok` | Proven | Checked at runtime | Not covered |
|---|---|---|---|---|
| Reactive graph | each settle keeps `ok`; every slot the UI reads is clean (the engine is lazy: unread slots may stay dirty) | `consistency.rs` on a model of craft_planes (values as integers, a ghost rank for acyclicity) | `CRAFT_AUDIT` | `untrack`, in-place rules, effects; `dynamic`, `pull`, `settle` models not connected |
| Routing, handlers | `step` from state, transaction and hit | hover, click, Tab order on their own (`routing.rs`) | tests | `events.rs` ladder, portals |
| Hit testing | target is the pruned `hit_at`; pruning only with extents `bounded` | `hit.rs`, in place | `bounded`, slop included (`check_frame`) | `HitSearch` implements the trusted `Hit` trait |
| Style | units and forest are the UI's for its values | `attribute::resolve` (the checker's reference only) | `check_resolved` compares craft_scene's resolution with it | craft_scene's resolution itself |
| Layout | as above | none for craft_flat | `check_layout` compares craft_flat's incremental layout with a fresh one | |
| Paint segments | as above | | `check_frame` against a fresh paint | |
| Canvas repaint, layers entering or leaving | `frame_ok`, chained frame to frame | `layer_change_repaint`, `incremental_repaint_is_full_repaint`, `plan.rs`, `diff_agrees` | passes and stacks (`check_frame`) | WHOLE_OPS and move shortcuts in `damage_change` are checked, not proven |
| Layer tiles | only retained, undamaged pixels can be reused | `held_pixel`, `incremental_repaint_is_full_repaint` | `check_composite` | prior undamaged contents, mapping the viewport into prefetch, raster coverage after clipping |
| Composite | each requested pixel is composited exactly once in pass order | `partitioned_composite`, `composite_is_flat_at`, `incremental_composite` | `composite_ok` in `check_composite` | effect layers, the renderer's `honest` and footprint premises |

`engine_is_ideal` proves, by induction over any sequence of transactions,
that after each the values the UI reads are the ideal run's, the
interaction states are equal, every transaction hits the ideal run's
element, and every pixel of every frame's screen is a full paint of the
ideal values' frame. Its steps: `reads_ideal` and `step_ideal`
(`lemma_from_scratch` and `scratch_by_inputs`, then `pruning_is_exact`
and `hit_same`), `engine_steps`, and `engine_frames` (`frame_shows`:
`layer_change_repaint`, each layer's incremental repaint, then
`incremental_composite`, chaining the canvas and the screen from the last
frame).

## 14. Glyph coverage on wgpu

The native and WebGPU renderers keep a disposable coverage atlas per
renderer. Scenes keep font and glyph IDs. The outline store owns the
geometry, so eviction, a device rebuild or disabling the atlas never
invalidates a scene. The headless Canvas 2D renderer draws outlines directly.

After culling, the renderer looks up each visible glyph by outline address,
full device size and the inverse transform relative to its whole-pixel
origin. Integer translation reuses a mask. A fractional move, a different
scale or a rotation can require a new mask. Clip, opacity and color apply
at the destination. Even one damaged pixel can populate a complete mask
for a later unclipped draw.

The first miss allocates a 1024 × 1024 R32Float texture (4 MiB). The
Scanline Sweeper rasterizes misses together in one pass per batch. The
destination shader reads individual texels without filtering. The 1,024
cells each hold a glyph up to 32 × 32 device pixels including its fringe.
A second-chance clock can only evict cells unused by the current batch,
including all its tiles. Oversized glyphs and overflow draw directly.
After two submissions that populated cells without a hit, a new key needs
a second observation for admission. The set of candidates is bounded by
the same cell count. This protects existing masks during continuous zoom.

Use `Renderer::glyph_cache_stats()` or the equivalent on native `Gpu`
after submission to inspect hits, misses, evictions, bypasses and resident
cells. `set_glyph_cache(false)` releases the atlas and its lookup tables.
Re-enable it with `set_glyph_cache(true)` to start empty.

Run the direct versus cached pixel checks and timing probe from `ui/gpu`.

```sh
cargo test --release --locked --test glyph_cache -- --include-ignored --nocapture --test-threads=1
```

## 15. Native presentation and diagnostics

The desktop host drains the event batch before committing pending damage.
An expose can present the retained target without rebuilding the scene.
The desktop and WebGPU hosts record painting and the final copy in the
same command encoder. A missed surface acquisition still submits the
retained frame, so the next incremental frame has a valid starting point.

A clear or a region that culling has proved to be a fully covered, solid
color uses a constant-color shader. Border pixels, gradients and partially
clipped pixels continue through the coverage shader. Scrolling a plain
subtree can copy whole pixels even when an unrelated element has a
transform. Sticky descendants and rotations in the subtree still prevent
a copy, as do rotated ancestors and nonuniform backdrops.

Set `CRAFT_TRACE_FRAMES=1` on a native launch to write diagnostic records
to stderr. All times are in milliseconds. This mode waits for GPU
completion on each drawn frame and changes scheduling. Leave it unset
for end-to-end timing.

| Record | Fields after the record name |
|---|---|
| `input` | Start, event category, handler duration |
| `frame` | Start, frame preparation, acquisition, recording and submission, remaining GPU wait, damaged pixels, fragments, draw calls, glyph hits, misses, bypasses |
| `present` | Start, time in queue presentation |

The event categories omit key values and typed text. Submission may
block on the driver, so add its time to the remaining GPU wait when
comparing rendering costs. Queue presentation time excludes the wait
until a monitor displays a frame.

## F. Phone measurement (2026-12-01)

The original craft_ui Phone Bench artifact compared both renderers on a
Pixel 9 Pro XL (Android 16, WebView, 1008×1870 px at 2.25).

| | scroll slow | scroll fast | list fast | dialog open | dialog close |
|---|---|---|---|---|---|
| WebGPU, composited and culled | 120 fps | 121 fps | 116 fps | 112 fps | 122 fps |
| WebGPU, flat and culled | 114 fps | 73 fps (56 ms stall) | 117 fps | 96 fps (53 ms) | 79 fps (71 ms) |
| WebGPU, flat, no culling | 65 fps (131 ms) | 60 fps (90 ms) | 106 fps | 64 fps (86 ms) | 60 fps (89 ms) |
| 2D, composited | 48 fps (129 ms) | 16 fps (400 ms) | 109 fps | 18 fps (329 ms) | 117 fps |
| 2D, flat | 74 fps (65 ms) | 53 fps (64 ms) | n/a | 89 fps | 104 fps |

WebGPU with compositing holds the display's 120 Hz in every scenario,
with GPU time 5 to 10 ms a frame and no stalls; flat, its fast scrolls and
dialogs stall. In the 2D canvas, compositing stalls instead: the gaps (90
to 400 ms) come with under 20 ms of the page's own work, so they are the
browser's GPU raster. That build allocated a separate canvas for each
256-pixel tile and copied every pass from a single growing scratch canvas.
The shared surfaces in §9 came later. These measurements predate the
split between interactive WebGPU apps and the headless Canvas 2D harness.

