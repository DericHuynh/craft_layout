# Gaps against zgui

What zgui ([zortax/zgui](https://github.com/zortax/zgui) at `cf90477`, v0.1.0)
has that craft_ui lacks. Built from two code surveys, one of each framework,
cross-referenced item by item. Each item was checked against craft's tree
where a grep could settle it. The benchmark of the same inbox app in both
(`tests/bench_compare.rs`, `compare-zgui/`) adds the gaps it measured.

Each item names zgui's evidence (paths in the zgui repo), craft's state,
and the check that closes it. Items that already have a line in
`ROADMAP.md` point to it, and closing either closes both.

Where craft is ahead, nothing is listed. That covers scaling and memory on
lists, proofs, i18n, layout conformance, container queries and the
software renderer. The last section says why those are not gaps.

## 1. Measured in the benchmark

- [ ] **Hover hit testing scales with the list.** A pointer move between
  rows costs 0.027 ms at 1,000 mounted rows and 0.36 ms at 5,000 (13× for
  5× rows). zgui takes 0.018 and 0.034 ms. zgui translates its hit index
  on scroll and updates entries in place (`docs/performance.md:37-41`).
  Check: hover on 5,000 mounted rows within 2× of 1,000.
- [ ] **Threads buy nothing.** At 4 threads, craft is no faster on any op,
  and slower at 1,000 rows (mark 2.1 → 3.0 ms). zgui gains 10–25% on mark
  and filter from its separate style and layout pools
  (`crates/zgui-runtime/src/app.rs:609-663`). This is the same item as
  ROADMAP "Parallelism decided (Q, A6)".
- [ ] **Shared caches outlive the window.** A process's first 1,000-row
  window leaves about 9.5 MB live after it is dropped (text and glyph
  caches). Later windows reuse it. zgui frees to within 1 MB. Check: caches
  bounded, or dropped with the last window, and the bound documented.
- [ ] **Mount-all cost is still the weakest number.** Mount is 61 ms at
  1,000 rows and 345 ms at 5,000. That is 4× better than zgui but far from
  ROADMAP's target of 5 ms per 1,000 rows. Filter is 11.8 and 70 ms. This
  tracks ROADMAP "Fast mount-all lists" and "Mount cost".

## 2. Styling

- [ ] **Keyframe animations.** zgui has Stylo animations
  (`zgui-style::driver::animations`). craft has transitions only: `ui/src`
  has no "keyframe" anywhere. Check: a looping and a one-shot animation
  declared in a style, honouring reduced motion and checked by the frame
  checker.
- [ ] **Filters: blur, backdrop blur, blend modes, masks.** zgui has
  `filter`, `backdrop-filter`, `mix-blend-mode` and `clip-path`
  (`docs/parity.md`), drawn as isolated groups. craft's `Style` has none of
  these. Shadow blur is the only blur. Check: each effect on the gallery,
  composited and flat paints equal.
- [ ] **A CSS text input, for anyone who wants it.** zgui runs real CSS
  (Stylo: cascade, selectors, custom properties, `@property`, 179 of 250
  longhands). craft is typed builders by design (`STYLING.md`). The gap is
  only an import path: a stylesheet or `style!` string lowered to
  `StyleRefinement`, for porting designs. This is a decision, not a
  must-have. Check: decided and written down in STYLING.md.
- [ ] **Theme switch without an effect per element.** zgui changes theme
  with one custom-property write (`README.md:117-145`). craft runs one
  effect per token-styled element, which is PERFORMANCE.md P3. Check: a
  theme flip costs about the same at 100 and 10,000 styled elements.

## 3. Layout and text

- [ ] **Floats and inline formatting.** zgui supports floats and `clear`
  through cephal. craft rules them out of scope (`README.md:98`). Decide:
  in scope or not, and say so in LAYOUT.md.
- [ ] **Grid beyond 8 tracks.** craft caps grid at 8 tracks (PARITY.md);
  zgui does not. Check: a 12-column grid on the gallery.
- **Tables (neither has them).** Neither framework has CSS tables. Listed here because a
  data table is the common need; see the `DataTable` item in §6.
- [ ] **RTL beyond unit tests.** zgui shapes bidi and forces base direction
  (`crates/zgui-text-parley/src/lib.rs:60-79`). craft has bidi with isolates
  but gates RTL only in unit tests. This is ROADMAP "Right-to-left and input
  methods".
- [ ] **Colour fonts and a system font fallback.** zgui has colour glyphs
  (`zgui-text-parley/src/font/color.rs`) and system fonts through fontique.
  craft bundles Inter (Latin subset) and asks the host for fallback. Check:
  emoji and CJK on desktop without the app shipping fonts.

## 4. Platform

- [ ] **Desktop accessibility through AccessKit.** zgui projects nodes and
  diffs them into AccessKit on every backend (`crates/zgui-a11y/src/lib.rs`),
  with actions routed back as clicks. craft has no AccessKit; its tree
  reaches screen readers only through the web DOM mirror. Check: NVDA or
  Orca reads and operates the gallery on desktop. This joins ROADMAP
  "Accessibility gate".
- [ ] **Desktop clipboard.** zgui has text clipboard and Linux primary
  selection (`crates/zgui-platform-winit/src/cx.rs:386`). craft's
  `ui/desktop/src` has no clipboard, and `Platform::write_clipboard` does
  nothing by default. Check: copy, cut and paste in a text field on
  desktop.
- [ ] **Native Wayland: layer shell, popups, fractional scale, text-input.**
  zgui has its own Wayland backend (`crates/zgui-platform-wayland`). craft
  goes through winit only. Decide whether winit is enough; layer shell is
  the visible gap.
- **Drag out of the app (neither has it).** Neither has it: zgui declares
  `drag_source = false`. craft has in-app drag and OS file drops
  (`desktop/src/lib.rs:466`). Not a gap yet, but both lack it.
- [ ] **Incremental present.** zgui can run its own swap chain (Vulkan or
  DXGI dirty rectangles) and verify each frame
  (`docs/guide/renderer.md:66-74`). craft's wgpu host presents whole
  frames. Check: damage rectangles reach the compositor on desktop.
- [ ] **Custom window chrome (CSD).** zgui has CSD (`examples/csd.rs`).
  craft has `TitleBar` as a component but no host-side support. Check:
  undecorated window with drag, resize and window buttons from the gallery.
- [ ] **Images, SVG documents and embedded GPU surfaces.** zgui loads
  images and SVG files (usvg) and embeds app wgpu surfaces and shaders
  (`README.md:39-40`). craft has images by id and writes SVG, but does not
  read SVG files or host app shaders. Check: an SVG icon file and a wgpu
  viewport on a gallery page.

## 5. Programming model

- [ ] **A view macro, as an option.** zgui's `view!` reads like markup.
  craft is builders only. Builders are fine; the gap is reading big trees.
  Decide alongside ROADMAP "One element type".
- [ ] **Suspense and error boundaries as components.** zgui has
  `Suspense`/`Await`/`Transition` and `ErrorBoundary`
  (`crates/zgui-view/src/flow/mod.rs`). craft has `resource`, `is_pending`
  and `catch` but no component that shows fallback content. Check: one
  component each, used on the Async data page.
- [ ] **A background worker pool.** zgui has `background` and `blocking` on
  a pool, plus optional tokio (`docs/guide/async.md:9-15`). craft runs
  tasks only on the UI thread. Check: a CPU-heavy task off the UI thread on
  desktop, results posted back.
- [ ] **Stable toolchain.** zgui builds on stable 1.90 and checks it in CI.
  craft_planes needs nightly for Polonius. This is ROADMAP "Stable
  toolchain".

## 6. Components

craft has about 80 components and zgui about 60. These are zgui's that craft
lacks or has only in part (checked by name in `ui/src/rx/components`):

- [ ] **Data table**: sort, filter, select, resize columns, page, virtualize
  (`crates/zgui-ui/src/data_table`). craft's `Table` sorts; check the rest.
- [ ] **Multi-line text area** (`zgui-ui/src/textarea`). No text area found
  in craft's components; check `entry.rs`.
- [ ] **Drawer** (`zgui-ui/src/drawer`). craft's `Sheet` may cover it.
- [ ] **Navigation menu** (`zgui-ui/src/navigation_menu`).
- [ ] **Toggle group** (`zgui-ui/src/toggle_group`).
- [ ] **Aspect ratio box** (`zgui-ui/src/aspect_ratio`).
- [ ] **Card, Empty and Item as named parts**: craft builds them inline.
  Decide whether they earn a name.

## 7. Tooling

- [ ] **CI.** zgui's `cargo xtask ci` runs fmt, clippy in both profiles,
  build, tests, doc tests, rustdoc and doc checks, semver, layering rules,
  miri, ThreadSanitizer with a planted race, loom, an MSRV build and a wasm
  build (`xtask/src/ci.rs`, `.github/workflows/ci.yml`). craft has no
  `.github` at all. This is ROADMAP "CI"; add miri on craft_planes, whose
  ~300 `unsafe` sites have no confirmed clean run.
- [ ] **A performance budget gated on counters.** zgui gates on work
  counters and same-run ratios, not microseconds. `skips` requires every
  avoided-work counter to have a test proving it can move, and `growth`
  fails if a live table grows over 1,000 scroll ticks (`xtask/src/main.rs`).
  This is ROADMAP "Performance budget in CI"; add a growth gate, since that
  is how zgui's own memory growth would have been caught.
- [ ] **Devtools overlay.** zgui opens an inspector on F12 with box model,
  frame panel and timeline (`crates/zgui-devtools`). craft has the pieces
  (`Harness::inspect`, flashes, work counters) and no overlay. This is
  ROADMAP "Built-in devtools".
- [ ] **Profiling spans and allocation tags.** zgui has `zgui-profile`
  (phase spans, per-frame counters, allocation tags) and `mem-probe`
  (bytes per tag, per frame stage). craft has callgrind workloads and dhat
  tests but nothing that runs in the app. Check: a per-frame stage
  breakdown and bytes by stage, from the gallery.
- [ ] **A property census.** zgui generates `docs/parity.md` from probes, so
  every style property says whether it is implemented. craft's
  `API_INVENTORY.md` is hand-run. Check: a generated list of style
  properties with a test that each one changes a paint or a layout.
- [ ] **Oracles beyond paint.** zgui checks hit-test results and the
  rectangles given to accessibility and IME against a rebuilt window
  (`xtask/src/oracle`). craft's frame checker covers paint only. Check: the
  checker also compares hit targets and a11y bounds on the gallery fuzz.
- [ ] **Docs checked by the build.** zgui requires `missing_docs` and
  `undocumented_unsafe_blocks`, and `xtask docs` checks the guide. craft's
  docs drift: the craft survey found eight stale claims, among them
  `graph.rs:1-4`, `REACTIVE.md:11`, `ARCHITECTURE.md:119` and
  `STYLING.md §2`. This joins ROADMAP "One current architecture document".

## Not gaps

These were compared and craft is ahead or level. They are listed so nobody
reopens them.

- **Scaling, every mount-all op.** craft is 4–350× faster per op on the
  same inbox, at 1,000 and 5,000 mounted rows.
- **Memory.** zgui holds 6× more heap after mount and keeps about 10 MB per
  filter cycle. craft stays flat from 5 to 40 cycles (27.5 → 28.4 MB).
- **Windowed lists.** zgui's keyed window costs grow with the whole list:
  insert 133 ms and filter 2 s at 50,000 rows, against craft's 1.4 and
  2.6 ms. zgui's heap is only 1.3× craft's here.
- **Cold start.** 1.9 ms and 9.7 MB resident, against 6.0 ms and 19.4 MB.
- **Correctness.** craft has Verus proofs of incremental layout and repaint,
  plus the frame checker under fuzz. zgui has no proofs.
- **i18n.** zgui has none: no catalogs, and a hand-filled English calendar
  locale.
- **Container queries.** zgui rejects `@container` at parse time.
- **Layout conformance.** 5,062 of 6,604 Chrome fixtures, against zgui's 9
  converted tests.
- **Reach.** no_std core, a software renderer for microcontrollers, SVG
  output.
- **Scroll.** craft draws a wheel step in one frame (0.08 ms). zgui animates
  it over about 20 frames (2–5 ms in all). Smooth scrolling is a choice;
  if craft adds it, measure the tail.
