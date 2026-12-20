# craft_ui styling engine: research and design

> **Historical.** Research and design of November 2026 for the styling engine. Much of it was built since; where this differs from the code (`ui/src/style`, `ui/src/recipe.rs`) the code is right.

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
| Reuse | Rust functions returning builders; `.style(recipe)` | No named variant recipes (no CVA-style variants) |
| States | hover, active, focus, named group hover and active | No disabled, checked, selected, expanded, open, invalid, focus-visible, focus-within or placeholder styling; no "has" (parent by child state); no peer states |
| Conditions | `container_query(bounds)` | No named containers, no preference queries (dark, reduced motion, contrast, coarse pointer), no overflow or wrap queries |
| Units | px, fraction of parent, screen, auto, fit content | No rem or type scale, no min/max/clamp expressions, no ch or line units, no aspect-aware min sizes |
| Layout | Stack, wrap, grid with N equal columns, free placement; insets (both edges since `Pos::PixelsFromEnd`) | No grid track sizes, row spans, named areas, masonry or dense packing; no `order` or reordering; no sticky; no per-line wrap control; no overflow or wrap signals |
| Color | Rgba plus theme tokens with alpha | No OKLCH or relative colors, no `mix` or `contrast_color`, no wide gamut, no contrast checks |
| Fill | Solid color, linear gradient | No radial or conic gradients, no images, no multiple backgrounds |
| Borders | Widths per side, one color, dashed, radius per corner | No per-side colors, no outline offset, no corner shapes |
| Shadow | One: y offset, blur, alpha | No x offset, spread, color or inset; no layering; no text shadow |
| Effects | Opacity, clip | No transforms, blur, backdrop blur, blend modes or masks |
| Motion | `cx.animated` memos (tween verified); spinner and shimmer | No transitions declared as properties, no enter/exit (in progress: `inert`), no animating to auto, no springs, no reduced-motion setting |
| Text | One family (Inter, others via `add_font`), size, leading, weight, italic, tracking, decoration, case, alignment, no_wrap, single-line ellipsis | No font stacks or variable axes, no OpenType features, no line clamp, no balance or pretty wrapping, no fit-to-width, no text shadow, no rich runs |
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
   - `z_order` works on everything.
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

   Kit enums that apps match on, and that will grow, are declared with `#[open_enum]`:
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
  - the kit declares `#[open_enum] pub enum ColorToken { Primary, Ring, Border, … }`;
  - an app adds its own family members, `enum Brand { Accent, Hero }` with
    `impl Names<kind::Token<Color>> for Brand {}`;
  - a theme maps keys of any type to values, and lookups never use strings;
  - names appear only when a theme is imported from or exported to a file.
- A builder taking a token stores the token, not its value, so a theme switch
  restyles without rebuilding, as colors already do.
- `with_theme` nests themes per subtree. It becomes the way to theme beyond dark and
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

- **`State`:** the kit's `#[open_enum]` of states from the graph's state bits and
  semantics: hover, pressed, focus, focus-visible, focus-within, disabled, checked,
  indeterminate, selected, expanded, open, invalid, placeholder-shown, dragging.
  - Combinators: `State::group(G, s)`, `State::peer(P, s)` and `State::has(s)`, where
    `G: Names<kind::Group>` and `P: Names<kind::Peer>` are app enums, not strings.
  - `has(s)`: the element is in that state, or any descendant is. The graph computes
    it incrementally from child bits, so it's the `:has()` people love, restricted to
    states so it stays cheap.
  - Apps add their own states (`enum Drop { Over }` with `impl Names<kind::State> for Drop {}`),
    set on an element from a signal: `.state(Drop::Over, hovering)`.
- **Preferences:** the kit's `#[open_enum] enum Pref { Dark, ReducedMotion, HighContrast,
  CoarsePointer, Print }`, set by the host (on the web, from media queries). Apps
  add their own `Names<kind::Pref>` enums and set them, as the gallery's density setting would
  be.
- **Containers:** `C: Names<kind::Container>` marks an element as a named container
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

The option enums (`ButtonVariant`, `Size`, …) are declared with `#[open_enum]`, so a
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
   - Areas are `Names<kind::Area>` values, not CSS's strings: the template places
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

`PaintOp` and `PathCommand` are `#[open_enum]` enums, and this phase adds several ops.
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
  - Features and axes are an `#[open_enum]` of the common ones (`Feature::TabularNums`,
    `Axis::Weight`), plus a `tag!("ss01")` escape, checked at compile time to be four
    ASCII characters.
- **Wrapping:**
  - `wrap: balance | pretty` (balance: equalize line lengths; pretty: avoid short
    last lines);
  - `line_clamp(n)` with an ellipsis;
  - `truncate: start | middle | end` (middle truncation is how file paths are shown).
- **`fit_text(min, max)`:** the font size that makes the text fill its width, solved
  by the text measurer as a monotone search. This is the 2026 typography wish.
