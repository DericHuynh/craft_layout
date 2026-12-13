# Storage that scales with what is used

> **Historical.** Design of 2026-12-06. Parts were built as craft_space (shared links) and paged columns (`craft_space::Paged`); the rest was not. What runs is in `ui/ARCHITECTURE.md`.

Status: design, 2026-12-06. Not built. The user's direction: "Aren't fenwick
trees and reactive graphs exactly our signal framework? Why not just use both
and fold it directly into a shared framework."

## 1. The principle

An element should cost what it *uses*, not what its type *could* hold.

- A field nobody set costs about one bit.
- A value nobody reads is not kept: it is computed when a reader asks.
- A summary over many elements (a count, a rank, a sum of extents) costs
  per chunk of elements, not per element, and its structure costs no
  memory: its edges are arithmetic.

## 2. Four copies of one primitive

The same idea is built four times today, each by hand:

| Where | What it keeps | Shape |
| --- | --- | --- |
| `craft_reactive` families (`FAMILIES.md` §3.1–3.3) | members in doubling chunks; `stale`/`dirty` bit planes with `ones` counts | chunked column + presence planes |
| `craft_layout` `LayoutTree` and the adapter core (`layout_tree/external.rs`) | `own_disabled` bits; overlays as a 4-byte index column; content sizes as `Column<_, Option<_>>`; rects as a dense column | per-node columns, each its own encoding |
| `LayoutTree`'s summed stack extents (`stack_units`, `stack_child_at`) | prefix sums of a long stack's children, for O(log n) seeks | a sum tree over one parent's children |
| `craft_ui` `Node` (`graph.rs`) | fixed fields, plus `Option<Box<Extra>>` and `Option<Box<TextPart>>` for what most elements lack | struct with boxed optional tails |

`FRAMEWORK.md` §5 already designs the fold side: aggregates classified by
algebra (groups O(1), monoids in sum trees O(log n)), the semidirect
product for positions, readers woken per dimension. This document is the
storage side, and reuses that algebra.

## 3. The primitive: an indexed family

One structure, used by both crates:

### 3.1 Slots in chunks that never move

- Elements are slots. Slots live in chunks of doubling size
  (1, 1, 2, 4, 8, …), as `family` members already do: a chunk never moves,
  so a slot's address is stable and growth never copies.
- A slot has a generation; a handle is (slot, generation), as `El` is.
- Slot order is storage order. It is *not* tree or sibling order (§3.4).

### 3.2 Presence planes and rank

Each optional field has a **presence plane**: one bit per slot, in words.

- The field's values are packed per chunk, only for slots whose bit is set.
- A slot's value is at `rank(slot)` within its chunk: the popcount of the
  plane's bits before it in the chunk. Two words of popcount for a chunk of
  128 slots.
- Setting or clearing a field shifts packed values *within one chunk* only.
  Chunks bound the cost: O(chunk) bytes moved, never O(n).
- Cost: about 1 bit per slot per field, plus a pointer and length per
  chunk, plus the present values.

Rank across chunks (needed for dense numbering, `select`, and counts) is a
fold of the per-chunk counts: §3.3 with the group `(ℤ, +)`.

### 3.3 Folds over chunks: Fenwick trees as reactive graphs

A summary over slots (count, sum of extents, max, flags) is kept per chunk,
and over chunks in a tree whose shape is implicit.

- For a **group** (counts, sums in exact units): a Fenwick tree over chunk
  summaries. A change at chunk `c` updates `c, c + lowbit(c), …`: O(log n)
  words, no stored edges.
- For a **monoid without inverse** (max, union, flags): a segment tree over
  chunk summaries, 2× the summaries, or a recompute of one chunk when it is
  small.
- For **positional** folds over a *child sequence* (offsets, extents with
  positions): `FRAMEWORK.md` §5.3–5.4's sum tree over the parent's children,
  not over storage slots.

This is the reactive graph with arithmetic edges:

- A summary node's readers are computed (`i + lowbit(i)` upward,
  `i - lowbit(i)` for a prefix), not stored in edge lists.
- A write marks its path dirty in a plane instead of recomputing it
  (§3.5); a read recomputes the dirty path. Lazy Fenwick: the same
  `stale`/`dirty` planes families already keep.
- Readers wake per summary dimension (`FRAMEWORK.md` §5.5): a count reader
  does not wake when an extent changes.

### 3.4 Order is a separate structure

Storage order and tree order differ: a node moves in the tree but not in
storage.

- Small child lists (K ≤ 32, `FRAMEWORK.md` §5.3) keep linked siblings, as
  today: a fold over them is a scan.
- Long ones keep a sum tree of slot ids in child order, which gives rank,
  seek and positional folds.
- Links themselves are a column like any other. A succinct encoding
  (preorder with subtree sizes, about 2 bits a node) is possible later; it
  is the smallest term, so it comes last.

