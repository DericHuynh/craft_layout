# A compositional layout engine

> **Historical.** Proposal of 2026-11-29 for a compositional layout engine. craft_ui now lays out with craft_flat (`../../flat`) inside craft_scene (`ui/ARCHITECTURE.md`).

Design, 2026-11-29. Status: proposal. Companion to [`STYLING.md`](STYLING.md), whose §5b moved styling to "a small set of primitives and one way to combine them". This document does the same for `craft_layout`, and says how the styling engine sits on top.

## 1. Why

The engine is verified and fast, but its features are modes, and each mode is spread through the code:

- **One concept, many places.** `ChildrenLayout` is matched at 273 sites in 37 files: sizing dispatch, intrinsic sizing, fill shares, flow, placement modes, the batch fast paths, incremental readers, registration rules, preparation passes. Adding wrap balance and a last-line arrangement (phase H) touched 17 files:
  - the declaration and the incremental comparison;
  - two kernels and their proof wiring;
  - the share function and six lemmas, and the locality theorem;
  - two batch fast paths that had to exclude the new options by hand;
  - the wrap cursor, a placement trait method and its adapter;
  - four UI files.

  None of that was the feature itself. The feature was 150 lines of kernel.
- **State without a home.** Grid lanes kept their running state in a local of the placement function. Placement leaves a grid's siblings to place an item's children, then comes back, so every item with children restarted the lanes at the grid's origin. Nothing in the structure says where sequential sibling state lives. The attribute-grammar work showed it is an attribute (an inherited sibling attribute, stored per child). The code had no slot for it.
- **Meanings that depend on the parent.** `LayoutParams` has 21 fields, and many mean something only under one parent mode:
  - `grid_span` and `grid_start` only in a grid;
  - `fill_weight` only in a stack;
  - `free_margins` only when placed freely;
  - `wrap_lines` only in a wrap.

  Nothing rejects or flags a field that the parent ignores.
- **Rules composed by conditionals.** The UI's lowering (`layout_params`, 230 lines) applies `LayoutDefaults` through interleaved `if`s, and recent rules emerged from several mechanisms meeting:
  - **Keep-content floor:** a `MinContent` floor, its inheritance through a `parent_floor` context, and a host text callback that reads a per-element mode.
  - **Mirrored layout:** a flipped origin in the engine, side swaps in the lowering, side swaps in paint, and in the conformance translator a compensation for CSS's physical insets.
- **Missing capabilities are modes away.** Grid row templates are absent (1,824 conformance fixtures need them) because rows are not a vocabulary, only a mode's internal behavior.

The verified foundations a compositional engine needs are already here:

- the attribute-grammar framework (`src/attribute_grammar.rs`: noncircularity by rank, unique solution, locality, early cutoff);
- per-slot dependency forms (`dependency_rules.rs`: `Form`, `Input`);
- kernels for distribution (`fill_compaction`), line breaking (`wrap_lines`, `wrap_balance`), tracks (`grid_template`), placement search (`grid_sparse`, `grid_search`), lanes (`lanes`) and alignment (`placement_geometry::resolve_position`).

The proposal reorganizes around them rather than replacing them.

## 2. The model

Layout is an attribute grammar over the node tree, with three kinds of attributes:

| Attribute | Direction | Examples today |
| --- | --- | --- |
| Synthesized | up, from children | min-content, pre-growth extents, intrinsic size, track bases |
| Inherited | down, from the parent | final size, fill share, frame (origin, flip), pixel scale |
| Chained | across siblings, left to right | stack cursor, line breaks, lane tops, collapsed margins |

A **node** is constraints applied to an arrangement of its children: `node = constraints(arrangement(children))`. That is the one combining rule. Every child is a node, so terms nest only through nodes, and each node carries an **item** record whose type is its parent arrangement's.

### 2.1 Primitives

Constraints, on one node:

| Primitive | Meaning | Today |
| --- | --- | --- |
| `Measure` | Its own content: none, fixed (image), text, custom | `text`, `image`, `content_measure` |
| `Size` | Per axis `clamp(base, min, max)`, `base` a pixel, fraction, fill, content or ratio declaration | `SizeRule` (already one rule, §5b.1) |
| `Insets` | Padding inside, margins outside, physical edges | `padding`, `margin` |
| `Floor` | The least its content can give up: `Words`, `Glyphs`, `None` | `MinContent` declarations and the UI's `ContentFloor` |
| `Flip(axis)` | A mirrored frame: children measured from the far edge | `children_origin_flipped` |

Arrangements: three kernels, each parameterized by policies.

| Arrangement | Children | Policies | Today |
| --- | --- | --- | --- |
| `Overlay` | Each placed alone in the content box, by insets and anchors | none | `Free`, `free_placement`, `free_margins` |
| `Sequence(axis, gap)` | One after another; with a line policy, broken into lines of such sequences | `Distribution`, `Arrange`; `Lines { breaker, last_line, line_gap }` when it wraps | `Stack`, `Wrap`, `WrapLines` |
| `Grid(columns, rows, gaps)` | Into cells of two track lists | `Placement`, track sizing | `Grid`, `GridTemplate`, lanes, subgrid |

A wrap is a sequence with a line policy, not a separate arrangement: a row, a column and a wrap share one item type, so switching between them is a value change (§2.4). CSS block flow is not an arrangement: it is a translation in the CSS layer (§3).

Policies: values with a verified kernel each, and no mode of their own.

| Policy | Values | Kernel |
| --- | --- | --- |
| `Distribution` | `None`, `Equal`, `Proportional` (by content), `Weighted`; with floors and caps | `fill_compaction` (verified) |
| `Breaker` | `Greedy`, `Balanced`, later `Pretty` | `wrap_lines`, `wrap_balance` (verified) |
| `LastLine` | `Same`, `Start`, `Center`, `End` | placement's line arrangement |
| `Tracks` | `px`, `fr`, `minmax`, `repeat`, `auto_fill`, `auto_fit`, inherited (subgrid), uniform | `grid_template` (verified) |
| `Placement` | `Sparse`, `Dense`, `Lanes`, explicit lines and spans | `grid_sparse`, `grid_search`, `lanes` (verified) |
| `Arrange` / `Align` | start, center, end, space-between and the others | `resolve_position`, `line_start_and_gap` (verified) |

Today's features map onto these:

- wrap balance is `Breaker::Balanced`;
- lanes are `Placement::Lanes`;
- right to left is `Flip(X)` plus the item rule below;
- the keep-content floor is `Floor`;
- grid row templates are a `Tracks` list on the second axis, which the model has a place for and the engine today does not.

### 2.2 The arrangement interface

Every arrangement implements one interface, four phases with declared reads:

```rust
trait Arrangement {
    /// What each child carries for this parent: basis, grow and shrink in a
    /// `Sequence`; lines and spans in a `Grid`; insets and anchor in an `Overlay`.
    type Item: Copy;
    /// What passes from one child to the next while placing (and breaking
    /// lines): a cursor, a line in progress, lane tops, a margin carry.
    /// `()` when siblings are independent.
    type Chain: Copy;

    /// The declared reads of each phase, per axis: from the parent (final
    /// size, share), from the children (contributions, finals), from the
    /// opposite axis. The scheduler's dependency rows come from these.
    fn reads(&self, phase: Phase, axis: Axis) -> Reads;

    /// Up: this node's content size from its children's contributions.
    fn intrinsic(&self, axis: Axis, children: &impl Contributions<Self::Item>) -> f32;
    /// Down: each child's budget (its share of a `Sequence`, its cell in a
    /// `Grid`, its line's share in a wrapping `Sequence`) from this node's final size.
    fn allocate(&self, axis: Axis, own: f32, children: &mut impl Budgets<Self::Item>);
    /// Down and across: each child's rectangle, the chain carried from the
    /// previous child and stored for the next.
    fn place(&self, frame: &Frame, chain: &mut Self::Chain, child: ChildBox<Self::Item>) -> Rect;
}
```

