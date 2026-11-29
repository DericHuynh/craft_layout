# craft_ui styling engine: research and design

Status: design, November 2026. Nothing here is implemented yet except where it says
"today".

This document does four things:
1. Records what people find hard about styling on the web, from surveys, the CSS
   Working Group's own list of mistakes, and the layout research of 2025–2026.
2. Lists what craft_ui's styling can and can't do today.
3. Sets principles from the two.
4. Proposes the engine, layer by layer, with a phased plan and how each phase is
   verified.

craft_ui isn't a browser. It has no stylesheets, selectors or cascade, so
interoperability, the problem people name most often, doesn't apply. The other
complaints are about the model itself, and those are the ones we design against.

---

## 1. What people want

### 1.1 What hurts (State of CSS 2026, free-text pain points)

| Area | Top answers, in order (answer counts) |
|---|---|
| Layout | Grid (193), browser vendor issues (106), Flexbox (100), element sizing (83), cognitive overload (83), positioning (66), responsive design (57), media queries (51) |
| Colors | Accessibility (152), theming (138), cognitive overload (97), browser vendor issues (81), wide-gamut colors (80) |
| Interactions | Animations (119), browser vendor issues (118), accessibility (41), carousels (40) |
| Shapes and graphics | Browser vendor issues (85), complex shapes (59), SVG (57) |
| General | Cognitive overload (86), browser vendor issues (79), tooling (52), maintenance (37) |

