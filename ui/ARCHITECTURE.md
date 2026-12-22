# craft_ui architecture

How the crate is put together as of 2026-12-13: the one current
description. Each part names the file to start reading from. Designs that
led here, and plans not built, are in `../docs/history/` and
`docs/design/` (see *Documents* at the end); where they disagree with this
page or the code, the code is right.

## The engine, end to end

An input event, a clock tick or a host change runs through these stages,
each one a cache that recomputes only what changed:

| stage | crate, file | what it keeps | how it is checked |
|---|---|---|---|
| events | `src/events.rs`, `src/routing.rs` | pointer, focus, pressed path; each handler call is its own transaction | `routing.rs` proofs (hover, click, Tab); tests |
| reactive graph | craft_planes (`../reactive/planes`) | cells, rules, keyed families, effects; lazy pull with equality cutoff | Verus models (`../reactive/planes/verus`); `CRAFT_AUDIT` |
| element store | `src/graph/elements.rs` | element records over a craft_space `Space` (links, generations), rectangles (`craft_scene::Rects`) | suites |
| style | craft_scene (`scene/`), grammar `Params` in `src/graph/scene.rs` | inherited style per element as keys of the graph | `CRAFT_SCENE_STYLE=check` compares with `style::attribute::resolve` (verified) |
| layout | craft_flat (`../flat`), inside craft_scene (`scene/src/flat.rs`) | corners and sizes per element, runs of siblings that shift together | `CRAFT_SCENE_STYLE=check`: incremental layout equals a fresh one (`check_layout`) |
| geometry outputs | `src/rx/layout.rs` | bounds, scroll ranges, container conditions, caret places as reactive values | suites |
| hit testing | `src/hit.rs`, `HitSearch` in `src/graph/hit.rs` | element extents, in device pixels | `hit` verified in place; extents checked to bound hits |
| paint | `src/graph/frame.rs` and `src/graph/frame/`, `src/plan.rs`, `src/prune.rs`, `src/walk.rs` | per-element segments, extents, ink; damage | `proofs/repaint.rs`; `check_frame` against a fresh full paint |
| compositor | `src/graph/compositor.rs` and `src/graph/compositor/`, `src/layer_change.rs` | scroll and effect layers as tiles | `proofs/repaint.rs` (§12–13 of `COMPOSITOR.md`); `check_composite` |
| interactive browser output | `web/craft-canvas.js`, `gpu/src/web.rs`, `gpu/` | WebGPU draws `WebApp::frame_passes` with compositing enabled on attach | `gpu/tests/composite.rs` checks GPU pixel equivalence |
| headless Canvas 2D | `src/web/mod.rs`, `src/wire.rs`, `web/craft-headless.js` | encoded frame and layer commands for automated tests | `wire::validate` verified, `tests/wire.mjs` checks replay |
| small displays | `src/soft.rs` | software rendering one scanline at a time | `tests/feedback_embedded.rs`, `tests/group_opacity.rs` |

`proofs/pipeline.rs` chains these into one theorem (`engine_is_ideal`):
craft's run equals re-evaluating, hit-testing and painting everything from
scratch, at every transaction and every pixel, given each stage's
contract. `COMPOSITOR.md` §13 says, stage by stage, which contracts are
proven, which are checked at runtime, and which are not covered.

## The reactive graph (craft_planes)

The view layer (`src/rx`) builds on craft_planes: cells (`cx.input`),
rules (`derive`), keyed collections and families, effects, scopes, tasks.
Reads are tracked; a write marks readers CHECK or DIRTY and nothing runs
until something reads (lazy pull). A rule whose value is unchanged stops
the wave (equality cutoff). Families give one closure per site and a
member per key, so a template row costs a key, not a closure. A cycle
panics (the COMPUTING bit). Its design and proofs are in
`../reactive/planes/DESIGN.md` and `../reactive/planes/FAMILIES.md`.

## The element store and the scene (`src/graph/elements.rs`, `src/graph/scene.rs`)