Three consequences:

1. **Chained state has a home.** `Chain` is an attribute stored per child, as the template-lanes plan stores each child's inherited lane state. Placement can stop at any child and resume from the stored chain, so the lanes bug is impossible by construction. The same storage lets unequal (template) lanes read the previous sibling's state, which is what the attribute-grammar proof (`lanes_are_evaluation`) needs.
2. **Dependencies are declared, not written per mode.** Registration rules and incremental read sets are computed from `reads`. Today `dependency_rules.rs` already reduces each slot to an `Input` (`OppositeFinal`, `ParentFinal`, `ParentShare`, `IntrinsicChildren`); the interface makes every arrangement state its inputs in that vocabulary. The scheduler (`ordered_plan`, `batch_order`, the warm sweep) keeps the slot model and is untouched: it receives the same graph, now derived.
3. **Fast paths are declared specializations.** A batch fast path (paired stack leaves, the wrap leaf roster, stack shares, the grid memo) becomes a specialized implementation of one arrangement with an applicability predicate over its policies and items. A new policy value is ineligible until a specialization claims it. Today each fast path has to be found and taught to step aside.

Dispatch stays static: one `enum Layout { Overlay(..), Sequence(..), Grid(..) }` with a single generic driver that matches once and calls the arrangement, monomorphized. There is no dynamic dispatch and no serialized program: the compiled-layout path stays removed.

### 2.3 Items are typed by their parent

A child's item record is the parent arrangement's `Item`. The fields that today mean something only under one parent mode move there:

- `fill_weight`, basis and shrink to `Sequence::Item`;
- `grid_span`, `grid_start` and self alignment to `Grid::Item`;
- `free_margins` and the insets to `Overlay::Item`.

A node's own record keeps only its constraints, its arrangement and its measure.

Decided (2026-11-29): a field the parent does not read is a compile error, at the engine API and in the UI, never a warning. That needs item properties to belong to the edge, set by the parent when it adds the child, typed by the parent's arrangement (as Jetpack Compose scopes `weight` to a `RowScope`; Flutter's runtime "Incorrect use of ParentDataWidget" shows the alternative). A property written on the child before it has a parent cannot be checked, so the API changes shape:

```rust
row()                                      // Div<Sequence>: its type is its arrangement
    .child(icon)                           // default item
    .item(search, |it| it.grow(1.0))       // it: SequenceItem
    .overlay(close, |at| at.top(px(8.0)).right(px(8.0)))  // out of flow, any container
grid().grid_cols(GridTemplate::auto_fill(420.0)).item(chart, |it| it.span(2, 1))
row().item(search, |it| it.span(2, 1));    // error[E0599]: no method `span` on `SequenceItem`
```