### 3.5 Values kept only while read

A **derived** field (a solved rect, a segment, caret places, a cached
measurement) is a column whose presence bit means "materialized".

- A reader (a reactive rule, a paint pass, a hit test) reads through the
  family: a missing value is computed, stored and its bit set.
- When the last reader of a slot's value goes, the value may be dropped and
  its bit cleared, under a budget (as the shared text-height table already
  bounds its memory).
- Which values have readers is the reactive engine's knowledge already
  (`Queue::readers`, subsets); this lets storage follow it.

## 4. Where it lives

A small `no_std` crate both depend on, verified like the rest
(`craft_layout` must not depend on `craft_reactive`):

- chunked columns with generations;
- presence planes with rank and select;
- Fenwick and segment folds over chunk summaries, lazy, with dirty planes;
- the sum tree of `FRAMEWORK.md` §5.3 for child sequences.

Proof obligations:

- rank/select agree with the plane (per chunk, and the cross-chunk fold);
- a packed value is the field's value of the slot its rank names, across
  set and clear;
- a Fenwick node holds the fold of its range after any order of updates and
  lazy recomputes;
- generations: a stale handle never reads a reused slot's value.

Existing proofs to build on: `reactive/verus/planes.rs` (planes, `ones`),
`reactive/verus/aspects.rs`, `proofs/arena.rs` (slots, generations).

## 5. What moves onto it, in order

Each step measured (bytes per element on wasm32, `ui/tests/memory.rs`;
instructions per frame under callgrind) before the next. The census (§6)
set the order:

0. Without the new primitive: `text_origin` into `TextPart`, where every
   element that has one already pays; and intern styles so identical ones
   share one `Rc<Style>`.
1. `craft_ui` `Node`'s optional parts as presence planes and packed
   columns: `Extra`'s fields one by one, `TextPart`, id, segment bodies,
   child indexes, and the sparse flags of `Node`'s fixed part.
2. `craft_layout`'s per-node columns in the adapter core: overlays, content
   sizes, `own_disabled`.
3. Derived outputs read on demand (§3.5): rects, segments, caret places.
4. Stack sums and long child lists as sum trees (`FRAMEWORK.md` §5.3).
5. `craft_reactive` families' rank and counts through the shared folds.

## 6. Census (2026-12-06)

`cargo test --release --test census elements -- --ignored --nocapture`
(`ui/tests/census.rs`, `__element_census` in `ui/src/graph.rs`), native
sizes:

- Fixed per element: `Node` 176 B, the tree's slot 40 B. Boxed when set:
  `Extra` 232 B, `TextPart` 256 B. `LayoutParams` is 1128 B, interned.

| Scene | Elements | Distinct styles | Distinct params (whole) | Distinct per part (rules, measure, layout, item, node) |
| --- | --- | --- | --- | --- |
| 400 empty divs | 403 | 3 | 3 | 2, 1, 2, 2, 1 |
| 400 styled divs | 403 | 403 | 4 | 3, 1, 2, 2, 1 |
| 400 texts | 403 | 3 | 4 | 2, 2, 2, 2, 1 |
| list of 400 rows | 3204 | 2003 | 9 | 7, 3, 4, 4, 2 |
| form of 100 rows | 1353 | 853 | 13 | 10, 2, 5, 4, 2 |

Measured as an app runs (`Harness::measured`: no inspector records). The
inspector's harness (`Harness::rx`) also records each element's style layers
in `Extra` and where it was built, which put `Extra` on 99.9% of elements;
earlier `ui/tests/memory.rs` numbers included that.

Bytes per element on wasm32 as an app runs (`ui/tests/memory.rs`,
`Harness::measured`), the baseline for §5: craft_layout node 233.5; empty
div 776.0; styled div 607.7; div with id 788.5; text 1,729.8; bound text
1,788.4; settings row (label, checkbox, switch) 53,249. An empty div was
259.5 on 2026-11-29: what grew since is part of step 0.

Share of elements setting each field (list of 400 rows / form of 100 rows;
in the 400-text scenes, every text element):

| Field | List | Form | Texts |
| --- | --- | --- | --- |
| `Extra` (any field) | 62.4% | 40.7% | 99.3% |
| `extra.text_origin` | 37.5% | 22.2% | 99.3% |
| `text_part`, `text.block` | 37.5% | 22.2% | 99.3% |
| segment body (paints) | 62.5% | 48.1% | 16.1% |
| `id` | 37.5% | 7.4% | 0% |
| `extra.handlers`, `extra.semantics`, `focusable` | 25.0% | 14.8% | 0% |
| `extra.icon`, `state` | 0% | 3.7% | 0% |
| every other `Extra` field (scroll, canvas, image, anchor, peer, group, container, live, arrows, dismiss, opened_by, a11y_id, concentric, has, layers) | 0% | 0% | 0% |

