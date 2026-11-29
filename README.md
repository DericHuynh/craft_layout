# `craft_layout`

`craft_layout` is a UI layout library that uses a new algorithm. It is a fork of `keru_layout`, the layout crate of the [Keru GUI library](https://github.com/kekelp/keru/), available here as a self-contained crate.

## The Idea

Most layout algorithms will do one or more traversals of the tree of UI elements and calculate the size and position of each element as they go.

However, the kind of dependencies that layout libraries usually expose can go along the direction of the tree (`Frac`, `Fill`), but also in the opposite direction (`FitContent`), or "laterally" (`AspectRatio`, wrapping text).

In short, the idea of this library is to consider the resulting graph of dependencies and to solve it directly. The algorithm traverses the abstract dependency graph rather than the real UI tree.

## Advantages

- Performance: this library is very fast. [See this page for benchmarks](https://kekelp.github.io/arewelayoutyet/). Forked from [this repo](https://github.com/marc2332/arewelayoutyet) from the Torin author.

    `craft_layout` is the fastest or close to the fastest in all the categories that it supports. While other libraries have their strengths and their weaknesses, `craft_layout` is consistently fast in all cases. 
    
    It's likely that the other libraries are going faster when their top-down or bottom-up traversals of the UI tree happen to line up with the real structure of the dependency graph, and slower when the shapes don't match as well. By traversing the dependency graph directly, the new algorithm has more consistent performance regardless of the layout.

- Correctness: in some rare cases, such as layouts with many `AspectRatio` dependencies, a traditional tree-based algorithm would have to perform many traversals of the UI tree in order to finally compute the correct results. To avoid spending too much time on layout, many libraries will cut corners and silently produce an inconsistent layout.

    I wrote about one of these cases in this older [blog post](https://kekelp.github.io/keru/blog/layout/).

- Developer Experience: while it's usually not a problem to work around the correctness issues of traditional layout algorithms, it can still be confusing to run into them during development. Using a more consistent algorithm leads to fewer surprises and less confusion.

- Debuggability: almost all layout systems can express cyclic dependencies between elements, but in a traditional tree-based algorithm, this will result in a silently "broken" or inconsistent layout. With this algorithm, we can give the user a clear warning and an accurate list of the nodes that were stuck in cycles.

## Benchmarks

Run `cargo bench --bench real_workloads` for browser, Linux compositor, and CAD layout scenarios. The suite measures full and incremental layout over the same edit sequences. [Workloads and measurement method](benchmarks/real_workloads/README.md)

The benchmark handoff covers first solves, peer engines, application edits, and topological-order experiments. [Benchmark runners and adapters](benchmarks/README.md)

## Usage

`craft_layout` has a trait-based API similar to Taffy's low-level API.
There's also an API similar to Taffy's high-level API, where the library owns the tree: `LayoutTree`. Each node can carry a context of your type, read and edited in place with `context` and `context_mut`, and node handles are `Copy`. craft_ui builds its element graph on it.

The trait-based API assumes that you already have a tree of UI elements, and that every UI element roughly corresponds to one layout element. Then, using the library looks like this:

1) Add a `LayoutParams` to each UI node. This is the struct that defines the node's layout role (size, position, stack, grid, etc).
2) Add a `NodeLayoutData` to each UI node. This is a small opaque struct that the solver uses to store per-node intermediate results and flags.

    >The layout solver could store all the `NodeLayoutData`s internally, but then it would have to maintain a mapping between your `NodeId`s and its own internal `NodeLayoutData` ids. If you help the solver out by storing the `NodeLayoutData`s in your own tree, it can go much faster.

    >If your UI nodes already have a lot of data in them, it may be good for performance to store the `LayoutParams` and `NodeLayoutData` separately: for example, in a `SecondaryMap` if the tree is a `SlotMap`, or in a parallel `Vec` if the tree is a `Slab`.

3) Add a single centralized `LayoutData` to your top level struct, or anywhere.

4) Implement the `TreeAdapter` trait for the whole UI tree:

    - Set the `NodeId` type to the Id that can be used to refer to nodes in the UI tree, such as a slotmap key or a slab index.
    - Fill in the `node_layout_params()`, `node_layout_data()`, `node_layout_data_mut()` and `layout_data()` to simply access the data corresponding to that `NodeId`.

    - Implement the `root()`, `parent()`, `first_child()`, `next_sibling()` methods so that the layout solver can read the preexisting tree links of your UI nodes.

    - Implement `measure_text_width()` and `measure_text_height()` for text, or `measure_content()` for other intrinsic content. These methods default to zero.

    - Finally, implement the `write_output_rect()` callback, and make it write provided output rects where you need them to go, such as a `rect` field in the UI node.

    - Optionally, implement the `layout_warning()` callback to notify the user about any cycles or other issues in their layout.