What the complaints say, in more detail (Brosset's reading of the 2025 and 2026 comments):

- **Grid:** hard to learn and verbose, with `justify-*` and `align-*` easily confused.
  - Common layouts are still hard: incomplete last rows, full-height scroll areas.
  - Wanted: wrapping like flexbox, a maximum column count, row and column
    selectors, and animating `fr` to `px`.
- **Flexbox:**
  - grow, shrink and basis are hard to reason about;
  - items shrink below their content, which needs the `min-width: 0` hack;
  - there's no per-line control or wrapped-row selector.
- **Sizing:** the largest layout pain point is *height*: filling the available space,
  chains of heights, and animating between fixed and auto.
- **Cognitive overload:** too many layout systems, properties and units.
- **Colors:**
  - contrast in dynamic contexts;
  - theming beyond light and dark;
  - relative color syntax is verbose;
  - OKLCH and out-of-gamut handling are hard.

### 1.2 What is missing

State of CSS 2026, ranked:
1. **mixins**;
2. **form control styling**;
3. **animations**, including transitions out of `display: none`;
4. **typography**: truncation and overflow control, text fit-to-width;
5. **layout**: masonry ("grid lanes"), grids that adapt like flexbox, content
   flowing between cells;
6. **control flow**.

Brosset's 2026 layout mini-survey, ranked by mentions:
1. **overflow and wrap detection** (about 12, far ahead);
2. regions;
3. exclusions;
4. **repositioning independent of the DOM**;
5. content-aware grid sizing;
6. page floats;
7. anchor-positioning extensions;
8. slot styling;
9. **text fit-to-width**;
10. **per-line flex-wrap control**;
11. **styling grid gaps and empty cells**.

### 1.3 What the CSS Working Group calls its mistakes

The defaults we should not repeat:
- Margins that collapse.
- `box-sizing` defaulting to `content-box`.
- `z-index` working only on positioned elements.
- `text-overflow` depending on `overflow`.
- Percentage heights that are undefined in auto contexts.
- Absolute replaced elements that don't stretch between opposite insets.
- Flexbox's tangle of `flex-basis` versus width.
- Alignment relative to `flex-flow` rather than to the writing mode.
- Two-axis values in inconsistent orders.

Its naming list says the same thing several ways: one concept should have one name.

### 1.4 What the other side does

- **StyleX** (Meta), now also used by Linear, removes the cascade:
  - each property's value is decided by plain last-one-wins merging;
  - the compiler handles specificity;
  - styles are colocated with components;
  - tokens are typed.
- **SwiftUI and Compose** go further: styling is an ordered chain of modifiers, each
  wrapping the last. That is unambiguous but surprising: padding before background
  differs from background before padding.

### 1.5 The wishes this design answers

What people want and the web finds hard:
1. Merging that can be predicted.
2. Reuse (mixins) and logic (conditions).
3. Sizes that need no hacks: heights, fill, intrinsic sizes.
4. Animating anything, including to and from auto, and in and out of existence.
5. Knowing when content overflows or wraps.
6. Controls styled entirely.
7. Colors that are accessible by construction, with themes beyond dark mode.
8. Typography that fits, balances and truncates.
9. Fewer concepts.

---

## 2. What craft_ui has today

**The model.** Builder methods named after Tailwind (1,955 of them in `style/styled.rs`)
record into a `StyleRefinement`.
- **Refinement:** a struct with one optional field per property; `refine` overlays
  another on top, field by field, last write wins.
- **Resolved style:** the element's `Style` is the default style refined, in order,
  by its base refinement, its reactive refinements and its state refinements.
  - Reactive refinements: `.reactive(|s| …)` and `.container_query(|bounds, s| …)`.
  - State refinements: focus, `group_hover`, hover, `group_active`, active.
- **Storage:** resolved styles are interned (`Rc<Style>`, with the 16 most recent
  shared).
- **Inheritance:** only text properties and opacity inherit.
- **Repaint:** what a style change invalidates is classed by `style_classes` (visual,
  inherited, visibility, radius, clip, z) and feeds the verified repaint machinery.

This is already StyleX's merging model, with no cascade. That's good, and we keep it.

| Area | Today | Gap |
|---|---|---|
| Merging | Last write wins per field; ordered state layers | None in the model; no way to see which call set a value |
| Reuse | Rust functions returning builders; `refine_style` | No named variant recipes (no CVA-style variants) |
| States | hover, active, focus, named group hover and active | No disabled, checked, selected, expanded, open, invalid, focus-visible, focus-within or placeholder styling; no "has" (parent by child state); no peer states |
| Conditions | `container_query(bounds)` | No named containers, no preference queries (dark, reduced motion, contrast, coarse pointer), no overflow or wrap queries |
| Units | px, fraction of parent, screen, auto, fit content | No rem or type scale, no min/max/clamp expressions, no ch or line units, no aspect-aware min sizes |
| Layout | Stack, wrap, grid with N equal columns, free placement; insets (both edges since `Pos::PixelsFromEnd`) | No grid track sizes, row spans, named areas, masonry or dense packing; no explicit flex basis or shrink; no `order` or reordering; no sticky; no per-line wrap control; no overflow or wrap signals |
| Color | Rgba plus theme tokens with alpha | No OKLCH or relative colors, no `mix` or `contrast_color`, no wide gamut, no contrast checks |
| Fill | Solid color, linear gradient | No radial or conic gradients, no images, no multiple backgrounds |
| Borders | Widths per side, one color, dashed, radius per corner | No per-side colors, no outline offset, no corner shapes |
| Shadow | One: y offset, blur, alpha | No x offset, spread, color or inset; no layering; no text shadow |
| Effects | Opacity, clip | No transforms, blur, backdrop blur, blend modes or masks |
| Motion | `cx.animated` memos (tween verified); spinner and shimmer | No transitions declared as properties, no enter/exit (in progress: `inert`), no animating to auto, no springs, no reduced-motion setting |
| Text | One family (Inter, others via `add_font`), size, leading, weight, italic, tracking, decoration, case, alignment, nowrap, single-line ellipsis | No font stacks or variable axes, no OpenType features, no line clamp, no balance or pretty wrapping, no fit-to-width, no text shadow, no rich runs |
| Forms | Every control is a craft_ui component, so styleable by construction | Fine; the gap is the state variants above |
| Tooling | `inspect` dumps an element | No provenance (which call set a property), no warnings for no-op styles |

The layout engine's own vocabulary limits several rows:
- `Size` is pixels, fraction, fill, fit content, auto or aspect ratio.
- Grid takes a column count or width.
- Children are placed free, stacked, wrapped, as blocks or in a grid.

By project rule, engine gaps get engine
changes with proofs, never UI workarounds.

---

## 3. Principles

Each principle answers a finding in section 1.

1. **No cascade. The last write wins, per property.** This is today's behavior and
   stays (StyleX; the CSS "mistakes"). No specificity and no source-order effects
   across components.
2. **Styles are values.**
   - Mixins are functions: `fn card(s: Div) -> Div`.
   - Logic is Rust `if` and `match`.
   - Variant recipes are data.

   The language provides the top two CSS wishes, so we add no syntax for them.
3. **One concept, one name, one default.**
   - Border-box everywhere.
   - No margin collapse: the engine's `Block` flow is never used for craft_ui
     elements, and we keep it that way.
   - `z_index` works on everything.
   - Truncation works without `overflow`.
   - Alignment uses logical start and end.
   - Two-axis values are always (x, y).
4. **States come from semantics.**
   - The accessibility states added for components (checked, selected, expanded,
     disabled, value) are also styling conditions. One source of truth: a checkbox
     can't look checked while announcing unchecked.
   - Interaction states (hover, pressed, focus, focus-visible, focus-within) come from
     the graph's state bits.
5. **Layout reports what it knows.** The engine knows when content overflows, which
   line each item wrapped to, and the measured size. Exposing these solves the top
   layout wish without JS-style measurement loops.
6. **Everything that changes can move, and reduced motion is global.**
   - Transitions are declared next to the property.
   - Elements enter and leave with transitions.
   - Sizes animate to and from fit content because the engine measures the target.
7. **Accessible colors by construction.**
   - `contrast_color(bg)` picks the foreground.
   - Themes are token tables, nestable per subtree.
   - A debug check flags text below its contrast target.
8. **Inspectable.** Every resolved property records which layer set it (base, state,
   reactive, container condition, transition). Debug builds warn about styles that do
   nothing, as `PixelsFromEnd` was made to stop silently happening.
9. **Names are keys, not strings.** Anything that names something (an element,
   group, container, grid area, token, font, action, message, icon, custom state or
   preference) is a value of a type the app or kit defines, usually an enum:
   - typos don't compile;
   - two libraries can't collide, because keys are told apart by type;
   - `match` works on them.

   Kit enums that apps match on, and that will grow, are declared with `open_enum!`:
   non-exhaustive by default, with an explicit exhaustive view for code that wants
   to break on upgrade. See 4.9.
10. **Constraints.**
   - `no_std` + `wasm32`.
   - Builder methods `#[inline(always)]`.
   - Per-element memory under 300 B: new state lives in side tables, only on the
     elements that use it.
   - Style changes keep feeding the verified invalidation classes.

---

## 4. Design

The engine has four layers. Each says which part of the system owns it.

### 4.1 Values: tokens, colors and lengths (`ui/src/style`)

**Tokens.**
- The theme today is a table of colors addressed by `Token(u16, alpha)` and looked up
  by name (`token_id("ring")`). Tokens become keys (4.9), one role per family: color,
  space, radius, shadow, type scale, font and motion (duration and easing):
  - the kit declares `open_enum! { pub enum ColorToken { Primary, Ring, Border, … } }`;
  - an app adds its own family members, `enum Brand { Accent, Hero }` with
    `impl TokenKey<Color> for Brand {}`;
  - a theme maps keys of any type to values, and lookups never use strings;
  - names appear only when a theme is imported from or exported to a file.
- A builder taking a token stores the token, not its value, so a theme switch
  restyles without rebuilding, as colors already do.
- `theme_scope` nests themes per subtree. It becomes the way to theme beyond dark and
  light: high contrast, brand, density.

**Colors.**
- Store OKLCH internally for tokens and derived colors.
- Operations: `lighten`, `darken`, `alpha`, `mix(other, t)`, `contrast_color()`
  (WCAG-aware choice between two candidates), `in_gamut()`.
- Derived colors resolve at style resolution, so they follow the theme.
- Output stays sRGB for the 2D canvas; the wgpu path can later render display-p3.

**Lengths.** A small typed expression:

```text
px(n) | rel(f) | rem(n) | screen
min(a, b) | max(a, b) | clamp(lo, v, hi) | a + b | a * k
fit | fill | auto | min_content | max_content
```

- Units are checked by the type: `px + rel` is fine, and lengths can't be multiplied
  by each other. This removes the `calc()` unit complaints.
- `rem` resolves against the theme's type scale, whose steps are a token family
  (`TypeScale::Sm`, …).
- `min_content` and `max_content` are engine queries.
- `min`, `max` and `clamp` need engine support for sizes that depend on the parent: a
  new `Size` form, proved like the others (phase G).

### 4.2 Conditions: states, queries and variants (`ui/src/style`, `ui/src/graph`)

`Styled` gains one general method; the current named ones become sugar over it:

```rust
div().when_state(State::Checked, |s| s.bg(colors().primary))
     .when_state(State::FocusVisible, |s| s.ring_2())
     .when_state(State::group(Hover::Card, State::Hover), |s| s.opacity(1.0))
     .when(Pref::ReducedMotion, |s| s.transition_none())
     .when(Density::Compact, |s| s.h_7())                    // an app's own preference
     .when(Containers::Sidebar.width_below(px(240.0)), |s| s.hidden())
```

Every condition is a key or is built from keys (4.9):

- **`State`:** the kit's `open_enum!` of states from the graph's state bits and
  semantics: hover, pressed, focus, focus-visible, focus-within, disabled, checked,
  indeterminate, selected, expanded, open, invalid, placeholder-shown, dragging.
  - Combinators: `State::group(G, s)`, `State::peer(P, s)` and `State::has(s)`, where
    `G: GroupKey` and `P: PeerKey` are app enums, not strings.
  - `has(s)`: the element is in that state, or any descendant is. The graph computes
    it incrementally from child bits, so it's the `:has()` people love, restricted to
    states so it stays cheap.
  - Apps add their own states (`enum Drop { Over }` with `impl StateKey for Drop {}`),
    set on an element from a signal: `.state(Drop::Over, hovering)`.
- **Preferences:** the kit's `open_enum! Pref { Dark, ReducedMotion, HighContrast,
  CoarsePointer, Print }`, set by the host (on the web, from media queries). Apps
  add their own `PrefKey` enums and set them, as the gallery's density setting would
  be.
- **Containers:** `C: ContainerKey` marks an element as a named container
  (`.container(Containers::Sidebar)`). Conditions ask about the nearest container of
  that key, or the nearest container of any key. This generalizes `container_query`
  without a closure.
- **Layout facts:** `Overflowing(axis)`, `Wrapped` (on a wrap child, its line index is
  greater than 0), `FirstInLine`, `LastInLine`, `Line(n)`. Section 4.3 gives their
  source.

**Resolution order** is fixed and documented, last wins:
1. default;
2. base;
3. variant recipes;
4. conditions, in declaration order;
5. reactive closures;
6. transitions (interpolated values).

Today's order is base, reactive, then the five state layers. The two differ in where
reactive closures fall relative to the state layers; deciding that is part of
phase E. Every resolved property records its layer (principle 8).

**Variant recipes, injected.** A component's look, for every combination of its
options, comes from outside the component (inversion of control):

```rust
pub trait Styleable: 'static {
    type Options;                                  // variant, size, flags
    type Default: Recipe<Self> + Default;          // the kit's look
}