What it decides:

- **A boxed optional tail fails as soon as one common field lands in it.**
  Every text element makes the whole 232 B `Extra` for one field,
  `text_origin`; the list's buttons make it for `handlers` and
  `semantics`. Presence planes (§3.2) make that failure impossible: each
  field costs its own bit and its own value.
- **Params interning works** (3 to 13 distinct over thousands of elements):
  interning per part buys nothing for params and is dropped.
- **Style interning misses**: identically styled elements get distinct
  `Rc<Style>`s (403 for 400 identical divs, 2003 in the list). Styles are
  where interning pays next.
- **Most fields are rare or unused** in these scenes (0 to 25%): the
  presence-plane case. `Node`'s 176 B fixed part holds flags and paint state
  that are also sparse (`state` 3.7%, `z_children` ~0%).
- Culled segments (83% in the scrolling scenes) already keep no body;
  §3.5 extends that to the rest of the derived state.

## 6a. Defaults: how far elements are from them

Each element's `Style` and `LayoutParams` as leaves (126 and 65), compared
with `Style::default()` and `LayoutParams::DEFAULT` (`tests/census.rs`
`elements`):

- Style: 0.04 leaves off default per element in plain scenes, 6 in the
  styled divs (width, height, the four channels of `bg`).
- Params: about 9 leaves off on *every* element, the same 9 each time:
  craft_ui's own defaults (start anchors and positions, a column, fit
  height) against `craft_layout`'s. Measured against the defaults of the
  framework that made the element, an element is off default in 0 to 2
  params leaves.

So an element's content is almost all default, provided "default" is the
framework's, per kind: the per-kind default is a constant, and only the
deviations are data (§3.2 with "absent" meaning "the kind's default").

## 6b. Caches, and what replaces each

The principle: a cache keeps `f(x)` by `x` because a change to `x` is not
observed or `f` has no cheap form. With every input change an event, the
value is *state* maintained by deltas; with `f` in a form cheap to query,
nothing is remembered.

| Cache | What it keeps | Cost seen | Replaced by |
| --- | --- | --- | --- |
| `rules_cache` (`ui/src/graph.rs`) | each element's resolved layout rules, an inherited attribute | one 60 B entry per element, plus map overhead | nearest override on the path: rules declared on few elements, read by a stab of preorder intervals (§3, inherited) |
| `text_cache` | each text element's inherited text style | one 60 B entry per text element | the same |
| `Styles` interning table | styles by hash, weak entries swept now and then | about one bucket per element (404 for 3 live styles) | hash-consing by construction: a trie of declaration sequences, so equal builders reach one node |
| text height table (`layout_tree/text_measure_cache.rs`), the frame's width column, the content cache | measurements by node and width | 256 buckets; 8 B per row; an entry per measured node | the measurement as a function: wrapped height is a non-increasing staircase in the width, kept once per text and rebuilt on its content event; widths are its ends |
| shape cache (`ui/src/text.rs`, LRU 16,384) | shaped runs by font and string | up to 16,384 runs | shaped runs shared by content with exact lifetimes (refcounted from the texts that show them), not evicted |
| `ViewportMemo` (`batch/memo.rs`) | up to 8 frames of records, 512 KB, by window size | up to 512 KB | layout as a piecewise-affine function of its constraint: between the widths where a wrap, clamp or min/max switches, positions and sizes are affine in the window; keep the coefficients and the interval, re-solve only on crossing a breakpoint |
| `GridMemo` (`batch/grid_memo.rs`) | grid snapshots by input size, 768 KB | up to 768 KB | the same, per grid |
| `LaneMemo` (`solve.rs`) | a lane fold's state partway through a grid's children | per chain | the fold's checkpoints as a sum tree over the children (state, maintained by splices) |
| `CACHED_SPANS` (`grid_search.rs`) | where backfill last found room | 8 spans per grid | occupancy rows as bit planes: the next free cell is a find-next-zero over words |
| `ContextMemo` (`ui/src/graph/frame.rs`) | what each element passes to its children while painting | per frame | composition along the path, carried by the walk (an action of the translation, opacity and clip monoids) |
| `ChildIndex` | children by vertical extent, for bands | per long list | the child sum tree with the semidirect product (`FRAMEWORK.md` §5.4): seek by advance |

Not caches, and kept: the scheduler's records (the fixpoint's state), the
reactive engine's derived values (materialized views with exact change
events), glyph atlases on the GPU (a device resource).

## 6c. Toward 64 bytes an element: layout in the representation

The user's target, 2026-12-06: an empty div near 64 B (776 B on wasm32
today), with layout "represented more directly in the topology and
mathematical constructs rather than computed and cached".