Then, you can call the trait's `solve_layout()` method to calculate the layout and write all the output sizes.

### `LayoutTree` API

Create a `LayoutTree`, then insert nodes into the layout tree to match the structure of your UI tree, run `tree.solve_layout()`, then use `tree.layout()` on each node to extract the results and use them to update the corresponding UI node.

`tree.root()` returns a `NodeId`, and insertion returns a `ChildId`. Borrow either handle for lookups and parent arguments. Moves and removals take a `ChildId`. Choose `Destination::LastChildOf` to append under a parent or `Destination::Before` to insert before a child under that child's current parent. Node operations report stale or foreign handles. `tree.layout()` returns the last published rectangle and reports `TreeError::LayoutUnavailable` for new or disabled nodes. Cloned trees have their own handles, accessible through the clone's root and children. The clone's first solve refreshes its measurements. `LayoutTree::with_capacity` returns a capacity error if the requested reservation fails.

Use `to_svg()` to draw the resulting layout. To reuse an output buffer across frames, clear a `String` and pass it to `write_svg()` or `write_svg_with_text()`.

```rust,no_run
use craft_layout::*;

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let mut tree: LayoutTree = LayoutTree::new();
let row = tree.add_node(&tree.root(), LayoutParams { size: Xy::new(Size::FitContent, Size::FitContent), ..LayoutParams::DEFAULT })?;
let item = tree.add_node(&row, LayoutParams { size: Xy::new(Size::Pixels(100.0), Size::Pixels(20.0)), ..LayoutParams::DEFAULT })?;
tree.solve_layout(Xy::new(800.0, 600.0));
// Read the output rect for the "item" node
let rect = tree.layout(&item)?;
// Draw the layout rectangles as SVG to inspect the layout
std::fs::write("example.svg", tree.to_svg())?;
# Ok(())
# }
```

### Wrapping, margins, and block flow

- `ChildrenLayout::Wrap` lays out successive rows or columns. Choose an axis, per-line arrangement, item spacing, and line spacing. Line breaks use item sizes before distributing the remaining main-axis space to weighted `Fill` children. The tallest or widest intrinsic item sets the cross-axis extent of its line. Cross-axis `Fill` children stretch inside that extent.
- `LayoutParams::margin` takes pairs of physical left/right and top/bottom edges. `Margin::px` accepts finite pixel values, including negative margins. Margins affect the space a child occupies in a stack, wrap, grid, or block, and the output rectangle is the child's box inside those margins.
- `ChildrenLayout::Block` implements CSS normal flow for block boxes. `Size::Auto` fills the containing width for an in-flow block and fits the content on the height axis. `Margin::AUTO` distributes spare inline space, so two auto inline margins center a fixed-width block. Adjoining vertical margins collapse between siblings, through empty blocks, and across eligible parent-child edges. Box dimensions include padding. This mode lays out block boxes in a UI tree. Floats, clearance, and inline CSS formatting are outside its scope.

### Custom content and pixel rounding

Set `LayoutParams::content_measure` to `ContentMeasure::Independent`, `HeightForWidth`, or `WidthForHeight` for intrinsic content such as a chart or embedded view. Use `TreeAdapter::measure_content` or `LayoutTree::solve_layout_with_content_measure` to supply the content-box dimensions. The callback receives the requested axis, any resolved orthogonal content-box dimension required by the mode, and any explicit pixel maximums. Craft adds padding and applies size constraints after measurement. When both text and custom callbacks are needed, use `LayoutTree::solve_layout_with_measurers`. Register changes with `register_content_change` or `mark_content_changed` when content changes independently of layout parameters.

Call `set_pixel_scale(Some(PixelScale::ONE))` on `LayoutData` or `LayoutTree` for whole-pixel output. Use `PixelScale::try_from(device_scale)` to validate a device scale for a higher-density grid. Craft snaps absolute edges and derives local rectangles from those same edges, so shared boundaries stay aligned. Measurements and positioning use unrounded dimensions. Pass `None` to disable rounding.

Pixel snapping uses the CPU features reported usable by Rust. On x86-64, the scale-1.0 path rounds all four edges in binary32. Builds with SSE4.1 enabled use packed floating-point truncation. Portable x86-64 builds reuse the packed kernel for powers of two with normal binary32 reciprocals and can use AVX-512, AVX2, or SSE2 at other scales. When AVX2 is enabled for the whole build, the scaled AVX kernels can inline. Enabling both AVX2 and FMA selects the fused kernel when both features are usable. Other architectures use the scalar implementation. Rust 1.89 or newer is required to compile the AVX-512 kernel. [Dispatch and arithmetic proofs](proofs/README.md)

Stack placement groups in-flow leaf rectangles when a runtime-dispatched AVX kernel can round them together. Each batch fits on the stack, shares the scale constants, and publishes rectangles in sibling order. AVX-512 rounds two complete rectangles per vector.