Mounting turns views into element records in `Elements`: slots on a
craft_space `Space` (links, generations, free slots), each with its graph
`Node` (kind, own style, conditions, handlers, paint caches). The store
owns a `craft_scene::Scene` over the same space (`Live`) and writes every
edit through to it as it makes it; a layout pass borrows it.

The scene holds the element tree's styles and layout as keys of the
reactive graph, generic over the style language (`Grammar`; craft_ui's is
`Params`). It resolves inherited styles, then lays out with craft_flat
(an element whose declarations craft_flat does not carry is laid out as a
plain stack, with a warning). Rectangles are kept from each element's parent corner
(`craft_scene::Rects`), so a subtree that moves keeps its own; long lists
keep their rows in runs (`craft_planes::host::runs::SlotRuns`) that shift
together, so inserting or removing a row moves the rows after it at once.
The store reads the changed rectangles and the shifted runs after each
pass (`Elements::publish`).

## Painting and damage (`src/graph/frame.rs`, `src/graph/frame/`)

Each element caches its segment: its paint operations in its own content
space with device-pixel footprints and opaque interiors. A frame
recomputes the segments of elements that changed, diffs them against the
cached ones operation by operation, and damages only what differs;
occlusion by unchanged opaque fills drops damage, and rectangles widen
until none cuts an antialiased edge. Each damage rectangle is a pass that
replays, in paint order, the units meeting it. Moved elements are carried
(their subtree kept), slid, or shifted as runs, and runs can move pixels
on the canvas instead of repainting (`PixelMove`). The decisions are made
by functions verified in place (`plan.rs`, `prune.rs`, `walk.rs`,
`damage.rs`); `proofs/repaint.rs` proves the canvas then equals a full
repaint at every pixel, under premises `check_frame` checks.

`frame.rs` opens with a table of the stages and the module each lives in
(`moves`, `recompute`, `compute`, `segment`, `place`, `geometry`,
`occlusion`, `emit`, `index`, `flashes`, `check`); each module states its
invariants at its top.

## Compositing (`src/graph/compositor.rs`, `src/graph/compositor/`)

Scroll containers' contents and elements whose opacity is changing paint
into layers kept as tiles. Scrolling moves a layer instead of repainting
it; a fading element composites at its opacity. Layers enter, leave,
sleep and wake (`layer_change.rs`, verified in place); each frame
composites anew only inside `Frame::composite`. `COMPOSITOR.md` is the
full design, with its rules and proofs. `compositor.rs` holds the layer
types and the state between frames; `compositor/choose.rs` picks a
frame's layers, `compositor/bookkeeping.rs` applies the choice, and
`compositor/frames.rs` paints each layer's frame.

## Hit testing and events (`src/hit.rs`, `src/events.rs`, `src/routing.rs`)

Hit testing walks element extents in device pixels, the space painting
uses, skipping subtrees whose extent misses the point (verified to find
what a full search finds when extents bound hits). An input event runs as
a ladder of transactions (dismiss, re-hit, press, focus, release, click,
default action), each followed by a settle; pointer events go to the hit
path, the pressed path while captured, keys to the focused path.

### Drag previews

`DragPreview` is in the prelude. List, Listbox, GridList, Table, Tree,
Dock and elements using `.drag_data(...)` share a floating preview with
a theme outline and shadow. The default shows the source label or a
localized selection count. A custom view gets the actual items, panel
id or payload. It is built once per pointer drag and moves in a portal.

```rust
use craft_ui::prelude::*;
use craft_ui::rx::components::Listbox;

let colors = Listbox::new().items(["Amber", "Blue"])
    .on_reorder(|_, event| { /* persist event.apply(&order) */ })
    .drag_preview(|_, items| label(Text::data(items.join(", "))).into());
```

The preview is inert and ignores hit testing. Keep buttons and labels
on the source. Keyboard and assistive drags retain the accessible drop
indicators and live announcements. For direct manipulation with
`.on(Drag, ...)`, use `.on(DragCancel, ...)` to clear transient state when
the host cancels capture or the user presses Escape.