- **Rich runs:** `text_spans` with per-run color, weight, slant and decoration,
  shaped together (built: `view::text_spans`, `span`).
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
| `Strings<M: Message>` | App, via context, per message type | English compiled into components: "Close", "OK", "Cancel", "Previous", "Next", "Page {n}", "Pagination", "Breadcrumb", "Select…", "Search…", "No matches". Also icon-only buttons named from the icon enum ("Chevron down"). Components ask for `KitMessage::Close`, `KitMessage::Page(n)`, …, an `#[open_enum]`. | `English`. A translation `match`es: `_ => English.text(m)` to translate part, or `.as_exhaustive()` to be told when the kit adds a message. An app's own messages are its own `Message` enum, translated the same way. |
| Keymap | App, via context, per subtree | Shortcuts that are only displayed (`MenuItem::shortcut("F2")` doesn't run Rename) and the kit's fixed keys (Escape closes, arrows move) | The kit's bindings of `KitAction` (`Dismiss`, `Confirm`, `Next`, …); apps rebind them and bind their own `Action` enums. Menus and tooltips display the bound shortcut, read from the keymap. |
| `Platform` | Host, once at start | **Done:** `Link` recorded URLs in a thread-local that no host read, so links never opened. Now: `Platform::open_url`. Still to move here: key-label style (`Kbd` shows ⌘⌃⌥ on every OS) and, later, system fonts. | `Requests`, a queue the web host drains inside the input event and the harness reads |
| `Icon` trait | App: any type implementing it | `IconName::path`, one compiled-in icon set | `IconName` (an `#[open_enum]`) implements it. An app adds `enum AppIcon { Logo }` with its own paths, and components take `impl Icon`. Restyling the kit's icons wholesale is an `IconSet` in context mapping `IconName` to paths. |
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
pub trait Names<kind::Id>: Name {}
pub trait Names<kind::Group>: Name {}
pub trait Names<kind::Peer>: Name {}
pub trait Names<kind::Container>: Name {}
pub trait Names<kind::Area>: Name {}
pub trait Names<kind::State>: Name {}
pub trait Names<kind::Pref>: Name {}
pub trait Names<kind::Token<V>>: Name {}        // V: the family's value type (Color, f32, Font, Motion, …)
pub trait Names<kind::Notification>: Name {}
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
impl Names<kind::Id> for AppId {}

#[open_enum]
pub enum Part { Close, Ok, Cancel, Trigger, List, Search, Item(u32), Page(u32) }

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
- **Components take ids as `impl Names<kind::Id>`**, optional per open question 1.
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

**`#[open_enum]` for the kit's public enums.** One attribute emits:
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

**Which enums.** Kit enums that apps match on and that will grow use `#[open_enum]`.
Those that are stable, or internal, stay plain.

| `#[open_enum]` | Stays plain |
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
| **Element ids.** `.id(impl Into<Text>)`; 19 components take `new(id)`; 11 sites derive child ids with `format!` on every mount | An allocation per derived id per mount; collisions; no duplicate check; a 16-byte string per element; linear string lookups | `Id`: a path of `Names<kind::Id>` names, interned (4 bytes per element), with indexed lookup |
| **Group names.** `.group("card")`, `.group_hover("card", …)` | A misspelled group silently never matches | `Names<kind::Group>` enums, as `State::group(Hover::Card, …)` |
| **Theme tokens.** `token_id("ring")` searches the token-name table linearly, inside style resolution, for every keyboard-focused element; `Color::Token(u16, f32)` | A misspelled token silently gives no ring; a raw `u16` can name nothing | `Names<kind::Token<_>>` families (`ColorToken::Ring`), so style resolution has no string search |
| **Key combinations.** `Kbd::new("cmd-enter")`, `MenuItem::shortcut("F2")`, `Tooltip::key_binding(…)` parse strings when they render | Unknown names render uppercased instead of failing; shortcuts are display-only | `Shortcut`, a newtype built from the event types (`Shortcut::new(Key::F(2))`, `Shortcut::primary(Key::Char('s')).shift()`; "primary" is Cmd on macOS and Ctrl elsewhere), with `shortcut!("mod-shift-s")` checked at compile time. Bound to `Action`s in the keymap and displayed from there. |
| **Notification ids.** `Notification::id(String)` | A free string for what is a key | `Names<kind::Notification>` names |
| **URLs.** `Link::href(Text)` goes straight to `Platform::open_url` | User content could open `javascript:` or `file:` URLs | `Url`, a newtype: the scheme is parsed; `https`, `http` and `mailto` are allowed by default; anything else is an explicit opt-in |
| **Image sources.** `src(Text)` | Path, URL and asset all look the same | `ImageSource`, a newtype (asset handle or `Url`) |
| **Container query names** (planned in 4.2), **grid areas** (4.3), **font families** (4.5) | Would have been strings, as in CSS | `Names<kind::Container>`, `Names<kind::Area>`, `Names<kind::Token<Font>>` |

Free text stays text: labels, placeholders, descriptions. The localizable ones
become `Message`s.

### 4.10 Headless identity: the typed semantic tree

An element's **headless identity** is its id path, its role, its label and its
states. It is the same in every locale and needs no rendering. One public type
carries it, for the codebase and for scripts:

```rust
pub struct Semantic<M> {
    pub id: Option<Id>,
    pub role: Role,                 // #[open_enum]
    pub label: Label<M>,
    pub states: States,             // checked, selected, expanded, disabled, value
    pub children: Vec<Semantic<M>>,
}
```

**Messages form a hierarchy.** Each feature declares its messages with `#[messages]`
(`macro_rules!`). That emits the enum, `Name` and a stable `encode`/`decode` built
from variant names and arguments (not `Debug`, whose format is not a contract).
`NAMESPACE` defaults to the type name and can be overridden. The app's root enum
composes them, `enum AppMessage { Kit(KitMessage), Issues(IssueMsg), … }`, and
decodes by trying each child's namespace.

**The label** is typed as far as it can be, using the same public/exhaustive pattern
as `#[open_enum]`, with a fallible conversion, because the other part has no typed form:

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
| **A. Correctness fixes** | **Done.** `Platform::open_url`, wired to the web host (inside the input event) and the desktop runner; links are focusable and follow Enter, as in browsers. `Url` (`ui/src/url.rs`): `Url::parse` returns a `Result`; https, http and mailto by default, other schemes through `parse_with_schemes`; whitespace and controls refused (browsers strip them, so `java\tscript:` would run); `Url::from_static` is `const` (a bad literal fails to compile). `Link::href` and `Platform::open_url` take `&Url`. | **Met:** GPUI's link tests (4 pass); `script_href_from_user_text_never_reaches_the_platform` |
| **B. Keys** | **Done.** `#[open_enum]` (`ui/src/open_enum.rs`) and all 31 enums of the 4.9 table converted, views under `craft_ui::exhaustive`; the sheet's `Placement` is `Edge`; `ui/gpu` matches the exhaustive `PaintOp`, `PathCommand` and `Background` views. `Name` and `Names<kind::Id>`, the interner and `Id` paths (`ui/src/name.rs`; 4-byte handles in the element record, so an element with only an id needs no `Extra`); `.id(key)`, `.part(key)`, `.id_path(id)`, `id_scope`; kit `Part`s nest under the nearest element with an id, across portals; components take ids optionally (`Button::new().id(…)`), and every `format!` id is gone; duplicate ids warn; typed harness targets (`app.click(Ids::Save)`, an id's text form `"#Page::Issues / Issues::Row(42)"` for scripts); `Names<kind::Notification>::Named(Id)`. Measured on wasm32: a div with an id 439 → 288 B; every element +4 B (empty div 251 → 255 B). **Next:Groups are `Names<kind::Group>` names (`Names<kind::Peer>` declared for E). `ColorToken` (`#[open_enum]`, generated from the token table) replaces `token_id` and the theme's string API (`Theme::color(ColorToken)`, `with`); `Names<kind::Token<V>>` marks token families. `ui/src/keymap.rs`: `Shortcut` (`shortcut!` checked at compile time; a primary modifier that is Command or Control by `Platform::primary_is_command`), `Action`, `KitAction` (Dismiss, focus moves, arrows, first/last, context menu), `bind`/`rebind`/`unbind`; `.on_action(action, f)` runs from the focused element up; Escape, Tab and every widget's arrows go through `KitAction`; `MenuItem::action` shows the bound key and runs the action; `Kbd::new(Shortcut)`, `Kbd::label`. `Names<kind::Notification>` is a role trait (`ToastId` is the list's own key). `Message` (English until D), `msg(key)` and `aria_label_message` record message keys on elements; `Semantic<M>`, `Label<M>` (`Message`/`Text`/`Unknown`/`None`, `try_into_exhaustive`), `Harness::semantics::<M>()`; `Role::X.named(key)`, `.labeled(text)` and `within(id)` targets; the inspector header (identity, label, states, a pasteable target). `A11yNode` stays as the wire record the browser mirror and the difftest read. Wire codes: `Key::wire_code`/`from_wire`, `PaintOp::wire_code`, `PathCommand::wire_code`, checked against `web/craft-canvas.js` by `tests/wire_codes.rs`. `ui/src/input.rs`: `Input` with a text form, `Harness::apply`; the desktop runner, the difftest and the web host (`craft_input`) use it. **Met:** wasm32 per element: div with id 439 → 288 B (empty div 251 → 255 B); difftest equal (20 × 150, 0 differ); `f2_runs_rename_and_the_menu_shows_f2`, `rebinding_dismiss_changes_what_closes_a_dialog`; `ui/gpu` matches the exhaustive `PaintOp`. | Per-element memory measured on wasm32 (expected to shrink: 4-byte handles instead of strings); difftest equal; a test that F2 runs Rename and that rebinding `KitAction::Dismiss` changes what closes a dialog; the `ui/gpu` painter matching `PaintOp::as_exhaustive()` |
| **C. Motion (was Phase 0)** | **Done.** `presence(when, motion, |cx, shown| …)` (`ui/src/view/flow.rs`) keeps content mounted while it leaves, with `shown.progress()` easing between 0 and 1 (from wherever it is, so reversing never jumps) and `shown.leaving()` for `.inert`. `ui/src/motion.rs`: `Motion` duration tokens resolved by the theme's `MotionTokens` (GPUI-Kit's values; Sonner's for toasts), `set_reduced_motion`, set by the web host from `prefers-reduced-motion` and by the desktop runner from `CRAFT_REDUCED_MOTION`. Reduced motion turns every duration to zero (GPUI-Kit's tests need dialogs to close in one frame), delays excepted. `cx.animated_with` reads its duration from a token. Dialog and alert dialog: GPUI-Kit's `DialogEntrance` (SlideDown, Fade, FadeSlide, None), played backwards on close; sheets slide from their edge; popover, menus and select fade (`Motion::Fast`); all inert while leaving. Toast timings and the tooltip delay come from tokens. Group opacity: an element with `opacity < 1` and children paints as one layer (`PaintOp::PushLayer`, wire `PUSH_LAYER alpha`, closed by `POP_CLIP`): members keep opacities that include the layer's, so the damage model, the diff and the frame checker are unchanged; renderers draw members over the layer's alpha and composite the group (Canvas2D offscreen canvases, Vello layers, SVG `<g opacity>`). The grammar is re-verified (`ui/proofs/repaint.rs`, 396 verified); the renderer premise names layers. Toasts fade in and out from the manager's progress on the animation clock. | **Met:** 13 tests in `ui/tests/motion.rs` port GPUI-Kit's dialog-entrance tests (reduced motion at rest and closing in one frame, closing plays the entrance backwards, reversing from the current sample, zero duration, the dialog below staying, input passing through a leaving backdrop, exiting content rejecting clicks, focus and text) plus a sheet, a menu, one layer per fading dialog and the toast fade; difftest equal after settling (20 × 150, 0 differ; its paint digest flattens layer brackets, the one intended difference) |
| **D. Recipes, messages and state** | **Done, except where noted.** `recipe.rs` (`Styleable`, `Recipe<C>`, `Kit`, `Look` with hover/active/focus/selected/disabled, `provide_recipe`, `with_recipe`, `ambient_look`) and `looks.rs`: Button, Surface (popover, menu, listbox, tooltip, hover card, dialog, sheet, toast), FocusIndicator, Alert, Tag, Kbd, Link, Progress, Badge, Choice (checkbox, switch, radio), Tabs, Accordion, Slider, GroupBox, Empty, List (menu rows, select options), Select, TextInput, Breadcrumb, Separator; pagination's look is the Button recipe's. **Since done (2026-11-30):** Avatar (`AvatarKind`, `AvatarOptions`, `AVATAR_TINTS`, `avatar_side`), DescriptionList (`DescriptionListPart`, `DescriptionListOptions`), Skeleton and Label (`LabelPart`) recipes (`tests/recipes_more.rs`; difftest equal). `model.rs`: `Model`/`IntoModel` (signal, `Store::field`, `controlled`, read-only, local) for checkbox, switch, radio, radio group, tabs, accordion, collapsible, button group, toggle, slider, select, text input, dialogs and pagination; typed selection (`TabBar<V>`, `RadioGroup<V>`, `Accordion<V>`, `ButtonGroup<V>`); `on_click(&ClickEvent)` everywhere. `strings.rs`: `#[messages]` (enum, exhaustive views, stable `encode`/`decode`, `NAMESPACE`), `message_root!`, `KitMessage` (every kit word, icon names, initials, key words), `Strings<M>`, `English`, `with_strings`, the identity and pseudo locales (`set_locale`, warning). `IconKey` (icons always have a name), `IconSet`, `with_icons`. Token families `SpaceToken`, `RadiusToken`, `TextToken`, `FontToken` (`Motion` already one); fonts are named, but the engine still shapes with its one compiled font. Engine fix: `provide`/`provide_with` build their children as the new scope, so ambient lookups while building see what a subtree provides (`scoped` shares its parent's scope). `remote.rs`: one script protocol; the desktop runner serves it (`--script ADDR`, `--locale`), the web host exports `craft_script`/`craft_locale` (`window.craftScript`, `?locale=identity`); `ui/script` (`craft_ui_script`): `Desktop`, `Cdp`, `headless::serve`, typed `Tree<M>`. `Harness::texts()`. **Met:** French `Strings<KitMessage>` via `as_exhaustive()` and Button+Strings overridden per subtree (`tests/strings.rs`); a recipe both ways (`Tall`, `TallExhaustive`); one checkbox with a signal, a store field and `controlled`; `SettingsTab` matched exhaustively in the gallery; the gallery in the identity locale with no literal (`gallery/tests/identity.rs`); `lookups::airplane_switch` shared by `gallery/tests/lookups.rs` and `script/tests/gallery.rs` over the socket protocol and over CDP against the web build in headless Chromium (`CRAFT_CDP=HOST:PORT`). Difftest 20 × 150: equal except two intended differences: the sidebar's Tasks link is named "Tasks", not "Tasks 3" (its count is no longer part of its name), and an unbound checkbox keeps its own state (seed 12 clicks "Assigned to me"). **After D (2026-11-29):** outlines as CSS with a width per side (`outline`, `outline_t/r/b/l`, `outline_offset`, `outline_dashed`), drawn as border-only quads (`PaintOp::Ring` and wire code 3 retired; Verus 395 verified); the focus indicator is offset 2px; `FOCUS_WITHIN` with `focus_within` and `group_focus_within`; pagination keeps keyboard focus across page changes; the engine moves absolute boxes by their margins (`LayoutParams::free_margins`, opt-in; view.rs 2088 verified both configurations; golden 0 mismatches), which centers the slider thumb. Difftest differences since: focus kept on pagination buttons, and paint. | One pass per component, so each changes once: its look becomes a `Recipe`; its value a `Model` (`IntoModel<'a, T>`); its selection typed values instead of indices (tabs, radio group, accordion); its events the one callback vocabulary. `Styleable`/`Recipe`, `provide_recipe`; port `Button` first, then every component; `Recipe<Surface>`, `Recipe<FocusIndicator>`, `Recipe<Toast>`. `#[messages]`, `KitMessage` and `Strings<M>` with `English`; the identity locale and the pseudo-locale. `craft_ui_script` (CDP and desktop transports) right after. The `Icon` trait and `IconSet`. Required labels for icon-only buttons. Token families beyond color (space, radius, type scale, font, motion) as `Names<kind::Token<_>>`s. | Difftest equal (same look, now injected); a test app overriding `Button` and `Strings` per subtree; a French `Strings<KitMessage>` written with `as_exhaustive()`, so it is complete; the gallery in the identity locale with no un-wrapped literal; a `craft_ui_script` script and a Rust test sharing one lookup function; a recipe written both ways (fallback and exhaustive); a settings page whose tabs are an app enum matched exhaustively; the same component used with a `Signal`, a `Store` field and `controlled(…)`. A design spike, not a gate: context keyed by marker types with lifetime-generic values (§7). |
| **E. Conditions** | `when_state` over graph and semantic states, `State::has`, `State::group` and `State::peer` with keys; `Pref` and app `Names<kind::Pref>`s; app `Names<kind::State>`s; `Names<kind::Container>` containers; documented resolution order with provenance; existing hover/active/focus/group builders become sugar | **Done (2026-11-29).** `ui/src/condition.rs`: one `when_state(condition, f)` over keys: the element's `State` (one enum for styles and semantics: pointer, focus, focus-visible, focus-within, checked, selected, expanded, disabled, indeterminate, open, invalid, placeholder-shown, dragging) or an app's `Names<kind::State>` (`.state(key, prop)`, a bit each), `State::group`, `State::peer` (`.peer(key)`), `State::has` (subtree bits kept by the graph for the elements that ask), `when_pref` (`Pref`, app `Names<kind::Pref>`s, `choose_pref`; the web host sets `Pref` from media queries), `when_container` (`.container(key)`, `AnyContainer`). Resolution order documented in the module: base, reactive and container queries, focus ring, conditions in declaration order, transitions. The hover/active/focus/group builders are sugar. The inspector lists each layer and the properties it sets (debug builds, `set_record_layers`). **Met:** a test per condition (`tests/conditions.rs`); difftest equal to the pre-E outputs; `Div` 1224 → 1176 bytes; the gallery's density is a `Names<kind::Pref>`. A unit test per condition; difftest equal; `Div` size unchanged; the gallery's density setting moved to a `Names<kind::Pref>` |
| **F. Paint** | Transforms (with hit testing), shadow lists, radial and conic gradients, per-side border colors, outline offset; declared transitions | **Done (2026-11-29).** Shadow lists (`x y blur spread color inset`), radial and conic gradients, per-side border colors, outlines with offset (D), translate/scale/rotate/origin (`.translate`, `.scale`, `.rotate`, `.transform_origin`) with hit testing and accessibility bounds through them, declared transitions (`.transition(Props, Motion)`). Translate and scale fold into each element's bounds and operations; a rotation is a `PushTransform` bracket (wire code 10), with `Place` carrying the rotation so damage, extents and occlusion use the bounds of rotated rectangles, and hit testing maps the pixel back. Code 3 (`RING`) retired. GPU renderer: blur deviation `blur/2·√2` and half-pixel brush alignment, measured against Chromium. **Met:** `gpu/tests/parity.rs` (Canvas2D in headless Chromium against Vello: away from edges ≤ 2 levels; curved-edge antialiasing differs by rasterizer); `ui/proofs/repaint.rs` 396 verified (wire grammar with the new quad and transform); hit-test proof statement includes transforms; checked frames under animated and still rotations; difftest equal to the E and F baselines. Scrolling under a rotation follows the turned axis: inside a rotation, scroll offsets compose into the `Place` map (from a `base` shift) as the renderer applies them, and hit testing and `Harness::bounds` use the same order. Renderer parity test (Canvas2D against GPU); hit-test proofs updated. Rounded corners (2026-11-29): `paint::corner_radii` is the one definition of the radii a box is drawn with (each corner at most half the shorter side); the frame emits radii through it for boxes, outlines and clips, also through transforms (`frame::shape_of`); the GPU encoder and SVG export use it, the 2D host's `roundedRect` mirrors it for the radii it derives; hit testing tests the same shape (`frame::shown_shape`, `paint::within_corners`) on the pixel's center mapped back through rotations, so a rounded corner, a rounded clip and a turned rounded button are hit only where they show (`tests/transforms.rs`) (the transform is part of `inside`) |
| **G. Engine I** | Overflow and wrap facts, basis and shrink, `min_content` floors, min/max/clamp sizes | **Done (2026-11-29).** Overflow and wrap facts: `LayoutFacts` from `NodeView::facts` (verified kernels `wrap_lines`, `overflows` in `src/layout_facts.rs`), delivered to the UI with bounds under the depth rule as `Fact::{Overflowing, Wrapped, FirstInLine, LastInLine, Line}` conditions. Min/max/clamp sizes as `w_clamp`/`w_min_of`/`w_max_of` (and `h_`): exact over the engine's min and max sizes. Margins on free nodes (`free_margins`). Flex sizing in the engine: `FillUnit::Content` (in the per-axis `SizeRule`) makes a content-capped item share in units of its content, so a row shrinks its items in proportion to their size as CSS's `flex-shrink: 1` does (an item with no content keeps its weight); `Size::MinContent` measures text at its longest unbreakable run (`Kernel::measure_text_min_width`, `LayoutTree::solve_layout_with_text_measures`) and containers by their children's min-content (a wrap by its widest item). The bounded share resolver no longer goes below zero: when children frozen at their floors overflow a stack, the other `Fill` children get zero instead of a negative size. That bug was in 5,928 of the 30,703 golden frames (every one with a negative extent, though the corpora declare none); they were re-recorded, and the golden check now also rejects any negative extent. A minimum above a `Fill` maximum no longer warns (the floor winning is the declared outcome). UI: auto-width row items shrink in proportion by default, down to what their content cannot give up (`LayoutDefaults::row_items_keep_content`, on in `CRAFT`, 2026-11-29): a `MinContent` floor whose text reports its whole line when it does not wrap, its longest word under `min_w_content`, and otherwise its widest glyph (it breaks inside words before anything overlaps); a row item that does not shrink counts its content's size toward that floor (`ContentFloor::{Glyphs, Words}` in `style/mod.rs`, per element in the graph). Before it, a row could squeeze a tab bar or a button below its labels, which then spilled over their neighbors; `min_w_0()` still lets an item shrink past its content. `gallery/tests/pages.rs` checks that no text is drawn over other text on any page at 760, 980 and 1280 px (`Harness::text_inks`: where glyphs are drawn, not just boxes); `flex_shrink_0()` (a no-op before) keeps an item whole, `flex_shrink()` opts in an item with an explicit size, `flex_none()` does both of grow 0 and shrink 0; `flex_basis(len)` sets the main size an item starts from (a growing item takes at least its basis, which is simpler than CSS's basis-plus-share); `min_w_content()` keeps the longest word whole, here and in everything inside without a width or minimum of its own (`Length::MinContent`; UI text measures its longest run between break opportunities, though narrow lines still break inside words). Under such an element a stretched child of a content-sized parent still stretches: the engine's `SizeBase::Maximum` makes a node take its `Fill` maximum (the parent's space, outside a stack share) as its size, floored by its minimum, so the minimum is free for `MinContent` instead of the `Fill`/`Fill` pair the stretch otherwise uses. **Met:** `view.rs` 2137 verified in both configurations (after H so far), `robust_order` 493, `arena` 18, `vertices` 79, `ui/proofs/repaint.rs` 396; golden 0 mismatches; conformance unchanged; `tests/flex_sizing.rs` (11, each also re-solved from scratch with and without ordered frames, bit for bit) and `ui/tests/flex.rs` (5); difftest equal to the F baseline. | Verus spec/exec duals for each new form, full `view.rs` runs in both configurations; golden 0 mismatches; conformance runner |
| **H. Engine II** | Grid templates, spans, areas, lanes (masonry), per-line wrap balance, order, sticky; mirrored layout (logical start/end edges and insets, rows that follow the writing direction, `Direction::{Ltr, Rtl}` inherited like layout rules) with a right-to-left pseudo-locale to test it | **Done (2026-12-01).** Track templates (`MainAxisCellSize::Tracks`, up to 8 `Track::{px, fr, minmax}`; `fr` tracks shrink to nothing rather than to their content, so no `minmax(0, 1fr)` hack; `minmax` freezes at its base as CSS's `fr` resolution does; verified kernel `src/grid_template.rs`; children read their assigned column through `finish_grid_column`; content-sized grids give each `fr` track the widest item per unit). Bases that overflow: `GridTracks::shrink_bases` scales every track by space ÷ bases instead of overflowing (csswg-drafts #12071). `FitWidth` (CSS `auto-fit` decided by the items' spans, so a spanning item cannot turn it off; `Width` stays `auto-fill`). Subgrid (`MainAxisCellSize::Subgrid`: the parent's tracks it spans, through the verified `window` and `subgrid_from`, with the parent's gap; at most 8 tracks; on the main axis only; a content-sized subgrid keeps the uniform content rule). `order(i)` with `ReadingOrder::{Source, Visual}`: the layout tree holds children in layout order, the graph keeps the source order for reading and Tab (accessibility tree, focus order, entry focus). Gap rules (`GapRule`, `column_rules`, `row_rules`): along grid tracks from the engine's `NodeView::grid_geometry`/`grid_cell`, broken around spanning items unless `full()`, inset as lengths, row rules over column rules, below the items; between a stack's items; a container with rules repaints when its children move, appear or go. UI: `grid_cols_tracks`, `grid_cols_fill`, `grid_cols_fit`, `grid_subgrid`. Explicit placement: `LayoutParams::grid_start` (lines from 1, 0 for auto; both axes set to place a cell; one set places along that line, as CSS does); explicit items take their cells first (verified `grid_sparse::seed`), then the auto-placed ones run the same first-fit search from that board (`assign_seeded`, proved equal to `canonical_run` from `seeded_grid`), so dense and sparse packing both fill around them; explicit items may overlap; a span clamps to the columns and its start moves back until it fits (the grid keeps its columns where CSS adds implicit ones); only a grid with the span flag (which an explicit child sets) scans for them, so other grids keep their fast paths. UI: `row_span`, `col_start`, `row_start`, `grid_cell`; typed areas (`Names<kind::Area>`, `GridAreas::new`/`with_gaps`, `.grid_areas`, `.area(key)`): a template whose area is not one filled rectangle is an `AreaError` naming it (CSS drops the template silently), a typo does not compile, an area the template lacks warns and auto-places. `view.rs` 2149 verified in both configurations; `tests/grid_placement.rs` (7), `ui/tests/grid_areas.rs` (6). Lanes (masonry, CSS's `grid-lanes`): `ChildrenLayout::Grid::lanes`; verified kernel `src/lanes.rs` (at most 64 lanes; each item goes to the window of lanes, as wide as its span, that ends highest, the earliest on a tie, and stacks under it); sizing folds the kernel over the children's pre-growth extents (`lanes_prefix`, `scan_lanes`, in `grid_intrinsic_value`; the grid's own other-axis track word joins the intrinsic read set in `same_state` and `same_intrinsic_inputs`), placement runs it over final sizes, every in-flow item advancing the lanes even when partial placement skips re-emitting it. Placement keeps the lanes in the grid's cursor (`Mode::Grid::lane_state`), since placing an item with children leaves the grid's siblings and comes back (before 2026-11-29 every such item restarted the lanes and landed at the grid's origin; `items_with_children_stack_into_lanes_too`). Equal lanes only (`Count`, `Width`, `FitWidth`): in a template an item's width would depend on the lane its height picks, a sequential sibling dependency the solver does not have, so a template grid lays out rows (the UI warns). UI: `grid_lanes()`; items keep their content height. `tests/grid_lanes.rs` (7). Sequential sibling dependencies are modeled as an L-attributed attribute grammar (`src/attribute_grammar.rs`, verified: noncircularity by rank, unique solution equal to left-to-right evaluation, Reps' incremental locality and early cutoff); the lanes fold is proved to be its evaluation (`lanes_are_evaluation`). Unequal (template) lanes are next on that basis: each child stores its inherited lane state (an attribute instance at its node), its width reads its previous sibling's state and final cross size (a new chain input), and the stored states are proved to solve the grammar's rules, hence equal its evaluation. `view.rs` 2169 verified in both configurations before the grammar module (which adds its own). Since done: wrap balance and last line (`flex_wrap_balance`, `wrap_last_line`), sticky (`tests/sticky.rs`), mirrored layout (`tests/mirror.rs`; the gallery in `Locale::PseudoRtl` mirrors with no overlap, `gallery/tests/pages.rs`). Unequal (template) lanes (2026-12-01): a grid with `grid_lanes()` and a `GridTemplate::list` has lanes of its tracks' widths; an item is as wide as the lane it lands in, which is the one that ends highest once the items before it are placed, so its height can follow from that width. The engine chains the items (`LAYOUT.md` status, `Reads::chain`): each one's slots along the lanes read the Final across of the item before it, the lane is folded by the verified lanes kernel over those Finals where the item's cell is read, and placement runs the same fold. A subgrid's lanes still lay out rows (the UI warns). `tests/grid_lanes.rs` (12), `ui/tests/grid_areas.rs` (8). | As G; conformance score for grid fixtures; the gallery in the right-to-left pseudo-locale mirrors with no overlap |
| **I. Text** | Stacks, axes, features, balance and pretty, line clamp, middle truncation, fit-to-width, rich runs; platform system fonts; bidirectional isolation of inserted values as spans of the text model, not as U+2068/U+2069 characters in the string (Fluent's isolation marks leak into copies, comparisons and tests) | **Done (2026-12-01).** `line_clamp(n)` (shown lines × line height, ellipsis on the last), `text_balance()` (equal lines by bisecting the width), `text_pretty()` (no last line under a third), `truncate_middle()`, `text_fit()` (the font shrinks to one line). Fonts: faces carry their family (typographic family name) and whether they are monospaced; `font_stack` keys interned lists (`"Inter, system-ui"` splits); `font(FontToken)`, `font_sans()`, `font_mono()`, `font_family(&str)` (no longer a no-op); generic `system-ui`/`sans-serif`/`monospace`; fallback tries the stack's families first. A host font source (`set_font_source`; `system_font_source` indexes Linux, macOS and Windows font folders; the desktop runner installs it) loads a stack's missing families on first use. OpenType features as `FontFeature` (`#[open_enum]`, inherited, turned on and off per element): `tabular_nums`, `proportional_nums`, `lining_nums`, `oldstyle_nums`, `slashed_zero`, `ordinal`, `diagonal_fractions`, `normal_nums`, `small_caps`, `font_feature(f)`; shaping plans and caches keyed by features. Axes: `font_stretch(percent)` (`wdth`), optical size follows the font size (`opsz`, CSS `font-optical-sizing: auto`). Rare text fields live in the boxed `Rare` part, so `Div` stays within 1176 bytes. Bidi isolation: message arguments are marked by `#[messages]` (`strings::isolate` for translations); the marks become isolated byte ranges of the element's text and bidi runs as if U+2068/U+2069 were there, while the shown, read and copied text has neither (`Message::english()` stays clean). Engine fix: a paragraph's base direction is the element's (`dir`), not its first strong character's (UAX 9 P2 is only `dir=auto`): an English message starting with an Arabic name ran right to left. **Met:** `tests/text_lines.rs` (5), `tests/fonts.rs` (4: tabular figures one width; features inherit and `normal_nums` undoes; a stack falling through a missing family to a platform monospace; an RTL name keeps the sentence order with no isolation characters, failing without the isolation). **Rich runs (2026-12-01):** `text_spans([span("Deploy "), span("failed").font_bold().text_color(colors().danger), …])` is one text element whose runs set their own weight, slant, color or decoration (`Span`: `font_weight`/`font_medium`/`font_semibold`/`font_bold`, `italic`, `text_color`, `underline`, `line_through`); what a run leaves unset follows the element. The runs are shaped as one paragraph (`TextSystem::layout_rich`): one bidi resolution and one set of break opportunities, with each run of another weight or slant in its own font instance (glyphs neither kern nor join across a font change, as in browsers), so lines break inside and between runs and the text measures, reads and copies as the runs joined. Color, slant and decoration are the painter's: each placed glyph takes its run's by the byte it starts at (`TextBlock::placed`), giving one `PaintOp::Glyphs` per stretch of one font, color and slant and one decoration quad per stretch of one line, decoration and color; no renderer changed. A token color is resolved again when the theme changes. A text transform drops the runs' styles (it moves the bytes they cover), and runs take no size or family of their own. **Met:** `tests/text_spans.rs` (6: a bold run in its own font widens the text; a colored run paints exactly its glyphs and changes no width; an underline and a line through lie under their runs only; a break inside a bold run; italic with the element's weight and color filling the rest; a token color following the theme). The differential harness had not compiled since quads gained `corners`; its source is fixed, and since no baseline from just before this change existed, this run is the baseline for the next phase. | Text unit tests; glyph-placement identity across targets; a right-to-left name inside an English message keeps the sentence order, and its text has no isolation characters |
| **J. Colors** | OKLCH tokens, `mix`, `contrast_color`, contrast check; typed token families | **Done (2026-11-30).** `ui/src/style/color.rs`: `oklch(l, c, h)` (gamut-mapped by bisecting chroma, as CSS Color 4), `Rgba::to_oklch`/`to_oklab`, `Rgba::mix` and `Color::mix` (OKLab, premultiplied alpha, CSS `color-mix(in oklab)`), `contrast_color` (CSS `contrast-color()`), `Rgba::contrast_ratio`/`luminance`/`over` (WCAG 2). Mixes and contrasts of tokens resolve per theme; they are interned (`Color::Derived(DerivedColor)`, 4 bytes), so `Div` stays within 1176 bytes. `Harness::text_contrasts` (`TextContrast`, `meets_aa`) composites each text's ancestors' backgrounds and opacity, skipping disabled controls (WCAG's exemption). The check found 50 texts below AA, fixed in the theme: light danger, info and success fills at 600–700 shades with white text, warning with dark text, dark-theme fills with dark text, light `muted-foreground` `#6b6b6b` (4.35 on `muted` before); avatar tints at 700 shades; the dashboard's trend text uses `success`/`danger` tokens instead of fixed colors. **Met:** `tests/colors.rs` (CSS Color 4 / culori reference conversions, round trips, gamut mapping, OKLab mixing, WCAG ratios, `contrast_color` through themes, every fill/foreground token pair ≥ 4.5 in both themes); `gallery/tests/contrast.rs` (every text on every page meets AA in both themes). Intended difftest differences: the retuned colors. | Reference conversion tests; contrast check over the gallery in both themes |
| **K. Localization** | From Fluent and ECMA-402 (2026-11-29). CLDR plural rules as a typed `PluralCategory` for translations to match on; number, date, relative-time and list formatting for placeables, with the formatting region a part of its own (inherited like the others), separate from the messages' locale, so an English UI in Germany formats German dates; locale negotiation that builds the strings chain from requested locales (`de-CH` → `de` → English); messages with several texts (value, tooltip, accessible name, access key) translated together; terms (shared nouns with gender and case forms that messages use); a translator-facing resource format compiled by a build script into `impl Strings<M>`, failing the build on a missing message or argument, so translators need no Rust and the exhaustive checks stay. Data from ICU4X (`no_std`, wasm). **In part (2026-12-01):** `ui/src/intl.rs`. `Language` is a checked BCP 47 tag (`Language::parse`, and `language!("de-CH")`, which refuses a bad literal at compile time) with its fallback chain (`zh-Hant-TW`, `zh-Hant`, `zh`). `plural(&language, n)` and `ordinal` give CLDR's `PluralCategory` (a closed enum, so a translation's `match` is checked) for a `Quantity`: an integer, or a decimal with the fraction digits shown. The formatting region is a part of its own (`with_region`, `Scope::provide_region`, `set_region` for the host's, `region()` where a message is built): `number`, `date` (`DateStyle` short to full) and `list` (`ListKind` and, or, unit) are written for it, and a message's `Date` or `Quantity` argument formats itself for it whatever the message's language (their keys stay region-free, `TaskMsg::Due(2026-12-01)`). `Catalog<M>` holds an app's strings by language and `negotiate(&requested)` chains them (`de-CH`, then `de`, then the next request's, English under all), each answering the messages it has. Cost, measured on wasm32 at `opt-level = "z"` with LTO: a module that never calls the module grows 2.3 KB (the demo: 2,920,652 → 2,922,993 bytes); one that calls `plural` pays 28 KB, `number` 32 KB, `list` 68 KB, and `date` 729 KB (every locale's month and weekday names and patterns), 777 KB for all four. **Resource files (2026-12-01):** `ui/strings-build` (the `craft_ui_strings` crate, for build scripts). A translator's file is entries of a message's name and its text, with `{ $0 }` for an argument, `{ $0 -> [one] … *[other] … }` for a choice by the plural category of a numeric argument in the file's language, `{{`/`}}` for braces, `#` comments and indented continuation lines: no Rust. `build(&[Resource::new("locales/de/tasks.ftl", "de", "crate::TaskMsg", "crate::task_msg_views", "German")], "strings.rs")` writes `pub struct German;` with `impl Strings<TaskMsg>` into `OUT_DIR`; a `partial()` resource (a regional variant) says which messages it has and leaves the rest to the chain. The build fails where the knowledge is: a file that does not parse stops the build script with the file and line; a message the enum has and the file lacks fails the compiler's exhaustiveness check on the generated `match` (each arm is `Ref::Name { .. }`, so the generator needs no arity); a name the enum lacks, or an argument a message lacks, fails a generated `const` assertion that names the file and line. For that `#[messages]` now gives each enum `__args()` (each argument's text where shown and its number, `strings::Arg`) and a `const fn __arity(name)`, and `MessageArg` has `quantity()`. **Messages with several texts (2026-12-01):** a message can have a tooltip, an accessible name, a description, a placeholder and an access key beside its value (`strings::MessagePart`), declared with it, `Save(String) => "Save {0}" { Tooltip: "Save {0} to disk", AccessKey: "S" }` (checked while the app is built: a text may name only arguments the message has), and translated with it: `Strings::part(message, part)`, found like the value (`strings::part`, `view::msg_part`, a text a translation leaves out falling to the strings under it and then to English, `⟦Key.tooltip⟧` in the identity locale). `Button::message(m)` takes its label and its tooltip from one message. In a resource file they are indented lines under the value, `.tooltip = …`, `.access-key = …`, plural choices allowed; a text the message does not have, or (in a complete resource) one it has and the file lacks, fails the build with the file and line. **Terms (2026-12-01):** in a resource file a term is a noun several messages share, `-app = …`, with named forms (`{ $case -> *[nominative] die Aufgabenliste [dative] der Aufgabenliste }`) and facts about itself (`.gender = feminine`). A message writes it in (`{ -app }`, `{ -app(case: "dative") }`) or chooses by a fact (`{ -app.gender -> [masculine] … *[other] … }`). Terms belong to their file and are resolved when it is compiled, so they cost nothing at run time; an unknown term, a form or a fact it does not have, and a term that contains itself each stop the build with the line. A hand-written `Strings` needs no such feature: its terms are functions. **Left, neither gated:** relative-time formatting, which ICU4X ships only as unstable (`icu_experimental`), so it waits on that; and a decision on dates for the web, where 729 KB is a lot and the browser's own `Intl` could do them through the host. | **Met (2026-12-01):** `tests/intl.rs` (5: Polish and Arabic plurals by category, ordinals and fractions; languages checked and chained; numbers, dates and lists by region; a German date and number under English messages; a negotiated chain falling back per message) and `strings-build/tests/build_gate.rs`, which builds a fixture app with cargo: complete German and Polish resources and a partial Swiss German one build and print the right forms (`1 otwarte zadanie`, `2 otwarte zadania`, `5 otwartych zadań`), and a resource missing a message, naming an unknown one, using an argument a message lacks, or failing to parse each fails the build with the message checked. The generator's own 7 unit tests cover the format, terms included, and the fixture's German title uses a term in its dative form. Several texts: `tests/intl.rs` (a message's tooltip from German and its access key from English, through a provider and a negotiated chain; a button taking its label and tooltip from one message) and the build gate (a Polish tooltip with a plural choice; a missing tooltip and a tooltip the message lacks each fail the build). |

**Why this order:**
- **A** fixes behavior that's wrong today.
- **B** comes before D and E because recipes, messages, groups and conditions are
  all keyed by names; converting later would mean touching every component twice.
  It is also where the shortcuts start to work, since they need `Action` names.
- **C** completes work already started.
- **D** is the largest API change, done once on top of keys.
- **G–H** are the verified engine work and can proceed in parallel with **F** and
  **I**.
- **K** follows I (rich runs and isolation spans carry formatted values) and J.

The remaining components (table, tree, sidebar, inputs, …) are built after **D**, so
each is written once against recipes, messages, keys and actions.

## 5a. Lessons from the CSS WG's own mistakes

The CSS Working Group keeps an
[incomplete list of mistakes](https://wiki.csswg.org/ideas/mistakes) it would fix
with a time machine. Rechecked item by item against the code on 2026-12-02; the list
had 50 items. Craft has no stylesheet syntax and no compatibility debt, so it must
not repeat them.

Status key:
- **Avoided:** the model never had the mistake.
- **Fixed:** it had it, and no longer does.
- **N/A:** the feature doesn't exist in craft.
- **Kept:** a deliberate decision, with the reason given.

Tests are in `tests/css_mistakes.rs`, named `mNN_...` by item number.

| # | Mistake | Status |
|---|---|---|
| 1 | Line wrapping put in `white-space` | **Fixed.** Wrapping is one setting, `text_wrap` / `text_balance` / `text_pretty` / `text_no_wrap`, the last call winning, apart from whitespace. The `whitespace_*` builders are gone. Test: `m01_m03`. |
| 2 | Percentage heights undefined in auto contexts | **Avoided.** A share of a content-sized parent is solved for: size = fixed ÷ (1 − Σ shares). `Fill` is fill-available. Test: `m02`. |
| 3 | `overflow-wrap` as a separate property | **Fixed** with 1: no second wrapping setting. |
| 4, 5 | unicode-range microsyntax | **N/A**: no syntax. |
| 6 | Unquoted font names in `font` | **N/A**: `font_family(name)` takes a value, with no shorthand to parse. |
| 7 | `@import` not deduplicated | **N/A**. |
| 8 | Comments everywhere | **N/A**. |
| 9 | `!important` | **N/A**: no specificity. Precedence is the documented layer order (`Element` rustdoc). |
| 10 | Selector error recovery | **N/A**: conditions are typed keys, checked at compile time. |
| 11 | Combinator spellings | **N/A**. |
| 12 | `:empty` | **N/A**: there is no "empty" state. |
| 13 | `:link` vs `:any-link` | **N/A**. |
| 14 | `:placeholder-shown` should be `:placeholder` | **Fixed**: `State::Placeholder`, formerly `PlaceholderShown`. |
| 15, 16 | Margins collapsing | **Avoided**: margins never collapse. The engine's CSS block flow exists only for conformance. Test: `m15_m16`. |
| 17 | Table layout | **Avoided**: tables are grids, with one track algorithm. |
| 18 | Tables not forming stacking contexts | **Avoided**: every element is its own stacking context. Test: `m18_m24_m39`. |
| 19 | `table-layout: fixed; width: auto` | **N/A**. |
| 20 | `nowrap` instead of `no-wrap` | **Avoided**: `text_no_wrap`, `flex_no_wrap`. |
| 21 | `animation-iteration-count` naming | **N/A**: there are no repeat counts. |
| 22, 23 | `vertical-align` on cells, and its `middle` | **N/A**: alignment uses `items_*`, `align_x` and `align_y`. |
| 24 | `z-index` should be `z-order` and work everywhere | **Fixed**: `z_order` (formerly `z_index`), on any element. Test: `m18_m24_m39`. |
| 25 | `currentColor` without a dash | **N/A**. |
| 26 | `border-radius` should be "corner" radius | **Avoided**: `rounded_*`, `corner_shape`. |
| 27 | `list-style` naming | **N/A**. |
| 28 | `display` should be `display-type` | **Avoided**: no `display` builder. The arrangement comes from the constructor (`row`, `column`, `grid`). |
| 29 | Blend-mode property names | **N/A**. |
| 30 | `shape-outside` read as clipping | **Avoided**: `follow_shape()` says what it does, which is text following the shape. |
| 31 | `hyphens` should be `hyphenate` | **N/A** for now: there is no hyphenation. When it's added, it will be called `hyphenate`. |
| 32 | `size` should be the `width`+`height` shorthand | **Avoided**: `size(len)` is exactly that. |
| 33–35 | Arbitrary X11 color names | **Avoided**: colors are `ColorToken`s, which a theme can override, and the `tw` palette is regular. |
| 36 | `text-overflow` depending on `overflow` | **Avoided**: an ellipsis applies whenever set, with or without a clip. Test: `m36`. |
| 37 | `flex-basis` vs `width` | **Avoided**: an auto width uses the basis; an explicit width is inflexible unless `flex_shrink()` opts in. Test: `m37`. |
| 38 | Flex weights as bare numbers, not `fr` | **Kept.** A sequence item's `grow(n)` and a grid track's `Track::fr(n)` divide free space the same way. The two keep separate names because one is an item property and the other a track definition. |
| 39 | `overflow: scroll` not a stacking context | **Avoided**: see 18. |
| 40 | The `span` keyword mixed with identifiers | **Avoided**: spans are numbers (`col_span(2)`, `span(cols, rows)`); areas are `Names<kind::Area>`s. |
| 41 | `box-sizing` defaulting to content-box | **Avoided**: sizes are border boxes. Test: `m41`. |
| 42 | `background-repeat` defaulting to repeat | **N/A**: there are no background images; an image fills its box once. |
| 43 | One-value `background-size` and `translate()` not duplicating | **Avoided**: `size(len)` and `visual_scale(f)` set both axes. Test: `m43`. |
| 44 | Two-axis values in inconsistent orders | **Avoided**: every two-axis API is horizontal first (`translate(x, y)`, `span(cols, rows)`, `grid_cell(col, row)`), and no API takes four sides at once. |
| 45 | Four-value shorthands clockwise rather than logical | **N/A**: sides are set one builder each (`pt_*`, `px_*`). |
| 46 | Absolute boxes not stretching between opposite insets | **Fixed** (2026-12-02). An out-of-flow `Fill` is the parent's box less its margins, in the engine (`sizing_finish::parent_extent_in`, `prepare_leaf`, and the batch fast paths, now `ParentFillMargins`). An element with both insets in pixels stretches between them. Test: `m46`. |
| 47 | `text-orientation` initial value | **N/A**: no vertical writing modes. |
| 48 | Flexbox alignment relative to `flex-flow` | **Fixed**: `align_x` and `align_y` align by physical axis whatever the direction. `justify_*` and `items_*` remain, relative to the direction. Test: `m48`. |
| 49 | `line-height: <percentage>` inheriting as a length | **Avoided**: a relative leading resolves per element. Test: `m49`. |
| 50 | `rgba()` and `hsla()` as separate functions | **Fixed**: `rgba` is gone. There is one constructor per space (`rgb`, `oklch`), with alpha on any color via `.with_alpha(a)`. |

## 5b. Primitives and one combining rule (2026-11-29)

craft should give a small set of primitives and one way to combine them,
not hundreds of interacting options. Where it had drifted:

1. **One size rule.** Every node's size on an axis is `clamp(base, min, max)`
   (`SizeRule`). `base` is its Regular size or its `Fill` maximum
   (`SizeBase::Maximum`, the parent's space); `fill_unit` says what a `Fill`
   bound counts in (`FillUnit::Pixels`, or `Content` for shrinking in
   proportion). The node-wide flags `fill_by_content` and `stretch` are gone.
   Changing a rule re-registers the node, which fixed a stale layout the
   flags had (`changing_only_the_fill_unit_resizes`).
2. **One track vocabulary.** A grid's columns are a `GridTemplate`: a `list`
   of `Track::px`/`fr`/`minmax`, `repeat(n, track)`, `auto_fill(min)`,
   `auto_fit(min)` or `subgrid()`, plus `shrink_bases()`. Uniform repeats
   lower to the solver's fast representations (`Count`, `Width`, `FitWidth`);
   the UI has one builder, `grid_cols(template)` (a count converts).
3. **Explicit defaults.** The UI's contextual rules are `LayoutDefaults`
   (`row_items`, `column_items` with `Shrink::{None, Equal, Proportional}`,
   `stretch_in_fitted_parent`, `min_content_inherits`,
   `scroll_containers_shrink`), read with `layout_defaults()` and replaced with
   `set_layout_defaults`, which lowers every element again.
4. **Rules pass down the element tree, by an explicit mode.** How an element
   gets its starting rules is an `Inherit<R>`: `From(Terminal<R>)` or
   `Nearest(Lookup, Terminal<R>)`, a lookup up the tree that falls back to a
   terminal. A `Terminal<R>` is `Root` (what the root holds: craft's built-in
   `LayoutDefaults::CRAFT` unless the app injects others) or `Value(R)`: built-in
   and empty rules are values like any other (`LayoutDefaults::CRAFT`,
   `LayoutDefaults::NONE`, `Theme::wireframe()`), so a component that wants
   craft's rules whatever the app set injects them with
   `with_layout(LayoutDefaults::CRAFT, …)`. The lookups are `Parent` (the direct
   parent element if it offers its rules), `Offering` (the nearest element that
   offers them, or `with_layout` scope) and `Scope` (the nearest scope, past
   every element edit). The same algebra (`craft_ui::inherit`) drives every
   other part a subtree configures, resolved over the view's provider scopes
   instead of the element tree: themes (`with_theme_edits(ThemeEdit)`, partial
   token changes over the inherited theme, reactive to switches above; root
   value the window's theme), recipes (`with_recipe_as`; each recipe layers over
   the look it inherits, root value `Kit`, `Headless` a value with no look),
   messages (`with_strings_as`; `Strings::has` passes unanswered messages to the
   inherited strings, root value English) and icons (`with_icons_as`; root value
   the kit's set). Modes pass down, `offers` hides a provider from `Parent` and
   `Offering`, and a `with_design` part is a scope `Lookup::Scope` finds. A fallback is always a
   terminal, so resolving always ends; the window is never a match, so the
   fallback means something. The default is `Nearest(Offering, Root)`, which
   cascades like CSS inherited properties. An element's mode is its own
   `with_layout_edits`'s, else its parent's `with_child_layout_edits`'s, else its
   parent's mode; whether it offers its rules (`offers`, on by default) is its
   own and not passed down. Its rules are its base with its parent's child edit,
   then its own edit. Both passes read only ancestors (`Graph::layout_rules`).
   A `LayoutEdit` sets any subset of the rules, the mode and the offer; edits
   compose (`then`); a full `LayoutDefaults` or an `Inherit` converts to an
   edit. A scope is a node with an identity: inside one, parents still edit what
   their children get.
5. **Scoped like the rest of the design.** `with_layout(defaults, children)`
   gives a subtree its own `LayoutDefaults`, as `with_theme` (formerly
   `theme_scope`) gives it its own tokens: each element built inside keeps the
   scope's rules (text runs take their element's), the nearest scope wins, and
   `layout_defaults()` reads it. A `Design` (`craft_ui::design`) bundles a
   theme, layout rules, recipes, messages and icons, applied with
   `env::refine(env::Design, design, children)`; each part stays its own concept (a theme is
   values, a recipe a rule per component) and deeper `with_*` scopes override
   any one part.
6. **CSS block flow is for conformance.** `ChildrenLayout::Block` (margin
   collapsing) is documented as such; craft_ui lays blocks out as vertical
   stacks and a test checks it never lowers to `Block`.

## 6. Open questions

Decided:
- **Names are keys:** closed enums in open sets, `Name` plus role traits. Kit enums use
  `#[open_enum]` with exhaustive views; no Cargo feature for exhaustiveness.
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
| **`#[open_enum]`** | Public kit enums apps match on (the 4.9 table). Enums that cross the wire get a `#[repr(u32)]` code, the single source of the numbers the JS host and desktop runner use. | Adding `Key::F(n)` and `Key::ContextMenu` took edits in three hand-kept tables: `web/host.rs` codes, `NAMED_KEYS` in `craft-canvas.js`, and the desktop runner's `NamedKey` match. `PaintOp` opcodes are mirrored in JS the same way. A generated JS constant file, or a test comparing the tables, closes this. |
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
  the same repository, so `#[open_enum]` buys nothing there.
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