## Incremental Relayout

`LayoutTree` evaluates its sizes with one of two methods, chosen when it rebuilds. Layout is an attribute grammar: each node's sizes are attributes, and each size reads sizes of its own node, its parent or its children.

- **Ordered frames.** Most trees (Free and Stack containers with fixed, fractional, fill and content sizes, wrapped text and aspect ratios that do not form a cycle) have a static visit sequence, as Blink's LayoutNG does: content sizes go up the tree, parent-relative sizes come down, and an axis whose sizes read the other axis is visited again after it. Such a frame keeps no dependency graph. A full frame walks the sequence once. An edit recomputes the sizes it changes in sequence order, and a size whose value changed recomputes its readers, which the grammar's rules find among the slots of its node, its parent and its children. Every rebuild certifies the sequence. Each size's inputs, as the solver requests them, must come earlier in the sequence and be found by those rules, with every hidden row counted as visible, so later visibility edits stay covered. `BatchLayoutStats::ordered` reports these frames.
- **Scheduled frames.** Any other tree (Block flow, wrapping, grids, cycles) is solved by the batch scheduler. Its first solve captures the sizing dependency graph and orders it with batch Pearce–Kelly. Later solves reevaluate only the sizes the edits reach: a dirty set over the schedule is swept in rank order, and a size whose value does not change stops the sweep from reaching its readers.

Both compute each size with the same code and produce identical layouts.

The `LayoutTree` API tracks edits automatically. Value edits, content edits, viewport changes and placement-only edits keep the graph. Visibility edits and edits that change which sizes depend on which capture the graph again, as do insertions, removals and moves, except for appending or removing a subtree at the end of a parent whose sizes do not read its children, which extends the graph in place. Content measurements are remembered per node by their exact inputs and reused until `mark_content_changed`, `update_node_context` or `invalidate()`; wrapped text heights are remembered the same way.

With a custom `TreeAdapter`, `solve_layout` is always a full solve and needs no registrations. `solve_layout_incremental` uses the batch scheduler after registered edits: call `register_child_attached(child)?` after an insertion (it returns an error for a root or detached child), `register_children_change(parent)` after a removal or reorder (for a move, also `register_child_attached(child)?`), `register_node_change` for parameter changes, `register_content_change` for content changes, and `register_structural_change()` when the location of an edit is unknown. The first incremental solve captures the graph, including on a tree that was never solved; after a full solve it reuses the full solve's measurements. Adapters that return `true` from `retains_output_rects()` receive only the rectangles whose bits changed. `solve_layout_incremental_checked` solves incrementally, publishes a full solve, compares the two complete ordered views bit for bit, and returns `BatchLayoutError::CheckMismatch` when they differ. Incremental solves return the scheduler's statistics.

Measurement results must be repeatable for the same node, constraints, and content. Report content changes so the solver can invalidate reused measurements. Callbacks can update private caches or logs while keeping the current solve's layout inputs stable.

Adapters that use Verus can implement `measurement::Measurer` to prove that their executable measurement code returns the same bits for the same inputs. The contract supports mutable caches and runs without a verifier dependency in ordinary Rust builds. [Downstream measurement verification](proofs/README.md#verify-a-downstream-measurer)

When sizes depend on each other in a cycle, the solver breaks the cycle the way a depth-first search over the sizes does: a size that reads another size still being computed sees its provisional value (zero, or infinity for a maximum), and the size being computed then finishes normally, including its minimum and maximum. The warnings name each such size. The batch scheduler finds the same back edges from the captured graph and reproduces this layout; a tree whose cycle runs through a grid is solved by the full solver's search on every frame, since grid cells and tracks are part of what a back edge's reader sees.

The batch scheduler's graph capture, order repair, rank installation, dependency rows, dirty sweep and cycle cut are verified with Verus, together with the theorem that a sweep with exact change reports computes the same sizes as a fresh evaluation. So are ordered frames: their certification, reader search, edit sweep and full walk, down to the theorem that each leaves every size consistent with its inputs, and that consistent sizes are unique. The verification guide lists what the proofs cover and what still rests on tests. [Layout proofs](proofs/README.md)

### Cargo features

The crate is `no_std` with `alloc` and builds for `wasm32-unknown-unknown`. The default `std` feature adds run-time CPU detection for the SIMD paths; without it, they follow the compile-time target features. `compact` favors code size, as for the web: sizing descends through a shorter native chain before it spills to its heap stack. Layouts are identical either way.

## FAQ

- **Is this the same as the Cassowary constraint solving algorithm?**

    No, it's different. This algorithm doesn't model all dependencies as constraints, doesn't use the simplex method, or anything like that.


## Screenshots

![Layout example](https://raw.githubusercontent.com/kekelp/keru_layout/main/examples/example.svg "Svg output for the layout in `example.rs`")

*SVG output of the `example.rs` example*