Where an empty div's bytes go today, none of it the layout itself:
craft_layout's node about 234 B (a 68 B record of all ten sizing slots,
scheduler vertices and slots, a 32 B record, a 32 B rect); craft_ui's
`Node` 176 B (paint state, flags, segment, extents, style); the caches of
§6b, 150 to 250 B; the element store's slot, 40 B.

**The principle: an element stores only what its position and kind do not
determine.**

1. **Topology: preorder with subtree sizes** (and a parent), 4 to 8 B. The
   first child is `i + 1`, the next sibling `i + size(i)`, a subtree the
   interval `[i, i + size(i))`: navigation, inheritance (stabbing), range
   invalidation and paint order from one array. Edits stay local with
   chunked preorder (blocks with gaps), as ordered frames splice intervals.
2. **Declarations: a kind and a hash-consed patch**, 4 to 6 B; patch 0 is
   the kind's default. Style and layout parameters are functions of (kind,
   patch, inherited context), stored for no element.
3. **Solver state only where the equations are not trivial.** An empty div
   in a column has width = the parent's content width, height = 0,
   position = its siblings' prefix: nothing to keep. Records, slots and
   vertices exist for nodes with real computation (text, content sizes,
   fill shares, wraps, grids, ratios, cycles); trivial nodes are contracted
   out of the dependency graph.
4. **Geometry: local and mostly implicit**, 0 to 16 B. Positions are
   prefix sums of sibling advances (a scan for short lists, a sum tree for
   long ones); sizes are stored only where computed, as `i32` (the 26.6
   step of the units plan); absolute rects are composed by the walk that
   needs them.
5. **Paint state only for what paints**: segments for painting elements,
   extents as per-chunk union summaries, flags as presence planes.
6. **Reactive cells only for what is bound.**

Budget for an empty div: preorder size and parent 8, generation 4 (or per
chunk), kind and patch 4 to 6, presence bits about 2: **about 20 B**. A
styled div adds a shared patch, a segment and 8 B of size when computed;
a text its string and its staircase.

**Prototype first** (`flat/`, crate `craft_flat`): the preorder store,
kinds and patches, sparse solved sizes and a solver for the common cases
(stacks of pixel, fill and fit-content boxes with padding and gaps, leaves
of fixed content), measured for bytes per element on wasm32 and checked
for exact parity with `LayoutTree` on the same random trees. Its numbers
set the target for the engines' migration (§5).

**Prototype results (2026-12-06, `flat/`):**

- Parity: 3,000 random trees of 2 to 200 nodes (301,072 nodes) give the
  same rectangles as `LayoutTree`, bit for bit (`flat/tests/parity.rs`).
  Two of `LayoutTree`'s rules surfaced: a child that fills gives its
  parent's content size nothing on either axis, and a fill share is
  rounded to the nearest unit, ties to even.
- Bytes per node on wasm32 (`flat/tests/memory.rs`, same on native):
  empty div 12.5, styled div 12.5 (one shared patch), text with fixed
  content 28.9 (its size is computed, so kept: 16 B as two `i64`, 8 B
  once lengths are `i32`). Random trees keep a size for 61% of nodes;
  trees of defaults keep none.
- Not in the prototype yet, each with its budget: handles that survive
  edits (a generation, 4 B or per chunk), edits without rebuilding
  (chunked preorder), incremental solves (a dirty plane and interval
  invalidation), paint state (segments only for painting elements), and
  the rest of the layout grammar (wraps, grids, ratios, min/max,
  anchors), each keeping state only where its equations need it.

## 6d. Layout as a reactive graph whose topology is the graph

The prototype's incremental solve (`flat/`, `Tree::solve_edits`) is a
reactive graph written by hand, with no edge stored. craft_layout's
scheduler is the same graph with its edges and vertices stored, which is
most of its 234 B a node. The user, 2026-12-06: "I can't help but feel
some of the issues are related to a reactive graph."

| The prototype | The reactive construct |
| --- | --- |
| a node's length along an axis | a member of the kind's family |
| a kept length | a materialized member |
| a derived length (fill across, fixed, empty fit) | a virtual member: computed when read, never stored |
| the slots edits mark | stale marks on the edited members |
| up: a node's content length from its children's | a fold edge, children → parent |
| down: a child's length from its parent's room | a broadcast edge, parent → children |
| positions: a child's offset from its siblings' lengths | a scan edge, a prefix over siblings (a sum tree when long, `FRAMEWORK.md` §5.3) |
| comparing a new kept length with the kept one | early cutoff |
| the "room changed" bit carried down | a change bit on an edge: the cutoff of a virtual member, which has no old value to compare |
| widths before heights | strata: a text's height reads its width |
| a child kept, then derived, when its parent's axis changes | a dependency change: the declaration decides the edges and whether a member is kept |

Each issue the prototype met is an invariant a reactive engine keeps once
for every rule:

- **Cutoff without an old value.** A virtual member cannot be compared
  with its earlier value (there is none); it changed when an input did.
  The engine carries a changed bit per member per solve (a plane, cleared
  after), raised by a write or by a changed input along an edge; a
  materialized member compares and stops it.
- **Edges decided by declarations.** Which edges a member has and whether
  it is kept are functions of its kind and declaration (a fill along its
  parent's axis reads its siblings and is kept; across, it reads the
  parent's room and is virtual). An edit to a declaration re-derives both:
  the edges are never stored, so nothing is rewired, but a member that
  becomes kept is written.
- **Strata.** Members of one axis are solved before the other's readers
  run.

**Shaped edges cost nothing.** The fold, broadcast and scan edges of a tree
are computed from its links (parent, first child, next sibling) and its
kinds: `FAMILIES.md` §3.2's shapes plus three structural ones. A member's
readers are its parent (fold), its children (broadcast) and its later
siblings (scan); its sources the reverse. Propagation walks links, as the
prototype does; the stale, dirty and changed marks are family planes.

**What craft_reactive needs to host layout:**

1. Structural edge shapes over a tree's link columns (fold, broadcast,
   scan), with no stored edges: readers and sources computed.
2. Virtual members: a rule decides, per member, materialized or computed
   on read; a changed plane is their cutoff.
3. Strata between families of one tree (widths, then heights).
4. Kinds as families with rules per kind (stack, leaf, text), each
   member's equations its kind's.

**The engine, stand-alone** (`flat/src/engine.rs`, 2026-12-06): the
prototype's solve is now the engine plus its kinds' rules. `engine::Graph`
is what a tree gives it (links, which members are kept, the previous kept
value, fold, broadcast, the root's rule, which members read across axes);
`engine::propagate` does the rest, and a full solve is a propagation with
every member stale: one code path, the same results.

**What craft_reactive has, against what this needs:**

| Needed | craft_reactive today | Gap |
| --- | --- | --- |
| members without a node each | `Family` members are `Derived` cells: a node, a value and an edge list (24 B) each | a structural family: members are slots of columns, with no node or edge list |
| edges computed from links | edges recorded per read (`Edges`), or the pointwise and subset shapes of §3.2 | fold, broadcast and scan shapes over a link column |
| virtual members | every member's value is stored once computed | a materialized plane per family; virtual members computed on read |
| a cutoff bit for virtual members | values compared (`PartialEq`) | a changed plane, raised along broadcast edges |
| a family refreshed as a whole | `FAMILIES.md` §3.4 (family refresh) | `engine::propagate` as a structural family's refresh |
| strata between families | one stratum per rule (`layout_stratum`) | a family's members along one axis before another's |
| reads from ordinary cells | general edges | a cell reading a member: a subset edge on that family, as §3.2 |

**Plan:** a structural family in craft_reactive whose refresh is the
engine: its members are columns over a tree's slots (kind, payload, links,
kept planes and packed values), its edges are the three shapes, its marks
the existing planes. Ordinary cells (a UI's bounds, a caret's place) read
members by key through a subset edge, so a member with readers outside
layout wakes them when it changes, and only then. Proofs: the engine's
cutoff (a member not recomputed has the value a full solve gives it, the
invariant `tests/parity.rs` checks from scratch after every edit) lifts to
the shapes, as the scheduler invariant lifts word by word (§3.3).

The prototype stays the reference: 21.9 B a node, an edit to a text in a
list of 1,000 rows lays out 4 nodes, exact parity with `LayoutTree` within
one unit, and every incremental solve equal to a solve from scratch. The
next step is to restate its solve in those terms (change planes, shaped
edges, virtual and kept members) as a stand-alone model, then build the
same in craft_reactive.

## 6e. Under more of CSS (2026-12-06)

The user: "Grow the prototype first. It might not work at higher
complexities of css." What each addition did to the construct, each
checked against `LayoutTree` through random edits (`flat/tests/parity.rs`):