pub trait Recipe<C: Styleable + ?Sized>: 'static {
    fn style(&self, options: &C::Options, s: StyleRefinement) -> StyleRefinement;
}
```

How the parts fit:
- **The component** asks `recipe::<C>(cx)` for its look. Its own rules are only "when
  to ask": it passes its options, then applies the caller's styles last.
- **The default recipe** is ordinary Rust. A `match` on the options gives the
  every-variant-has-a-row check at compile time; a tuple `match` gives compound
  rules; statement order is the precedence.
- **An app** implements `Recipe<Button>` for its own type and installs it with
  `cx.provide_recipe::<Button>(BrandButton)`, at the root or for a subtree.
  `recipe::<C>` falls back to `C::Default` when none is provided.
- **Decorating:** an implementation can call `KitButton.style(o, s)` and change only
  what it wants.

The cost is one dynamic call per component mount (not per frame); the result is a
plain refinement.

The option enums (`ButtonVariant`, `Size`, …) are declared with `open_enum!`, so a
recipe outside the crate chooses how strict to be:
- **The usual way:** `match` the option and end with `_ => KitButton.style(o, s)`.
  New kit variants then fall back to the kit's look.
- **A complete design system:** `match o.variant.as_exhaustive()`, so a new kit
  variant stops the build until the design system styles it.

**Storage.** Conditions are stored once per *style*, not per element:
- An interned `Style` becomes `{ base: Rc<Resolved>, layers: Rc<[(Condition, Refinement)]> }`.
- The element keeps its condition bits.
- Resolution is cached per (style, bits); the cache is the current interner keyed by
  bits.

### 4.3 Layout (craft_layout, with proofs)

Ordered by demand and fit. Each adds to `LayoutParams` or `ChildrenLayout`, with
spec/exec duals in the verified placement or sizing code, as `Pos::PixelsFromEnd`
did.

1. **Overflow and wrap facts** (wish #1).
   - The engine already computes each wrap child's line and each container's content
     extent.
   - Publish both as cheap per-node outputs: `overflowing: [bool; 2]`, `line: u32`,
     `first_in_line`, `last_in_line`.
   - They feed `Overflowing`, `Wrapped` and so on through the existing bounds-notify
     path. Their depth rule bounds feedback, and since this session it reports a loop
     only after it persists for 3 frames.
   - This enables "+3 more" badges and collapsing toolbars without measurement code.
2. **Explicit flex sizing.**
   - `basis` and `shrink` per item.
   - `min_content` as an explicit floor: today's row items shrink to nothing, which
     is the documented choice instead of CSS's `min-width: auto` trap. Keep that
     default and make the floor opt-in.
   - This fixes the "items shrink below content" complaint without the hack.
3. **Grid templates.**
   - Track lists (`px`, `fr`, `fit`, `minmax`, `repeat(auto-fill, minmax)`), row and
     column spans, named areas, and `grid-flow: dense`.
   - Areas are `AreaKey` values, not CSS's strings: the template places
     `Area::Header`, and a child takes `.grid_area(Area::Header)`.
   - Lanes (masonry, the top layout feature request) as a grid mode: items go to the
     shortest lane.
   - The current `Count(n)` and `Width(w)` become sugar.
   - `max_columns` with wrapping: grids that "adapt like flexbox", which people asked
     for.
4. **Per-line wrap control.** `wrap_balance` (lines of similar length, like
   `text-wrap: balance` but for items) and `last_line: Start | Center | Stretch`
   (the incomplete-last-row complaint).
5. **Order.** `order(i)` and grid-area placement move items independently of the tree
   (wish #4). Reading and Tab order keep tree order unless `reading_order: Visual` is
   set. This is accessibility-preserving by default, a trap the web is still
   specifying around.
6. **Sticky** within the nearest scroll container. Scrolling is a placement offset,
   so it costs nothing at layout.
7. **Fill everywhere.** `fill` on the cross axis in any container, so heights chain
   without the percentage-height problem. Already true for stack children; extend
   it to grid and wrap lines.

Out of scope: regions, exclusions and page floats. They're rarely needed in app UIs
and large to verify.

### 4.4 Paint (`ui/src/paint`, both renderers)

- **Transforms:** `translate`, `scale`, `rotate` and `transform_origin`, at paint
  time.
  - They don't affect layout.
  - Hit testing and the accessibility bounds apply the inverse and forward matrix.
  - A new scene op pushes and pops a transform. In Canvas2D it's `setTransform`; in
    Vello, `push_layer` with a transform.
  - This is what makes enter and exit motion cheap.
- **Shadows:**
  - a list of `{x, y, blur, spread, color, inset}`;
  - Vello has blurred rounded rectangles;
  - Canvas2D uses `shadowBlur` per shadow (inset by clipping).
- **Fills:**
  - radial and conic gradients;
  - images (`Fill::Image(handle, fit)`);
  - several layers per element.
- **Borders:** a color per side; outline with offset; per-corner radius stays.
- **Effects:**
  - `blur(r)` through a layer (Vello);
  - backdrop blur on wgpu only, with a solid fallback in 2D;
  - blend modes (Vello `Mix`, Canvas2D `globalCompositeOperation`).

The paint parity test compares the Canvas2D and GPU renderers on the same scene (the
gallery render test pattern).

`PaintOp` and `PathCommand` are `open_enum!`s, and this phase adds several ops.
Renderers are the case the exhaustive view exists for: the Vello painter (`ui/gpu`)
matches `op.as_exhaustive()`, so a new op can't ship until the GPU renderer draws
it. The JS renderer has its own op table, checked by the parity test instead.

### 4.5 Text (`ui/src/text`)

- **Fonts:** font stacks with fallback by script, variable axes (`wght`, `wdth`,
  `opsz`), and OpenType features (`tnum`, `ss01`, …). harfrust already supports them;
  the style plumbs them through.
  - Families are keys, not names: an app's `enum Font { Body, Mono, Display }` is a
    token family the theme maps to font data and fallbacks, used as
    `.font(Font::Mono)`.
  - Features and axes are an `open_enum!` of the common ones (`Feature::TabularNums`,
    `Axis::Weight`), plus a `tag!("ss01")` escape, checked at compile time to be four
    ASCII characters.
- **Wrapping:**
  - `wrap: balance | pretty` (balance: equalize line lengths; pretty: avoid short
    last lines);
  - `line_clamp(n)` with an ellipsis;
  - `truncate: start | middle | end` (middle truncation is how file paths are shown).
- **`fit_text(min, max)`:** the font size that makes the text fill its width, solved
  by the text measurer as a monotone search. This is the 2026 typography wish.
- **Rich runs:** `text_spans` with per-run color, weight and decoration, shaped
  together.
- **Text shadow:** through the shadow list.

### 4.6 Motion (`ui/src/animate`, `ui/src/graph`)

- **Transitions as declarations:**

  ```rust
  div().transition(Props::OPACITY | Props::COLORS | Props::TRANSFORM | Props::SIZE, motion::standard())
  ```

  When a resolved property in that set changes, the graph interpolates from its
  current value over the motion's duration with the verified `tween`:
  - one side-table entry per element that is moving;
  - nothing per frame for elements that are still.
- **Enter and exit:**
  - `presence(when, …)` keeps content mounted while it leaves, marks it
    `inert`, and returns focus at once. The inert part is implemented, uncommitted,
    in this session.
  - `.enter(|s| s.opacity(0.0).translate_y(px(8.0)))` and `.exit(…)` give the start
    and end styles; transitions run between them and the resolved style.
- **Sizes to and from fit:** a `SIZE` transition between `fit` and pixels uses the
  engine's measured fit size as the endpoint. This is what `interpolate-size` and
  `calc-size()` do in CSS, which people list as a favorite yet can't rely on across
  browsers.
- **Springs:** `motion::spring(stiffness, damping)` alongside eased durations,
  interruptible from the current velocity.
- **Motion tokens:** `motion::standard()` and the like are motion-token keys
  (`Motion::Standard`, `Motion::Emphasized`, an app's own), resolved by the theme. A
  theme, or reduced motion, retunes every transition at once.
- **Reduced motion:** a global preference (`Pref::ReducedMotion`, set by the host)
  turns every duration to 0 except opacity, which keeps a short fade.

### 4.7 Tooling

- **Provenance:** `Harness::inspect` gains per-property provenance, for example
  `bg: ColorToken::Primary (variant ButtonVariant::Primary)` or `opacity: 0.4
  (transition Motion::Standard, 120/200 ms)`. Keys print through `Debug`, so the
  inspector shows the app's own names; element ids show as paths
  (`AppId::EditDialog/Part::Close`).
- **The inspector header.** Each element in `Harness::inspect` (and the browser's
  Alt+Shift+click inspector, which shares the function) starts with what assistive
  technology sees, then today's layout and style details:

  ```text
  Page::Issues / Issues::Row(IssueId(42))                    row (no role)
    └ checkbox AppMessage::Issues(IssueMsg::Done)  [checked: false]  name from: message
      target: within(issues(Issues::Row(IssueId(42)))).click(Role::Checkbox.named(IssueMsg::Done))
  ```

  - **Role:** the computed role, including implicit ones (a focusable clickable
    element is a button), not only a declared one.
  - **Name and its source:** message, `aria_label`, text content, tooltip or
    placeholder.
  - **States.**
  - **Target:** what a test writes to reach the element: its id path, or else the
    nearest named ancestor plus role and name (`.nth(i)` when siblings share both).
    This replaces bracketed structural indexes.
  - **Warning:** an interactive element with no accessible name is flagged.
- **No-op warnings** (debug builds only):
  - `grid_cols` without `grid`;
  - `gap` on a free-placement container;
  - end insets on non-absolute elements;
  - text below its contrast target.

  Each warns once per call site.
- **The differential harness** (`ui/difftest`) is the regression gate for every
  phase. It compares the accessibility tree and a scene digest after settling, across
  seeds, against a baseline build. It was built in this session and validated: it
  catches a planted bug in 7 of 8 seeds.

### 4.8 Injection points: what the host and the app supply

The same inversion as recipes, applied to every place where a component today
hard-codes a decision that belongs to someone else. Each has a default, so nothing is
required.

| Abstraction | Supplied by | Replaces | Default |
|---|---|---|---|
| `Recipe<C>` per component | App or design system, via context, per subtree | Styles hard-coded in all 25 components. Also the focus ring (`view/element.rs:305`: a 2 px ring decided in the element builder) and overlay surfaces (dialog, sheet, popover, menu, select and toast each restyle the panel) via `Recipe<FocusIndicator>` and `Recipe<Surface>`. Toast layout via `Recipe<Toast>`. | The kit's current look |
| `Strings<M: Message>` | App, via context, per message type | English compiled into components: "Close", "OK", "Cancel", "Previous", "Next", "Page {n}", "Pagination", "Breadcrumb", "Select…", "Search…", "No matches". Also icon-only buttons named from the icon enum ("Chevron down"). Components ask for `KitMessage::Close`, `KitMessage::Page(n)`, …, an `open_enum!`. | `English`. A translation `match`es: `_ => English.text(m)` to translate part, or `.as_exhaustive()` to be told when the kit adds a message. An app's own messages are its own `Message` enum, translated the same way. |
| Keymap | App, via context, per subtree | Shortcuts that are only displayed (`MenuItem::shortcut("F2")` doesn't run Rename) and the kit's fixed keys (Escape closes, arrows move) | The kit's bindings of `KitAction` (`Dismiss`, `Confirm`, `Next`, …); apps rebind them and bind their own `Action` enums. Menus and tooltips display the bound shortcut, read from the keymap. |
| `Platform` | Host, once at start | **Done:** `Link` recorded URLs in a thread-local that no host read, so links never opened. Now: `Platform::open_url`. Still to move here: key-label style (`Kbd` shows ⌘⌃⌥ on every OS) and, later, system fonts. | `Requests`, a queue the web host drains inside the input event and the harness reads |
| `Icon` trait | App: any type implementing it | `IconName::path`, one compiled-in icon set | `IconName` (an `open_enum!`) implements it. An app adds `enum AppIcon { Logo }` with its own paths, and components take `impl Icon`. Restyling the kit's icons wholesale is an `IconSet` in context mapping `IconName` to paths. |
| Builder closures (per instance, not context) | The call site | `Select` filtering hard-wired to `to_lowercase().contains`; items rendered only through `Display`; the toaster's fixed corner, limit of 5 and 5 s autohide | Today's behavior |
| Motion tokens (data, not a trait) | Theme | `TOOLTIP_DELAY = 500.0`, toast timings, enter/exit durations | Today's values; reduced motion applies to all |

These already work this way:
- theme colors (token data in context);
- the clock (the host pushes time);
- flush scheduling (an injected callback);
- clipboard and input methods (host-driven);
- rendering (the `Scene` data boundary);
- warnings (a pull API).

### 4.9 Keys: names as closed enums in open sets

Names (ids, groups, containers, areas, tokens, fonts, states, preferences, actions,
messages, notification ids) are values of types the app or kit defines. They are
not strings. Values with rules of their own (URLs, image sources, shortcuts) are
newtypes. Both replace the strings listed at the end of this section.

**The traits.**

```rust
/// Anything that names something: blanket-implemented for every small `'static`
/// type with equality, hashing and debug output.
pub trait Name: Clone + Eq + Hash + Debug + 'static {}
impl<T: Clone + Eq + Hash + Debug + 'static> Name for T {}