## Windows (`src/window.rs`)

A `Window` owns one window's state: its element graph, reactive root,
clock and timers, pointer and touch state, and window hooks. Several
windows can live on one thread, for example two OS windows or two
`Harness`es in one test. The one in use is *current*.

Per-window statics are declared with `window_local!` (`src/local.rs`)
instead of `ui_local!`. Each one joins the window system's list the first
time it is used. `Window::enter` moves every listed value out to the
outgoing window's table and loads the incoming window's values; a window
that never set a value gets its initial one. No hand-kept list exists, so
a new per-window value cannot be left out.

The app opens windows with `window::open_window(title, size, app)`. A host
collects the requests with `take_window_requests()` and opens a `WebApp`
for each. The desktop runner (`desktop/`) keeps one OS window per `WebApp`,
all sharing one GPU device, and exits when the last window closes
(`desktop/examples/windows.rs`).

App-wide settings are shared by every window: theme, keymap, preferences,
images, fonts, locale. When one of them changes, the change is counted
app-wide (`rx::env::changed`). Each window keeps the count it has seen, so
a window that was not current takes in the change on its next pass.

`Harness` and `WebApp` each own a `Window` and enter it in every method.

## The frame pipeline (`src/pipeline.rs`)

`settle()` runs these phases until nothing changes (at most 64 passes):

1. **focus**: deliver pending focus moves (back to what opened a closed
   overlay, into a modal that opened).
2. **reactive**: shared data from other windows lands, a new theme
   restyles, due rules run and tasks are polled (`rx::tick`, `rx::poll`).
3. **layout**: when the tree changed, up to `LAYOUT_PASSES` scene passes
   (`Graph::pass_begin`, `graph::scene::pass`, `Graph::pass_scene`); a
   rule that reads layout mid-phase pulls it (`rx::layout::ensure_layout`).
4. **post-layout**: scroll requests, then reveals (`Graph::run_after_layout`,
   from `Graph::solve_end`).
5. **outputs**: the layout family takes in what the pass changed (bounds,
   scroll ranges, container conditions, caret places) and scroll offsets
   come back to their cells (`rx::sync_layout`).

Once settled, components that asked are told (`Ui::on_settled`), and with
`CRAFT_AUDIT` set every rule's value is checked against its recomputation.
Painting happens after the pipeline settles, when the host asks for a
frame.

Conditions are checked again only when something they read changed
(`Graph::condition_epoch`, `condition::pref_epoch`):
- an element whose conditions read only its own state (plain hover, focus
  and pressed styles) when that element's state changed
  (`Graph::take_state_changes`);
- conditions on other elements' state (group, peer, `has`) on any state
  change;
- everything after a layout or a preference change.

## One interaction state (`src/condition.rs`, `src/rx/mount.rs`)

Hover, focus and pressed live only as the graph's state bits. An element's
`hover`, `focus` and `active` builders add conditions on those bits, one
slot each (setting one again replaces it): `Kind::OwnEnabled` for hover and
pressed, which a disabled control does not show, and `Kind::Own` for focus.
At mount they sort after the element's other conditions, so they take
precedence. No per-element state cells exist.

The full precedence rule is documented on `Element` (rustdoc): the recipe's
look and the element's own builders in the order written, then reactive
styles, then conditions in the order written, then hover, focus and pressed,
in that order wherever they are written. There is no specificity.

## The graph (`src/graph.rs`, `src/graph/`)

The graph holds one window's state: the element store (`Elements`), the
paint pipeline and the compositor, and the interaction state. Each
subsystem has its own state struct and module:

| field | type | module |
|---|---|---|
| `pointer` | `Pointer`: hovered and pressed paths, position (`at`), drag | `events.rs` |
| `focus` | `Focus`: the focused element, where focus returns, modals | `graph/focus.rs` |
| `overlays` | `Overlays`: anchored elements, dismissal, screen-sized | `graph/overlays.rs` |
| `a11y` | `A11y`: reading order, live regions | `graph/a11y.rs` |
| `tools` | `Tools`: build sites, counted work | `graph.rs`, `graph/switches.rs` |

