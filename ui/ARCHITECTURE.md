# craft_ui architecture

How the crate is put together, as of the 2026-12 rearchitecture. Each part
names the file to start reading from.

## Windows (`src/window.rs`)

A `Window` owns one window's state: its element graph, reactive root,
clock and timers, pointer and touch state, and window hooks. Several
windows can live on one thread, for example two OS windows or two
`Harness`es in one test. The one in use is *current*: `Window::enter`
saves the previous window's state and restores this one's. Each subsystem
does its own saving through a `save()`/`restore()` pair (`graph::save`,
`rx::save`, `events::save`, `tasks::save`).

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

Conditions are checked again only when a state bit, the layout or a
preference changed since the last pass (`Graph::condition_epoch`,
`condition::pref_epoch`).

## One interaction state (`src/condition.rs`, `src/rx/mount.rs`)

Hover, focus and pressed live only as the graph's state bits. An element's
`hover`, `focus` and `active` styles are conditions on those bits:
`Kind::OwnEnabled` for hover and pressed, which a disabled control does not
show, and `Kind::Own` for focus. They are evaluated with the other
conditions and come after them, so they take precedence. No per-element
state cells exist.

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
group alpha (`Open`). Clips, layers and transforms reach the backend
through `push` and `pop`. Two renderers are built on it:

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
| `context.rs`, `regions.rs` | context values; portals and regions |
| `components/` | the kit, one file per family: `button`, `display`, `forms`, `layout`, `menus`, `overlays` |

An `Element` keeps its common fields inline: kind, style, conditions,
handlers and children. Rarely set fields are grouped into boxed parts, made
on first use:

- `Semantics`: role, label, description, link, value, live region
- `Overlay`: anchor, dismissal, modality, inert
- `Scrolling`: scroll axes and offset cell
- `Drawing`: icon, image, canvas painter, styled text runs

`tests/element_size.rs` fails if `Element` grows past its current size
(784 bytes).