| Added | What it needed of the engine | Result |
| --- | --- | --- |
| min and max bounds | nothing: rules (a bound on every length; fill shares frozen at bounds by summed violation, as CSS flexbox; a filling child gives its parent its minimum) | exact |
| row wraps | a member reading **its children's** other axis (a wrap's lines break by its children's widths): a second cross-axis edge, besides a member reading its own other axis (a text) | exact |
| column wraps | **strata are per member, not per axis**: a column wrap's width reads its height, a row wrap's height its width. Passes alternate (x, y, x, ...) while members that read across see a change | exact; `LayoutTree` reports a cycle on some (it declares a column wrap's width and height as reading each other), not compared there |
| children that fill in wraps | lines broken by what children ask for, not their final sizes; fill across = the line's thickness | exact |
| grids, fixed count and fixed/`fr` templates | rules: cells by index, the `fr` unit rounded before weighting | exact |
| grid columns sized by their items (`max-content`) | a strided fold (a column: every `n`-th child) inside the grid's own rule: a grid reads all its children, so no new edge shape | exact where the grid fills or is fixed across; a template that fits its content follows craft_layout rules not pinned here (each guess broke on the next case) |
| hypothetical sizes | in a wrap, a child that fills across breaks lines and keeps its length along the line at its unstretched cross length: the engine run over its subtree as a tree of its own (the root a parameter), computed when asked | the wrap cycles are gone; exact where `LayoutTree` does not report a cycle |

Every length is still kept only where computed and every edge computed
from links: **21.9 B a node, unchanged by any of it** (features cost per
declaration, interned), and an edit to a text in a list of 1,000 rows still
lays out 4 nodes.

**Where it stopped, and how it was resolved: a genuine cycle.** A column wrap breaks its lines by its
children's heights; a child that fills across takes its line's thickness;
if its height depends on its width (a text, a row wrap), lines depend on
heights depend on widths depend on lines. Alternating passes then reach
different fixed points from different starts (an incremental solve and one
from scratch disagreed). CSS defines its way out: lines break by
hypothetical sizes (an item's size before stretching), then items stretch.
In this construct that is **another family of members per node**
(hypothetical, or min- and max-content, lengths) that the final lengths
read, so the dependency is acyclic by construction. Virtual by default,
they cost nothing stored; they make a node's members a small set of
families, not one per axis. Built 2026-12-06: a hypothetical length is the
engine run over the child's subtree with its cross length given, so the
construct needed no new mechanism, only the root of a propagation as a
parameter. A first cut broke lines by hypothetical lengths but laid
children out at their stretched width; alternating passes then oscillated
(a stretched child's height fed a sibling's share, whose width set the
line's thickness): fixing a stretched child's length along the line to its
hypothetical one, as CSS does, removed it. The engine now reports a
propagation that stops at its pass cap still changing, and the test
requires none.

**Still to try:** items spanning several tracks, CSS `auto` tracks (sized by
items, then stretched), rows sized by their items, and backfilled
placement: what CSS grid's track sizing algorithm does beyond one strided
fold.

**The oracle's limits** (counted in the test, not hidden): `LayoutTree`
places some offsets through float math (0.6% of nodes one unit, 1/65536
px, off); measures text in a column wrap unwrapped (its known "column
wrap text" defect; no text in column wraps); and reports cycles on 199 of
about 31,000 solves, not compared.

## 6f. Toward full parity with `LayoutTree`

The user, 2026-12-06: "This seems to be working. Let's try going until
full parity." Every field of `LayoutParams`, in the order worked through
(most used first). Status: **done** (matches `LayoutTree` exactly, to the
unit, in `flat/tests/parity.rs`), **partial**, or open.

| # | Feature | Fields | Status |
| --- | --- | --- | --- |
| 1 | stacks: axis, gap, arrangement (start, center, end, space between) | `arrangement: Sequence` | done |
| 2 | sizes: pixels, fill, fit content | `rules.size` | done |
| 3 | padding | `rules.padding` | done |
| 4 | min and max in pixels | `rules.min`, `rules.max` | done |
| 5 | alignment across a stack, in a cell (start, center, end), per axis | `item.position`, `item.anchor` (matching) | done |
| 6 | wrapping text, fixed content; text measured by its caller (shaped: its staircase of sizes, `Tree::add_shaped`) | `measure.text` | done |
| 7 | wraps (greedy lines, gap; fills inside) | `Sequence { lines: Some(Lines::new) }` | done |
| 8 | grids: count, fixed/`fr`/content templates | `Grid { Count, Tracks }` | done (fit-content template grids open) |
| 9 | hidden nodes | `node.disabled` | done |
| 10 | size kinds: fraction, min-content, automatic, aspect ratio; bounds in any kind | `Size::{Frac, MinContent, Automatic, AspectRatio}` | partial: fractions, `Fill` bounds done |
| 11 | margins | `item.margin` | |
| 12 | fill weights | `item.fill_weight` | done |
| 13 | remaining arrangements | `Arrange::{SpaceAround, SpaceEvenly}` | |
| 14 | free layout: positions and anchors (pixels, fractions, from end) | `Free`, `Pos`, `Anchor` | |
| 15 | relative offset | `item.offset` | |
| 16 | free placement in a flow | `item.free_placement`, `free_margins`, `static_position` | |
| 17 | flex basis, shrink, maximum base, fill unit | `rules.rule` (`SizeRule`) | partial: fill unit done |
| 18 | line options: balance, last line, align, stretch | `Lines` | |
| 19 | grid cell width, fit width, spans, starts, backfill | `MainAxisCellSize::{Width, FitWidth}`, `grid_span`, `grid_start`, `backfill` | |
| 20 | grid rows template, implicit tracks, track alignment | `grid_rows`, `implicit_tracks`, `track_align` | |
| 21 | track kinds: auto, minmax, min-content, fit-content | `Track` | |
| 22 | auto margins, safe alignment | `item.auto_margins`, `item.safe`, `safe_arrange` | |
| 23 | flipped origins | `origin_flipped` | |
| 24 | images, custom content | `measure.image`, `measure.custom` | |
| 25 | scrolling boxes | `rules.scrolls` | |
| 26 | window overflow | `item.window_overflow` | |
| 27 | subgrids | `Subgrid`, `subgrid_rows` | |
| 28 | lanes (masonry) | `Grid { lanes }` | |
| 29 | geometry: turned, transforms, outlines, containment, contours, clearance | `node.turned`, `transform`, `outline`, `containment`, `contour_spacing`, `clearance` | |

Rules found on the way (item 10 and the exactness):

- A `Fill` minimum or maximum is the stack's even share (in a wrap, its
  line's; across, the content box; in a grid, the cell; at the root, the
  window). Along a stack's axis a node with one shares the room as one
  that fills: the freeze works on its fixed bounds and its own size (a
  `Fill` maximum caps it at its size, else its size floors it), and the
  `Fill` bounds then clamp the result as the final even share, a minimum
  winning. Violations summing under 66 units freeze nothing
  (`EVEN_SHARE_EPSILON`).
- The share follows craft_layout's `freeze_fill_share` exactly: weights
  per unit of 65,536, a lone constrained child with no unconstrained ones
  taking the whole budget, signed shares floored at nothing only at the
  end. A child's length is then its own size (the even share times its
  weight where it fills) within its bounds, a `Fill` bound being the even
  share times its fill weight and, counted in content units, times its
  unbounded content, each product rounded.
- A box that fits its content and has a `Fill` bound keeps two lengths:
  its content, which its parent fits and wraps break lines at, and its
  clamped length. The engine keeps the content beside the member
  (`Graph::keeps_content`) and gives folds and broadcasts a reader of it
  across axes.

- A fraction is of its parent's content box; along a stack's axis, of the
  box less the gaps between children; in a wrap's line, of the whole box.
- A box that fits fractions of itself is solved as craft_layout's
  `fit_stack` does: from an estimate of nothing, a fraction its bounds
  change counts as the bound, the rest are free, and the box is the fixed
  part over what the free fractions leave, until it settles (the fixed part
  alone when they leave under 1/1000). Gaps are left out of the basis, in a
  wrap too.
- Centering (alignment and the center arrangement) rounds in window
  coordinates: the middle of the room and half the size, each half to even.
  Rounding the slack relative to the parent instead was the whole of the
  one-unit drift once put down to float math; with it, parity is exact.

From 2026-12-06 the prototype is also scored against web-platform-tests
(`flat/tests/wpt.rs`): the conformance runner's CSS translation gives
`LayoutParams`, each node maps to a `craft_flat` declaration only where
the round trip through the parity mapping gives them back exactly, and the
boxes are checked against the test authors' expectations. Unsupported
cases are counted by the first field that does not map, which orders the
remaining work by what real tests use (first run: 6 pass, 1 fail; most
blocked by the translation itself, then `Fill` bounds, stretch, align,
templates with other tracks, per-axis alignment, grid rows).

The test harness minimizes a failing tree (removes subtrees while the
engines still differ, from scratch) and prints it with both engines'
rectangles; it also solves a fresh `LayoutTree` to tell a stale oracle from
a real difference.

### Census of craft_ui's use (2026-12-08)

`ui/src/graph/flat_census.rs`, run over craft_ui's whole suite (`CRAFT_SCENE=1
CRAFT_FLAT_CENSUS=<dir>`), each element counted once per binary. It counts
what `craft_flat::layout_params::spec_of` cannot carry (the round trip of a
declaration through `LayoutParams`), so it follows craft_flat as it grows.
A first census, from a hand-kept list of features, overstated the gaps
(alignment per axis, `Fill` and `MinContent` bounds and the size rule were
already carried).

| Elements | Carried | Carried but text measured by a callback, before shaped text | Not carried |
| --- | --- | --- | --- |
| 81,478 | 81,312 (99.8%) | (14,200 of them) | 166 |

What the 166 use: positions in pixels (141; free placement), a free layout
of several children, outlines and containment, a fraction bound, a grid
start, contour spacing.

### craft_flat laying craft_ui out, checked (2026-12-08)

`ui/src/graph/flat_mirror.rs` (`CRAFT_FLAT=<dir>`): after each layout pass
of the whole suite, a craft_flat tree of the element store, each text as
the staircase of its measured sizes (`shape_sized`, bisection over the
text system's measure), solved from scratch and compared with the store's
rectangles.

| Passes | Compared | Rectangles equal | Differing |
| --- | --- | --- | --- |
| 34,660 | 30,151 | 5,146,820 | 0 |

Passes not compared, by the first element that could not be carried:
positions in pixels (3,979), a free layout (321), containment and outlines
(100), a snapped pixel grid (54), turned nodes (27), grid starts (7),
balanced lines (6), contour spacing (6). So what remains before craft_ui
lays out on craft_flat: free positions (item 14), then snapping to the
pixel grid; then the mirror kept incrementally instead of rebuilt.

## 6g. The engine hosted in craft_planes (2026-12-08)

`flat/planes` (`craft_flat_planes`): a tree's rectangles as one keyed
family of craft_planes' graph, refreshed as a whole by the engine, as
`craft_scene` hosts craft_layout's solver.

- **Inputs** are collections: each node's parent, declaration and words
  (`Layout::nodes`), each node's children in order (`Layout::children`),
  and the window. An edit writes one entry.
- **Rectangles** (`Layout::bounds`) are a projection keyed by node. Its
  rule keeps a `craft_flat::Tree` as its state and applies the edits since
  its last run: removals; child lists from the top down, from the last
  child back, each before the one placed after it (a child already in
  place is left alone, not laid out again); declarations (another kind is
  built again in place) and words. It solves incrementally.
- **What it walks again.** A rectangle can change only below the parent
  of a node the solve reported (size changed; added, set or moved), the
  parent of a node it laid out (`Tree::reached`: a wrap breaks lines at
  what each child asks for and a grid's content columns read contents, so
  a place reads more than sizes), or the parent a node was removed or
  moved from. Centering rounds in window coordinates, so a subtree moves
  with its corner and offsets relative to a parent are not stable: the
  rule walks again (`Tree::walk_from`) below the highest of those parents
  from the corner it published for it, which nothing reported can have
  moved, and publishes the rectangles that differ. What the walk does not
  reach below such a parent is hidden now, and its rectangle goes.
- **Readers** of one rectangle (`Layout::bounds_of` in any rule) bring
  layout up to date on demand and run again only when that rectangle
  changes.

Checked by `flat/planes/tests/hosted.rs`: 3,000 random trees (the parity
test's declarations: stacks, wraps, grids with templates, texts, leaves,
every bound and rule) through 30 steps each of random edits (adds,
removals, moves, reorders, declarations of the same or another kind,
words, hiding, the window), 89,986 steps in all. After every step the
projection equals craft_flat's own walk of the rule's tree, and that
tree equals one built from the inputs (structure, declarations, words).

| An edit to a list of 1,000 rows (3,002 nodes) | laid out | walked | published |
| --- | --- | --- | --- |
| a text to as many lines | 1 | 3 | 0 |
| a text to more lines (its row grows; 300 rows below move) | 4 | 3,002 | 900 |

A reader of one row's rectangle runs again when a row above it grows,
and not when a row below it changes.

Bugs the random test found in the hosting, each a way the rule's tree
drifted from the inputs: a new node's subtree from the inputs holding a
node already in the tree (moved under it in the same run: it was built a
second time; now moved); a node moved under one that holds no children
(`move_to` refuses: it stayed; now out of the tree, as a tree built from
the inputs leaves it out); a node moved under a node not in the tree (its
new parent's list is never applied: it stayed under its old parent; now
every child a changed list no longer holds leaves the tree); and the
solve's report alone as what moves (a node whose kept content changed
but not its size re-broke its parent's wrap: hence `Tree::reached`).

**A cycle, not a defect:** one step in 89,986 where craft_flat's
incremental solve differs from its solve from scratch (seed 164, step
15, minimized to 9 nodes: a grid added to a `Fill`-height grid in a
column inside a column wrap). The rule's tree equals the inputs' there,
and craft_layout's `LayoutTree` reports a cycle on the same tree: a
column wrap whose children fill across (§6e), whose fixed point depends
on where a solve starts. The test asks `LayoutTree` on every differing
step, counts cycles apart, as `flat/tests/parity.rs` excludes them, and
fails on any other difference; 3,000 seeds give none.

**Limits.** A row that grows makes its column, and so the root, the
highest parent: the walk covers the whole tree (3,002 positions computed
to publish 900). Walking from the first moved child rather than its
parent would cover only what follows it, where the arrangement starts at
the start; centered and end arrangements move every child. The layout's
inputs are craft_flat declarations: craft_ui's elements reach it only
through a translation of `LayoutParams`, which covers 51% of its elements
today (the census above), so craft_ui does not lay out on it yet (task 6,
after task 4).

## 7. Open questions

- Chunk size for packed values: bigger chunks amortize the per-chunk header,
  smaller ones bound the shift on set and clear. The census's densities
  decide.
- Whether a derived value's budget is per family or global.
- Whether the presence plane of a field and the reactive `stale` plane of
  the same family share words (fewer cache lines) or stay apart (simpler
  proofs).
