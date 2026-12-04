# craft_ui architecture

How the crate is put together, as of the 2026-12 rearchitecture. Each part
names the file to start reading from.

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

1. **focus**: deliver pending focus moves.
2. **reactive**: run due rules and poll tasks (`rx::tick`, `rx::poll`).
3. **layout**: solve when the tree changed (`Graph::solve`).
4. **post-layout**: scroll requests, then reveals (`Graph::run_after_layout`).
5. **outputs**: write bounds, scroll offsets and condition bits back to cells
   (`rx::sync_bounds`).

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

The graph holds the layout tree, the paint pipeline and the compositor.
Each subsystem has its own state struct and module:

| field | type | module |
|---|---|---|
| `pointer` | `Pointer`: hovered and pressed paths, position (`at`), drag | `events.rs` |
| `focus` | `Focus`: the focused element, where focus returns, modals | `graph/focus.rs` |
| `overlays` | `Overlays`: anchored elements, dismissal, screen-sized | `graph/overlays.rs` |
| `a11y` | `A11y`: reading order, live regions | `graph/a11y.rs` |
| `tools` | `Tools`: build sites, counted work | `graph.rs` |

The frame, the compositor and the input readers are in `graph/frame.rs`,
`graph/compositor.rs` and `graph/inputs.rs`.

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
| `root.rs` | the reactive root, handler queueing, `HostCell`, actions, `sync_bounds` |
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
  entry itself (`craft_reactive::Entry`): `cx[item]` reads it, tracking that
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

## Places for inputs (`reactive/src/lib.rs`: `Place`, `PlaceMut`, `Entry`, `Lens`)

Inputs bind to any place, not only to cells:

- a cell;
- a collection's entry (`Entry`);
- a part of either (`lens(entry, |i| &i.title, |i| &mut i.title)`).

A `Binding` covers the rest: its own cell (`Binding::own(false)`), or a
getter and a setter for values that need converting and settings kept
outside cells (`Switch::new(Binding::split(|cx| dark(cx), |_, on| env::set(env::Theme, if on { Theme::dark() } else { Theme::light() }.into())))`).
Every value-taking component accepts a place or a `Binding`
(`impl IntoBinding<'b, T>`).