// The roles a name plays. A type opts in to each, so an id can't be used as a
// group by mistake.
pub trait IdKey: Name {}
pub trait GroupKey: Name {}
pub trait PeerKey: Name {}
pub trait ContainerKey: Name {}
pub trait AreaKey: Name {}
pub trait StateKey: Name {}
pub trait PrefKey: Name {}
pub trait TokenKey<V>: Name {}        // V: the family's value type (Color, f32, Font, Motion, …)
pub trait NotificationKey: Name {}
pub trait Action: Name {}
pub trait Message: Name {}
```

The base trait is `Name` rather than `Key` because `craft_ui::events::Key` is the
keyboard key.

**Storage.**
- The graph interns each name as `(TypeId, value)` in a table (`hashbrown`, already a
  dependency; `TypeId` is in `core`). Elements store 4-byte handles.
- Equality is the type plus the value, so `KitGroup::Row` and `MyGroup::Row` differ.
  Two libraries can't collide.
- Interning costs one hash per name per mount; comparing two names is an integer
  comparison.
- Variants that carry data (`AppId::Row(42)`) work.

**Ids compose by path.** An element's `Id` is a path of names: the app's name for a
component, then the kit's names for its parts.

```rust
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum AppId { Save, EditDialog, Row(u32) }
impl IdKey for AppId {}