The frame, the compositor and the input readers are in `graph/frame.rs`,
`graph/compositor.rs` and `graph/inputs.rs`. The rest of the graph is split
by concern, each module stating its invariants at its top; the table at the
top of `graph.rs` lists them: `window` (the installed window and how it is
lent), `commands`, `tree`, `node` (the element record), `styles`, `rules`
(inherited rules, theme scopes), `states`, `content`, `scroll`, `passes`,
`queries`, `hit`, `switches` and `census`.

## Rendering targets (`src/paint.rs`)

`Scene::replay(backend, bounds, scale)` hands each drawing operation to a
`Backend` after applying shifts, together with the open clip rectangle and
the open layers' opacity (`Open`). Clips, layers and transforms reach the
backend through `push` and `pop`.

A layer (`PushLayer`, a translucent element's subtree) is faded as one
group, as CSS `opacity` is: where its members overlap, only the top one
shows. The scene stores each member's opacity with the layer's multiplied
in, for targets that draw no layers; `replay` takes it back out
(`PaintOp::over_layer`), so a backend composites the layer on `pop`. Every
renderer that composites does: the GPU renderer, the software renderer
(a line buffer per open layer) and the SVG writer (`<g opacity>`).
`tests/group_opacity.rs` and `gpu/tests/group_opacity.rs` check them.

Two renderers are built on `replay`:

- the line-at-a-time software renderer (`soft.rs`)
- the SVG writer (`to_svg`)

The wire encoder and the compositor's frame code walk scenes directly. They
encode shifts and layers for the host and the GPU, so they need the
structure as it is.

## The view layer (`src/rx/`)

| file | what it holds |
|---|---|
| `mod.rs` | `Ui`, `Sub`, the prelude |
| `root.rs` | the reactive root, handler queueing, `HostCell`, actions |
| `layout.rs` | the layout family: bounds, scroll ranges, container conditions, caret places (`sync_layout`) |
| `element.rs` | `View`, `IntoView`, `Element` and its builders |
| `mount.rs` | turning views into graph nodes |
| `env.rs` | the host-changed values (`Env`: prefs, host cells, theme, region) |
| `context.rs`, `regions.rs` | context values; portals and regions (`each`, `keyed`, `show`, `when`) |
| `lists.rs` | rows over a collection (`each_of`, `Selection`, `EntryRow`) |
| `components/` | the kit, one file per family: `button`, `display`, `forms`, `layout`, `menus`, `overlays` |

An `Element` keeps its common fields inline: kind, style, conditions,
handlers and children. Rarely set fields are grouped into boxed parts, made
on first use:

- `Semantics`: role, label, description, link, value, live region
- `Overlay`: anchor, dismissal, modality, inert
- `Scrolling`: scroll axes and offset cell
- `Drawing`: icon, image, canvas painter, styled text runs

`tests/element_size.rs` fails if `Element` grows past its current size
(760 bytes). `Element` is a builder value consumed at mount; what an
element keeps is its graph `Node`.

## Lists (`src/rx/regions.rs`, `src/rx/lists.rs`)

`for_each` shows a row per item (`src/rx/for_each.rs`), with its options
on one builder: `.key(f)` (else rows go by position), `.pairs()` (items
that are `(key, value)`), `.empty(view)`, `.presence(motion)` (rows ease
in and out, reading `Row::presence`) and `.virtualized(cx, estimate, row)`
(only the rows in view mount). Each row has its own scope, kept while its
key is listed. There are two sources:

- `for_each(items).key(key).row(row)` is for lists computed from other values: a range,
  search results. The items closure returns any iterator, and each row gets
  a cell holding a copy of its item. An iterator that borrows `cx` has to
  `.collect::<Vec<_>>()`, a limit of Rust closure inference (no solver or
  borrow-checker flag lifts it; see the design study in the 2026-12 notes).
- `for_each_in(shown).row(row)` is for app data held in a collection
  (`cx.keyed::<K, V>()`), shown whole or through a `Selection`:
  `cx.filter(tasks, keep)`, `cx.sort_by(tasks, by)`, or
  `cx.select(tasks, |t| keep.then_some(rank))` for both. A row's item is the
  entry itself (`craft_planes::Entry`): `cx[item]` reads it, tracking that
  key only, and `cx[item].done = true` writes the collection, through a
  filter or an order too. An edit reruns only what reads that entry. On a
  list of 1,000 it costs 1.3M instructions, against 8M for `each` over a
  `Vec` cell (callgrind).

Indexing has one impl, over the engine's `Place`/`PlaceMut` traits, which
cells (`Read`/`Write`) and entries implement. With a second `Index` impl,
rustc no longer knows the index's type in advance, stops reborrowing
handles, and every closure that indexes would need `move`.

## Data shared across windows (`src/rx/shared.rs`)

Each window has its own reactive root, so a window's cells and collections
can't be read in another window. App-wide records live in a
`Shared<K, V>`: a value made once and cloned into each window's app.

- `cx.shared(&store)` returns this window's `Keyed` view of the store. Rows,
  selections and entry writes work on it as on any collection.
- Each settle starts by copying the keys changed since the window's last
  look into its view (`pipeline`, reactive phase), so readers of one key
  rerun only for that key.
- A write in the window's view is copied back to the store by an effect in
  the window's root. Writes from outside any window (`Shared::insert`,
  `update`, `remove`) reach every window the same way.