As built (2026-11-29, `ui/src/view/arrange.rs`):
- **Item builders.** `SequenceItem`, `GridItem` and `OverlayItem` take their methods from the capability traits: `Grows` (`flex_1`, `grow`, `flex_shrink_0`, `flex_basis`), `Aligns` (`align`, `self_*`), `Spans` (`col_span`, `span`, `row_start`, `area`), `Orders`, `Insets` (`top`, `inset_*`, `translate_center_*`) and `Margins` (`m*`).
- **Reactive items.** `it.reactive(move |it| ..)` makes an item follow signals.
- **Container traits.** `SequenceStyle` (direction, wrapping, `justify_*`), `GridStyle` (`grid_cols`, `grid_lanes`, `grid_areas`) and `ContainerStyle` (gaps, gap rules, `items_*`: a sequence's cross axis, a grid cell's vertical).
- **Child-side placement.** `out_of_flow(view, |at| ..)` is the one item a child may give itself. It is sound because every arrangement places an overlay item. Rows of a `for_each` use it to sit at their own offsets, and portal content uses it to sit in the overlay layer.
- **Intrinsic sizing.** What a component wants for itself is said with sizes it owns: `w_fit`/`h_fit` (never stretched; shrinks as auto does) and `h_fill`/`w_fill` (stretched whatever the container's alignment).

A container's own parameters are typed the same way: `cols` and the placement policies exist only on `Grid`, line breaking (`wrap`, `balance`, `last_line`, `line_gap`) only on `Sequence`, so `grid().balance()` does not compile. A container's type is its arrangement; the values inside it stay reactive (row or column, wrapping or not), and switching to another arrangement with the same children is a typed choice (§2.4). The only untyped inputs left are `LayoutParams` (kept as the front end of the conformance translator and the golden corpus) and data-driven inputs such as scripts, which reject unread fields at lowering with an error.

### 2.4 Switching layouts

Three kinds of change, from most to least common:

1. **Values within an arrangement.** Row or column, wrapping or not, the number of columns, gaps, alignment and distribution are parameters, and parameters can be reactive. The item type does not change, so nothing about the children changes either.

   ```rust
   sequence(move || if wide.get() { Axis::X } else { Axis::Y })   // row or column
       .reactive(move |s| if wide.get() { s.flex_wrap() } else { s })  // wrapping or not
       .item(search, |it| it.reactive(move |it| if wide.get() { it.grow(1.0) } else { it }))
   ```

   Most responsive layouts are this kind, and some need no switch at all: `GridTemplate::auto_fill(420.0)` already changes the column count with the width (the Controls page uses it).

2. **Cases: one `switch()` for layouts and for content.** `switch(selector, cases)` picks a case by key.

   **Exhaustive cases: a struct literal, no default.** Rust checks two things for exhaustiveness: a `match` and a struct literal, which must name every field. A `match` cannot hold the cases, because its arms must share one type and a grid case and a column case are different types; merging them would lose the kinds `on::<Kind>` checks. So a key enum with unit variants gets a struct with one field per variant, each with its own type parameter.
   - **Where it comes from.** It is generated by `#[open_enum]` into the enum's views module (`width_views::Cases`), and for an app's key enums by a small `cases!` macro.
   - **Field names** are the variant names, so it reads like a `match`:

   ```rust
   switch(move || width.get(), width_views::Cases {
       Wide: grid().cols(GridTemplate::list(&[Track::fr(2.0), Track::fr(1.0)]).unwrap())
           .item(summary, |it| it.span(2, 1)),           // its own child, typed by its arrangement
       Medium: grid().cols(1u16),
       Narrow: column().gap_3().child(compact_header),
   })
   .child(title)                                          // shared: in every case
   .item(chart, |it| it
       .align(Align::Start)                               // every case aligns: one method
       .on::<Grid>(|g| g.span(2, 1))                      // both grid cases
       .on::<Sequence>(|s| s.grow(1.0)))                  // the column
   .child(table)

   switch(move || page.get(), page_cases::Cases {        // content cases: the gallery's router
       Dashboard: content(|cx| dashboard(cx)),
       Tasks: content(|cx| tasks(cx)),
       // … every page, or it does not compile
   })
   ```

   What the struct literal gives:
   - **Exhaustive.** Leaving a variant out is a compile error ("missing field `Medium` in initializer of `Cases`"). Adding a variant to the key enum breaks every switch over it until it has a case, as a `match` would. There is nothing for a default to catch, so there is none.
   - **Typed cases.** Each field is a case: a container, whose own children are typed by its arrangement, or one view, `content(|cx| view)`. (A closure in a struct field gets no higher-ranked signature, so a view case goes through `content`, which fixes it.)
   - **Kinds known.** The field types are known, so the switch knows which arrangement kinds its cases use, and `on::<Kind>` stays checked. `bool` keys use a built-in `Branches { yes, no }`.

   **Other keys: a builder with a default.** Keys whose values cannot be listed take the builder: numbers, strings, foreign types and enums with data. So does a switch that wants cases for a few variants and one for the rest. There `case_or_default` is required, because the cases cannot be exhaustive. `switch_on(selector)` starts it (Rust has no overloading, so the builder has its own name):
   - **Layout cases.** `.case(key, container)` opens a case: its arrangement, and the children added until `.end_case()`, which exist only in that case and are typed by its arrangement (a grid case's `.item` takes a grid item directly).
   - **The default.** `.case_or_default(key, container)` is a case that also shows when the selector matches no case.
   - **Shared children.** Children added outside any case are in every case, arranged by the active case.
   - **Order.** A switch's children are placed in the order they are written, skipping the other cases' blocks.
   - **Content cases.** `.case(key, content(|cx| view))` is a case of one view, complete in one call.

   ```rust
   switch_on(move || width.get())
       .child(title)                                   // shared: first in every case
       .case(Width::Wide, grid().grid_cols(GridTemplate::list(&[Track::fr(2.0), Track::fr(1.0)]).unwrap()))
           .item(summary, |it| it.span(2, 1))          // only in Wide; a grid item directly
       .end_case()
       .case(Width::Medium, grid().grid_cols(1u16))
       .end_case()
       .case_or_default(Width::Narrow, column().gap_3())
           .child(compact_header)                      // only in Narrow, and when nothing matches
       .end_case()
       .item(chart, |it| it
           .align(Align::Start)                        // every case aligns: one method
           .on::<Grid>(|g| g.span(2, 1))               // both grid cases
           .on::<Sequence>(|s| s.grow(1.0)))           // the column
       .child(table)                                   // shared: last in every case

   switch_on(move || page.get())                       // content cases from code
       .case_or_default(Page::Dashboard, content(|cx| dashboard(cx)))
       .cases(|s| {
           for page in Page::ALL.into_iter().skip(1) {
               s.case(page, move |cx| page.view(cx));  // a method fixes the closure's signature
           }
       })
       .layout_cases(|s| {                             // layout cases from code: one kind per closure
           if debug {
               s.case(Page::Debug, column()).child(log_view); // a block ends with its statement
           }
       })
   ```

   Wide shows `[title, summary, chart, table]`; Narrow shows `[title, compact_header, chart, table]`. The builder's types make the shape correct by construction, each with a message from `#[diagnostic::on_unimplemented]`:
   - a switch without a `case_or_default` does not become a view ("mark one case with `case_or_default`"), so a switch always shows a case;
   - a second `case_or_default` does not compile;
   - an open case must be closed with `.end_case()` before the next case or before the switch becomes a view.

   **Conditional code.** Two closures take ordinary Rust (loops, `if`, `match`) where a builder chain cannot hold them. `.cases(|s| …)` adds content cases (`s.case(key, |cx| view)`) and shared children (`s.child`). `.layout_cases::<L>(|s| …)` adds layout cases of one arrangement kind: `s.case(key, container)` returns the open case, whose children follow in the same statement, and the block ends with the statement. The kind is inferred from the containers, and when only content cases would leave it unknown, they go in `.cases` instead. A closure cannot change the switch's type through `&mut s`, so each closure holds one kind; cases of several kinds chosen conditionally take one closure per kind, or the chain. The default case stays in the chain, where its type is tracked.

   **Where the cases come from.** `cases!(mod page_cases for Page { Dashboard, Tasks, … })` makes an app enum's `Cases`, its index a `match` that names every variant. `#[open_enum]` makes one for kit enums declared `enum X in x_views with cases { … }`. It is opt-in: the kinds of n cases are a type n deep, and a 100-variant token enum need not carry it.

   **Items.** A shared child's item has one slot per arrangement kind (`Sequence`, `Grid`, `Overlay`: the set is closed), shared by every case of that kind: two grid cases share the grid item. `on::<Grid>(…)` sets that slot. A property every case's arrangement reads is one method on the item, through capability traits (`Aligns`, `Grows`, `Spans`, `Orders`, `Insets`), applied to each slot. The switch's type records which kinds its cases use, as each `.case` is added. So these do not compile, each with a message from `#[diagnostic::on_unimplemented]`:
   - `on::<Overlay>` on a switch with no overlay case ("this switch has no `Overlay` case");
   - a shared `.item` written before any case, since its slots follow the cases before it ("write the cases before the shared children whose items depend on them");
   - `it.grow(…)` on a switch with a grid case (the grid's item does not grow).

   Because slots are per kind, any number of cases can share one; a single type parameter is enough for `on::<…>` (no position in a list to infer). If arrangements ever became open to apps, the closed slot set would need revisiting.

   **Nothing unmounts.** A case mounts the first time it is selected and then stays mounted. Inactive cases are hidden the way the `loading` boundary hides its content (`Command::Hidden`): out of layout, paint, hit testing, focus and the accessibility tree.
   - Their state survives: text typed, scroll positions, component state, async data in flight.
   - The switch's shared children are never remounted, only re-placed, so a layout transition can animate each from its old box to its new one.
   - Hidden cases stay live: craft's signals update only what changes, and layout and paint skip hidden subtrees, so showing a case again is immediate, with nothing to catch up.
   - `.unmount_hidden()` returns a switch to remounting, for heavy cases rarely revisited.

   Underneath, switching is one parameter change of the container, one item change per shared child and a hidden flag per case, all written before the frame's layout. The engine sees edits, never a remount. Its typed API states the layout change atomically: `tree.set_layout(handle, grid, |child| item)` takes a `Handle<Sequence>` and returns a `Handle<Grid>`.

3. **Different children, removed for good.** Conditional content that should not keep its state (`show`, `.unmount_hidden()`).

**What is wrong with conditional items.** Nothing, as long as the arrangement is fixed: `it.grow(move || if wide.get() { 1.0 } else { 0.0 })` is a reactive value of a typed item, and `if wide { it.grow(1.0) } else { it }` in the closure is an ordinary choice (the plain `if` runs once, when the child is added; the `move ||` form follows the signal). What cannot work is a conditional item kind: `if wide { it.span(2, 1) } else { it.grow(1.0) }` asks one value to be a grid item and a sequence item at once, and `it` has one type, fixed by its container. If the container's type were "some arrangement, decided at run time", `it` could not be checked, and unread fields would be back to warnings. A switch's per-kind item is conditional items made typed: each kind's item is written in its own typed closure, `on::<Kind>`, and the active case decides which applies.

### 2.5 The node record

`LayoutParams` splits by owner. Its 21 fields today mix what a node is, how it arranges its children, and how its parent places it:

| Part | Owner | Fields today |
| --- | --- | --- |
| `BoxRules` | the node: its size on each axis | `size`, `min_size`, `max_size`, `size_rule`, `padding` |
| `Measure` | the node: its own content | `text`, `content_measure`, `image` |
| `Layout` | the node, for its children | `children_layout` (`Free`, `Sequence { lines }` with the line policy in `Lines`, `Grid`), `grid_rows`, `children_origin_flipped` (its frame: reversed or right to left) |
| `Item` | the parent, for this child: an enum keyed by the parent's `Layout` | `position` and `anchor` (alignment in the parent), `margin`, `fill_weight` (sequence: grow, shrink, basis, floor), `grid_span` and `grid_start` (grid), `free_placement`, `free_margins` and `window_overflow` (out of flow, in any container) |
| flags | the node | `disabled` |

The split helps:

- **Types.** The typed API needs it: `Handle<L>` carries the layout, and adding a child takes an `L::Item`. The dynamic API (`NodeId`, `Layout` and `Item` enums) is for hosts that build trees from data, such as the CSS translation. It rejects an item that does not match its parent's layout with an error.
- **Invalidation.** Change detection works per part. A changed item invalidates the parent's allocation and placement of that child; a changed layout invalidates the container and its children's allocation; a changed `BoxRules` invalidates the node's sizing. Today `SameInput` compares the whole record and `readers::edited` seeds by field, which is why the proofs README lists edit seeding as unproved ("locality compares whole parameter records"). Parts give locality a field-level read model, so edit seeding can be proved.
- **Memory.**
  - Each part stores only what applies.
  - The `Item` enum is as large as its largest variant (a grid item's lines and spans: eight bytes plus alignment).
  - Large layout parameters (track lists) sit in the per-tree side table (§5).
  - Today every node carries every field, whether its parent reads it or not.
- **Margins.** They end up where they have a meaning. In-flow margins are item spacing in a sequence or grid; an out-of-flow item's margins move it or are ignored (`Overlay` keeps the golden corpus's "free placement ignores margins" as the default, and the UI's absolute boxes ask for CSS's movement).

## 3. The styling engine on top

`STYLING.md` §5b left the UI with primitives (style ops), one size rule, one track vocabulary and explicit `LayoutDefaults` that pass down by an `Inherit` mode. The layout side completes the picture:

- **Lowering builds a term.** `layout_params(style, parent, context)` becomes a term builder that emits `constraints(arrangement)` plus the item for the parent's arrangement. Its 230 lines of interleaved rules become a base translation followed by rules.
- **`LayoutDefaults` become rewrite rules.** Each rule is a term-to-term function with a name, a test and a line of documentation. The value type keeps its fields; the lowering applies them in a fixed order:

  | Rule | Rewrite |
  | --- | --- |
  | `row_items: Shrink` | wraps a row's items in `Distribution::{None, Equal, Proportional}` |
  | `row_items_keep_content` | adds `Floor::Glyphs` to shrinking row items and their subtrees |
  | `stretch_in_fitted_parent` | turns a stretched child of a content-sized parent into content floored, capped at fill |
  | `min_content_inherits` | passes a `Floor` down to children without their own width or minimum |
  | `scroll_containers_shrink` | caps a content-sized scroll container at its share on the axes it scrolls |
  | `dir` | `Mirror`: `Flip(X)` on every arrangement frame, and the sides of insets, borders, corners and text alignment traded |

  Rules compose in the documented order. The interaction we met with the keep-content floor and mirroring (a floor inherited through a mirrored parent) is then one rule applied after another, rather than two conditionals sharing a context field.
- **Item-level style properties move to the parent.** `grow`, `shrink`, `basis`, `self_align`, grid placement, `order`, insets and margins in flow are set where the parent adds the child, typed by its arrangement (§2.3); `Styled` keeps what every element owns (size, padding, colors, borders, text). Components set the items of what they add themselves (a `TabBar` gives its tabs their no-shrink item, which a look sets from outside today); whoever places a component sets its outer item. About 120 call sites move: 35 `flex_1`, 24 `absolute()`, 22 `flex_shrink_0`, the grid placements and the rest.
- **Paint-time offsets stay outside layout, composed in one place.** Transforms, rotation and sticky offsets are applied after layout by `transform_of` (and the rotations path), which paint, hit testing, extents and accessibility bounds all use. Shapes follow the rule adopted for corner radii: one function, used in lockstep by painting and hit testing (`paint::corner_radii`, `frame::shape_of`, `frame::sided`).
- **CSS block flow is a translation.** A CSS layer (a `craft_css` crate, used by the conformance runner and any host that lays out CSS) translates `display: block` to a vertical `Sequence` that stretches its children across, with `margin: auto` centering as item alignment, and with margins already collapsed. Collapsing is a function of the tree in the subset conformance covers: adjacency (no padding, border or content between), emptiness (auto height, no in-flow content, zero minimum) and the arithmetic of positive and negative margins are all static. So the translation computes collapsed margins once, with the verified kernel in `block_flow.rs` moving to the CSS layer. The engine loses its only arrangement that exists for conformance alone, and craft_ui already never produces it.
- **Mirroring becomes one rule.** Right to left is today spread over the lowering (sides traded, origin flipped), paint (`sided`), text (bidi base level), icons (mirrored paths) and, for CSS, the translator (physical insets). With `Mirror` as one rewrite on the layout term and `sided` as its paint counterpart, the spread reduces to those two functions plus text and icons, which are content rather than layout.

## 4. Verification

The existing proofs are kept:

- the scheduler (ordered plans, batch order, warm sweep, cycle cut);
- the kernels;
- the attribute-grammar framework;
- placement geometry;
- the hit-test and repaint proofs in `ui/`.

The proofs about modes are restated over the interface:

- **Locality.** `finish_locality` is proved today for every slot of every node under every layout, by enumerating modes. It becomes a theorem over any arrangement whose phases read only what `reads` declares, plus one obligation per arrangement: its reads stay within its declaration. The Wrap share proofs (`share_trace`, `wrap_share_locality`) become that obligation for a wrapping `Sequence`.
- **Noncircularity.** It follows from the attribute ranks: synthesized before inherited, chains left to right. This is the framework's existing theorem, applied to declared reads instead of hand-written rows.
- **Placement completeness and sibling progress** (`placement_complete`, `executed_sibling_plan`) are proved for the generic driver over any `Chain`. Each arrangement adds only its own geometry.
- **Policies** keep their functional specs, as `wrap_balance` has today: never more lines, operation for operation in `FrameFloat`.

Most existing lemmas move rather than change. The largest proof work is the generic locality theorem and the derived registration rules.

## 5. Representation and performance

- **Per-element memory stays within the wasm budget.**
  - A node record holds packed per-axis constraints, an arrangement tag with small parameters, and the item record (a union keyed by the parent's tag).
  - Large parameters (track lists, policies with data) live in a per-tree side table indexed by `u32`.
  - The target is the same or smaller than today's `LayoutParams` plus records, under the per-element measurement in `ui/tests/memory.rs`.
- **Specialization, not interpretation.** The driver is generic and monomorphized. The batch fast paths survive as declared specializations (§2.2), measured by the real-workload benchmarks' `full_p50` (forced warm sweep) and warm columns.

## 6. Migration

One phase (decided 2026-11-29), in this order inside it. The gates hold at the end and are run at each step that can run them:

- golden 0 mismatches;
- the conformance ratchet (1,184 fixtures at the start, 1,442 now);
- `proofs/view.rs` in both configurations;
- the UI suite and difftest;
- the wasm build and per-element memory;
- real-workload timings within noise.

1. **The node record and the interface.**
   - The `BoxRules`, `Measure`, `Layout` and `Item` records, with `LayoutParams` lowering to them.
   - The `Arrangement` interface and the generic driver.
   - Change detection per part.
2. **`Sequence`.** Over today's stack and wrap kernels, with `Distribution`, `Arrange` and the `Lines` policy. Balance and the last line become policies. The stack and wrap match sites go.
3. **`Grid`.**
   - `Tracks` on both axes, so row templates come with it.
   - `Placement`: sparse, dense, explicit, and lanes with stored chain state; template lanes on that state.
   - Subgrid as inherited tracks.
4. **`Overlay`.** Out-of-flow items in any container.
5. **Block flow out of the engine.** The CSS translation in `craft_css` replaces `Flow`; the conformance runner moves onto it with no fixture lost.
6. **Dependencies from declarations.** Registration rules and incremental read sets derived from `reads`, with the scheduler's graph checked equal to today's on the golden corpus, edge for edge; then per-mode rules deleted. Locality restated over the interface; edit seeding proved on the part-level read model.
7. **The public terms and the typed API.**
   - `Handle<L>`, typed items, and `set_layout` for switches.
   - The dynamic API with item validation.
   - `LayoutParams` kept only as the golden corpus's input until the corpus is re-expressed, then removed.
8. **The UI.**
   - Containers typed by layout, and items set by the parent with capability traits.
   - One `switch()` for layout and content cases, kept mounted, with `on::<Kind>` items; the gallery's router keeps each page's state across navigation.
   - `LayoutDefaults` as ordered rewrite rules.
   - The about 120 item call sites moved, and the about 650 `h_flex`/`v_flex`/`div` sites moved to `row`/`column` (§7.6).
   - `layout_params` becomes translation plus rules.

### Status (2026-12-01)

**Done:**
- Step 7, the public terms: `craft_layout::{NodeSpec, BoxRules, Measure, Layout, Item, Handle<L>}`.
  - The dynamic API `LayoutTree::add` / `set_item` / `set_layout` / `set_layout_with` rejects items that do not fit with `TreeError::ItemMismatch`.
  - The typed API is `set_root` / `add_child` / `add_free` / `rearrange`; `tests/model.rs` and a `compile_fail` doctest cover it.
  - `LayoutParams` is still the solver's input: specs lower to it.
- Step 8, the UI.
  - Typed containers and parent-set items; the about 650 constructor sites and the item sites moved.
  - `switch` and `switch_on`, kept mounted, with `on::<Kind>` and seven `compile_fail` checks. The gallery's router runs on `switch`.
  - `layout_params` is a base translation followed by the `LayoutDefaults` rules in their documented order. It was checked equal to the old lowering on every element of the UI and gallery suites before the old one was removed.
  - Grid cells take `items_*` and `align` vertically.
- Gates for this step:
  - UI 401, gallery 9 and GPU 6 tests pass.
  - The gallery is pixel- and accessibility-identical to the build before the step on every page at 1280×820.
  - At 420 px wide (188 px beside the sidebar), tags and links differ. Their `self_start` in a look became an intrinsic `w_fit` / `h_fit`.
    - A tag in a centered row now sits centered rather than at the top.
    - A tag inside another row item (the Tasks page's priority button) counts its whole width toward that item's minimum, so the item no longer squeezes it to one character per line.

**Step 3 in part: grid row templates.**
- `LayoutParams::grid_rows` (`Grid::rows`, the UI's `grid_rows(&[Track])`) gives the tracks across a grid's main axis.
  - They are sized as its columns are, with the column template's verified kernels on the other axis: fixed, `fr`, `minmax(px, fr)`, and content-sized `fr` rows.
  - Rows past the template are empty tracks.
  - An edit to the template rebuilds the graph; the fast paths take the general path for such a grid.
- Conformance: grid 38 → 254 fixtures, all 1,184 → 1,400, with no ratcheted fixture lost.
- Not yet: CSS's `auto` and content rows, implicit tracks (`grid-auto-rows`), and its `fr` intrinsic rules for spanning items.

**Step 5 done: block flow is out of the engine.**
- `ChildrenLayout::Block`, `Size::Auto` and `Margin::AUTO` are gone. So are block placement, the margin fold and its arena, the block request walk, the three block flag bits, and their proofs (`block_flow`, `block_schedule`, `margin_storage` and the Kani `block_flow_native`).
- `craft_css::BlockFlow` lowers marked block containers to columns before a solve:
  - margins collapse statically: adjacent siblings, a parent with its first and last child, and boxes that collapse through (no in-flow children or content, a zero or auto height or a zero maximum, no minimum, no padding);
  - an auto width is shrink-to-fit: `FitContent` with a `Fill` maximum, counted from the maximum;
  - a flexible height under an auto-height parent becomes `FitContent`, and padding floors the height;
  - auto inline margins become alignment.
- The conformance runner and the browser workload use it. Conformance: 1,400 → 1,442 fixtures, with no ratcheted fixture lost.
- Golden: the rounding tape's block group is now a lowered column, and its 202 pixel-scale frames were re-recorded. The other groups and tapes are bit-identical.
- Not covered: collapse-through is decided from the declarations, so a box whose measured content turns out empty does not collapse through. Clearance and floats are not translated.

**Step 2 in part: one `Sequence` in the engine.**
- `ChildrenLayout::Stack` and `ChildrenLayout::Wrap` are one `ChildrenLayout::Sequence { axis, arrange, spacing, lines: Option<Lines> }`. The line policy (`Lines { gap, balance, last_line }`, shared with the public `Sequence`) moved out of the separate `LayoutParams::wrap_lines` field, so it exists only where lines do.
- `ChildrenLayout::{wraps, balanced, last_line}` are dual exec/spec helpers; the stack-or-wrap alternations at the match sites became one pattern.
- 306 sites were rewritten mechanically. Golden, conformance (1,442), the engine suites and `view.rs` (2,117) are unchanged.

**Step 3 in part: content-sized tracks.**
- A `Track` is CSS's `minmax(min, max)`: `TrackMin` is `Px`, `Auto`, `MinContent` or `MaxContent`; `TrackMax` is `Px`, `Fr`, `Auto`, `MinContent`, `MaxContent` or `FitContent(px)`. The constructors are `px`, `fr`, `minmax`, `auto`, `min_content`, `max_content`, `fit_content` and `between`.
- `grid_content::resolve_tracks` is CSS's track sizing for single-track items:
  - floors and growth limits come from each track's bounds and its items' contributions;
  - free space grows the tracks equally to their limits;
  - without `fr` tracks, the `auto` tracks stretch;
  - the result is a fixed-and-`fr` template that the existing kernels size.
  It is verified against its specification in the float model.
- In the engine:
  - A grid's Final on an axis whose template reads its items lists the items' declarations as inputs. It then resolves the tracks as a finish effect (`ResolveTracks`, like the width grid's cell assignment), stored per grid in `LayoutData::content_tracks`.
  - Items' extents, placement and `NodeView::grid_geometry` read the resolution. A content-sized grid's own size resolves the tracks at their limits.
  - A templated axis never takes the seeding or direct-Final shortcuts, and an item's margin edit seeds its parent's Final.
- Not yet:
  - items spanning several content tracks (they do not size them);
  - implicit `auto` rows (without a template, rows are uniform);
  - percentage tracks and `repeat(auto-fill)` of content tracks;
  - a subgrid's window of content tracks.
- Conformance: 1,442 → 1,782 (grid 254 → 586).
- Since (as of 2026-12-01): `src/grid_sizing.rs` is CSS's track sizing for any number of tracks, so the first three items above are done. Items spanning several tracks size them (taken in order of span, items crossing a flexible track last); implicit tracks (`LayoutParams::implicit_tracks`, CSS `grid-auto-columns` and `grid-auto-rows`) are sized with the template's; tracks take percentages. Conformance: 2,949 (grid 1,583). Still not: `repeat(auto-fill)` of content tracks, and a subgrid's window of content tracks.

**Steps 1 and 6 in part (2026-12-01): the arrangement interface in the engine.**
- `src/arrangement.rs` holds the interface's declarations. `Overlay`, `Sequence` and `Grid` are the arrangements, each with its layout's parameters, and `Arranged` is the one enum the engine matches on (`arranged(layout)`). Every arrangement declares its `reads(phase, axis)` as a `Reads` record: the node's even share, its line words, its Final across the axis, its items' declarations, their margins.
- **Dependencies come from the declarations.** The host's topology predicates (stack parent, parent Flow, the other parent Final, intrinsic Flow, content tracks, flow mode), the proofs' link premises (`parent_links`, `intrinsic_links`) and the edit seeds' contexts are computed from `reads`. The former per-mode rules were asserted equal to the derived ones on every evaluation of the engine suite and the golden corpus in a debug build, then deleted; `arrangement::derived_axes` and `derived_reads` prove the closed forms for every layout.
- **The phases go through the interface** (`src/sizing_finish/arrange.rs`, trait `Sizing`):
  - Allocate: `budget`, a child's budget from its parent's box. The driver reads the line or the parent's Final as `reads` says, calls the parent's arrangement, and subtracts margins where `reads.margins`.
  - Intrinsic: `content`, the children's extent and gaps from their contributions. `fit_content` is the driver.
  - Finish: `finish`, what a published Final leaves for the children (a grid's cell assignment and item-sized tracks).
  - Placement starts each parent's `Chain` (the former `Mode`) from its arrangement.
- **Locality is a theorem over the interface.** Each arrangement states what its budget and its content read beyond the defaults (`same_budget_reads`, `same_content_reads`) and discharges two obligations per phase: the value depends on nothing else (`budget_local`, `content_local`), and those reads are data and state the scheduler tracks for the slot (`budget_reads_tracked`, `content_reads_tracked`). `parent_locality` and `intrinsic_locality` call them through `Arranged`; a new arrangement has to implement them to compile. The five intrinsic producers of `compute_size`'s contract are kept as a derived characterization (`intrinsic_cases`).
- The edit-seeding dispatcher (`src/incremental/readers.rs`) is verified again: it had been in no proof root since the incremental solver was removed.
- Gates: golden 0 mismatches; conformance 2,949 with no ratcheted fixture lost; the engine suites; `proofs/view.rs` in both configurations (2,247 verified).
- Timings against the inline dispatch it replaced, on the six real workloads: instruction counts within 0.7%, steady full and incremental frames within 3%, cold first solves within 2% on five. The sixth (`browser/product_catalog`, +8% cold) executes the same instructions; its extra time is branch mispredictions in the parameter-interning comparator, whose code is unchanged, so it follows the binary's layout.

**Step 1 finished (2026-12-01): change detection per part.**
- `incremental::Parts` names the parts of a node's parameters by owner (§2.5): rules, measure, layout, item, and what no part holds (visibility, frame and shape). Each field has one owner, in one exhaustive pattern.
- An edit carries the parts it changed. `update_node_params` compares the record once to find them; the typed setters (`set_rules`, `set_measure`, `set_item`, `set_layout`) write one part into the node's parameters and compare only that part, so the node's other parameters stay as they were (they used to be rebuilt from the spec, dropping what no spec holds).
- The scheduler's rules read only the parts that can concern them (`State::parameters_changed`, `NodeChange::between`): a changed item cannot change the node's declarations, and only an item, a layout or a visibility change can be a placement-only edit.
- `tests/edit_fields.rs` edits every parameter, one at a time, on a container, an item and a nested container, under nine arrangements and three container shapes, and compares each frame (and the edit undone) with a fresh tree, bit for bit: 5,184 cases. It found three reads that change detection missed. A wrapping sequence's `balance` (its line breaks stayed) and a grid's implicit tracks and track alignment (its rows stayed) now re-register their node. A corner-avoiding container's size across an axis is read by its insets along the axis (`geometry::declared_bound`), not through a slot: editing its height left its children's widths as they were. That change now counts as an inner change on the other axis (`NodeChange::between`), which seeds its children's budgets and its own content size there; the Kani oracle states it.
- The Kani registration harness runs again (`proofs/same_input.py`): its oracle knows the size rules, the column kinds, lanes and balance, and both harnesses pass. It found the comparator disagreeing with bit equality: transforms and outlines were compared as floats (so `+0` and `−0` were one input), and a subgrid never equalled itself (so re-setting its parameters always rebuilt the graph). Both are fixed.

**Step 3 in part (2026-12-01): lanes over a template.**
- A grid with `lanes` and a column template has lanes of its tracks' widths. An item is as wide as the lane it lands in, and it lands in the lane that ends highest once the items before it are placed, so its height can follow from that width (text, an aspect ratio) and the next item's lane from that height. Before this a template grid ignored `lanes` and laid out rows.
- This is the sibling dependency §2.2 gives `Chain` for. The arrangement declares it (`Reads::chain`), and the dispatcher's topology has a chain input (`Topology::chain`, `sizing_requests::chained`):
  - a chained item's slots that read its parent along the lanes, and its Final across them, list the Final across of the item before it;
  - the grid's content size across the lanes lists its last item's Final there: its content is where the chain ends.
- The lane itself is not stored. Where an item's cell is read (`FinishAccess::grid_column`), the host folds the verified lanes kernel (`lanes::Lanes::place`) over the Finals of the items before it; the chain inputs make those ready. Placement runs the same fold over the same Finals (`Chain::Grid`), so sizing and placement agree on every lane. Nothing is written per child, and no fast path has to run an effect to keep a chain alive.
- The fold resumes along a pass (`LayoutData::lane_memos`): a pass runs a chain in order, so each item's lane continues from the one before it, and a grid of `n` items costs `n` kernel steps, not `n²`. The memo is cleared when a pass starts and dropped when a chained Final is published out of order; debug builds check every lane it gives against the plain fold. Capture finds an item's predecessor through a previous-sibling table built for the children of chaining grids only (`TreeAdapter::previous_sibling`, whose default walks the parent's children). 4,000 chained items solve in 4.3 ms and re-chain after an edit to the first in 1.3 ms; the same grid laid out in rows takes 2.9 ms.
- A link of the chain can move while its own size stays (the item before it grew). So a chained item's Final across the lanes is never a prepared constant, always runs on the general path and always notifies its readers; a margin across the lanes seeds it (`registration_rules::Context::chain_link`).
- Ordered frames have no place for a slot that follows a sibling: `ordered_plan::hides` assumes none does, and the glue refuses such trees, which run on the scheduler.
- Tests: `tests/grid_lanes.rs` (lane widths, heights that follow lanes, spans and fractions, an edit sequence against fresh solves), the one-field-edit differential test with a template-lanes container (1,674 cases in all), and `ui/tests/grid_areas.rs` through the UI (`grid_cols(GridTemplate::list(..)).grid_lanes()`).
- Gates: `proofs/view.rs` 2,248 verified in both configurations; the engine suites (376 tests, release and debug); golden 0 mismatches; conformance unchanged; UI 460, gallery 10 and GPU 14 tests; the wasm builds.
- Not covered: a subgrid's lanes (it lays out rows, and the UI warns), and a template's content-sized tracks under lanes (they are sized as the grid's rows would place its items).

**Step 3 finished (2026-12-01): subgrid rows.**
- `LayoutParams::subgrid_rows` (`Grid::subgrid_rows` in the typed model, `grid_rows_subgrid()` in the UI): a grid that is an item of a grid takes the parent's rows it spans, with the parent's gap between them (CSS `grid-template-rows: subgrid`), as `MainAxisCellSize::Subgrid` gives it the parent's columns. The parts of cards side by side line up row by row.
- It mirrors subgrid columns: `sizing_finish::subgrid_rows_from` is the window of the parent's row template from the subgrid's assigned row (the verified `grid_template::window`), or as many equal rows as it spans where the parent has no row template; `Grid::budget` sizes its children's cross extents from it, and locality tracks it as state (`same_state`, `same_budget_reads`). Placement and `NodeView::grid_geometry` read the same window.
- Like subgrid columns it takes a fixed or flexible parent template. A parent's content-sized rows are not sized by a subgrid's children (CSS's main use of subgrid rows with `auto` tracks): that is "a subgrid's window of content tracks", still not done on either axis.
- Tests: `tests/grid_rows.rs` (the parent's rows and gap, a subgrid placed lower, an edit sequence against fresh solves), two subgrid edits in `tests/edit_fields.rs`, and `ui/tests/grid_areas.rs` through the UI.
- Gates at the end of this step: `proofs/view.rs` 2,250 verified in both configurations; both Kani harnesses; the engine suites (379 tests, release and debug); golden 0 mismatches; conformance 2,949; UI 461, gallery 10 and GPU 14 tests; the wasm builds.

**Step 6, tested harder (2026-12-01): random edits against fresh trees.**
- `tests/shaped_edits.rs` builds random scenes (a container with a random arrangement, shape, padding and row template, items of every size form, a nested container), applies random field edits one at a time and in sequences of six, and compares every frame with a tree built from the edited parameters, bit for bit. It also solves each fresh tree twice. A frame that reports a dependency cycle is compared by its report alone, as the golden corpus does. One mode has no shapes at all (boxes in boxes). `SHAPED_EDITS=n` runs `n` times the scenes; at 400 it is 2.4 million single edits and 800,000 sequences per mode, in two minutes.
- `tests/edit_fields.rs` edits each field once with one value, and the golden corpus has no grids with row templates, no turned items and no shapes. The random test found ten defects that both had missed, most of them reads that no slot lists. Each is fixed where the read is:
  - A corner-avoiding container's region on an axis reads its padding on both axes, its declared size across, and (per item, per cell) its gaps: any of them now counts as an inner change on both axes (`NodeChange::between`). A change of its children's origin rebuilds its graph, since contour spacing and per-cell insets are off while flipped.
  - A grid with a row template or implicit tracks resolves them at its Final, from its inner extent, its gap and its pixel bounds. A padding or gap edit left a fixed-size grid's Final alone (now seeded: `Context::templated`), and a minimum or maximum edit left its content size alone (now an inner change).
  - A grid that counts its columns from its width and sizes its rows from its items read its items' rows before its column Final had assigned them: its row Final now lists its column Final as an input (`sizing_requests::content_inputs`, with the dispatcher's proofs). This one changed a first solve too, after a structural edit.
  - Lanes have no rows, but a row template beside `lanes` sized the items across the lanes from whichever row the last placement had left them in: solving the same tree twice gave two layouts. A grid in lanes now ignores its row template in sizing (`sized_axis`, `Grid::budget`).
  - A turned child reads its parent on the other axis and a transformed one on both. A parent's inner change seeded only the child's same axis, and the child's own margin and weight seeded only its same axis: both now reach both axes (`readers.rs`).
  - Content tracks read a turned item's size, minimum, padding and scrolling on the grid's axis, not the item's own (`solve::axis_sizing`), so a turned Fill item counted as a fixed one from its last Final.
- The Kani oracle states the new change-detection rules (`proofs/node_change.rs`), and the dispatcher, liveness, ordered-plan and seeding proofs cover the new input and seeds.
- Gates after these fixes: `proofs/view.rs` 2,250 verified in both configurations; both Kani harnesses; the engine suites (382 tests, release and debug); golden 0 mismatches; conformance 2,949; UI 461, gallery 10 and GPU 14 tests; the wasm builds. Timings were not measured again.

**Fast paths as declared specializations (2026-12-01, §2.2 point 3).**
- `arrangement` names the layouts the batch fast paths are written for: `stack` (a sequence on one line, with its axis, arrangement and gap), `wrap` (a sequence in lines, with its line policies), `greedy` (lines broken greedily with the last like the others: the wrap leaf roster's), `lineless` (an overlay or a stack: what the leaf specializations accept as the leaf's own layout), `equal_cells` (a grid of counted or width-derived columns with equal rows: `DirectSize::GridFill`) and `any_grid`. Each takes the layout apart field by field.
- The scheduler, its fast paths, the fill finisher and the preparation passes ask these, or (in the verified modules, whose patterns their proofs read) name every field of the layout. 68 patterns that ended in `..` are gone from them. The two places that choose a child's direct `Fill` operation (`batch.rs`, `warm.rs`) are now one chain over the specializations, with the general path last.
- `tests/specializations.rs` scans those sources and fails on a rest pattern over a layout. A new policy field is then a compile error in `arrangement` and at each exhaustive pattern, where its author decides; before, it was accepted silently wherever a `..` stood, which is how wrap balance and lanes each reached fast paths that did not handle them.
- This is the applicability half of the design point. The fast paths are still separate code from the arrangements' `Sizing` implementations, not implementations of the interface.
- Gates: `proofs/view.rs` 2,256 verified in both configurations; the engine suite (384 tests, release) with golden 0 mismatches.

**Against Chrome (2026-12-01).** `benchmarks/chrome/` lays the same generated trees out in headless Chromium 156 and in craft (through the conformance translator), checks every rectangle equal, and compares Blink's `Layout` trace time with craft's edit and solve: 3.0× for a first layout, 7.1× for a resize and 5.0× for a local edit in craft's favor (geometric means over ten workloads of 1,000 and 10,000 boxes; 1.3× at the closest, an edit that moves most of a long list). Building it found that the translator gave a growing flex item no automatic minimum (`min-width: auto`): it now does, the workloads use CSS's defaults throughout, and conformance is 2,953 (four more flex fixtures, none lost).

**Subgrid lanes (2026-12-01).**
- A subgrid with `lanes` stacks its items in the tracks of its parent's template it spans: `arrangement::template_lanes` covers `MainAxisCellSize::Subgrid`, so its items chain as a template's do, and the host's fold (`Solve::chain_lanes`) and placement (`placement_modes`, `Chain::Grid`) take as many lanes as its window has tracks.
- A subgrid that is itself an item of a lanes grid takes its window from its lane, which is folded from the items before it and never stored: `Solve::item_column` is the one reading of an item's column (its lane, or its assigned cell), for sizing's lane count, `FinishAccess::grid_column` and placement's `subgrid_template`. Placement read the stored cell before, which is not the lane.
- Its children read that window while its own size can stay the same (a subgrid spanning two lanes of 50, 100 and 50 is 150 wide over either pair, with a first column of 50 or 100). They now follow its Final across its parent's chain (`Solve::chain_input`): a child's `Fill` or fraction along its tracks, and, where the subgrid chains its own items, the first item's Final across them, which the later ones follow. The random edit test found both: the first as a stale height after an earlier sibling's edit, the second as a rebuilt solve that differed from a fresh one.
- Tests: `tests/grid_lanes.rs` (a subgrid's lanes are its parent's tracks, restacked by an edit; a subgrid following its lane when only its window changes, which fails without the chain input), and subgrids in the random scenes of `tests/shaped_edits.rs` (300 times the scenes: 1.8 million single edits and 600,000 sequences per mode).
- `NodeView::grid_cell` still reports a laned item's assigned cell, not its lane (for equal lanes and template lanes alike): the lane is not stored.
- Gates: `proofs/view.rs` 2,256 verified in both configurations; both Kani harnesses; the engine suites (386 tests, release and debug); golden 0 mismatches.

**Content-sized lanes (2026-12-01).**
- A lanes grid's tracks that read their items (`auto`, `min-content`, `max-content`, `fit-content`) are sized from every item in every lane it could land in, as CSS's masonry sizes its tracks (`solve::axis_sizing`). An item's lane comes from the items before it, which are sized by their lanes' widths: the widths cannot wait for the lanes. Before, the tracks were sized from the cells auto-placement would give the items in rows, which lanes do not use: a lane could be narrower than the item that landed in it.
- Tests: `tests/grid_lanes.rs` (`content_sized_lanes_fit_every_item`: lanes of `auto`, 50 and `auto` are 80, 50 and 80 for items of 80, 40, a fill and 30, and follow the widest item when it narrows); the random scenes already had content tracks under lanes (200 times the scenes pass).
- Gates: the engine suites (387 tests, release and debug); golden 0 mismatches; conformance 2,953. The change is in the host's item gathering, outside the proof root.

**A subgrid over item-sized tracks (2026-12-01).**
- Where its parent sizes tracks from its items (`auto`, `min-content`, `max-content`, `fit-content`, implicit tracks), a subgrid's tracks are the parent's as the parent's Final sized them, columns and rows alike: `FinishModel::finish_subgrid_window` gives its window of them as fixed tracks with the parent's gap, and `subgrid_tracks` and `subgrid_rows_tracks` take it where there is one. A template of fixed and flexible tracks is still re-resolved in the subgrid's extent, where it comes out the same. Placement (`place.rs`) and `NodeView::grid_geometry` read the same window (`solve::resolved_subgrid_window`).
- The proofs did not change shape: the two window functions were already what locality compares (`same_budget_reads`, `same_state`), so they now stand for a window that can come from state.
- A subgrid's child follows the parent grid's Final on the axis (`Solve::chain_input`), which writes the tracks, whatever the subgrid's own size reads: a card of a fixed height moves its parts with its parent's rows.
- The random edit test, with subgrids and subgrid rows now in its scenes, found three more reads that nothing listed, all older than this change: a subgrid's children read its parent's gaps (a grid with a subgrid item is captured again when its gaps change); a subgrid's row in a grid that counts its columns from its width is assigned at that grid's Final (its children now follow it); and a lanes grid with item-sized lanes starts its chain from its own Final, which writes their widths.
- Still not as CSS: a subgrid's children do not size its parent's tracks. The parent's item-sized tracks are sized by its other items and by the subgrid as a whole.
- Tests: `tests/grid_rows.rs` (`a_subgrid_takes_rows_its_parent_sized_from_its_items`: rows of `auto`, 40 and `auto` sized by a second column; the card's parts on them; an edit; a fixed-height card), and the random scenes.
- Gates (2026-12-01): engine suites 388 passed in release and debug; golden replays 0 mismatches (20,000 single edits, 10,400 sequence frames, 303 rounding frames); random edits at 400× scenes pass; conformance 2,953; proof root `proofs/view.rs` 2,256 verified in both configurations.

**Not yet:** the rest of step 6.
- Edit seeding proved on the field-level read model. Locality still compares whole parameter records. First stage done (2026-12-01): the geometry model's values take only the fields they read (`geometry::ShapeFields` for a node's own shape, `ChildShape` for what its contour saving reads of its children; `shape_fields`, `child_shapes`), so two nodes that agree on those agree on every shape value. Second stage, first cut (2026-12-01): locality compares fields, not records. `sizing_finish::FinishFields` holds every field the finishers read: all but the placement-only `track_align`, `anchor`, `window_overflow`, `grid_start` and `disabled`. `same_data`, the arrangement obligations, the intrinsic and flow lemmas and `sizing_child`'s fill lemmas take `same_fields` (equal `FinishFields`). Children enter as `flow_fields`. New bridging lemmas: `same_fields_spans` and `same_fields_automatic` (grid tracks and automatic minimums), `flow_fields_reads` (pulled margins, contour shapes), `content_gaps_local`. Proof root 2,260 verified in both configurations. So an edit to a placement-only field provably changes no sizing value.
  Per-kind read sets (2026-12-01): a declared scalar slot's own reads are `ScalarFields` (its declarations, fill weight, margins, placement, grid span, frame); a Final's are `FinalFields` (its declarations, scrolling, grid span, frame and shape); an EvenShare's are its shape fields with its frame; intrinsic slots read all of `FinishFields`. `same_scalar_data`, `same_final_data` and `same_share_data` replace `same_data` in `scalar_locality`, `parent_locality`, the arrangements' budget obligations, `final_locality` and `share_locality`, with bridges from `same_data`. Root 2,263 verified in both configurations.
  The read sets found a stale layout. `scrolls` is in a Final's read set (a scroll container's automatic minimum is no floor, `automatic_floor_at`), but no edit category, structural rule or rebuild covered it: turning scrolling on alone, on a node with an automatic minimum, left its old size. Fixed by recapturing the graph on a `scrolls` edit (`batch.rs::parameters_changed`); `tests/contour_edits.rs` checks it, and the random edit test now edits `scrolls` and automatic minima (it finds 46 stale scenes at 200× without the fix). The same check of `position` (read only by a contour-spaced parent's saving) found it covered: a child edit under a contour-spaced parent rebuilds (`layout_tree.rs`), also in `tests/contour_edits.rs`.
  Left: seeding completeness as a proof. The read sets above, `NodeChange::between`'s categories (the Kani oracle `proofs/node_change.rs` pins them down), `readers::edited`'s seeds per category, and the rebuild conditions (`parameters_changed`, the contour-parent rebuild in `layout_tree.rs`) have to be shown to cover every read field together. The single `FinishFields` set is coarser than the seeding (`readers::edited` seeds by field and kind), so completeness cannot be stated against it. Seeding does not work on fields either: `NodeChange::between` sorts an edit into declared sizes, inner per axis, margin per axis, fill weight and content, and other field changes (positions, contour inputs, grid structure) take other paths, such as a rebuild in `batch.rs::parameters_changed`. Completeness therefore has to model all three together (`NodeChange::between`, `readers::edited`'s seeds per category, the rebuild conditions) against the per-kind read sets.

## 7. Decisions

Made 2026-11-29:

1. **Public input.** The terms are the engine's public API (typed handles and items), with a dynamic API for hosts that build trees from data.
2. **Item typing.** A compile error, with item properties set by the parent (§2.3).
3. **Block flow.** A translation in the CSS layer, not an arrangement (§3).
4. **Milestone.** All of §6 as one phase.
5. **Constructors.** A sequence is built with `row()` or `column()`, or with `sequence(axis)` when the axis is reactive (`row().wrap()` is still a `Sequence`). Both start with the same cross-axis default, stretch; centering is written out (`.items_center()`). `grid()` builds a `Grid`.
6. **Aliases.** `h_flex()` (`row().items_center()`, as GPUI-Kit's), `v_flex()` (`column()`) and `div()` (`column()`, as GPUI's box) are aliases with their exact current behavior. They sit outside the prelude, for the GPUI-Kit port (`tests/kit.rs`, `compare-gpui`) and for code ported from GPUI. craft's own components, the gallery and the tests move to `row`, `column` and `sequence`: about 650 call sites (111 `h_flex`, 158 `v_flex`, 380 `div`). The rewrite is mechanical and keeps layouts identical (`h_flex()` becomes `row().items_center()`), checked by the difftest and the golden corpus; it is part of the UI step (§6.8).
7. **One `switch()`.** Layout cases and content cases are one `switch()`, which never unmounts by default; shared children's items take `on::<Kind>()`, one slot per arrangement kind (§2.4).
   - **Enumerable keys** (unit-variant enums, `bool`) give their cases as a struct literal with a field per variant (`width_views::Cases { Wide: …, … }`), generated by `#[open_enum]` or `cases!`. It is exhaustive by construction and needs no default.
   - **Other keys, or a few cases and a default,** use the builder: a case is a block closed by `end_case()` or one view, and exactly one `case_or_default` is required, enforced by the builder's type. Children are placed in the order written, and `.cases(|s| …)` holds loops and conditionals, one arrangement kind per closure.

   `either`, `choose`, `on_a` and `on_b` are gone.

Open:

- **Capability traits.** The list: `Aligns`, `Grows`, `Spans`, `Orders`, `Insets`. Any property two arrangements read with the same meaning belongs in one.