open_enum! { pub enum Part { Close, Ok, Cancel, Trigger, List, Search, Item(u32), Page(u32) } }

Dialog::new(AppId::EditDialog, open)        // its close button is AppId::EditDialog / Part::Close
list.on_click_within(|id: &Id| match (id.get::<AppId>(), id.get::<Part>()) {
    (Some(AppId::Row(n)), _) => select(*n),
    (Some(AppId::EditDialog), Some(Part::Close)) => log_close(),
    _ => {}
});
app.click(Id::from(AppId::EditDialog).child(Part::Close));   // tests
```

What this changes:
- **No more formatted ids.** The 11 `format!("{id}-close")` sites go away: no
  allocation, no collisions.
- **Duplicates are caught:** debug builds warn when two live elements share an id.
- **Components take ids as `impl IdKey`**, optional per open question 1.
- **Features don't know where they're mounted.** `id_scope(Page::Issues, view)`
  prefixes every id inside it, so feature modules compose without knowing each
  other's ids. `ID_EXAMPLES.md` shows this in a mock app, with ids required and
  optional.

**Composition by wrapping.** An app that wants one type to match over several
sources wraps them, with `From` impls:

```rust
enum AppAction { Edit(Edit), Kit(KitAction), Quit }
```

Names stay distinct by type, so wrapping is the app's choice of how to organize its
own handling. The framework never requires it.

**`open_enum!` for the kit's public enums.** One `macro_rules!` declaration emits:
- the public `#[non_exhaustive]` enum, which is the type used as a name;
- `exhaustive::T` and `exhaustive::TRef<'_>`, views for matching;
- `into_exhaustive` and `as_exhaustive`, and the `From` impl.

The rules:
- The `From` impl is itself a `match` inside the kit, so the views can't drift.
- The views implement no role traits, so they can never be used as names.
- The `exhaustive` module is documented as exempt from semver: matching on it opts
  in to breaking when the kit adds variants.

The app's own enums are plain, exhaustive enums; the app owns them.

A Cargo feature that removes `#[non_exhaustive]` was considered and rejected. Cargo
unifies features across the dependency graph, so any dependency could switch it on
for everyone. Every crate with `_ =>` arms would then get `unreachable_patterns`
warnings, which fail `-D warnings` builds. A `--cfg craft_exhaustive` flag set by
the binary's builder avoids the first problem but not the second, so it is at most
a documented escape hatch.

**Which enums.** Kit enums that apps match on and that will grow use `open_enum!`.
Those that are stable, or internal, stay plain.

