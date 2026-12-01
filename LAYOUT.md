# A compositional layout engine

Design, 2026-11-29. Status: proposal. Companion to [`ui/STYLING.md`](ui/STYLING.md), whose §5b moved styling to "a small set of primitives and one way to combine them". This document does the same for `craft_layout`, and says how the styling engine sits on top.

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
   - **Where it comes from.** It is generated by `open_enum!` into the enum's views module (`width_views::Cases`), and for an app's key enums by a small `cases!` macro.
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

   **Where the cases come from.** `cases!(mod page_cases for Page { Dashboard, Tasks, … })` makes an app enum's `Cases`, its index a `match` that names every variant. `open_enum!` makes one for kit enums declared `enum X in x_views with cases { … }`. It is opt-in: the kinds of n cases are a type n deep, and a 100-variant token enum need not carry it.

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

`ui/STYLING.md` §5b left the UI with primitives (style ops), one size rule, one track vocabulary and explicit `LayoutDefaults` that pass down by an `Inherit` mode. The layout side completes the picture:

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

### Status (2026-11-29)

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

**Not yet:** the rest of steps 1, 2, 3 and 6, the engine internals behind the API.
- The `Arrangement` interface and generic driver, with change detection per part.
- `Sequence` and `Grid` on it: lanes chain state, subgrid rows, `auto` and content tracks.
- Registration rules derived from declared reads, and the restated proofs.
- The Kani registration harness (`proofs/node_change.rs`, run by `proofs/same_input.py`) predates the `size_rule` fields, the new column kinds and row templates. Its oracle needs them before it can run again.

## 7. Decisions

Made 2026-11-29:

1. **Public input.** The terms are the engine's public API (typed handles and items), with a dynamic API for hosts that build trees from data.
2. **Item typing.** A compile error, with item properties set by the parent (§2.3).
3. **Block flow.** A translation in the CSS layer, not an arrangement (§3).
4. **Milestone.** All of §6 as one phase.
5. **Constructors.** A sequence is built with `row()` or `column()`, or with `sequence(axis)` when the axis is reactive (`row().wrap()` is still a `Sequence`). Both start with the same cross-axis default, stretch; centering is written out (`.items_center()`). `grid()` builds a `Grid`.
6. **Aliases.** `h_flex()` (`row().items_center()`, as GPUI-Kit's), `v_flex()` (`column()`) and `div()` (`column()`, as GPUI's box) are aliases with their exact current behavior. They sit outside the prelude, for the GPUI-Kit port (`tests/kit.rs`, `compare-gpui`) and for code ported from GPUI. craft's own components, the gallery and the tests move to `row`, `column` and `sequence`: about 650 call sites (111 `h_flex`, 158 `v_flex`, 380 `div`). The rewrite is mechanical and keeps layouts identical (`h_flex()` becomes `row().items_center()`), checked by the difftest and the golden corpus; it is part of the UI step (§6.8).
7. **One `switch()`.** Layout cases and content cases are one `switch()`, which never unmounts by default; shared children's items take `on::<Kind>()`, one slot per arrangement kind (§2.4).
   - **Enumerable keys** (unit-variant enums, `bool`) give their cases as a struct literal with a field per variant (`width_views::Cases { Wide: …, … }`), generated by `open_enum!` or `cases!`. It is exhaustive by construction and needs no default.
   - **Other keys, or a few cases and a default,** use the builder: a case is a block closed by `end_case()` or one view, and exactly one `case_or_default` is required, enforced by the builder's type. Children are placed in the order written, and `.cases(|s| …)` holds loops and conditionals, one arrangement kind per closure.

   `either`, `choose`, `on_a` and `on_b` are gone.

Open:

- **Capability traits.** The list: `Aligns`, `Grows`, `Spans`, `Orders`, `Insets`. Any property two arrangements read with the same meaning belongs in one.