## Routing (`src/rx/switch.rs`)

A router is a `switch` over a route cell.

- `content_case(key, page)` builds a page whose closure gets
  `&mut Sub<'c, 'b>`, so it can use the app's state.
- `content_match(select, page)` handles routes with a parameter
  (`Route::Issue(id)`): the page gets the parameter and is rebuilt when it
  changes. A `show`/`when` around such a page would keep the first value.

## Places for inputs (`reactive/planes/src/lib.rs`: `Place`, `PlaceMut`, `Entry`, `Lens`)

Inputs bind to any place, not only to cells:

- a cell;
- a collection's entry (`Entry`);
- a part of either (`lens(entry, |i| &i.title, |i| &mut i.title)`).

A `Binding` covers the rest: its own cell (`Binding::own(false)`), or a
getter and a setter for values that need converting and settings kept
outside cells (`Switch::new(Binding::split(|cx| dark(cx), |_, on| env::set(env::Theme, if on { Theme::dark() } else { Theme::light() }.into())))`).
Every value-taking component accepts a place or a `Binding`
(`impl IntoBinding<'b, T>`).

## Documents

Current, kept up to date with the code:

| document | what it holds |
|---|---|
| `ARCHITECTURE.md` | this page: how craft_ui is put together |
| `CONTRIBUTING.md` | building, the suite modes, adding a test, reading a failing frame |
| `COMPOSITOR.md` | repainting and compositing: rules, proofs and what each covers (§13 for the whole pipeline) |
| `ROADMAP.md` | what is left to do, area by area, each item with its check |
| `PERFORMANCE.md` | measurements (its early plan is history) |
| `FEEDBACK.md`, `FRICTION.md`, `tracker/PAIN_POINTS.md` | developer feedback and friction, with the tests that answer them |
| `API_INVENTORY.md` | the public API, generated by `tools/api_inventory.py` |
| `proofs/` | the Verus roots; each file's header says what it proves |
| `scene/README.md` | craft_scene |
| `../reactive/planes/README.md` (a tutorial), `../reactive/planes/DESIGN.md`, `../reactive/planes/FAMILIES.md` | craft_planes |
| `../GEOMETRY.md`, `../PARITY.md` | layout geometry rules; Chromium parity |

Designs not built yet: `docs/design/OWNERSHIP.md` (one element record,
roadmap A4) and `docs/design/REDESIGN.md` (the API, roadmap §5). Designs
that led here: `../docs/history/README.md`.