| `open_enum!` | Stays plain |
|---|---|
| **Meaning:** `a11y::Role`, `a11y::State`, `events::Key` (it just grew `F(n)` and `ContextMenu`), `MouseButton` | `Equals`, `Prop` (reactive plumbing) |
| **Components:** `ButtonVariant`, `AlertVariant`, `TabVariant`, `GroupBoxVariant`, `DescriptionLayout`, `Size`, `CloseReason`, `ToastTransitionStatus` | `PaginationItem` (`Page` or `Ellipsis`, complete by definition) |
| **Placement:** `graph::Placement`, and the sheet's edge. Today that is a second enum also named `Placement`; it becomes `Edge`. | `Target` (`#[non_exhaustive]` only; it is a test helper) |
| **Style values:** `Length`, `Display`, `Direction`, `Justify`, `Align`, `Position`, `Inset`, `MarginValue`, `TextAlign`, `Decoration`, `Transform`, `LineHeight`, `Background`, `Fill`, `Color` (all of these grow in sections 4.1–4.5) | `Op`, the refinement record (made crate-private; builders are the API) |
| **Paint:** `PaintOp`, `PathCommand` (the GPU renderer matches the exhaustive view, see 4.4) | `routing::Pointer` (internal) |
| **New:** `Part`, `KitAction`, `KitMessage`, `ColorToken` and the other token families, `Pref`, `Feature`, `Axis`, `IconName` | |

**Strings replaced.**

| Today | Problem | Becomes |
|---|---|---|
| **Element ids.** `.id(impl Into<Text>)`; 19 components take `new(id)`; 11 sites derive child ids with `format!` on every mount | An allocation per derived id per mount; collisions; no duplicate check; a 16-byte string per element; linear string lookups | `Id`: a path of `IdKey` names, interned (4 bytes per element), with indexed lookup |
| **Group names.** `.group("card")`, `.group_hover("card", …)` | A misspelled group silently never matches | `GroupKey` enums, as `State::group(Hover::Card, …)` |
| **Theme tokens.** `token_id("ring")` searches the token-name table linearly, inside style resolution, for every keyboard-focused element; `Color::Token(u16, f32)` | A misspelled token silently gives no ring; a raw `u16` can name nothing | `TokenKey` families (`ColorToken::Ring`), so style resolution has no string search |
| **Key combinations.** `Kbd::new("cmd-enter")`, `MenuItem::shortcut("F2")`, `Tooltip::key_binding(…)` parse strings when they render | Unknown names render uppercased instead of failing; shortcuts are display-only | `Shortcut`, a newtype built from the event types (`Shortcut::new(Key::F(2))`, `Shortcut::primary(Key::Char('s')).shift()`; "primary" is Cmd on macOS and Ctrl elsewhere), with `shortcut!("mod-shift-s")` checked at compile time. Bound to `Action`s in the keymap and displayed from there. |
| **Notification ids.** `Notification::id(String)` | A free string for what is a key | `NotificationKey` names |
| **URLs.** `Link::href(Text)` goes straight to `Platform::open_url` | User content could open `javascript:` or `file:` URLs | `Url`, a newtype: the scheme is parsed; `https`, `http` and `mailto` are allowed by default; anything else is an explicit opt-in |
| **Image sources.** `src(Text)` | Path, URL and asset all look the same | `ImageSource`, a newtype (asset handle or `Url`) |
| **Container query names** (planned in 4.2), **grid areas** (4.3), **font families** (4.5) | Would have been strings, as in CSS | `ContainerKey`, `AreaKey`, `TokenKey<Font>` |

Free text stays text: labels, placeholders, descriptions. The localizable ones
become `Message`s.

### 4.10 Headless identity: the typed semantic tree

An element's **headless identity** is its id path, its role, its label and its
states. It is the same in every locale and needs no rendering. One public type
carries it, for the codebase and for scripts:

```rust
pub struct Semantic<M> {
    pub id: Option<Id>,
    pub role: Role,                 // open_enum!
    pub label: Label<M>,
    pub states: States,             // checked, selected, expanded, disabled, value
    pub children: Vec<Semantic<M>>,
}
```

**Messages form a hierarchy.** Each feature declares its messages with `messages!`
(`macro_rules!`). That emits the enum, `Name` and a stable `encode`/`decode` built
from variant names and arguments (not `Debug`, whose format is not a contract).
`NAMESPACE` defaults to the type name and can be overridden. The app's root enum
composes them, `enum AppMessage { Kit(KitMessage), Issues(IssueMsg), … }`, and
decodes by trying each child's namespace.

**The label** is typed as far as it can be, using the same public/exhaustive pattern
as `open_enum!`, with a fallible conversion, because the other part has no typed form:

```rust
#[non_exhaustive]
pub enum Label<M> {
    Message(M),            // matched: the hierarchy
    Text(String),          // free text: user data, or a literal that never went through a message
    Unknown(MessageKey),   // a key this build does not know (script and app versions differ)
    None,
}
pub mod exhaustive { pub enum Label<M> { Message(M), None } }
impl<M> Label<M> { pub fn try_into_exhaustive(self) -> Result<exhaustive::Label<M>, Untyped> { … } }
```

The public enum is non-exhaustive across versions, not only within the crate: a
script built against an older app sees `Unknown`, not a wrong match.

**Two transports, one API.**
- **In-process** (the codebase, Rust tests, the inspector): `app.semantics::<AppMessage>()`.
  - When text comes from a message, the graph records the message key next to the
    element: one interned 4-byte handle, like ids.
  - Labels come back as `Label::Message` with no strings parsed, in any active locale.
  - Rust tests target typed keys: `Role::Button.named(KitMessage::Close)` resolves
    through the active locale.
- **Out-of-process** (typed Rust scripts): a `craft_ui_script` crate drives the web
  build over CDP, or the desktop runner over a socket.
  - It runs the app in the **identity locale**, where every message's text is its
    encoded key (`⟦KitMessage::Page(3)⟧`) and dates and numbers use canonical
    formats.
  - It decodes the accessibility tree with `AppMessage::decode` into the same
    `Semantic<AppMessage>`.
  - Script code and app code share functions such as `fn new_issue_button(tree:
    &Semantic<AppMessage>)`.

**Two side uses of the identity locale:**
- **Finding literals.** In the identity locale, visible text without `⟦ ⟧` never
  went through a message. The inspector and a gallery test list them.
- **A pseudo-locale for layout.** A sibling locale, accented and about 40% longer
  (`[Ćĺôšé ~~~~]`), tests layout under translation. It uses the same mechanism.

Neither locale is ever a default. A windowed host logs a warning when one is
active, since screen readers would read keys.

`Semantic` supersedes today's `A11yNode` list. The browser's accessibility mirror
and the JSON export are produced from it, with labels rendered through the active
locale.

---

## 5. Plan

One plan for the styling engine, the injection points and the keys. The
**Gate** column must hold before the next phase starts. Every phase also keeps these
green:
- all `ui/` suites and the gallery tests;
- the `no_std` + wasm32 build;
- the differential harness against the previous phase's baseline copy (`ui/difftest`,
  20 seeds × 150 steps). Equal is required unless the phase changes behavior on
  purpose; every expected difference is listed in the phase's notes.

| Phase | Contents | Gate |
|---|---|---|
| **A. Correctness fixes** | **Done:** `Platform::open_url`, wired to the web host (inside the input event) and the desktop runner; links are now focusable and follow Enter, as in browsers. **Next:** the `Url` newtype and its scheme check | GPUI's link tests (ported: 4 pass); a test that a `javascript:` href does not reach the platform |
| **B. Keys** | `open_enum!` and the existing public enums converted (the table in 4.9, including renaming the sheet's `Placement` to `Edge`). The `Name` and role traits and the interning table. `Id` paths and `Part` through `Div`, all components and `Harness` (every `format!` id site removed, duplicate warning). `GroupKey` and `PeerKey` in place of group strings. `ColorToken` keys in place of `token_id`. `Shortcut`, `Action`, `KitAction` and the keymap (shortcuts fire; menus display bindings). `NotificationKey`. The message handle on elements, `Semantic<M>` and `Label<M>` (replacing the `A11yNode` list), typed harness targets (`within`, `Role::X.named(key)`), and the inspector header. The theme's string API becomes keys. Wire codes for `Key`, `PaintOp` and `PathCommand` come from their enums (a generated JS table, or a test comparing them). One `Input`/`Target` vocabulary shared by `Harness`, the desktop runner, `ui/difftest` and the CDP scripts. | Per-element memory measured on wasm32 (expected to shrink: 4-byte handles instead of strings); difftest equal; a test that F2 runs Rename and that rebinding `KitAction::Dismiss` changes what closes a dialog; the `ui/gpu` painter matching `PaintOp::as_exhaustive()` |
| **C. Motion (was Phase 0)** | Finish `presence` (`inert` is done); reduced-motion preference; enter and exit for dialog, sheet, popover, menu, select and toast; motion tokens replace the timing constants | GPUI's dialog-entrance tests; difftest equal after settling |
| **D. Recipes, messages and state** | One pass per component, so each changes once: its look becomes a `Recipe`; its value a `Model` (`IntoModel<'a, T>`); its selection typed values instead of indices (tabs, radio group, accordion); its events the one callback vocabulary. `Styleable`/`Recipe`, `provide_recipe`; port `Button` first, then every component; `Recipe<Surface>`, `Recipe<FocusIndicator>`, `Recipe<Toast>`. `messages!`, `KitMessage` and `Strings<M>` with `English`; the identity locale and the pseudo-locale. `craft_ui_script` (CDP and desktop transports) right after. The `Icon` trait and `IconSet`. Required labels for icon-only buttons. Token families beyond color (space, radius, type scale, font, motion) as `TokenKey`s. | Difftest equal (same look, now injected); a test app overriding `Button` and `Strings` per subtree; a French `Strings<KitMessage>` written with `as_exhaustive()`, so it is complete; the gallery in the identity locale with no un-wrapped literal; a `craft_ui_script` script and a Rust test sharing one lookup function; a recipe written both ways (fallback and exhaustive); a settings page whose tabs are an app enum matched exhaustively; the same component used with a `Signal`, a `Store` field and `controlled(…)`. A design spike, not a gate: context keyed by marker types with lifetime-generic values (§7). |
| **E. Conditions** | `when_state` over graph and semantic states, `State::has`, `State::group` and `State::peer` with keys; `Pref` and app `PrefKey`s; app `StateKey`s; `ContainerKey` containers; documented resolution order with provenance; existing hover/active/focus/group builders become sugar | A unit test per condition; difftest equal; `Div` size unchanged; the gallery's density setting moved to a `PrefKey` |
| **F. Paint** | Transforms (with hit testing), shadow lists, radial and conic gradients, per-side border colors, outline offset; declared transitions | Renderer parity test (Canvas2D against GPU); hit-test proofs updated (the transform is part of `inside`) |
| **G. Engine I** | Overflow and wrap facts, basis and shrink, `min_content` floors, min/max/clamp sizes | Verus spec/exec duals for each new form, full `view.rs` runs in both configurations; golden 0 mismatches; conformance runner |
| **H. Engine II** | Grid templates, spans, areas, lanes (masonry), per-line wrap balance, order, sticky | As G; conformance score for grid fixtures |
| **I. Text** | Stacks, axes, features, balance and pretty, line clamp, middle truncation, fit-to-width, rich runs; platform system fonts | Text unit tests; glyph-placement identity across targets |
| **J. Colors** | OKLCH tokens, `mix`, `contrast_color`, contrast check; typed token families | Reference conversion tests; contrast check over the gallery in both themes |

**Why this order:**
- **A** fixes behavior that's wrong today.
- **B** comes before D and E because recipes, messages, groups and conditions are
  all keyed by names; converting later would mean touching every component twice.
  It is also where the shortcuts start to work, since they need `Action` names.
- **C** completes work already started.
- **D** is the largest API change, done once on top of keys.
- **G–H** are the verified engine work and can proceed in parallel with **F** and
  **I**.

The remaining components (table, tree, sidebar, inputs, …) are built after **D**, so
each is written once against recipes, messages, keys and actions.

## 6. Open questions

Decided:
- **Names are keys:** closed enums in open sets, `Name` plus role traits. Kit enums use
  `open_enum!` with exhaustive views; no Cargo feature for exhaustiveness.
- **Ids are optional** (version B of `ID_EXAMPLES.md`): an id says something refers to
  the element; kit parts and mounted feature scopes always have one.
- **`Url::parse` returns a `Result`.** URLs come from user input (a comment linking
  to a site), so a disallowed scheme is a value the caller handles, not a debug
  warning. `Link::href` takes a `Url`, so an unchecked string can't reach the
  platform.
- **`Model<T>` replaces both state patterns.** There are no consumers yet, so the
  API break costs nothing.
- **Lifetime-generic context: spiked and kept** (§7). `ScopedKey` + `provide_scoped`
  / `with_scoped` are in `reactive/mod.rs`, and the gallery uses them for
  notifications.

- **`Has`:** how far up a state propagates. Unbounded is simplest; limiting it to the
  nearest `group` would make it cheaper.
- **Reading order:** whether `order` and areas change reading and Tab order. Proposed:
  never by default, with an opt-in.
- **Backdrop blur:** whether to commit to it, since the 2D renderer can only fake it.

## 7. Pattern map: which pattern goes where

From a survey of `ui/src` (36,000 lines) after the designs above. Each pattern is
listed with where it applies, the evidence for it, and where it must not be used.

| Pattern | Apply to | Evidence |
|---|---|---|
| **Keys** (`Name` + role traits, 4.9) | Element ids, groups, peers, containers, grid areas, tokens, fonts, states, preferences, actions, messages, notification keys. **Also:** the theme's public API and **selection values**. | `Theme::color("primary-foreground")` and `Theme::with("primary", …)` are string-keyed (`theme/mod.rs`). `TabBar`, `RadioGroup` and `Accordion` select by `usize` index, so content does `match index { 0 => … }`. With keys, `enum SettingsTab { Account, Security }` is matched exhaustively. |
| **`open_enum!`** | Public kit enums apps match on (the 4.9 table). Enums that cross the wire get a `#[repr(u32)]` code, the single source of the numbers the JS host and desktop runner use. | Adding `Key::F(n)` and `Key::ContextMenu` took edits in three hand-kept tables: `web/host.rs` codes, `NAMED_KEYS` in `craft-canvas.js`, and the desktop runner's `NamedKey` match. `PaintOp` opcodes are mirrored in JS the same way. A generated JS constant file, or a test comparing the tables, closes this. |
| **IoC traits** (4.8) | `Recipe<C>`, `Strings<M>`, `Platform`, `Icon`, the keymap. **Also: a `Model<T>` for component state** (below). | 25 components hard-code their looks; 12 English literals; links that never opened (fixed). |
| **`Model<'a, T>`: who owns state, injected** | Every component with a value: checkbox, switch, toggle, radio group, tabs, accordion, pagination, select, slider, text input, dialog/sheet `open` | Two incompatible patterns are in use today. **Controlled:** `checked(prop)` + `on_click(Fn(bool))`; `selected_index(prop)` + `on_change(Fn(usize))`. **Bound:** `new(id, &Signal<T>)` for text input, select, slider and dialogs. A `Model` trait covers both: `&Signal<T>`, a `Store` field, `controlled(prop, on_change)`, or `Model::local(initial)` when the app doesn't care. Every component then takes `impl IntoModel<'a, T>`. |
| **One callback vocabulary** | Component events | `on_click` has four signatures: `Fn()` (tabs, menu items, breadcrumb), `Fn(bool)` (checkable), `Fn(usize)` (pagination, button group, tab bar) and `Fn(&ClickEvent)` (button, link). Proposed: `on_click(&ClickEvent)` only for activation; value changes go through the `Model`; commands are `Action`s. |
| **Newtypes** | `Url`, `Shortcut`, `ImageSource`; pagination pages as `Page(NonZeroU32)` | `PaginationState::new` clamps page 0 to 1 at run time; the type can rule it out |
| **Typed semantic tree** (4.10) | Replaces the `A11yNode` list everywhere: harness lookups, the inspector, the browser's accessibility mirror, the difftest snapshot, `craft_ui_script` | Today the difftest re-derives depth from parent ids and prints `Debug` strings; the harness finds elements by text with linear scans |
| **One input vocabulary** | A shared `Input` (click, press, type, hover, scroll, wait, resize) and `Target` (id, role + typed name, point) used by `Harness`, the desktop runner's `--do`, `ui/difftest`, `craft_ui_script` and the CDP scripts | Five copies exist: `Harness` methods; `desktop::Step` parsed from strings; the difftest's action generator; the scratchpad CDP library; and `craft_ui_script` would add a sixth |
| **Context keyed by a marker type with a lifetime-generic value**: spiked and kept | Scope-borrowed services: notifications (done in the gallery), overlay managers, keymaps built from signals | The design: `trait ScopedKey: 'static { type Value<'a>: 'a; }`. A scope provides `&'a K::Value<'a>`; a consumer calls `cx.with_scoped::<K, _>(\|v\| …)` with a closure that is generic over the provider's lifetime (`for<'x> FnOnce(&'a K::Value<'x>) -> R`). A "return `&'b Value<'b>`" design was rejected: it needs covariance, and `Notifications<'a>` is invariant. **Checked:** a doctest of the intended use compiles; two compile-fail doctests confirm the value can't be returned or stored outside the call, both failing with "lifetime may not live long enough" at the escape; runtime tests (nested consumer, nearest provider wins, absence is `None`) pass under Miri; the gallery dropped its hand-passed handle; difftest shows no change. **Cost:** consumers write their view inside the closure, which reads naturally for a page or component body. |

**Where these patterns don't go:**
- **The verified kernels keep their own small traits and plain enums:**
  - scheduler (`reactive/sched.rs`);
  - routing (`routing.rs`, which has its own `Key` trait);
  - hit testing, the walk, extents, scope chains;
  - `notify_rounds`, `tween`;
  - the whole layout engine.

  Their shapes are fixed by their proofs. They are internal, and the engine ships in
  the same repository, so `open_enum!` buys nothing there.
- **Internal message enums stay plain and crate-private:** `graph::Command` (worth
  consolidating the semantic commands into one `Semantics` patch, since it grew to
  seven of them in this work), `style::Op` and `routing::Pointer`.
- **The builder vocabulary** (`Styled`'s 1,955 methods, `FluentBuilder`, `IntoView`,
  `IntoProp`, `IntoText`) stays. Only the values behind it change.
  - `IntoText` gains an impl for `Message` keys, so `text(IssueMsg::NewIssue)`
    records the key for the semantic tree.
- **Free text stays text.** `Select` items keep `Display` for user data, and gain
  `.label_of(|item| Msg)` when the labels are the app's own words.

## Sources

- [State of CSS 2026: pain points](https://2026.stateofcss.com/en-US/pain-points/)
- [Patrick Brosset: What's missing in CSS layout (May 2026)](https://patrickbrosset.com/articles/2026-05-20-whats-missing-in-css-layout/)
- [Patrick Brosset: State of CSS 2026 (August 2026)](https://patrickbrosset.com/articles/2026-08-07-state-of-css-2026/)
- [State of CSS 2025: usage](https://2025.stateofcss.com/en-US/usage/)
- [CSS Working Group: Incomplete List of Mistakes in the Design of CSS](https://wiki.csswg.org/ideas/mistakes)
- [web.dev: Interop 2026](https://web.dev/blog/interop-2026)
- [Meta Engineering: StyleX, a styling library for CSS at scale](https://engineering.fb.com/2025/11/11/web/stylex-a-styling-library-for-css-at-scale/)
- [Linear: Styling Linear for the future with StyleX](https://linear.app/now/styling-linear-for-the-future-stylex)
- [Android Developers: Constraints and modifier order](https://developer.android.com/jetpack/compose/layouts/constraints-modifiers)
- [Swift by Sundell: SwiftUI modifier order](https://swiftbysundell.com/questions/swiftui-modifier-order)
