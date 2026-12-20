# One graph: a mathematical framework for craft's style, layout and paint

> **Historical.** Proposal of 2026-12-02 for one graph through style, layout and paint. Built in another form: craft_planes' graph with craft_scene's style and layout keys (`ui/ARCHITECTURE.md`).

Design, 2026-12-02. Status: proposal, design only; nothing here is built.

Companions:

- [`LAYOUT.md`](LAYOUT.md): the compositional layout engine, already framed as an attribute grammar.
- [`GEOMETRY.md`](../../GEOMETRY.md): shapes and rotation.
- [`STYLING.md`](STYLING.md): styling primitives and the one combining rule.
- [`ui/COMPOSITOR.md`](../../ui/COMPOSITOR.md): layers and damage.
- [`ui/PERFORMANCE.md`](../../ui/PERFORMANCE.md): the measured per-element and structural costs this framework answers.
- [`ComptuationEngineDesignDoc.md`](ComptuationEngineDesignDoc.md) §1.2: `craft_reactive` as an attribute grammar over keyed structures.

## Contents

0. [Summary](#0-summary)
1. [Why a framework](#1-why-a-framework)
2. [Research](#2-research)
3. [The model](#3-the-model)
4. [The graph](#4-the-graph)
5. [Algebra of children: monoids, groups and sum trees](#5-algebra-of-children-monoids-groups-and-sum-trees)
6. [Coordinates: relative positions and the translation group](#6-coordinates-relative-positions-and-the-translation-group)
7. [Exact arithmetic](#7-exact-arithmetic)
8. [The style stratum](#8-the-style-stratum)
9. [The paint stratum](#9-the-paint-stratum)
10. [Change: deltas, order and propagation](#10-change-deltas-order-and-propagation)
11. [Structural edits](#11-structural-edits)
12. [Demand](#12-demand)
13. [Cycles and fixpoints](#13-cycles-and-fixpoints)
14. [The reactive layer in the same model](#14-the-reactive-layer-in-the-same-model)
15. [Theorems and proof obligations](#15-theorems-and-proof-obligations)
16. [Representation and memory](#16-representation-and-memory)
17. [Today's code in the framework](#17-todays-code-in-the-framework)
18. [Migration](#18-migration)
19. [Decisions to make](#19-decisions-to-make)
20. [Rejected alternatives](#20-rejected-alternatives)
21. [Bibliography](#21-bibliography)

## 0. Summary

craft computes an **attribution of a tree**: values for attributes of every node, from what the app gives (styles, content, the viewport, state). Style, layout, geometry and paint are four strata of one attribute grammar over one tree. The framework says how that grammar is written, how its dependency graph looks, how changes move through it, and what is proved.

The framework starts from the algorithm craft_layout already uses. craft_layout is a fork of `keru_layout`, and keru's algorithm (§4.6) builds a graph whose nodes are `(node, axis, size type)` and solves that graph directly instead of traversing the UI tree. That graph is this framework's instance dependency graph, and keru's depth-first solve is one of its evaluators. The framework does not replace the algorithm. It names what the algorithm is, extends it to style and paint, and adds what it lacks: static orders, algebraic aggregates, structural incrementality and exact arithmetic.

Seven decisions carry it:

1. **Attribute grammar (Knuth 1968).**
   - Every computed value is an attribute of a node, defined by a local equation of the node's production (its container kind).
   - Equations read only the node itself, its parent, its children (through aggregates), and its previous sibling (through chains).
   - The instance dependency graph is the grammar's local graphs pasted along the tree.
2. **Static order where the grammar allows it (Kastens 1980).**
   - Productions whose local graphs admit a visit order are evaluated by static visit sequences, and their instance edges are never stored.
   - Edges are stored, and ordered by Pearce–Kelly, only for the irregular residue (grids with spans, cycles), and only inside that residue, not for the whole frame.
3. **Aggregates are collection attributes over monoids** (Hoover & Teitelbaum 1986; Boyland 2005; Magnusson, Ekman & Hedin 2007).
   - A parent's read of its children is one hyperedge labelled with a monoid: sum, max, union, or a semidirect product for positions.
   - Large child sequences keep the monoid's partial sums in a balanced *sum tree* (Hinze & Paterson 2006; Zed's `SumTree`). Inserting, removing or changing one child then costs O(log n) at the parent, not O(n).
4. **Positions are relative (§6).**
   - A child's offset is a prefix aggregate of its siblings, and absolute position is a product along the root path in the translation group (Chromium's property trees take the same view).
   - Paint segments are kept in local coordinates. A move changes one origin, so the segment, its footprints and its exactness are untouched.
5. **Exact arithmetic for anything aggregated (§7).**
   - Associativity is what lets a sum tree regroup a fold, and IEEE float addition is not associative.
   - Lengths that enter sums are therefore fixed-point layout units, as in Blink (1/64 px) and Gecko (1/60 px).
   - Only then is "incremental equals from scratch" a theorem rather than a hope.
6. **Change is a delta, propagated in a maintained order** (Reps, Teitelbaum & Demers 1983; Acar 2005; DBSP 2023).
   - Edits are signed changes (Z-sets).
   - Dirty attributes are swept in a global order whose labels are kept by an order-maintenance structure (Dietz & Sleator 1987; Bender et al. 2002), as Spineless Traversal does for browser layout (Kirisame, Wang & Panchekha 2024).
   - Propagation stops where a value comes out equal (early cutoff).
7. **Demand and fixpoints.**
   - What no output reads is not computed: off-screen paint, and subtrees behind relayout boundaries (Adapton 2014; Flutter).
   - The few genuinely circular attributes have least-fixpoint semantics on a lattice (Farrow 1986; Magnusson & Hedin 2007; Cousot & Cousot 1977), or a documented cut where CSS defines one.

What it buys, per edit (n = a container's children, N = nodes, k = elements actually affected):

| Edit | Today | Framework |
| --- | --- | --- |
| Change one child's size in a column of n | O(k) slots, but the parent's fold reads all n children | O(k + log n) |
| Insert or remove a subtree of size s | Rebuild the frame: O(N) | O(s + k + log n) |
| Move or reorder one child | O(n) (fold and placement of all children) | O(k + log n) |
| Siblings shifted by an insert (paint) | Rebuild each shifted segment: O(shifted) | No per-sibling work: one damage rectangle, or a compositor shift |
| Find the visible children of a long list (paint, hit test) | Walk all n children | O(log n + visible) |
| Theme switch | One reactive effect per token-styled element: O(N) | O(elements painting a changed token) |
| Style edit on one element | Resolve, compare and intern a 984-byte record, walk to the root | O(1) amortized with hash-consing, plus inherited readers |

## 1. Why a framework

The performance work (`ui/PERFORMANCE.md`) found costs that share one cause: craft computes the right values, but its *representation of dependencies* does not match the mathematics of the problem.

- **Aggregates without algebra.**
  - A fit-content column's height is a sum over its children; the engine recomputes it by folding all children.
  - Appending one row to a 10,000-row column cost 86M instructions, almost all in replanning and refolding.
  - A sum over a sequence should cost O(log n) to update.
- **Positions baked in.**
  - Segments hold absolute coordinates, so a row that moves is repainted, and translating a cached segment is not exact.
  - A position is a *difference* (offset from the parent), and storing it as an absolute value forces work on every shift.
- **Structure edits as rebuilds.**
  - Both evaluators (Pearce–Kelly and ordered frames) treat insertion and removal as a new graph.
  - Attribute-grammar theory has treated subtree replacement as the primary incremental edit since 1981 (Demers, Reps & Teitelbaum).
- **Walks instead of attributes.**
  - `layout_rules` and paint's `context_at` walk to the root per element.
  - Both are inherited attributes, which an attribute grammar evaluates once per dirty region, top-down.
- **Effects instead of dependencies.**
  - Each token-styled element owns a reactive effect so a theme switch can reach it.
  - A dependency on a token is an edge from one shared input to its readers. It needs no closure per element.

Each fix in `PERFORMANCE.md` (P1–P6) is a local instance of one of the decisions in §0. This document states the whole model once, so the fixes compose instead of accumulating as special cases.

## 2. Research

What each body of work says, and what craft takes from it. Full references are in §21.

### 2.1 Attribute grammars

- **Knuth, "Semantics of context-free languages" (1968).**
  - Attributes on derivation-tree nodes, defined by functions attached to each production.
  - *Synthesized* attributes flow up, *inherited* ones down; Knuth credits inherited attributes to a conversation with Peter Wegner.
  - Non-circularity is decidable.
  - **Take:** the whole model. `src/attribute_grammar.rs` already cites it.
- **Kastens, "Ordered attributed grammars" (Acta Informatica 13, 1980).**
  - A grammar is *ordered* when each symbol's attributes have a partial order consistent with every context.
  - Ordered grammars are evaluated by *visit sequences* computed from the grammar, with no per-instance dependency graph, and the property is checkable in polynomial time in the grammar.
  - **Take:** this is what ordered frames are (`ordered_plan::settle` certifies an instance against a static sequence). The framework lifts the certification from instances to productions (§4.4).
- **Demers, Reps & Teitelbaum (POPL 1981); Reps, Teitelbaum & Demers, "Incremental context-dependent analysis for language-based editors" (TOPLAS 5(3), 1983).**
  - The tree is edited by pruning and grafting subtrees.
  - After an edit, re-evaluation is *optimal*: time proportional to |AFFECTED|, the attributes whose values change, for arbitrary non-circular grammars. Specialized optimal algorithms exist for ordered grammars.
  - Reps (Acta Informatica 1988) extends this to unrestricted movement between modifications.
  - **Take:** the complexity goal (O(|AFFECTED|) plus aggregate costs), early cutoff, and subtree replacement as the primary edit (§11). `attribute_grammar.rs` already proves early cutoff and the edit-keeps-prefix property for L-attributed runs.
- **Hoover & Teitelbaum, "Efficient incremental evaluation of aggregate values in attribute grammars" (SIGPLAN CC 1986).**
  - Aggregates (symbol tables, sets) as finite-function-valued attributes.
  - Propagation is restricted to the attributes that depend on the changed part of the aggregate.
  - **Take:** aggregates are attributes with their own incremental update, not recomputed folds. Readers are woken only by the part of the aggregate they read (§5.5).
- **Vogt, Swierstra & Kuiper, "Higher order attribute grammars" (PLDI 1989).**
  - Attributes whose values are trees, which are then attributed in turn (the tree expands as a result of attribute computation).
  - Incremental evaluation follows in Vogt, Kuiper & Swierstra (1990) and Bransen, Dijkstra & Swierstra.
  - **Take:** CSS anonymous boxes, generated content and a grid's implicit tracks are higher-order attributes. So is `craft_reactive`'s `project`.
- **Boyland, "Remote attribute grammars" (JACM 52(4), 2005).**
  - References passed through the attribute system; circularity of remote grammars is undecidable.
  - Collection attributes: a node's value combines contributions from distant nodes.
  - **Take:** collection attributes as the formal home of "children contribute to the parent's size" and "every element using token t". Reference attributes (reading a non-local node) are restricted to declared cases (§13), because unrestricted ones lose decidable circularity.
- **Magnusson & Hedin, "Circular reference attributed grammars" (LDTA 2003; Science of Computer Programming 68(1), 2007).**
  - Circular attributes defined as least fixpoints, evaluated by iteration.
  - Farrow (1986) gave the classical condition: recursive definitions over lattices with monotone equations have computable least fixpoints.
  - **Take:** the semantics of the few cycles layout has (§13).
- **Magnusson, Ekman & Hedin, "Extending attribute grammars with collection attributes" (SCAM 2007).**
  - Several evaluation algorithms for collection attributes, measured on large inputs (JastAdd).
  - **Take:** confirmation that collection attributes are practical at scale, and their evaluation choices.
- **Söderberg & Hedin, "Incremental evaluation of reference attribute grammars using dynamic dependency tracking" (Lund TR 2012).**
  - Dynamic dependency tracking for reference attribute grammars, where static analysis cannot see the edges.
  - **Take:** the split between static edges (ordered productions) and dynamically tracked edges (the irregular residue, §4.4).

### 2.2 Layout as a formal object

- **Keru: layout as a dependency graph** (kekelp, the `keru_layout` crate and its two blog posts, the second dated 2026-11-03). craft_layout is a fork of it and uses its algorithm today.
  - **The observation.** UI layout dependencies go down the tree (`Frac`, `Fill`), up it (`FitContent`) and sideways (`AspectRatio`, wrapping text). An engine that traverses the tree top-down or bottom-up is fast only when its traversal happens to match the dependencies.
  - **The giraffe.** In the post's example, a wrapping paragraph fills the width of a single-line label, and an image takes its width from its height by aspect ratio. Engines built on tree passes either cannot solve it or need many traversals.
  - **The model.** Solve the dependency graph directly. Its nodes are `(NodeID, Axis, SizeType)` with `SizeType ∈ {Min, Max, Regular, Final}`; its edges come from rules per node kind.
  - **The solver, first version.** Write the edges, then run Kahn's topological sort.
  - **The solver, current version.** A memoized depth-first search with no edge list: `solve(node)` first solves every unsolved dependency, then the node.
  - **Cycles.** A node visited while still `IN_PROGRESS` closes a cycle. Keru warns, names the nodes stuck in it, and uses a fallback value.
  - **Incremental relayout.** Changed values are solved, their dependents are queued in buckets by level (the longest distance from a source), and lower levels go first. This covers non-structural edits of cycle-free layouts only.
  - **Performance.** Measured consistently fast across categories on the `arewelayoutyet` benchmark.
  - **Take:** everything; it is the base this framework formalizes (§4.6). What the framework adds is listed there.
- **Meyerovich & Bodík, "Fast and parallel webpage layout" (WWW 2010); Meyerovich, "Parallel layout engines" (PhD, Berkeley 2013).**
  - CSS layout specified as an attribute grammar; traversal schedules synthesized and parallelized from it.
  - Berkeley Style Sheets: a simplified layout language specified as an attribute grammar, to which CSS is translated.
  - Reported speedups up to 80× on popular sites for parallel selector matching, layout and font work.
  - **Take:** the confirmation that a CSS-class layout language *is* an attribute grammar; the translation architecture (LAYOUT.md §3 already moves CSS block flow to a translation layer); parallel tree traversals as a later option (§19).
- **Kirisame, Wang & Panchekha, "Spineless traversal for layout invalidation" (arXiv 2411.10659, 2024).**
  - Browser layout invalidation with a priority queue of dirty nodes, jumping from one dirty node to the next, instead of the "double dirty bit" walk that visits clean ancestors.
  - Fields must be recomputed in a fixed order, kept with an **order-maintenance** structure that gives each field of each node a logical time.
  - Built in Megatron, a layout DSL and compiler, and measured on 2216 incremental layouts of 50 real pages. The reported speedup differs between arXiv versions: a 3.23× mean in v1, 1.78× in a later one.
  - **Take:** exactly the propagation design of §10: craft's ordered sweep is already a priority queue, and order maintenance is what lets it accept inserted rows without renumbering.
- **Panchekha & Torlak, "Automated reasoning for web page layout" (OOPSLA 2016); Panchekha's dissertation (UW 2019); "Modular verification of web page layout" (OOPSLA 2019, the Troika proof assistant).**
  - A large part of CSS formalized as quantifier-free linear real arithmetic (Cassius), used for verification, debugging and synthesis.
  - Modular proofs scale to pages an order of magnitude larger.
  - **Take:** an independent reference semantics for testing (§15.4), not an evaluator.
- **Badros, Borning, Marriott & Stuckey, "Constraint cascading style sheets for the web" (UIST 1999); Badros, Borning & Stuckey, "The Cassowary linear arithmetic constraint solving algorithm" (TOCHI 8(4), 2001).**
  - Style as constraints solved by an incremental dual simplex.
  - **Take:** the boundary of the model. General linear constraints are more than craft needs and cost more than attribute evaluation; rejected as the core (§20).
- **Blink LayoutNG ("RenderingNG deep-dive: LayoutNG").**
  - Layout results are immutable fragments, cached and keyed by the *constraint space*: the immutable record of everything the parent passed down.
  - A central diff of old and new inputs decides whether a child lays out again (a fixed-width child ignores a larger available size; a percentage child does not).
  - Explicit inputs and outputs remove a class of non-idempotent layout bugs.
  - **Take:** a subtree's layout is a function of its inherited attributes. Caching by those attributes is the same early cutoff, applied at subtree granularity (§12.2).
- **Flutter's render protocol.**
  - "Constraints go down, sizes go up, the parent sets the position."
  - A *relayout boundary* is a node whose size the parent does not read (or that is sized only by its constraints); its subtree relays out without its parent.
  - **Take:** relayout boundaries are attributes with no upward dependency. The framework derives them from the grammar instead of declaring them (§12.2).
- **Jetpack Compose and SwiftUI.**
  - Compose measures each child at most once per pass; measuring twice is an error. Information needed before measuring comes from *intrinsic* queries, which custom layouts must keep consistent with measurement.
  - SwiftUI's `Layout` protocol (`sizeThatFits`, `placeSubviews`, proposed sizes) is the same down-up-down shape.
  - **Take:** the attribute directions are the industry consensus. Intrinsic queries are separate synthesized attributes (craft's Regular, Min and Max slots), and "measure once" is non-circularity.

### 2.3 Incremental computation

- **Acar, Blelloch & Harper, "Adaptive functional programming" (POPL 2002; TOPLAS 2006); Acar, "Self-adjusting computation" (PhD, CMU 2005).**
  - Change propagation through a dynamic dependence graph; time-stamps kept with Dietz–Sleator order maintenance; O(1) tracking overhead.
  - A later experimental study warns that asymptotic gains are rare in general: for many computations change propagation is no faster than recomputing.
  - **Take:** order maintenance for time-stamps; and the warning. Generic dynamic tracking costs memory and constant factors, so craft tracks dynamically only where the grammar cannot be ordered.
- **Hammer, Phang, Hicks & Foster, "Adapton: composable, demand-driven incremental computation" (PLDI 2014).**
  - Incremental computation driven by *demand*: what no observer needs is not recomputed. Hierarchical demanded computation graphs.
  - **Take:** demand for paint and off-screen subtrees (§12).
- **Salsa (rust-analyzer).**
  - The red-green algorithm: re-validate a memo by checking its inputs.
  - Early cutoff ("backdating": an equal result keeps its old change time).
  - *Durability*: inputs that rarely change (the standard library) let validation skip whole regions.
  - **Take:** durability maps to craft's strata: theme and fonts are high-durability inputs, element text and hover state low (§10.5).
- **Mokhov, Mitchell & Peyton Jones, "Build systems à la carte" (ICFP 2018; JFP 2020).**
  - Every build system is a *scheduler* (topological, restarting, suspending) plus a *rebuilder* (dirty bit, verifying traces, constructive traces).
  - **Take:** the vocabulary for craft's evaluators (§4.5): a static topological scheduler (ordered productions), a dynamic topological one (Pearce–Kelly), and a value-comparing rebuilder (early cutoff).
- **Budiu, McSherry, Ryzhyk & Tannen, "DBSP: automatic incremental view maintenance for rich query languages" (PVLDB 16(7), 2023).**
  - Streams of changes; two operators (lift, delay); `Q^Δ = D ∘ ↑Q ∘ I`.
  - Data as **Z-sets** (elements with integer weights, an abelian group) so deletion is negation.
  - Linear operators are their own incremental versions; the theory covers aggregation, recursion, SQL and Datalog.
  - **Take:** the algebra of change (§10.1). `craft_reactive`'s `fold` over a `Group` is a linear operator in this sense, and `changed_since` is a Z-set delta stream.
- **McSherry, Murray, Isaacs & Isard, "Differential dataflow" (CIDR 2013).**
  - Differences indexed by a partially ordered time, which allows incremental *and* iterative computation together.
  - **Take:** frames and fixpoint rounds as a two-dimensional time, if layout fixpoints ever iterate incrementally (§13).
- **Gupta, Mumick & Subrahmanian, "Maintaining views incrementally" (SIGMOD 1993).**
  - *Counting* (keep the number of derivations; optimal for non-recursive views) and *DRed* (delete, then rederive; for recursive views).
  - **Take:** counting is the right maintenance for collection attributes whose monoid has no inverse but whose contributions are discrete (who uses token t; how many children are visible).
- **Green, Karvounarakis & Tannen, "Provenance semirings" (PODS 2007).**
  - Annotations in a commutative semiring explain *why* a result holds; N[X] is universal.
  - **Take:** a debugging tool, not core. "Why is this box 412 px?" is a provenance query over the attribute graph (§19).

### 2.4 Dynamic graph algorithms

- **Pearce & Kelly, "A dynamic topological sort algorithm for directed acyclic graphs" (ACM JEA 11, 2006/2007).**
  - Maintain a topological order under edge insertions and deletions; the best measured for sparse graphs.
  - **Take:** already craft's batch scheduler (`batch_order`, `robust_order.rs`). Its role shrinks to the irregular residue (§4.4).
- **Haeupler, Kavitha, Mathew, Sen & Tarjan, "Incremental cycle detection, topological ordering, and strong component maintenance" (TALG 8, 2012); Bender, Fineman, Gilbert & Tarjan, "A new approach to incremental cycle detection and related problems" (TALG 12(2), 2015).**
  - Incremental topological order and cycle detection with O(m^{3/2}) total for sparse graphs (Bender et al.: min(m^{1/2}, n^{2/3}) per arc amortized), and strong-component maintenance.
  - **Take:** if the residue ever needs incremental strong components (cycles that appear and disappear with edits), these are the algorithms.
- **Dietz & Sleator, "Two algorithms for maintaining order in a list" (STOC 1987); Bender, Cole, Demaine, Farach-Colton & Zito, "Two simplified algorithms for maintaining order in a list" (ESA 2002).**
  - Insert an element between two others, and compare any two, in O(1) amortized.
  - **Take:** the labels of the global evaluation order (§10.3). Inserting a row gets labels between its neighbours; nothing is renumbered.
- **Sleator & Tarjan, "A data structure for dynamic trees" (JCSS 26(3), 1983); Alstrup, Holm, de Lichtenberg & Thorup, "Maintaining information in fully dynamic trees with top trees" (TALG 1(2), 2005).**
  - Link-cut trees: path aggregates (sum, max) on root paths under link and cut in O(log n) amortized. Top trees: a simpler interface for path and subtree information under fully dynamic edits.
  - **Take:** the theory of absolute position as a path aggregate (§6.3). craft uses a cheaper special case: a per-frame memo of path products along dirty paths. Link-cut trees are the escape hatch for very deep trees with frequent moves.

### 2.5 Aggregation structures

- **Hinze & Paterson, "Finger trees: a simple general-purpose data structure" (JFP 16(2), 2006).**
  - Sequences annotated with a *measure* in a monoid; split by a monotone predicate on prefix measures.
  - One structure serves as sequence, priority queue and search tree.
  - **Take:** the abstraction of §5.3 (a child sequence measured in a monoid, searched by prefix).
- **Zed's `SumTree` ("Zed decoded: rope and SumTree").**
  - A B+-tree whose internal nodes store the *summary* of their subtree.
  - Summaries project to *dimensions*, each a zero plus an accumulate step, and cursors seek by a dimension (byte offset to line and column, and back).
  - **Take:** the concrete representation (§5.3). A B-tree, not a finger tree, for cache behaviour and no_std simplicity; dimensions are craft's attribute projections.
- **Tangwongsan, Hirzel & Schneider, "Optimal and general out-of-order sliding-window aggregation" (PVLDB 12(10), 2019): the finger B-tree aggregator (FiBA).**
  - Any monoid; O(log d) amortized insert or evict at distance d from an end, via fingers to both ends.
  - **Take:** fingers at both ends of a child sequence make appends, prepends and edits near either end O(1) amortized. Lists mostly grow at one end and are viewed near the top.
- **Fenwick, "A new data structure for cumulative frequency tables" (Software: Practice and Experience 24(3), 1994).**
  - Prefix sums over a group in O(log n) with an array.
  - **Take:** the alternative for *fixed* sequences with group aggregates (grid tracks), where a B-tree's flexibility is not needed.

### 2.6 Selectors, cascade and sharing

- **Selectors as tree queries.**
  - Gottlob & Koch, "Monadic datalog and the expressive power of languages for web information extraction" (JACM 51(1), 2004): monadic datalog over trees has exactly the power of MSO and evaluates in linear time in data and query.
  - Neven & Schwentick ("Query automata over finite trees", TCS 2002): query automata as an equivalent characterization.
  - Hague, Lin & Hong, "CSS minification via constraint solving" (TOPLAS 2019): CSS selectors as *CSS automata*, at least as expressive as the selectors themselves.
  - **Take:** if craft ever has selectors, matching is a monadic-datalog program over the tree. Most of it is a set of inherited and synthesized boolean attributes, so it fits the same grammar (§8.2).
- **Servo's Stylo.**
  - The *rule tree*: the matched rules of an element as a path in a trie, so equal rule lists share one node.
  - The *style sharing cache*, which skips matching for elements that share local information with a recent sibling.
  - A counting Bloom filter of ancestors' tags, ids and classes rejects descendant selectors fast.
  - **Take:** hash-consing styles by rule path (§8.4), which is the theory behind P2.
- **Filliâtre & Conchon, "Type-safe modular hash-consing" (ML Workshop 2006).**
  - Maximal sharing behind an abstract type; equality becomes physical equality.
  - **Take:** style records and paint parameters as hash-consed values (§8.4).

### 2.7 Fixpoints

- **Tarski (1955)** for monotone maps on complete lattices; **Kleene iteration** from the bottom element.
- **Cousot & Cousot, "Abstract interpretation" (POPL 1977)**, and their later work:
  - *chaotic iteration*: from a prefixpoint, every fair update order reaches the same limit;
  - *widening* to force termination on infinite ascending chains.
  - Møller & Schwartzbach's *Static Program Analysis* gives the monotone-framework form (Kildall 1973).
- **Take:** cycles get a semantics independent of evaluation order (§13). That order-independence is the property craft's two evaluators need in order to agree.

### 2.8 Paint and compositing

- **Chromium property trees ("How cc works"; "Key data structures in RenderingNG").**
  - Transform, clip, effect and scroll as four separate trees; each paint chunk names one node in each.
  - Updates scale with the number of interesting nodes, not the number of layers.
  - Scrolling, clipping and positioning need not share one hierarchy, which is why the trees are separate.
  - **Take:** the geometry stratum's output (§9.2). A chunk's absolute transform is a path product in the transform tree; craft's places and layers become that.

### 2.9 Text

- **Knuth & Plass, "Breaking paragraphs into lines" (Software: Practice and Experience 11, 1981).**
  - Boxes, glue and penalties; the best breaks are a shortest path through feasible breakpoints, found by dynamic programming. Near-linear in practice.
  - **Take:** line breaking is a chain attribute that is not a monoid (§5.6). `text_pretty` is Knuth–Plass, and a paragraph cache keyed by (text, width) is its incremental form, as in LayoutNG.

## 3. The model

### 3.1 Documents and edits

A **document** is a finite ordered tree `T = (N, root, parent, children)`.

- `children(n)` is a *sequence* (order matters).
- Every node has a **production** `p(n)`: what it is as a container (`Overlay`, `Sequence(axis, lines?)`, `Grid(..)`, as in LAYOUT.md §2.1) together with its leaf measure (`None`, `Text`, `Image`, `Custom`).

An **edit** is one of:

| Edit | Meaning |
| --- | --- |
| `set(n, a, v)` | Set an intrinsic attribute `a` of `n` (a style op, text, an image, a state bit, the viewport) |
| `insert(p, i, S)` | Graft subtree `S` as the i-th child of `p` |
| `remove(n)` | Prune `n`'s subtree |
| `move(n, p, i)` | Prune and regraft without destroying (keeps identity) |
| `permute(p, π)` | Reorder `p`'s children by permutation π |

A **frame** applies a finite sequence of edits, then reads the outputs (paint, hit testing, accessibility).

Edits form a free monoid. A frame's batch is reduced before propagation: inserts then removes of the same node cancel, a permutation composes with moves, and repeated sets keep the last. This is the Z-set normal form of §10.1.

### 3.2 Attributes

Every node has the attributes below. Each belongs to a stratum (§3.3). "Dir." is the direction of the dependency: I = intrinsic (given), ↓ = inherited, ↑ = synthesized, → = chained across siblings, ↺ = possibly circular.

| Stratum | Attribute | Dir. | Value | Today |
| --- | --- | --- | --- | --- |
| Style | `ops(n)` | I | the element's style operations and conditions | `Styled`, `StyleRefinement`, conditions |
| Style | `state(n)` | I | hover, focus, pressed, disabled bits | graph state bits |
| Style | `ctx(n)` | ↓ | inherited style: text, color, direction, layout rules, theme, recipe | `Inherited`, `layout_rules`, provider scopes |
| Style | `σ(n)` | ↑ (local) | computed style record | `Style` (984 bytes) |
| Layout | `R_a(n)` | local | resolved size rule per axis: Regular, Min, Max | the Regular, Min and Max slots |
| Layout | `C_a(n)` | ↑ | content contribution per axis (min-content, max-content) | `IntrinsicChildren` reads, text measure |
| Layout | `F_a(n)` | ↓ | final size per axis | the Final slots |
| Layout | `S_a(n)` | ↓ | the share a parent offers its Fill children | the `EvenShare` slot |
| Layout | `χ(n)` | → | chain state carried from the previous sibling: cursor, line, lanes | chain inputs, lanes |
| Layout | `o(n)` | ↓→ | offset in the parent's content frame | placement output |
| Geometry | `τ(n)` | local | local transform (translation, quarter turns, rotation, scale) | `transform_of`, rotations |
| Geometry | `κ(n)` | local | clip it applies to its children (shape, radii) | `clip`, corner radii |
| Geometry | `A(n)` | ↓ (path) | absolute transform: product along the root path | `context_at`'s `Place` |
| Paint | `seg(n)` | local | paint segment in local coordinates | `Segment` (today absolute) |
| Paint | `ext(n)` | ↑ | extent of `n` and its subtree in `n`'s frame | `extent`, `ink` |
| Paint | `dmg` | output | damage this frame | damage lists |
| Access | `hit(n)`, `a11y(n)` | ↑ / output | hit regions, semantic tree | `hit`, `a11y` |

### 3.3 Strata

The strata are evaluated in the order **Style → Layout → Geometry → Paint**. Within one frame, an attribute reads only attributes of its own stratum or of earlier ones. This is *stratification* in the Datalog sense: no stratum depends on a later one inside a frame.

The exceptions are named and cut (§13.3):

- **Container queries:** style reads the size of a container.
- **Scroll extents:** whether a scrollbar shows depends on content size, and the scrollbar takes space.
- **Sticky offsets:** paint-time geometry that reads layout.

Each exception is either:

- *stratified by containment*: the read container's size does not depend on its content, so the read goes to an attribute that is already final in an earlier sub-stratum; or
- *delayed*: the read sees the previous frame, and a changed value schedules one more frame, bounded by a lattice argument (§13.3).

### 3.4 Semantic equations and declared reads

Each production `p` defines, for each attribute of a node with that production and for each attribute its children inherit, an equation `a(n) = f_{p,a}(reads)`. The reads come from a closed vocabulary. It extends today's `dependency_rules::Input` (`OppositeFinal`, `ParentFinal`, `ParentShare`, `IntrinsicChildren`):

| Read | From | Example |
| --- | --- | --- |
| `Own(b)` | another attribute of `n` | Final reads Regular, Min, Max |
| `Opposite(b)` | `n`'s attribute on the other axis | wrapped text's height reads its width |
| `Parent(b)` | `parent(n)` | Fill reads the parent's Final; `ctx` reads the parent's `ctx` |
| `Share` | the parent's `S_a` | a Fill child in a stack |
| `Children(M, c)` | an aggregate of the children: monoid `M`, contribution `c` | fit-content height, extents |
| `Previous(χ)` | the previous sibling's chain | cursor, lines, lanes |
| `Token(t)` | a shared input outside the tree | theme tokens, fonts, viewport |

Two properties are required of every production. Both are proof obligations (§15):

- **Locality (Knuth's local restriction).** An equation reads only through this vocabulary. This is `finish_locality`, already proved per slot.
- **Declaration.** `reads(p, a)` is a function of the production alone, not of the instance, so the grammar's local dependency graphs are static. This is LAYOUT.md §2.2's `Arrangement::reads`.

## 4. The graph

### 4.1 Three graphs

| Graph | Vertices | Edges | Kept |
| --- | --- | --- | --- |
| The tree `T` | nodes | parent to child, ordered | yes |
| The grammar graph `G_p` | attributes of one production's local context (the node, its parent's, its children's) | the declared reads of `p` | once per production, at build time |
| The instance graph `D(T)` | attribute instances `(n, a)` | the reads of each equation, instantiated | only for the irregular residue (§4.4) |

`D(T)` is the union of the `G_{p(n)}`, pasted along `T` (Knuth's construction). Its structure is not arbitrary: every edge stays within one node, one parent–child pair, or one sibling pair. This locality is what makes the implicit representation possible.

### 4.2 Aggregate hyperedges

A read `Children(M, c)` is not n edges. It is **one hyperedge** from the child sequence to the parent, labelled with a monoid `(M, ⊕, e)` and a contribution `c : child attributes → M`:

```text
agg(p) = c(k_1) ⊕ c(k_2) ⊕ … ⊕ c(k_n)        (k_i = children(p) in order)
```

The graph is therefore a *labelled hypergraph*: ordinary edges for local reads, and algebraically labelled hyperedges for aggregates. The label tells the evaluator how to update the aggregate when one child changes, according to the class of `M` (§5.1). Storing n edges and refolding is never needed.

### 4.3 The evaluation order

An evaluation order is a linear order on attribute instances that extends `D(T)`. In the framework it is built from three parts:

1. **The stratum,** in the order Style, Layout, Geometry, Paint.
2. **A visit index within the production:** Kastens's visit sequence. Content sizes go up, parent-relative sizes come down, the X axis precedes Y, and shares precede share readers. Today this is `ordered_plan`'s rank fields: pass, level, scan.
3. **A position of the node in tree order,** kept by **order-maintenance labels** (§10.3), so an insert takes labels between its neighbours.

The order key of `(n, a)` is the tuple `(stratum, visit(p(n), a), label(n))`, compared lexicographically. Today's `ordered_plan` packs pass, visit, axis and row number into one `u64`. The only change is that the row number becomes an order-maintenance label.

### 4.4 Ordered regions and the residue

Today a whole frame is either ordered (static visits) or scheduled (Pearce–Kelly over stored edges). The framework classifies **productions**, not frames:

- A production is **ordered** when its instances admit a static visit sequence. Free and Stack productions are ordered today; `ordered_plan` certifies them per instance.
- **The grammar is not ordered in Kastens's sense (established 2026-12-02, `tests/grammar.rs`).** One production, a row that fits its content across and fills its parent down, needs its two axes in opposite orders in two contexts:
  - Under a child that takes its width from its height, its Y Final precedes its X content size.
  - Under a parent that measures its height from its width, its X content size precedes its Y Final.
  - Both contexts at once are a genuine cycle.
  So no visit order per production works in every context, and certification stays per instance (`ordered_plan::settle`, and on a splice for the new rows and their parent). Instance certification is still linear and runs only on rebuilds and splices.
- **Irregular** productions are those that are not ordered:
  - grids whose items span tracks;
  - wrapping sequences whose line structure depends on sizes that depend on lines;
  - aspect ratios across axes;
  - anything inside a cycle.
- An **ordered region** is a maximal subtree of ordered productions. The **residue** is everything else.
  - Instance edges are stored, and ordered by Pearce–Kelly, only within the residue.
  - The interface between a region and the residue is a set of attribute instances, the region's boundary attributes. The residue reads them as inputs and the region reads the residue's outputs.
  - A grid inside a stack is one residue island inside one ordered region. It no longer turns the whole frame into a scheduled one, as it does today.

#### 4.4.1 Residue islands, the design (2026-12-02)

An **island** is the subtree under an irregular node `r`, a wrapping sequence or a grid by column width, with `r` included. Its slots are evaluated by the scheduler (Pearce–Kelly over a graph captured for the island alone). The rest of the frame keeps the static visit sequence (`ordered_plan`).

- **Boundary.** By locality (`grammar_locality::reads_into_subtrees`), the only reads across the island's edge are:
  - reads by `r`'s parent and chaining siblings of `r`'s own slots (its declarations and Finals): the island's **outputs**;
  - reads by `r`'s slots of its parent's Final and share, and of a sibling's chained slot: the island's **inputs**.
- **`r` keeps its row in the plan.** Its shape gets one new code, `ISLAND`. For certification, each of `r`'s output slots reads the island's inputs that it reaches through the island's captured graph, the transitive closure inside the island. Certification is the existing `settle`, with these reads in place of the dispatcher's for `r`.
  - A certified plan then ranks every output after every input it depends on, which is the condition for the evaluation below.
- **Evaluation.** When the static sweep or walk reaches an output slot of `r`, it asks the island to **advance**: run the scheduler on the island's dirty slots whose inputs are all computed, which includes every slot the output needs (by certification). An island can advance several times in one frame, once per pass that reaches one of its outputs. This is how its two axes interleave with the region, as a wrapping row's height follows its width.
- **Edits.**
  - An edit inside an island is seeded into the island's scheduler.
  - When an output of the island changes, the static sweep's readers of `r` are seeded as today (`Plan::readers`).
  - Structural edits inside the island use the scheduler's existing capture and tail paths, scoped to the island.
- **Obligations (Verus):**
  1. **Closure.** The island's input closure, computed by the glue, is complete with respect to `sizing_requests::inputs`.
  2. **The sweep.** `Pending::sweep` with island steps keeps the consistency invariant: an advance makes every island slot reaching an output consistent.
  3. **Agreement.** `consistent_values_agree` covers the frame, so island frames produce the same layout as the whole-frame scheduler. The fuzzers check this as `ordered_sequences_match_full` does today.
- **The evaluator: keru's depth-first solver, not a captured graph.** The batch host implements `Solve` (`ordered.rs` reads its shapes through it), so `Solve::solve_slot`, the demand-driven search with verified cycle cuts (`sizing_stack`, `cycle_cut`), can evaluate an island directly.
  - **Advance** becomes demanding the output slot. The search recurses through the island's unsolved slots and reads the region's slots, which the static sequence has computed by then.
  - It needs the region's computed slots marked solved and the island's dirty slots marked unsolved (the `NodeFlags` states the scheduler already keeps).
  - It needs no stored graph per island for evaluation.
  - **Certification still needs the closure.** An output's rank must follow the external inputs it reaches through the island; a wrapping row's content size reads its children, whose fills read the row's own Final. So certification computes, per output, that reachability through `sizing_requests::inputs` inside the subtree, and `settle` ranks the output by it.
  - This is a change to the verified `ordered_plan`: a new shape whose inputs come from the closure. Its obligation is that the closure is complete (obligation 1).
  - Interior slots no output reaches (placement of the island's items, say) are demanded after the sweep, in the island's order.
  - Of the two designs, this one reuses verified code and is the one to build first.
- **Prototype result (2026-12-02), reverted.** It was built for width grids:
  - certification saw each root as a leaf measured height-for-width (`ContentMeasure::HeightForWidth`), with its interior hidden;
  - each root slot reset the island and demanded the slot from `Solve::solve_slot`, and a pass demanded the island's Finals afterwards.
  - **What worked:** frames with width grids certified as ordered, and the sizes of every node outside the island matched the scheduler.
  - **What failed:** the depth-first solver gave a different answer for fill items inside the grid. A fill-height item came out zero-height where the scheduler gives it its row's height, because the scheduler resolves grid fills through a dedicated path (`direct_fill` with the grid's tracks) that `solve_slot` does not take.
  - **The solver is not at fault.** `tests/dfs_grids.rs` shows the depth-first full solve (`TreeAdapter::solve_layout`) agrees with the scheduler on random width grids with fill items. The prototype misused it: it demanded the fill items' slots one by one, while the full solve reaches them through their parent's fill pass.
  - **A second prototype** evaluated each island after the pass with the full solve's own sizing pass from its root (`sizing_pass::solve_subtree`). It failed the same way, with the same zero-height fill item, so demand order is not the cause either.
  - The difference is in the grid state the batch host keeps for the scheduler's grid-fill path (`direct_fill` with `GridFillTrack`, the grid memos), which a `TreeAdapter` full solve does not use.
  - **So the first build step** is to find which of that state a grid fill reads in the batch host, and keep it right when the depth-first search runs there.
  - **Lead (2026-12-02):** `sizing_fill::children` resolves fills only for grids by column count. A width grid's fill items take the general track path, which reads the content tracks the search keeps in `LayoutData::content_tracks`. The batch host clears these on a rebuild and otherwise serves grids from its grid memos (`grid_memo`, `GridFillTrack`). Check those tracks first. Reverted; both prototypes are kept outside the tree.
  - The prototype is kept outside the tree.
- **Steps:**
  1. Capture one island's graph inside an ordered frame, and compute its closure. With the depth-first evaluator instead: mark an island's slots unsolved on an edit, and demand its outputs from the sweep.
  2. Add the `ISLAND` shape and certification by closure.
  3. Make advance a step of the sweep and the walk.
  4. Seed edits.
  5. Handle structural edits inside islands.

This is the "hybrid" of `memory/hybrid-ordered-frames.md` made per subtree. The ordered region keeps its static plan; the residue keeps its graph. Structural edits inside an ordered region never touch the residue's graph unless they cross a boundary.

### 4.5 Evaluators, named

In the vocabulary of Mokhov, Mitchell & Peyton Jones:

| Part | Scheduler | Rebuilder |
| --- | --- | --- |
| Ordered region | static topological: Kastens visits, swept in label order | dirty marks plus value comparison (early cutoff) |
| Residue | dynamic topological: Pearce–Kelly ranks over stored edges | dirty marks plus value comparison |
| A cycle | fixpoint iteration within the strongly connected component | iterate to the least fixpoint, or a documented cut (§13) |
| Demand-driven parts (§12) | suspending: computed when read | memo with validity, as in Adapton and Salsa |
| Full solve (checked mode; grids with cycles, `solve_by_search`) | keru's depth-first search over slots (§4.6) | none: every slot is computed once |

### 4.6 Keru's algorithm in the framework

craft_layout already uses keru's algorithm. The framework is a reading of that algorithm as attribute evaluation, followed by its generalization.

**What it is, in this document's terms:**

| Keru | Framework | Where in craft today |
| --- | --- | --- |
| Graph nodes `(NodeID, Axis, SizeType)`, SizeType ∈ {Min, Max, Regular, Final} | Attribute instances `(n, a)`: the size attributes R (Regular, Min, Max) and F (Final) of §3.2, per axis | the slots (`Kind::Regular`, `Min`, `Max`, `Final`, plus `EvenShare`) |
| The rules that write a node kind's dependencies | The declared reads of each production (§3.4). They are a function of the node's container kind and size forms, a finite set, so the graph is the instance graph of a **finite attribute grammar** | `dependency_rules.rs` (`Form`, `Input`), `sizing_requests` |
| "Solve the dependency graph, not the tree" | Evaluate in an order extending `D(T)` (§4.3), not in a fixed tree traversal. Every edge of the giraffe is local (own other axis, parent, children); only the *order* differs from a tree pass. | the whole solver |
| Kahn's sort over written edges | Dynamic topological evaluation over stored edges | the batch scheduler: Pearce–Kelly ranks over captured edges (`batch_order`, `robust_order.rs`) |
| Memoized depth-first `solve(node)` | Demand-driven (recursive) attribute evaluation, as in JastAdd | the full solver's sizing search (`sizing_stack.rs`: bounded native descent with a spill to a worklist) |
| The `IN_PROGRESS` flag | Circularity detected at run time | `cycle_rules::{UNSOLVED, IN_PROGRESS, SOLVED}`; a read of an open slot is `Entry::BackEdge` |
| The cycle fallback value | A cut semantics (§13.2): the reader of a back edge sees a provisional value | `cycle_cut.rs`: zero, or infinity for a maximum. Verified (`proofs/cycle_dfs.rs`, `proofs/cycle_cut.rs`, `proofs/robust_order.rs`): the search's back edges are exactly the reads of open slots, and the replay is a fixed point of the cut system. The batch scheduler finds the same back edges, so both evaluators agree on cyclic trees. |
| Level buckets for incremental relayout | The rank-ordered sweep with early cutoff (§10.2), with the longest-path level as the rank | the ordered sweep (`Pending::sweep`) and the scheduler's dirty ranks |

craft has already gone past keru in four ways: ordered frames (a static visit order with no per-instance edges, §4.4); verified cycle cuts that both evaluators share; incremental edits on scheduled frames (Pearce–Kelly repair); and one appended tail as an incremental structural edit.

**What the framework adds to the algorithm:**

1. **A static order where the grammar has one.** Keru discovers the order per instance on every solve, by the depth-first search. The framework certifies container kinds once (Kastens, §4.4), so their instances need neither the search nor stored edges. The depth-first search and the scheduler remain the evaluators of the irregular residue, and only inside it.
2. **Aggregate hyperedges.** Keru writes one edge from a fit-content parent to each child. The framework writes one hyperedge labelled with the read's algebra (sum, max, union, semidirect product), so a change to one child costs O(log n) at the parent instead of a refold over n edges (§4.2, §5).
3. **Structural incrementality.** Keru's levels are longest-path distances, so an inserted node can change the levels of everything above it, which is why keru's incremental mode excludes structural edits. Order-maintenance labels (§10.3) and sum tree edits (§11) make inserts, removals and moves incremental.
4. **Cycle semantics as a choice.** Keru's single fallback, which craft keeps verified, becomes one of two documented semantics per cycle: the CSS-defined cut, or a least fixpoint where the cycle is a genuine iteration (§13).
5. **The other strata.** Style, geometry and paint attributes join the same graph and the same sweep. Keru's graph covers sizes; the framework's covers everything a frame computes.
6. **Exactness.** Sums in fixed-point units make "incremental equals from scratch" bitwise and provable (§7). craft's sizes are `f32` today, and a regrouped float sum is not the same value.

## 5. Algebra of children: monoids, groups and sum trees

### 5.1 Classes of aggregates

An aggregate `agg(p) = ⊕_k c(k)` is updated according to the algebra of `⊕`:

| Class | Laws | Update after one child changes | Examples |
| --- | --- | --- | --- |
| Abelian group | associative, commutative, identity, inverse | `agg += c'(k) - c(k)`: O(1) | counts, in-flow sizes summed (in exact units, §7), grow weights, (count, sum) tuples |
| Commutative idempotent monoid (semilattice) | associative, commutative, `x ⊕ x = x` | sum tree: O(log n); or counting (§2.3) if values are few | max cross size, min-content max, flags (OR), bounding boxes (union) |
| Monoid, not commutative | associative only | sum tree in child order: O(log n) | positions (prefix sums), extents with positions (semidirect product, §5.4), chains with representable composition (§5.6) |
| Not a monoid | none | recompute from the first change, with early cutoff | line breaking, masonry lanes, grid auto-placement |

The classification is part of each production's declaration: `reads` says which monoid a `Children` read uses. The evaluator picks the update rule from the class, and the proof obligations are the class's laws (§15.2).

### 5.2 Groups: O(1) updates

For an abelian group the parent keeps `agg` as a value, and a child change applies `agg := agg ⊖ old ⊕ new`.

This is DBSP's observation that linear operators incrementalize themselves, and it is what `craft_reactive`'s `fold` over `Group` already does (ComptuationEngineDesignDoc §1.2: "a change to one node costs its old contribution out and its new one in").

The requirement is an exact inverse, which floats do not have (§7).

### 5.3 Sum trees: O(log n) for any monoid

For a monoid without a usable inverse, and for anything positional, the parent keeps its child sequence in a **sum tree**:

- a B+-tree with fanout `B` (8 to 16) whose leaves hold child ids in order;
- each internal node holds the summary `⊕` of its subtree, per declared dimension (Zed's `SumTree`; Hinze & Paterson's measured finger trees).

| Operation | Cost |
| --- | --- |
| Change one child's contribution | O(log_B n): recompute the summaries on its root path |
| Insert or remove a child at position i | O(log_B n) |
| Move a child within the parent | O(log_B n): a remove plus an insert |
| Concatenate or split sequences (moving a range of rows) | O(log_B n) |
| Total `agg(p)` | O(1): the root summary |
| Prefix `⊕_{j<i} c(k_j)` | O(log_B n) |
| Seek: the first i whose prefix passes a monotone threshold (scroll offset to row, point to child) | O(log_B n) |
| Rank of a child (its index) | O(log_B n) with parent pointers in the tree |

Small containers do not pay for this.

- A container with at most `K` children (`K` around 32; §19) keeps today's linked siblings and folds on demand. K folds are cheaper than a tree.
- A container switches representation when it crosses `K`, in either direction with hysteresis.
- This is the same hybrid strategy as small-vector optimizations, and it keeps per-element memory within the wasm budget (§16).

Fingers at both ends (FiBA) make edits near either end O(1) amortized. That is where lists change most: appended at the bottom, prepended at the top.

### 5.4 The semidirect product: aggregates that carry position

Many aggregates need each child's contribution *at its position*. Examples: a sequence's extent (the bounding box of children laid end to end), its hit-test index, its damage when a range shifts. Position is the prefix sum of the main-axis advances, so a naive summary would change whenever an earlier sibling changes.

The fix is to measure each child as a pair: `(advance, box)`.

- `advance ∈ (ℤ, +)` is the main-axis length it occupies (its outer size plus the gap, in exact units).
- `box` lies in a monoid `B` (here, bounding boxes under union) on which translations act.

Pairs combine as

```text
(a₁, b₁) ⊕ (a₂, b₂) = (a₁ + a₂,  b₁ ∪ shift(a₁) · b₂)
```

This is the **semidirect product** `ℤ ⋉ B`.

- It is associative whenever `shift` is an action of `(ℤ, +)` by monoid homomorphisms, which holds for translating boxes. It is not commutative.
- A subtree's summary is position-free: it describes a range of children *relative to the range's start*.
- Inserting a child before others changes no summary of the later range itself, only the ancestors that combine it, in O(log n).

The same construction carries:

- **Extents.** `B` = boxes under union.
- **Hit testing.** Seek by the advance dimension to the child under a point, then recurse into it: O(log n) per level instead of a scan.
- **Visible range for paint.** Seek the first child whose prefix reaches the viewport's start, and iterate until it passes the end: O(log n + visible).
- **Damage of a shift.** The damage of inserting a child of advance `a` at position `x` is the visible part of `[x, ∞)` along the main axis. That is one rectangle from prefix sums: either a repaint of that region, or a compositor shift of it by `a` plus a repaint of the new child (COMPOSITOR.md's exact `Shift` ops; §9.4).

### 5.5 Waking only the readers of what changed

Hoover & Teitelbaum's point: an aggregate change should wake only the readers of the *part* that changed.

- A summary has dimensions: count, advance sum, cross max, grow sum, flags.
- A parent's equations read declared dimensions: Final height reads the advance sum, the cross size reads the cross max.
- After a child changes, the evaluator compares the root summary per dimension and wakes the readers of the dimensions that changed. This is early cutoff at the dimension level.
- **Example.** A row whose width changes in a column whose width is the max of its rows changes nothing for the column's *height* readers.

### 5.6 Chains

A chain (`χ`, LAYOUT.md's chained attributes) has the L-attributed form proved in `attribute_grammar.rs`:

```text
χ(k₀) = init,   χ(k_{i+1}) = step_i(χ(k_i))      (step_i depends on k_i's own attributes)
```

The chain's final value is the composition `step_{n-1} ∘ … ∘ step_0` applied to `init`. Function composition is a monoid. When the step functions belong to a family that is **closed under composition and has a finite representation**, the chain is an aggregate in that monoid and gets a sum tree:

| Chain | Step family | Representation | Class |
| --- | --- | --- | --- |
| Sequence cursor | `x ↦ x + advance_i` | translations: one integer | group `(ℤ, +)`: prefix sums (§5.4) |
| Cursor with alignment (`space-between`, `center`) | `x ↦ x + advance_i + gap'`, where `gap'` depends on totals | translations, after totals are known | the same, in a second pass after totals |
| Max-plus recurrences (a running maximum plus a length) | `x ↦ max(x, l_i) + a_i` | pairs `(l, a)` under max-plus composition | monoid in the tropical semiring: sum tree |
| Line breaking (greedy) | `(line, used) ↦ …`, break when full | not finitely closed in general | not a monoid: recompute from the first change with early cutoff (`edit_keeps_prefix`, `early_cutoff`); greedy re-syncs once a line starts at the same child |
| Line breaking (balanced, pretty) | global optimum (Knuth–Plass shortest path) | not a fold | recompute the paragraph; cache by (content, width) |
| Masonry lanes | `tops ↦ tops[argmin] += h_i` | not closed | recompute from the first change; resynchronizes when the lane vector matches the old one (early cutoff) |

The table is a design obligation for every new chain: either find its composition monoid, or accept recomputation from the first change with early cutoff.

### 5.7 Distribution (fill) as a root of a monotone function

A stack's share is a fixed point of the CSS "resolve flexible lengths" loop, which `fill_compaction` implements and proves.

- **Mathematically,** without clamping the share `s` solves `Σ_k w_k · s = available - Σ_k base_k`, a quotient of two group aggregates: O(1) per change.
- **With clamping,** the total `g(s) = Σ_k clamp(base_k + w_k·s, min_k, max_k)` is a non-decreasing, piecewise linear function of `s` with breakpoints at `(min_k - base_k)/w_k` and `(max_k - base_k)/w_k`. A "water-filling" solution is the root of `g(s) = available`. With children also indexed by breakpoint in a second sum tree, it is found by a search in O(log² n).
- **Caveat.** CSS's freezing loop resolves min and max violations in rounds, by the sign of the total violation. Whether its fixed point always equals the water-filling root is not established here.
- **Decision.** The verified kernel stays the semantics. The sum tree provides its totals in O(1), and the kernel runs over the clamped children only, which are rare. Proving equivalence with the water-filling root, which would make the whole distribution O(log² n), is a research item (§19).

## 6. Coordinates: relative positions and the translation group

### 6.1 Offsets, not positions

`o(n)`, the offset of `n` in its parent's content frame, is the layout stratum's only positional attribute. For a child of a sequence it is not stored per child. It is a function of the parent's sum tree:

```text
o(k_i) = start(p) + arrange(totals(p), count(p), i) + prefix_advance(p, i)  (main axis)
o(k_i) = align(cross_final(p), cross_size(k_i))                            (cross axis)
```

Here `prefix_advance` is a sum tree query (§5.3), and `arrange` covers `space-between`, `center` and the others: a closed form in the totals and the index.

- For an overlay child, `o` is its own placement (insets, anchors) and is stored.
- For a grid child, `o` is the start of its track span: a prefix of track sizes, kept in a Fenwick array over the tracks.

### 6.2 Local frames

The geometry stratum defines `n`'s frame by a transform `τ(n)` relative to its parent's content frame:

```text
τ(n) = translate(o(n) + border/padding offsets) ∘ rotation/scale(n)   (when present)
```

Most `τ` are pure translations, the group `(ℤ², +)`. Quarter turns are exact integer matrices (GEOMETRY.md §2.2), and arbitrary rotations are affine maps in floating point, kept out of exact paths.

### 6.3 Absolute position as a path product

```text
A(n) = τ(root) ∘ τ(n₁) ∘ … ∘ τ(n)      (the root path of n)
```

This is a path aggregate in the group of affine maps, in the translation subgroup for most nodes.

- **Per frame,** `A` is computed top-down for the nodes paint and hit testing read, with a memo per node per frame. Siblings share their parent's `A`, and a clean ancestor's `A` is reused across frames.
- **The theory for the general case** is dynamic trees (Sleator & Tarjan's link-cut trees; top trees): path aggregates in O(log n) under link and cut. craft does not need them as long as trees are shallow (depth below 64) and per-frame memos suffice; they are the documented escape hatch.
- **This is Chromium's property trees** (§2.8): a paint chunk names a transform node, and its absolute transform is the product along the transform tree.

### 6.4 What a move costs

When `n` moves (an earlier sibling grew, a row was inserted above it, its parent was reordered):

- `o(n)` changes, but nothing is stored for it in a sequence. Its old value is not needed either, since damage comes from the parent's prefix sums (§5.4).
- `τ(n)` and `A(n)` change; `A` is recomputed for painted nodes only.
- `seg(n)`, in local coordinates, does **not** change. Neither do its footprints, its opaque interiors, its glyph positions or the segments of its subtree.
- So the bit-exactness problem of `ui/PERFORMANCE.md` P5 disappears. A moved segment is the *same value*, and the frame checker compares local segments plus origins.

## 7. Exact arithmetic

### 7.1 Why

A sum tree regroups a fold: it computes `(a ⊕ b) ⊕ (c ⊕ d)` where a left fold computes `((a ⊕ b) ⊕ c) ⊕ d`. These are equal only if `⊕` is associative on the *machine values*.

- IEEE float addition is not associative. A column's height computed through a sum tree would then depend on the tree's shape, and the shape depends on the edit history.
- That would break the central theorem (incremental equals from scratch, §15.1), and today's frame checker would report differences.
- `max` and `min` on floats are associative and commutative except for signed zeros and NaN, so semilattice aggregates over floats are exact *if* compared by a total order (`total_cmp`).

### 7.2 The decision: fixed-point layout units for additive quantities

Every length that enters an additive aggregate or a position is a **layout unit**: an integer count of `1/U` CSS pixels.

- **Choice of U.** Blink uses `U = 64` (`LayoutUnit`) and Gecko uses `U = 60` (app units). With `U = 64` and `i32`, the range is ±33.5 million px. Positions in a very long virtual list may need `i64` sums (§19).
- **Associativity.** Integer addition is associative and commutative; overflow is checked and saturating.
- **Rounding.** Lengths are rounded to units *once*, where they enter the aggregate: `to_lu(x) = round_half_even(x · U)`. Kernels that compute a single value from local inputs (text measure, aspect ratios, rotations) may stay in `f32`. Their results are quantized when they become contributions.
- **Conformance.** Browsers lay out in these units, so the conformance fixtures already are in them. Today's `f32` sums can differ from Chrome in the last bits; layout units should close that gap rather than widen it.
- **Pixel snapping.** Snapping to device pixels happens at paint (§9), from exact unit positions, so it is a pure function of the final values.

### 7.3 What changes for the proofs

The `FrameFloat` kernels stay as they are, proved over `f32` words. What is new:

- the quantization boundary (`to_lu` and `from_lu`), as a trusted or proved conversion;
- integer aggregates, whose laws Verus proves directly from integer arithmetic (`(a + b) + c == a + (b + c)`, with overflow excluded by the range checks);
- the theorem that a sum tree's root equals the left fold, which holds for any associative operator and is proved once, generically (§15.2).

### 7.4 Integer units throughout (decided 2026-12-02)

**Decision.** The engine computes in integer layout units, `1/64` px, everywhere, not only in aggregates. This supersedes D2. `f32` remains only at the API edge: the app's declarations and measurements come in as `f32` and are rounded once, and published rectangles go out as `f32` (exact, since a unit count below 2^24 converts exactly).

**Why.** Verus does not model floating point: today every `FrameFloat` operation is an uninterpreted function, so proofs about layout values are proofs about symbols. With integers, Verus proves the arithmetic itself, including sizes, sums, clamps, shares and placement, with no trusted float layer. Exactness and associativity everywhere is a further gain.

**The type and the transition plan (decided 2026-12-02).** `Lu`, a newtype over `i64` holding a count of `1/PER_PX` px.
- **Revised the same day: `PER_PX = 65536` from the start** (48.16 fixed point: 16 bits of sub-pixel precision, ±1.4·10¹⁴ px).
  - **Why:**
    - rounding stays invisible under fractional display scales (125 %, 150 %), zoom, scale transforms and slow sub-pixel animation;
    - damage rectangles can snap outward from exact positions at the paint boundary;
    - one unit type serves layout, hit testing and damage.
  - **What it gives up:** bit-for-bit rounding parity with Chrome's 1/64 `LayoutUnit`. Fixture values convert exactly, since every 1/64 value is a whole number of 1/65536 units, but computed values such as centring can differ from Chrome's by up to 1/128 px.
  - **Ranges:** `i64` sums of lengths never reach the bounds, so addition is exact and associative, which sum trees need. Ratio products fit `i128`.
  - **The GPU boundary:** shaders take `f32`, which keeps 24 bits of significand, so positions go to the GPU relative to the viewport, subtracted in `i64` first (U5).
- **What keeps the switch to one line:**
  - `PER_PX` is named only in `src/units.rs`.
  - Every float crossing goes through `from_px` and `to_px`; every ratio through `scaled`.
  - Proofs state bounds in terms of the type, never 64.
  - Tests and golden files compare pixels.
  - `to_px` returns `f64`, exact below 2^53 units.
- The scale stays one constant, so a later change of scale still costs only one golden re-record.
- **Saturation** is at the `i64` bounds, which layout does not reach. A conversion from `f32` rounds half to even and maps NaN to zero.
- **Considered:**
  - `i32`, as Chrome: half the memory, but Chrome's document-length ceiling, and saturation breaks associativity at the edge.
  - Unsigned: positions, margins and differences are negative.
  - 1/64 at `i64`, as Chrome rounds: chosen first, then replaced by 1/65536 (above).
  - 1/65535: not a power of two, so conversions would need true division.

**Route A in practice (2026-12-03):**
- **`src/length.rs`:** the `Length` trait, the number type kernels move to. Its operations are `zero`, `infinity`, `add`, `sub`, `max`, `min`, `is_before`, `at_most`, `is_finite`, `scale` (a non-negative rational), and `from_px`/`to_px` at the edge.
- **Instances:**
  - `Lu`, whose specs are `units.rs`'s integer arithmetic;
  - `Fl<F>`, an `f32` computed with a `FrameFloat` `F`, whose specs are `F`'s.
- **How a module is ported:**
  1. Its kernels and specs become generic over `L: Length` / `L: LengthSpec`.
  2. Unported callers instantiate `Fl<F>`, so their proofs connect unchanged. Values cross with `fl` and `.0`, and vectors with the verified `fls`.
  3. A unit test runs the kernel on both `Fl<RustFloat>` and `Lu` and compares.
  4. Each port is one commit, with the full proof root (both configurations) and the engine and ui suites green.
- **Ported so far:**
  - `lanes.rs`, used by sizing (`intrinsic.rs`) and placement. For the latter, `placement_modes`' cursor (`Chain`, `Siblings`) gained the float type `M`.
  - `wrap_balance.rs`, used by `flow.rs`.
- **Next:** the remaining `FrameFloat` users, smallest and most self-contained first:
  1. `packed_stack_leaf`, `layout_facts`, `wrap_metrics`, `stack_fit`, `warm/ratio`, `prepare_leaf`;
  2. `grid_content`, `grid_template`, `prepare_pair`, `prepare_fill_stack`, `sizing_fill`;
  3. the large ones: `geometry`, `placement_geometry`, `sizing_finish` with `intrinsic` and `flow`, `placement_modes`, `prepare_frame`, `solve`.

  Then U1c: storage in `Lu` and the `Fl` instance removed.

**The switch is done (2026-12-03): the engine computes in `Lu`.**
- **How:** the engine's internal lengths were renamed `Num` (and their bit words `Word`) while still `f32`, then both aliases flipped to `Lu` and `u64` in `src/units.rs`, and the compiler found every crossing. This replaced the per-module route A: the engine's storage was concrete `f32` while its arithmetic was generic, so porting module by module would have threaded a length type through every record.
- **`FrameFloat` is now an interface over `Lu`.** The kernels keep their specs, stated through `FrameFloat`'s functions; `RustFloat` implements them with `Lu`'s verified methods.
- **No edge (2026-12-03, branch `units-api`):** the public API is `Lu` too, so nothing converts. Every declared length, the window, measurement inputs and results, and published rectangles are `pub struct Lu(i64)`; factors (fractions, aspect ratios, percentages, fill and `fr` weights, transform entries, the pixel scale) use the same 16.16 representation with `Lu::ONE` as one. Declarations compare by their units, and measurement and output words are 64 bits. `Lu::px`, `Lu::from_px(f64)`, `to_px()`, `Display` (the shortest decimal that reads back) and `FromStr` are the host's conversions. Pixel snapping is integer: an edge goes to its nearest device pixel (ties away from zero) and back to the nearest unit (ties to even); the SIMD kernels and their proofs are gone. craft_ui keeps `f32` for its style values and paint, converting where it builds `LayoutParams` and reads rectangles (`ui/src/math.rs`, `lu` and `px`).
  - **Factor precision:** a factor is a multiple of 2⁻¹⁶, so 0.2 and 0.4 are not exact. Two RTL grid fixtures with a 20% column lose a pixel when their edge, exactly 150.5 px in Chrome, lands 21 units short and snaps down; the kit slider's 0.4 share lands 0.001 px early on a 168 px track.
  - **One name:** the internal alias `Num` was folded into `Lu`, the NaN normalisation before publication (`stable_edges`) removed, and the two native arithmetic types merged into `placement_geometry::RustFloat`.
  - **Centring keeps sizes:** a range centred in another (`centered_range`, a reframed node in its slot) rounds its start once and ends `size` past it; halving both insets grew odd-unit boxes by a unit.
- **Geometry** keeps its `f64` curve math. It rounds outward where a length must hold its content (footprints, `contain`, declared bounds, cell extensions) and inward where it must fit (regions, fitting boxes).
- **Semantics that changed:**
  - **No NaN:** an absent fill bound is the infinity on its side.
  - **No signed zero:** a −0 viewport publishes +0, and a −0 declaration is 0.
  - **Exact sums:** order no longer changes a share.
  - **Word width:** packed line, grid and slot words widen to 64 bits, so `NodeLayoutData` grows.
- **Verified (2026-12-03):**
  - `proofs/view.rs`: 2,385 items, in both configurations.
  - Other roots: `robust_order` 551, `geometry` 98, `shaped_lines` 8, `arena` 18, `vertices` 79, ui `repaint` 374.
  - Native checks of `f32` layout arithmetic are retired (`proofs/README.md`).
- **Tests:** the engine suite passes (416) and the ui suite passes.
  - Precision expectations moved to 1/65536 px; frozen kit sizes are now exact sums rather than 1/64-unit sums.
  - The golden corpora are re-recorded. Every frame keeps its cycle status; only rectangle bits moved.
- **Verified after the API switch (2026-12-03):** `proofs/view.rs` 2,346 items in both configurations, `robust_order` 554, `geometry` 98, `shaped_lines` 8, `arena` 18, `vertices` 79, ui `repaint` 374. Engine tests: 413 pass; the conformance ratchet fails on the two factor-precision fixtures above. ui tests: 651 pass. The golden corpora are re-recorded with 64-bit hashes: the generator draws the same trees, every frame label and cycle status is unchanged.
- **Left:**
  - **U5:** craft_ui reads exact units, with viewport-relative `f32` for the GPU.
  - Factor precision: decide whether factors keep 16 fraction bits.
  - Clean-ups: route A's `Fl` bridge is redundant now that `FrameFloat` is over `Lu`, and `FrameFloat`'s specs could be tied to `Lu`'s (an interpreted instance).

**U0 is done (2026-12-02):** `src/units.rs`, 34 items verified in `proofs/view.rs` (`--verify-module units`).
- `add`, `sub`, `max` and `min` are proved against `clamp`.
- `scaled` is proved against `round_div` (half to even).
- `split` is proved to give non-negative shares that sum to the budget exactly.

**Rounding rules,** each deterministic and proved where it matters:
- **Addition and subtraction** are exact (saturating).
- **Fractions and fill shares:** a budget `B` split by weights `w_i` (integers: weights scaled by 2^16) gives each child its floor quotient, and the remainder goes one unit at a time to the first children in order. The shares then sum to `B` exactly. Today's `f32` shares do not.
- **Centring and other arrange offsets:** `floor(free / 2)` and its like, with remainders placed after.
- **Ratios** (`AspectRatio`, height-for-width measures): the product computed in `i128`, then divided rounding half to even.
- **Percentages:** the same as ratios.
- **Measurements** (text, content): rounded once on entry.
- **Pixel snapping:** from units to device pixels at output, `round(units · scale / 64)`. Integer when the scale is rational. Today's scales are `f32`, converted once.

**Migration, in stages, each green before the next:**
1. **U0, the type.** `Lu` with Verus specs and lemmas (saturation, exactness in range, conversion round trips). No callers yet.
2. **U1, storage.** Slot values in `NodeLayoutData` become units. `FrameFloat` gains an integer implementation behind the same interface (`add`, `subtract`, `multiply`, `divide` and the rest, over unit words). Kernels stay generic, and each kernel's spec is re-proved over `int`.
3. **U2, kernels,** module by module: sizing finish, intrinsic, fills, grids, wraps, lanes, geometry. Each module's tests and the golden comparisons are run with the integer instance.
4. **U3, placement.** Cursors in units; the published `f32` rectangle is converted at the edge.
5. **U4, removal.** Delete the `f32` instance and its uninterpreted specs, and re-record the golden snapshots once, at the end.
6. **U5, craft_ui.** Paint and hit testing take unit rectangles, so device placement is `units · scale / 64` in one place.

**Costs:**
- Every proof that mentions `FrameFloat` specs is touched.
- Conformance fixtures may move by up to 1/128 px, and differences there are judged against the spec, not against Chrome's floats.
- The public API keeps `f32` so apps are unaffected.

## 8. The style stratum

### 8.1 What craft has

craft has no selectors (STYLING.md):

- an element's style is its own operations;
- conditions (hover, focus, media, container) select layered refinements;
- inherited context comes from provider scopes (`Inherit`: theme, layout rules, recipes, strings, icons).

### 8.2 Style as attributes

```text
ctx(n) = inherit(ctx(parent(n)), edits(n))                                    ↓
σ(n)   = base(ctx(n)) ⊕ r₁ ⊕ r₂ ⊕ … ⊕ r_m                                       local
         where r_j are the refinements of n whose conditions hold, in layer order
```

**The override monoid.** Refinements are partial records combined by right-biased union: each field takes the last writer's value. This is a monoid, associative with the empty record as identity, and not commutative. CSS's cascade is the same thing:

- The cascade's priority order (origin, layer, specificity, order of appearance) is a total order ≺ on declarations.
- Each property's value is the ≺-maximum of its matched declarations: a semilattice join per property.
- Sorting by ≺ then folding with right-biased union gives the same result.

So the cascade is a fold in a monoid, and §5's machinery applies. An element has few refinements (m is small), so it keeps them in a short array and folds. A condition flip refolds m entries and compares (§8.4).

**Conditions.**

- Hover, focus and pressed are intrinsic state bits, so a flip is a `set` edit on one node.
- Media conditions read a token (the viewport).
- Container conditions read a layout attribute of an ancestor (§13.3).

**Selectors, if ever.** A selector is a monadic-datalog query over the tree (Gottlob & Koch), and its matching state decomposes into boolean attributes:

- inherited: "some ancestor matches X";
- synthesized: "some descendant matches Y", for `:has`;
- chained: "the previous sibling matches Z".

Matching then lives in the same grammar and the same incremental evaluator, with the Bloom filter as an optimization of the inherited "ancestor has" attributes.

### 8.3 Tokens are read at use

A theme token is a shared input (`Token(t)` in §3.4). Its readers are the attributes that *use* it: mostly paint colors, and some layout lengths (spacing tokens).

- `σ(n)` keeps tokens unresolved (`Color::Token(t)`).
- `seg(n)` resolves them through `ctx(n).theme`.
- The reader set "attributes reading token t under theme scope s" is a collection attribute, maintained by counting (Gupta, Mumick & Subrahmanian), not by one reactive effect per element.
- A theme edit that changes tokens `T` wakes exactly the readers of `T`. That costs O(readers), against today's O(N) effects created at mount and disposed at unmount.

### 8.4 Hash-consing and sharing

- **Interning.** `σ(n)` is hash-consed: equal records are one shared value, and equality is pointer equality (Filliâtre & Conchon). `ui/PERFORMANCE.md` P2 measured 10.4M instructions in a 16-entry linear scan with deep equality; a hash table of weak references replaces it.
- **The rule-path memo.** Stylo's rule tree generalizes to a memo:

  ```text
  σ(n) = memo[(ptr(base(ctx(n))), ptr(r₁), …, ptr(r_m))]
  ```

  Siblings with the same refinements and the same context, which covers every row of a list, share one computation as well as one result. This is Stylo's style sharing.
- **Hot and rare parts.** The record splits so equality and copying touch only what most elements set (ui/PERFORMANCE.md P2).
  - Rare fields sit behind shared, interned sub-records: transforms, shadows, gap rules, grid placement, text rarities.
  - Equality compares the hot part and the sub-record pointers.

### 8.5 From style to layout

The layout attributes' intrinsic inputs are projections of `σ(n)`: `LayoutParams` split into parts (LAYOUT.md §2.5).

- The projection is a function, so it is recomputed only when `σ(n)` changes, which is a pointer comparison.
- Its result is compared *per part*: `BoxRules`, `Layout`, `Item`, `Measure`.
- Only the layout attributes that read a changed part are seeded. This is the field-level locality that LAYOUT.md §2.5 says edit seeding lacks, and that the proofs README lists as unproved.

## 9. The paint stratum

### 9.1 Segments in local coordinates

`seg(n)` is the list of `n`'s paint operations in its own frame (§6.2), together with its footprints, opaque interiors and flat regions in local integer units.

- It is a function of `σ(n)`, `ctx(n)` (inherited paint context: opacity, theme), `F(n)` (its size) and its content. It does not depend on `o(n)` or `A(n)`.
- **Bit-exactness becomes structural.** A cached segment equals a fresh one whenever its inputs are equal, regardless of where the element moved.

### 9.2 Property trees and the scene

The geometry stratum produces four trees, as in Chromium:

| Tree | Node | Product along a path |
| --- | --- | --- |
| Transform | a frame whose `τ` is not the identity, or any frame paint addresses | composition of affine maps |
| Clip | an element that clips its children | intersection of clip regions, each in its own transform space |
| Effect | opacity, blend, filters, group opacity | composition of effects |
| Scroll | a scroll container | scroll offsets; a scroll node owns a transform node |

- **A paint chunk** is `(seg(n), transform node, clip node, effect node)`.
- **The scene** is the list of chunks in paint order, with each chunk's device placement:

  ```text
  device(op) = snap(A(n) · op)      (one composition and one rounding per op)
  ```

  It applies the absolute transform once, so the rounding happens in exactly one place and is the same for incremental and full builds.
- **Layers** (COMPOSITOR.md) are subtrees of the effect and scroll trees whose chunks are rasterized once and composited by their node's transform.
  - Today's scroll layers and effect layers are the special cases "scroll node with a layer" and "effect node with a layer".
  - "Places" (`compositor::Layer::place`, `frame::Place`) become the path products of these trees.

### 9.3 Extents and culling

`ext(n)`, the extent of `n` and its subtree in `n`'s frame, is a synthesized attribute:

```text
ext(n) = local_extent(seg(n)) ∪ ⋃_k τ(k) · ext(k)
```

- For a large sequence this is the semidirect-product aggregate of §5.4, so it costs O(log n) per change.
- **Culling** reads `ext` top-down: a subtree whose `A(n) · ext(n)` misses the damage is skipped.
- In a large sequence, the seek of §5.4 finds the intersecting children in O(log n + visible).

### 9.4 Damage as a geometric delta

Damage is the change in pixels between two frames, expressed in device space:

| Change | Damage |
| --- | --- |
| `seg(n)` changed in place | `A(n) · (footprints that differ)`: today's `diff_damage`, in local coordinates |
| `n` moved (any `τ` on its path changed) | `A_old(n) · ext(n) ∪ A_new(n) · ext(n)`: no comparison of units (P5 part one, shipped) |
| A range of a sequence shifted by `a` | One rectangle: the visible part of the range, old ∪ new. Or, with a layer, a compositor **shift** of those pixels by `a` (COMPOSITOR.md `Shift`) plus the new child's rectangle. Per-sibling work is zero. |
| A child inserted or removed | The rectangle of its slot plus the shifted range |
| An effect changed (opacity, translation) | None in the canvas, if the node has a layer: a composite |

The repaint proofs (`ui/proofs/repaint.rs`) keep their statement: the damage covers every pixel whose stack of drawing units changed. The new obligations are that a shifted range's rectangle covers the old and new extents of every child in the range, and that a compositor shift moves pixels exactly. COMPOSITOR.md §2 already proves the latter for scroll layers.

## 10. Change: deltas, order and propagation

### 10.1 Changes as Z-sets

A frame's edits become a **delta**: a finite map from attribute instances (and, for structure, from (parent, position, node) triples) to signed weights or new values.

- Insertion is `+1`, removal is `-1`, and a value change is a remove plus an insert of the pair (key, value).
- Deltas form an abelian group, so batches compose and cancel (DBSP).
- **Group aggregates** (§5.2) apply deltas directly: the new aggregate is the old one plus the weighted contributions.
- **Monoid aggregates** (§5.3) apply them as sum tree edits.
- **Readers** see the delta of what they read. This is `craft_reactive`'s `changed_since` (keys changed since a count) generalized to every collection attribute.

### 10.2 The dirty set and the sweep

Propagation is Reps's algorithm specialized to this graph:

1. **Seed.** Each edit marks the attribute instances that read the edited input directly: `readers::edited` today, derived from declared reads.
2. **Sweep.** A priority queue ordered by the evaluation order (§4.3) pops the least dirty instance, recomputes it and compares the result bitwise. If it changed, it marks its readers:
   - local reads, through the grammar graph;
   - aggregate readers, per changed dimension (§5.5);
   - token readers.
3. **Cutoff.** An unchanged value marks nothing (early cutoff).

The total work is O(|AFFECTED| · (log q + log n)), with q the queue size and n the fanout at aggregate updates. This is Reps's optimality up to the aggregate structures, which are themselves optimal for their algebra.

### 10.3 Order maintenance

Today a node's place in the order is its row index (dense, breadth-first at rebuild). Inserting rows forces new rows at the end or a renumbering, which is why the interim splice in the working tree appends rows and leaves holes. The framework instead gives each node an **order-maintenance label**:

- The labels of a node's children lie between the node's label and its next sibling's subtree. That is a preorder labelling, so "in tree order" is a label comparison.
- Inserting a subtree takes labels from the gap between its neighbours. When a gap runs out, a local relabelling (Bender et al.) renumbers O(log N) amortized labels, and nothing else moves.
- The rank key `(stratum, visit, label)` stays a fixed-width integer. Spineless Traversal uses this construction for the same purpose.

### 10.4 Bucket queues

Ranks are bounded integers, and the queue is drained in order. Within a visit, a radix or bucket queue keyed by label prefix is faster than a binary heap. `memory/hybrid-ordered-frames.md` already identifies the heap as the remaining per-slot overhead (around 70 ns).

### 10.5 Durability

Inputs differ in how often they change. In decreasing order: fonts, theme, layout rules, element styles, element text, hover state, scroll.

Following Salsa's durability levels, each attribute records the least durable input it transitively reads. A frame whose edits touch only low-durability inputs skips validating attributes that depend only on high-durability ones. The main use is cheap idle and hover frames: they validate nothing outside the hovered element's readers.

## 11. Structural edits

Each edit, with what happens in each stratum and its cost. Here s is the size of the edited subtree, n the parent's child count, and k the attributes whose values change.

### 11.1 Insert a subtree `S` at position i under `p`

1. **Tree:** link `S`. Give its nodes order-maintenance labels between their neighbours' (§10.3).
2. **Style:** evaluate `ctx` and `σ` top-down over `S`, sharing through the rule-path memo (§8.4). Cost O(s), or less with sharing.
3. **Layout, inside `S`:** evaluate `S`'s attributes; its inherited inputs from `p` are read as they are.
   - If `S`'s productions are ordered, nothing is certified per instance: the productions were certified once.
   - If `S` contains irregular productions, a residue island is created with its own stored edges (§4.4).
4. **Layout, at `p`:** insert `S`'s root contribution into `p`'s sum tree, O(log n), or into its linked list for small `p`. Compare the root summary per dimension and wake `p`'s readers of the changed dimensions.
5. **Siblings:** none are touched. Their offsets are prefix queries (§6.1), and their segments are local.
6. **Paint:** paint `S`'s segments. Damage is `S`'s slot plus the shifted range, as one rectangle or a compositor shift (§9.4).

Total: O(s + k + log n).

### 11.2 Remove the subtree of `n` under `p`

The mirror of 11.1:

- unlink;
- remove `n`'s contribution from `p`'s sum tree;
- release `S`'s labels;
- drop `S`'s attribute storage and any residue islands inside it;
- damage: `n`'s old slot plus the shifted range.

Total: O(s + k + log n). The s term is only the deallocation; it can be deferred to idle time.

### 11.3 Move within the parent, and permutations

- **A move within the same parent** is a sum tree remove plus insert: O(log n) plus readers. `σ`, `F`, `seg` and `ext` of the moved node do not change; its `o` changes implicitly.
- **A permutation** of m children is m moves. The UI computes the minimal set of moves (a longest increasing subsequence, as `rx/regions.rs` now does), so a single moved row is one move.
- **Labels:** a moved subtree takes new labels between its new neighbours. Its internal labels can be kept if the label space allows an offset, or relabelled in O(s).

### 11.4 Move to another parent

A remove from one sum tree and an insert into another. `ctx` of the moved subtree is recomputed if the new parent's context differs, with early cutoff, so a subtree moved between two similar parents costs nothing below its root.

### 11.5 Visibility

Hiding `n` sets its contribution to the identity `e` (count 0, advance 0, empty box): a contribution change, O(log n). Its subtree's attributes are kept but not demanded (§12), so showing it again costs only what changed while it was hidden.

### 11.6 Value edits

A `set` on an intrinsic attribute seeds its readers (§10.2). If `n`'s contribution to its parent changes, the parent's sum tree is updated, O(log n).

### 11.7 What this replaces

| Today (2026-12-02) | Framework |
| --- | --- |
| Pearce–Kelly frame: an insert or remove captures the whole graph, except one appended "tail" under a parent that does not read child sizes | Residue islands only; ordered regions never capture |
| Ordered frame: an insert or remove re-certifies the frame | Productions are certified once; the instance needs no certification |
| Interim splice (working tree, unverified): rows appended at the end, holes on removal, parent relinked by walking its live children (O(n)), the parent's fold recomputed over all children (O(n)) | Labels instead of row order; sum tree instead of the relink walk and the fold |

## 12. Demand

### 12.1 Outputs demand attributes

Outputs are the scene, hit testing, accessibility and the layout values the app reads (bounds, scroll extents). An attribute is **demanded** if some output reads it, transitively.

- An undemanded attribute that becomes dirty is *marked stale* instead of recomputed. It is recomputed when an output reads it, as in Adapton's demanded computation graph.
- **Paint is demand-driven by the viewport.** `seg(n)` for a node whose `A(n) · ext(n)` lies outside every scrollport, plus a margin, is not built; a scroll that brings it into view demands it. A 10,000-row list then builds about 30 segments, not 10,000.
  A waiting node's subtree waits with it, unvisited (`frame::waits_below`), when nothing in it drew as of the last frame and every descendant lies inside the node's layout rectangle and draws nothing past its own (no transform, sticky offset, shadow, outline, rotation, scroll offset or layer): each descendant is then at least as far from the demand, and the node's extent, its bounds grown, holds theirs. The node is marked (`below_waits`), and whichever visit builds it builds its children. Mounting or filtering in many rows then visits each row's top, not its every element; the frame checker requires that nothing waiting shows on the canvas.
- **Layout is demanded by sizes.** A row's height contributes to the list's scroll extent, so it is demanded even off-screen, but its *internal* layout is not, unless its height depends on it (§12.2).

### 12.2 Relayout boundaries, derived

A node `b` is a **relayout boundary** when no attribute outside its subtree reads any of its subtree's synthesized attributes. In particular, its parent reads neither `C(b)` nor `F(b)`, because `b`'s size is determined by its inherited inputs alone (fixed size, or Fill under a fixed parent). Flutter declares such nodes; the framework *derives* them from the declared reads (§3.4):

- An edit inside a boundary never propagates above it.
- The subtree's layout is a function of `b`'s inherited attributes, so it can be cached by them, as LayoutNG caches by constraint space. It can also be deferred while not demanded, the effect of CSS's `content-visibility: auto`.

### 12.3 Virtual lists are demand plus sum trees

A virtual list is today a component that mounts only visible rows.

- With sum trees and demand, the engine provides the core: row heights are contributions (estimated until measured), the scroll offset seeks the first visible row in O(log n), and only demanded rows are laid out and painted.
- What remains in the UI is mounting (`craft_reactive` scopes for visible rows) and estimation policy.

## 13. Cycles and fixpoints

### 13.1 Where cycles come from

| Cycle | Example | Today |
| --- | --- | --- |
| Percentage of an indefinite size | a `50%` child of a fit-content parent | back edges with provisional values, as CSS defines ("treated as auto") |
| Aspect ratio across axes | width from height and height from width | warning `AspectRatioOnBothAxes`; scheduler |
| Wrap and width | a wrapping row inside a fit-content parent | scheduler; CSS's intrinsic sizing rules |
| Grid intrinsic tracks with spans | track sizes from items, item sizes from tracks | the grid algorithm's ordered steps |
| Scrollbars | content size decides the scrollbar, which takes space | not yet a cycle in craft |
| Container queries | style reads a container's size, which depends on style | not yet supported |

### 13.2 Two semantics, chosen per cycle

- **A cut, where CSS defines one.**
  - The cycle is broken at a named edge, whose reader sees a defined provisional value. That is today's back edges, with warnings naming the producers: keru's `IN_PROGRESS` detection and fallback, made precise and verified in craft (`cycle_cut.rs`, §4.6).
  - The semantics is a non-circular grammar with one edge replaced, and is documented per cut.
  - The spec decides the cut, as `memory/spec-over-fixtures.md` requires.
- **A least fixpoint, where the cycle is a genuine iteration.**
  - The attributes in the strongly connected component take values in a lattice of finite height, and the equations are monotone. The component's value is the least fixpoint, from bottom (Tarski, Kleene).
  - Its evaluation is chaotic iteration, which reaches the same limit in any fair order (Cousot). That is what makes the ordered and the scheduled evaluators agree on it.
  - **Scrollbars:** the lattice is {no scrollbar < scrollbar} per axis, so there are at most 2 + 2 iterations.
  - **Intrinsic track sizing:** monotone growth of track bases, bounded.
  - Where a lattice has infinite chains (lengths), a widening bounds it, and the cut semantics is used instead.

### 13.3 Cross-stratum reads

A container query reads `F(c)` of a container `c` from the style stratum.

- **Stratified case.** With size containment (`c`'s size does not read its subtree), `F(c)` is final before any style inside `c` is computed. The evaluation then interleaves: lay out down to `c`, then style and lay out `c`'s subtree. The order key gains one more component, the containment depth, and the grammar stays non-circular.
- **Without containment** the read is *delayed*: it sees the previous frame's value. A changed value schedules one more frame, at most a bounded number of times (the lattice argument above, with "changed" as the order). That keeps the frame non-circular and makes the oscillation bound explicit, unlike browsers, which forbid the case.

## 14. The reactive layer in the same model

`craft_reactive` is already an attribute grammar over keyed structures (ComptuationEngineDesignDoc §1.2):

| Construct | Its role in the framework |
| --- | --- |
| `input`, `keyed` | intrinsic attributes |
| `derive`, `family` | synthesized and reference attributes |
| `filter_map` | per-entry attributes |
| `project` | higher-order attributes |
| `fold` over `Group` | linear collection attributes (§5.2) |
| `changed_since` (2026-12-02) | Z-set delta streams (§10.1) |

The framework adds three things here.

1. **One delta vocabulary across the boundary.**
   - Lists (`rx/regions.rs`, `rx/lists.rs`) translate collection deltas into structural edits of the element tree: insert at a position, remove, and the minimal moves for a reorder.
   - The engine consumes structural edits as §11 does, so a row appended to a keyed collection is one `insert` all the way down to one sum tree insert and one damage rectangle.
2. **Sorted selections as sum trees.** `Selection`'s sorted index (`Order`, a `BTreeSet<(S, K)>`) is a sum tree keyed by sort key with count as the dimension. `first(n)`, rank and paging are seeks in it.
3. **Scope-owned layout outputs.** `REACTIVE.md` §"Layout and style engines" proposes layout outputs as cells in scopes. In the framework they are *demanded* attributes: a container query or an app read of bounds demands the attribute, and the reactive reader is woken only when that attribute's value changes. Today's per-element effects are not needed.

## 15. Theorems and proof obligations

The framework is worth adopting only if its central claims are proved, as the engine's are today.

### 15.1 The central theorem

**Consistency.** For every document `T`, every edit sequence `δ₁ … δ_m`, and every interleaving of solves:

```text
attribution after incremental evaluation = attribution of a from-scratch evaluation of T·δ₁⋯δ_m   (bitwise)
```

It decomposes into:

1. **Well-definedness.** For a non-circular grammar the equations have exactly one solution. Proved for L-attributed runs (`solutions_agree`); to generalize to the full grammar by ranks (`edges_rise`).
2. **Evaluation correctness.** Any order extending `D(T)` computes that solution (`evaluation_solves`, generalized).
3. **Propagation completeness.** After seeding and sweeping, every instance whose inputs changed has been recomputed. Proved for the ordered sweep (`Pending::sweep` ends all-consistent) and the `readers` search; to extend to aggregate dimensions and token readers.
4. **Aggregate correctness.** A sum tree's root equals the left fold of its children's contributions, for any associative `⊕` (§15.2).
5. **Exactness.** Every aggregate operator is associative on machine values: integers for sums, `total_cmp` max for floats (§7). This is what makes 4 bitwise.
6. **Edit correctness.** After each structural edit the representation (labels, sum trees, residue islands) is the one a from-scratch build would produce, up to observational equivalence: equal summaries and equal label order.

### 15.2 Generic algebraic lemmas, proved once

- **Monoid laws** for each declared summary type: associativity and identity, with commutativity where claimed. Integer instances are immediate.
- **Sum tree invariant.** Every internal node's summary is the fold of its subtree, preserved by insert, remove, split and concatenate. This is a Verus proof of a B-tree with a generic `Monoid` trait, in the style of `ordered_plan.rs`.
- **Fold equivalence.** For an associative `⊕`, every bracketing of a sequence has the same value. Standard, by induction on the sequence.
- **Semidirect product associativity** (§5.4), given that `shift` is an action by homomorphisms.

### 15.3 Per-production obligations

- **Locality:** reads stay within the declared vocabulary (`finish_locality`, generalized as LAYOUT.md §4 plans).
- **Order compatibility:** each instance's visits are compatible with the global order. This is certified per instance, since the grammar is not ordered per production (§4.4).
- **Contribution monotonicity**, where a fixpoint uses the production (§13.2).
- **Chain classification:** a chain declared as a monoid has a proved composition. Otherwise it is evaluated from the first change and uses the proved `edit_keeps_prefix` and `early_cutoff`.

### 15.4 Testing obligations

These are not proofs; they keep the implementation honest.

- **Differential testing against from-scratch.** Today's fuzzers (`batch_edges`, `edit_sequences`, `incremental_fuzz`) compare incremental and full solves after random edits. The framework adds structural edits at any position and sum tree shapes from long histories.
- **The frame checker** (`check_frame`) compares local segments and origins, not absolute segments.
- **A reference semantics.** A Cassius-style constraint encoding of a subset (Panchekha & Torlak) as an oracle for the CSS translation layer.

## 16. Representation and memory

The per-element budget on wasm32 is under 300 bytes per `div` (`memory/per-element-memory.md`). The framework must fit it.

| Item | Cost | Notes |
| --- | --- | --- |
| Order-maintenance label | 4–8 bytes per node | replaces the row index's role in ranks |
| Sum tree, container ≤ K children | 0 | linked siblings as today |
| Sum tree, container > K children | ~4 bytes per child (leaf id) plus summary size × n/B per container | leaves hold child ids only; contributions are read from the child rows; internal nodes hold summaries (count, advance, grow, cross max, flags, box: about 40 bytes) |
| Local segment | as today | origins are not stored for sequence children |
| Hash-consed style | shared across equal elements | P2's split puts rare parts behind pointers |
| Token reader sets | 1 entry per (element, token) | replaces one reactive effect per element (far larger) |
| Residue islands | edges only inside islands | today the whole frame's edges when scheduled |

Storage stays structure-of-arrays by node row, with order labels as a separate column. Rows keep a free list, so removals leave reusable holes, not compaction work. A rebuild, which still exists for capacity or error recovery, compacts.

All structures are `alloc`-only and `no_std`, as `ui/` and `craft_layout` require.

## 17. Today's code in the framework

| Today | In the framework | Change |
| --- | --- | --- |
| keru's algorithm: the `(node, axis, slot)` graph, solved directly (craft_layout is a fork of `keru_layout`) | the instance graph `D(T)` and its evaluators (§4.6) | kept; generalized as §4.6 lists |
| `sizing_stack.rs`, `cycle_rules.rs` (`IN_PROGRESS`), `cycle_cut.rs` (back edges, verified) | keru's depth-first search; demand-driven evaluation with a verified cut semantics | kept as the full solver and the residue's cycle semantics |
| `src/attribute_grammar.rs` | the theory core: ranks, uniqueness, locality, early cutoff | generalize from L-attributed runs to the grammar |
| `dependency_rules.rs` (`Form`, `Input`) | the declared-reads vocabulary (§3.4) | add `Children(M, c)`, `Previous`, `Token` |
| `ordered_plan.rs` (verified ranks, settle, readers, sweep, walk, bucket) | the ordered-region evaluator (§4.5) | rows become labels; certification moves from instances to productions; regions instead of frames |
| `batch_order`, `robust_order.rs`, `dependency_rows` (Pearce–Kelly) | the residue evaluator | scoped to residue islands |
| `batch/structural_delta.rs` (one tail) and the interim `batch/splice.rs` | §11 | replaced by label insertion and sum tree edits |
| `fill_compaction` | distribution semantics | totals from sum trees; kernel over clamped children |
| `wrap_lines`, `wrap_balance`, `lanes` | non-monoid chains | recompute from the first change with early cutoff |
| `grid_template`, `grid_sparse`, `grid_search` | residue productions | tracks as a Fenwick array; spans stay in the residue |
| Placement (`placement_modes`, stack placement) | offsets as prefix queries | stored only for overlays |
| ui `Graph::layout_rules`, `context_at` | inherited attributes `ctx`, `A` | top-down per dirty region, memoized per frame (P1) |
| ui `Style`, `Styles::intern` | `σ`, hash-consed, rule-path memo | P2 |
| ui per-element theme effects | token reader sets | P3 |
| ui `Segment` (absolute) | `seg` (local) plus property trees | P5 part two |
| `compositor`, places, layers | property trees and their layers | places become path products |
| `damage_change` (P5 part one) | the "moved" row of §9.4 | kept |
| `rx/regions.rs` (LIS moves, per-row state) | the producer of structural deltas | unchanged in role |
| `craft_reactive` `fold`, `changed_since` | group aggregates, Z-set streams | unchanged in role |

## 18. Migration

These are the phases the framework suggests, in dependency order. Each phase is complete on its own and measured with `ui/tests/perf_probe.rs` and `ui/tracker/tests/perf_open.rs`. None regresses the standard workloads (`ui/PERFORMANCE.md`).

| Phase | Content | Prerequisite | Answers |
| --- | --- | --- | --- |
| F0 | Accept this design; decide D1–D4 (§19) | | |
| F1 | Layout units for additive quantities and positions, behind the `to_lu` boundary; conformance and golden comparisons | F0 | §7; the precondition for F2 |
| F2 | The sum tree as a verified generic structure (monoid trait, invariant, fold equivalence) | F1 | §5.3, §15.2 |
| F3 | Sequence and overlay summaries on sum trees for containers above K; aggregate readers per dimension | F2 | P4's O(n) parent fold; O(log n) value edits |
| F4 | Order-maintenance labels for ranks; structural edits as label insertions plus sum tree edits in ordered regions | F3 | P4; replaces the interim splice |
| F5 | Offsets as prefix queries; local segments; scene composition from property trees | F3 | P5 part two; seek-based culling and hit testing |
| F6 | Residue islands: Pearce–Kelly scoped to irregular productions inside ordered regions | F4 | grids no longer make whole frames scheduled |
| F7 | Style stratum: `ctx` as an attribute, hash-consed `σ`, rule-path memo, token reader sets | (independent) | P1, P2, P3 |
| F8 | Demand: stale-not-recomputed paint off-screen; derived relayout boundaries | F5 | long lists; idle frames |
| F9 | Cycles: named cuts documented per cycle; fixpoint components (scrollbars) | F6 | §13 |
| F10 | Container queries by containment stratification | F7, F9 | §13.3 |

The interim P4 splice in the working tree, which is unverified, is either finished as a stopgap for ordered frames or dropped in favour of F4. Since F4 replaces it, the recommendation is to keep it only if lists need relief before F4.

### 18.1 Progress

**F0, decisions (2026-12-02).**
- **D1:** layout units of 1/64 px. Per-node lengths are `i32`; sums and positions are `i64`, so a 10⁷-row list stays exact.
- **D2:** the `f32` kernels stay for local values (text measure, ratios, rotations, distribution internals). Lengths are quantized where they enter a sum that a sum tree regroups. The first such sum is the stack main-axis extent of stacks without fractional children; fractional stacks keep the sequential recipe (`fit_stack_recipe` iterates an estimate).
- **D3:** K = 32 and B = 16, to be confirmed by measurement in F3.
- **D4:** whole-frame classification stays until F6.
- **Row order (F4):** order-maintenance labels turn out not to be needed for correctness. An ordered frame's ranks come from certified visits and levels (`ordered_plan`), not from row positions, so spliced rows can sit at the end of the row table. The labels move to F6, where residue islands need a tree order.

**F4, structural edits in ordered frames (2026-12-02): done.**
- **Code:** `src/layout_tree/batch/splice.rs`. Inserts anywhere, removals of any subtree, and moves of a pending insert are recorded while the frame is clean, and applied at the next solve:
  - removed rows become holes;
  - inserted subtrees take new rows, certified with their parent;
  - the parent's links and child summary are read again from the live tree;
  - the new rows, the parents and the parents' fraction children (which read the gap count from the record, not a slot) are marked for the sweep;
  - more holes than live rows rebuild and compact.
- **Results:**
  - The engine probe (`tests/structural_cost.rs`) went from 20,012 computed slots per insert or remove in a 10,000-row column to 4–12.
  - Appending one row to a 10,000-row UI list went from 96M to 23.8M instructions. 11.3M of what remains is the engine's O(n) parent fold, which is F1–F3.
- **Checks:**
  - all smoke suites pass;
  - `ordered_sequences_match_full` with 3,000 sequences (36,000 frames, 30,889 ordered incremental edits) has 0 bad sequences;
  - `mixed_sequences_match_full` with 4,000 sequences passes;
  - two `batch_layout` tests now accept an ordered splice where they required a rebuild.

**The attribute grammar (2026-12-02): §3–§4 and §15.1 as proofs.**
- **The general theorems** (`src/attribute_grammar.rs`, `Grammar`). They hold for any grammar instantiated on a document, given that it is `ranked` (every read goes to a lower rank) and `local` (each equation depends only on what it reads):
  - **Existence:** `iteration_is_attribution`.
  - **Uniqueness:** `attributions_agree`.
  - **Order independence:** `any_order_attributes`. Any order that respects the reads computes the attribution, so the static visit sequence and the scheduler agree.
  - **Change propagation:** `changes_propagate`. A changed instance was edited or reads a changed one, which is the completeness of a sweep with early cutoff.
  - **Fold splitting:** `fold_splits`, for monoid aggregates: any bracketing of a fold has the same value, the basis of the sum trees.
- **Locality** (`proofs/grammar_locality.rs`, `inputs_are_local`). Every input of every slot in `sizing_requests::inputs` is on the slot's own node, its parent, one of its children, or is the slot its chain follows. It covers Finals, shares, flows and every declaration form, for every document whose child lists and parent links agree and whose stack parents are parents.
- **Aggregate labels** (`arrangement::Aggregate`, `content_aggregate`). The label of each container's child hyperedge is `Sum` (stack axis), `Max` (across a stack, or a free container), `Lines` (wrap) or `Tracks` (grid). Proved against the kernels (`sizing_finish::intrinsic`):
  - `stack_prefix_is_sum_fold`: without fractions, a stack's content size is the left fold by `F::sum` of its in-flow children's extents.
  - `largest_prefix_is_max_fold`: the largest-extent scan is the fold by `F::maximum`.
  - `aggregates_label_the_kernels`: each label matches the kernel that sizes the slot.
  These folds run in child order over `f32`, so they are labelled but not yet regroupable: that takes the exact units of F1.
- **Not ordered per production:** see §4.4. `tests/grammar.rs` has the two contexts and the cycle they make together.
- **A bug found on the way.** Turning ordered frames off after an ordered solve kept the old ordered plan through the rebuild; a rebuild now clears it.
- **Verus:** `proofs/view.rs` passes with 2,286 verified and 0 errors in both configurations, up from 2,263.

**F1, exact layout units (2026-12-02): done for stack sums.**
- **Conversion.** `FrameFloat::to_units` and `from_units` (spec `units` and `of_units`, with the `units_bounded` axiom) convert to 1/64 px, rounded half to even and saturating at ±2⁶². The rounding is two IEEE additions, tested against `rint` (`prepare_frame::unit_tests`).
- **The stack recipe.**
  - Its fixed extent is an integer sum of each child's units: `stack_row_progress`, `stack_prefix`, the new verified loop `scan_stack`, and `fit_stack`.
  - Its overflow bound comes from the `ChildCount` axiom (fewer than 2³² children).
  - `stack_prefix_is_sum_fold` is now a fold in the integer monoid `sum_fold` (`units_add_is_monoid`), so any grouping of it is the same value.
- **The `StackFit` fast path** sums in units too.
- **Effects.**
  - Every ratcheted Chrome conformance fixture still passes (2,953).
  - The golden corpus was re-recorded; its header says why.
  - Eight frozen component sizes moved by less than 1/64 px.
  - Three engine assertions now state exact-unit sums.
  - `solve::tests::main_axis_pixel_fit…` now expects 7.25 (exact) where the float sum lost a 1 and gave 6.25.

**F2, sum trees (2026-12-02): done.** `src/sum_tree.rs` is an arena B+ tree over a `Summary` monoid.
- Insert, remove and update by id, `prefix`, `seek` and `index_of` each cost O(log n); the root total is O(1).
- It is tested against a vector model with a non-commutative summary (8 seeds × 4,000 edits) and for logarithmic height at 100,000 items.
- Its correctness argument is `attribute_grammar::fold_splits`.

**F3, summed stacks (2026-12-02): done for a stack's main-axis content size.**
- **Where trees live.** In ordered frames, a content-sized stack with at least 32 placed children keeps a sum tree of its children's contributions per axis (`layout_tree/batch/stack_sums.rs`).
- **How a contribution is computed.** By the kernel's own per-child step (`intrinsic::child_units`, via `solve::stack_child_units`).
- **How the kernel uses it.** The verified `fit_stack` reads the total through `IntrinsicRows::stack_units`. The host is trusted to keep the scan's value, and debug builds check every use against a scan.
- **How trees are kept current:**
  - a child's entry follows each of its slots the sweep computes;
  - splices insert and remove entries;
  - an edit drops the trees of the edited node and its parent;
  - visibility changes, invalidation and rebuilds drop them all;
  - order does not matter, since units commute.
- **Checks.** `tests/stack_sums.rs` (6 seeds × 150 edits on a 200-row column with a nested 40-row stack) passes in debug, where the scan check is active, and in release.
- **Splice certification no longer re-reads the parent's children.** When the new subtree's root ranks below every parent slot that may read it, the parent's certification is kept (`Ordered::child_ranks_below_parent`). This is sound by locality.
- **Results:**
  - Appending a row to a 10,000-row list went from 23.8M to 18.4M instructions.
  - Mounting 10,000 rows is 3.4% lower and 2,000 buttons 3.0% lower, after a fix to `set_style` (below).
- **What remains linear** is placement of the parent's children (positions as prefix sums: F5) and the UI's per-update list work.

**F9, cycles (2026-12-02): the semantics named and pinned** (`tests/cycles.rs`).
- **A fixpoint.** Fractions of a content-sized stack are iterated to a fixpoint (`fit_stack_recipe`): the stack is `fixed / (1 − Σ fractions)`, with no warning, and it stays an ordered frame.
- **A cut.** A ratio on both axes, and every other genuine cycle, is cut where a read finds its slot still open. The reader sees the slot's provisional value (zero, or infinity for a maximum: `cycle_cut.rs`, verified), and the cycle is reported (`AspectRatioOnBothAxes`, `Cycle`).
- **Not a cycle.** A Fill in a parent that fits its content does not contribute to that content (`Form::contributes_to_intrinsic`): the parent collapses, with `FitContentCollapsed`.
- **The two other semantics of §13.2:**
  - Craft has no scrollbars that take layout space, so the least-fixpoint semantics has no other client yet.
  - The CSS-defined cut for a percentage of an indefinite size is the general cut above with a provisional value of zero.

**F10, cross-stratum reads (2026-12-02): delayed reads, with a bug fixed.**
- **How they work.** Container conditions read their container's layout from the last pass. A changed condition restyles and lays out again in the next pass of the same settle. Each layout output is written once a frame, so a container query that feeds back into its container takes one step a frame and never spins.
- **The bug.** A condition held back as written-this-frame let the condition epoch advance, so the next frame thought nothing was stale and the condition stuck. It now keeps the old epoch (`rx/root.rs`, `conditions_wait`).
- **Test:** `tests/conditions.rs` `a_container_query_that_feeds_back_takes_one_step_a_frame`, which fails without the fix.
- **Not done:** stratification by size containment (§13.3), which would settle such a query within one pass. Craft has no size containment to declare yet.

**F7, style stratum (2026-12-02): partly done.**
- **`ctx` as an attribute.** `Graph::layout_rules` resolves each node from its parent's cached record in O(1): `rules_cache`, with the Offering lookup as the recurrence `find`. Entries of a subtree are dropped when a rule input in it changes. Debug builds check every lookup against the full walk.
- **Paint context.** `context_at` is memoized per frame per ancestor (`context_memo`, `ContextMemo`), with debug builds checking it against `context_at`.
- **Hash-consing.** `Styles` interns by a fingerprint into a table of weak references, so a style is compared only with live styles that share its fingerprint; the default style is shared; `set_style` returns on pointer equality.
- **Token readers.** A static style that reads theme tokens registers with the graph (`Graph::read_tokens`), which re-resolves it when the window theme changes (`restyle_themed`, from the pipeline's reactive phase). It no longer gets a reactive effect of its own.
- **Results:**
  - Opening the issue list went from 196.6M to 164.0M instructions (−17%).
  - Opening the board went from 228.3M to 193.3M.
  - Moving a card went from 54.2M to 49.9M.
- **A fix found while measuring.** An equal style held from before, in another allocation, counted as a change once comparison was by pointer. `set_style` now also compares values, which restored hover frames and lowered mounts by about 3%.
- **The hot/rare split of `Style` was built and measured, then reverted (2026-12-02).**
  - The build moved 21 rarely set fields (about 520 of 984 bytes: grid tracks, gap rules, transform, sticky, insets, shadows, outline, layout transforms) into a shared `Rc<RareStyle>`, with one default every plain element shares.
  - Every suite passed, but paint reads those fields for every element:
    - full repaint of 10,000 rows rose 3.2% and mounting them 0.9%;
    - a card move rose 4% (52.1M against 49.9M);
    - opening the issue list barely moved (163.4M against 164.0M).
  - The extra pointer chase cost more than the smaller copies saved. Hash-consing already shares equal styles, so the split is not worth keeping. Revisit only with a paint path that reads a pre-resolved paint record.
- **Still to do:** keep tokens unresolved for paint-only fields.

**F6, first step (2026-12-02): grids by column count in ordered frames.**
- **What changed:** a frame holding grids by column count now certifies as ordered, instead of falling back to the scheduler.
  - The cells of their items are assigned before each pass, in either evaluator (`assign_count_grids`, shared with the scheduler).
  - Each pass also clears the lane memos.
  - Such a frame rebuilds on a visibility toggle (`covers_visibility` is false), since which items show changes where the others are placed.
- **Still scheduled:** grids by column width, wrapping sequences, and anything certification refuses. These are whole frames still, not residue islands.
  - Admitting width grids was tried: certification refuses them by itself. A width grid's column count reads its own width (`MainAxisCellSize::Width`), which the static plan does not order.
  - They need a change to the verified `ordered_plan`. `tests/ordered_grids.rs` pins that they are still scheduled.
  - Precisely: a width grid's content size reads lines (`arrangement::layout_reads_of`), as a wrapping sequence's does, so `shape_of` refuses it (`intrinsic_uses_flow`).
  - The plan has no slot for flow (`ordered_plan::slot_at` stops at the share slot), and by §4.4 it should not get one. Wrapping sequences and width grids are irregular productions: their lines depend on sizes that depend on lines. They belong in residue islands, not in the static plan.
  - The next F6 step is residue islands: the scheduler run over one such subtree, with its boundary attributes ranked inside the ordered frame's sequence. Today the whole frame goes to the scheduler.
  - The design question to settle first: how an island's boundary slots enter the static ranks, so that the region reads the island's outputs after the island has read its inputs.
- **Tests:**
  - `tests/ordered_grids.rs`: the frame is ordered, and under random edits of items, columns and visibility its layout equals the scheduler's.
  - The golden corpus, the engine suite, both fuzzers and the ui and tracker suites pass.
  - `proofs/view.rs`: 2,301 verified.

**Offsets as prefix sums, first step (2026-12-02).** F5 §6.1 and §12.3, for feedback rows 33–35 and 77.
- **Order.** Summed stacks now keep their children in order.
  - A splice inserts a new child after its previous sibling (`StackSums::insert_after`).
  - A reorder drops the parent's trees.
  - Debug builds check each tree's order against the child links.
- **Contributions.** Each child's contribution is a `StackContribution`: out of flow, units, or a fraction. Hidden and out-of-flow children add no gap.
- **Query.** `LayoutTree::stack_child_at(stack, offset)` finds the child an offset along a long, content-sized stack falls in, by a seek in its sum tree (O(log n)).
- **Tests:** `tests/stack_sums.rs::seeks_in_a_long_column_find_each_row`. Under random inserts, moves, removals, resizes and visibility toggles, every row is found from an offset inside it.
- **Not done:**
  - positions themselves still come from the placement pass, not from prefixes;
  - stacks with fractional children, and short stacks, keep no sums;
  - the UI's `virtual_list_by` does not use the query yet;
  - property trees.

**Relayout boundaries, the theory (2026-12-02): proved; not yet used by the engine.** Serves F8 (§12.2) and F10 (§13.3).
- **`attribute_grammar::closed_regions_keep_edits`.** When every edited instance lies in a region that no instance outside reads into (`closed`), every value outside the region is unchanged. A relayout boundary is such a region.
- **`grammar_locality::reads_into_subtrees`.** In the layout grammar, a slot outside `b`'s subtree that reads a slot inside it reads one of `b`'s own slots, and is either `b`'s parent's or a sibling's that chains to `b`.
  - So a subtree is closed as soon as its root's parent and its chaining siblings don't read its root's slots, which can be checked locally.
  - The premise `chains_siblings` states what `Topology::chain` documents.
- **Verified:** `proofs/view.rs`, 2,301 items with 0 errors, in both configurations.
- **The executable test:** `LayoutTree::relayout_boundary` (`src/layout_tree/batch/boundary.rs`).
  - A node is a boundary when no slot of its parent and no slot of a sibling reads any of its slots. The reads are listed by the scheduler's own request rules (`sizing_requests::request_inputs`).
  - Under a parent that arranges its children (anything but `Free`), its own size must also read nothing in its subtree, because placement is outside the sizing grammar.
  - The test may miss a boundary, never invent one.
- **Tests:** `tests/boundaries.rs`. On random trees, an edit inside a boundary that leaves it a boundary moves nothing outside it. The random test found the two conditions above; the run found no counterexample in 400 trees.
- **Not done:**
  - **Proved (2026-12-02):** `grammar_locality::boundary_test_closes`. For a node with a parent, the test's condition (`boundary_test`) implies that no slot outside the node's subtree reads into it, so its subtree is `closed`. The engine enumerates exactly that condition through the verified `sizing_requests::request_inputs`. The extra condition under arranging parents (placement) is outside the sizing grammar and is checked by the random test;
  - laying out a boundary's subtree alone (F8 layout demand);
  - the stratified container-query pass (F10).

**Style module (2026-12-02): inherited style attributes, verified.** Part of F7, §8.2.
- **The model:** an inherited attribute gives each element a value by one equation over what its parent passes down and its own inputs. Code and proofs: `ui/src/style/attribute.rs`, mounted in `ui/proofs/repaint.rs`.
  - `resolve` climbs to the nearest cached element and folds the equation back down, caching each value. It returns the defined value and keeps the cache `sound`: every cached value is the element's value, and an element is cached only with its parent.
  - `edited` follows an edit of one element's inputs. Values outside that element's subtree cannot change (`outside`). If the element's own value is unchanged, no value changes (`cutoff`) and the cache stays. Otherwise its subtree's entries are dropped.
  - `edited` reports whether values may have changed, and a `false` answer is proved to mean none did.
- **Instances** (`ui/src/graph.rs`):
  - `Rules`, the layout rules. `resolve_rules` is now its equation: the record carries the edit an element passes to its children (`RulesNode::for_children`), so a child reads only its parent's record, never its parent's style.
  - `TextStyle`, the inherited text style. It replaces a walk to the root on every read.
- **What replaced what:** the hand-written rules cache and `forget_rules` are gone. `set_style` calls `edited` and re-lowers or re-shapes a subtree only when values may have changed. Removal drops the subtree's entries.
- **Trusted boundary:** the glue's `parent_of`, `step_of`, `same` (`PartialEq`) and `forget_below`. Debug builds check every read against the old walks (`layout_rules_walk`, `resolved_text_walk`).
- **Tests:** `graph::tests::text_style_edits_reach_the_subtree_or_cut_off`, plus every ui suite in debug builds, where every read is checked against the walks.
- **Not done:** the paint context (`frame::Inherited`) stays a per-frame memo, since it mixes in compositor state (effect roots) and places. Tokens are still resolved in the style record rather than at use (§8.3).

**F5, local segments (2026-12-02): built; offsets as prefix sums and property trees not yet.**
- **What it does:** a segment's paint operations and glyphs are built with the element at its sub-pixel remainder: its device position minus the whole device pixel at or below it, where a position within 1/1024 pixel of a whole one counts as whole.
  - That whole pixel is the segment's `origin`. Its rectangles (bounds, footprints, opaque interiors, flat regions, drawn) are kept in content space, moved by `origin` through an integer add.
  - Code: `Segment::origin`, `Segment::local`, `Segment::translate` and `Segment::landing`, `localized`, `is_local`, `device_bounds` and `Graph::moved_segment` in `ui/src/graph/frame.rs`.
- **Reuse on a move:** a frame flag `dirty::MOVED` (`ui/src/invalidation.rs`) is set only by `take_moved`, and any other queuing clears it.
  - An element whose only change is a move, visited at its own entry rather than in a parent's subtree pass, keeps its segment if its key is unchanged. The key is its remainders, size and scale.
  - The kept segment is translated, and only its clip is rebuilt from the new bounds. This is the value `compute_segment` builds, and the frame checker compares the two on every checked frame.
- **Excluded:** elements that are turned, or that have gap rules (which read their children's places), stay absolute, with origin 0.
- **Emission:** operations are emitted translated by `origin / scale`, under the place's `Shift`, as `Scene::resolved` folds a shift.
  - A `Shift` per segment was tried first. It is exact, but it made tab frames 12% larger on the wire.
  - The checker models the same fold, so incremental and full frames stay bit-identical.
- **Consistency:** pixel bounds used by hit testing and by the checker (`device_bounds`) follow the segment's rounding. A waiting segment (F8) keeps its rounded-out bounds grown by one pixel.
- **Tests:** `ui/tests/repaint.rs::rows_moved_by_whole_pixels_keep_their_segments` at scales 1 and 2: rows moved by whole pixels are reused, and a resized row rebuilds. All ui, tracker and GPU suites pass, as does the wasm build.
- **Measured:** within about 1% on the standard workloads. A tracker card move costs 52.3M against 51.8M with F8 alone, from the extra rounding in hit testing.
- **Not done:**
  - Offsets as sum-tree prefix queries (§6.1): positions still come from the engine's placement pass.
  - Property trees (§9.2).

**F8, demand (2026-12-02): paint by demand done; derived boundaries not yet.**
- **What it does:** an element's segment is not built while its bounds, grown by 64 device pixels for glyph overhang, lie outside the *demand rectangle*: the canvas grown by its own size on every side.
  - The element keeps its bounds, so extents still cover it; it is marked `stale` and listed.
  - Only elements on the canvas layer qualify: no scroll or effect layer, no rotation, and nothing drawn past the bounds (shadow, outline, transform, sticky offset).
  - Code: `Graph::cull_distance`, `wake_stale` and `paint_frame` in `ui/src/graph/frame.rs`; `Node::stale` and the fields beside `rules_cache` in `ui/src/graph.rs`.
- **Waking:** each listed element keeps how far outside the demand it was and the *scroll travel* at the time.
  - Travel is the device pixels scrolled by any container in all; a viewport change counts as unbounded.
  - An element cannot have come near before travel grows by its distance, so a frame checks only those that may have. Checking 10,000 waiting rows every frame cost more than the culling saved.
  - A layout that moves an element recomputes it, which tests it again.
- **The frame checker** skips waiting segments (they lie outside every damage rectangle) and checks each one when it is built.
- **Test:** `ui/tests/repaint.rs::far_rows_paint_when_they_come_near` scrolls a 300-row list down in steps and back, at three pixel scales, against a full repaint every frame. With waking disabled it fails, so it does exercise culling.
- **Measured** (callgrind, instructions, against the build before F8):

  | Workload | Before | After | Change |
  |---|---|---|---|
  | 10,000-row list, full repaint per frame | 247.4M | 101.5M | −59% |
  | Mounting that list | 2925.7M | 2644.8M | −9.6% |
  | Tracker, open issues | 164.0M | 150.9M | −8% |
  | Tracker, open board | 193.3M | 184.9M | −4% |
  | Tracker, move a card | 49.9M | 51.8M | +3.8% |
  | Click, hover, tab | | | within 1.3% |

  The card move pays for the per-element test and a one-time recheck after the board's first scroll restores.
- **Engine fix found on the way:** the full walk (`evaluate_ordered_all`) kept stack sums up to date for every slot, about 45 instructions per slot. A card move runs that walk over about 15,000 slots, so the walk now keeps no sums; the next sweep builds them for the stacks it recomputes.
- **Not done:**
  - Layout demand: an off-screen row's internal layout is still computed.
  - Derived relayout boundaries (§12.2).
  - Engine-provided virtual lists (§12.3).

## 19. Decisions to make

- **D1. Layout unit size and width.**
  - The options are 1/64 px in `i32` (Blink's choice), or `i64` for positions with `i32` per-node lengths.
  - What decides it: the longest virtual list craft must support (rows × row height), and wasm cost.
- **D2. Where `f32` kernels end.**
  - Which kernels stay in `FrameFloat` (text measure, ratios, rotations, distribution internals), and where their outputs are quantized.
  - The more is quantized, the more is exactly associative; the less, the fewer proofs change.
- **D3. The threshold K and fanout B for sum trees.** Measure: fold cost against tree overhead on wasm32 and x86.
- **D4. Regions per subtree, or per frame first.**
  - Per subtree (§4.4) is the target.
  - Keeping whole-frame classification until F6 makes F3–F5 simpler.
- **Research items:**
  - whether CSS flex resolution's fixed point equals the water-filling root (§5.7);
  - a monoid for wrap greedy line breaking under bounded line state;
  - parallel traversals (Meyerovich) once wasm threads are a target;
  - provenance queries for a "why this size" developer tool (Green et al.).

## 20. Rejected alternatives

- **A linear constraint solver as the core (Cassowary, CCSS).**
  - It is fully general, but every edit is a simplex pivot sequence over a global tableau.
  - Locality and the O(|AFFECTED|) bound are lost, and verifying it to craft's standard is far harder.
  - It is kept as a reference semantics (§15.4).
- **Generic self-adjusting computation for everything (dynamic dependence graphs per instance).**
  - It costs memory per instance and constant factors per read, which the per-element budget cannot pay.
  - Acar's own experimental study warns that gains are often absent.
  - It is kept only where the grammar is irregular (the residue).
- **A Datalog engine for style.** The model *is* Datalog-shaped, but craft has no selectors. The cascade is a per-element monoid fold, and a general engine would add interpretation cost to a problem the grammar solves directly.
- **Floats with error bounds instead of fixed point.** Bounding the drift does not give bitwise consistency. The frame checker, the fuzzers and the proofs all rely on equality.
- **Link-cut trees for absolute positions.** Correct and O(log n), but per-frame path memos are simpler and sufficient for UI trees of bounded depth. They are the documented escape hatch (§6.3).
- **Keeping absolute segments and translating them on moves.** Shown inexact in P5: float re-association changes the last bit.

## 21. Bibliography

Attribute grammars:

1. D. E. Knuth. Semantics of context-free languages. *Mathematical Systems Theory* 2(2):127–145, 1968. doi:10.1007/BF01692511.
2. U. Kastens. Ordered attributed grammars. *Acta Informatica* 13:229–256, 1980. doi:10.1007/BF00288644.
3. A. Demers, T. Reps, T. Teitelbaum. Incremental evaluation for attribute grammars with application to syntax-directed editors. *POPL* 1981.
4. T. Reps, T. Teitelbaum, A. Demers. Incremental context-dependent analysis for language-based editors. *ACM TOPLAS* 5(3):449–477, 1983.
5. T. Reps. Incremental evaluation for attribute grammars with unrestricted movement between tree modifications. *Acta Informatica*, 1988.
6. R. Hoover, T. Teitelbaum. Efficient incremental evaluation of aggregate values in attribute grammars. *SIGPLAN Symposium on Compiler Construction*, 39–50, 1986. doi:10.1145/12276.13315.
7. R. Hoover. Incremental graph evaluation. PhD thesis, Cornell University, TR 87-836, 1987.
8. H. Vogt, S. D. Swierstra, M. F. Kuiper. Higher order attribute grammars. *PLDI* 1989, 131–145. doi:10.1145/73141.74830.
9. H. Vogt, M. F. Kuiper, S. D. Swierstra. On the efficient incremental evaluation of higher order attribute grammars. Utrecht University report, 1990.
10. J. Bransen, A. Dijkstra, S. D. Swierstra. Incremental evaluation of higher order attributes.
11. R. Farrow. Automatic generation of fixed-point-finding evaluators for circular, but well-defined, attribute grammars. *SIGPLAN Symposium on Compiler Construction*, 1986.
12. J. T. Boyland. Remote attribute grammars. *Journal of the ACM* 52(4), 2005. doi:10.1145/1082036.1082042.
13. E. Magnusson, G. Hedin. Circular reference attributed grammars: their evaluation and applications. *LDTA* 2003 (ENTCS 82); *Science of Computer Programming* 68(1):21–37, 2007.
14. E. Magnusson, T. Ekman, G. Hedin. Extending attribute grammars with collection attributes: evaluation and applications. *SCAM* 2007.
15. E. Söderberg, G. Hedin. Incremental evaluation of reference attribute grammars using dynamic dependency tracking. Lund University, LU-CS-TR:2012-249, 2012.

Layout:

- K0a. kekelp. The first Keru layout post, on the experimental algorithm and the cases tree traversals get wrong. https://kekelp.github.io/keru/blog/layout/
- K0b. kekelp. The second Keru layout post (graph solved by depth-first search, cycle detection, level-bucket incremental relayout), 2026-11-03. https://kekelp.github.io/keru/blog/layout2/
- K0c. `keru_layout`, the layout crate of the Keru GUI library, of which craft_layout is a fork. https://github.com/kekelp/keru_layout
- K0d. Are we layout yet? (layout engine benchmarks, forked from marc2332's suite). https://kekelp.github.io/arewelayoutyet/

16. L. A. Meyerovich, R. Bodík. Fast and parallel webpage layout. *WWW* 2010.
17. L. A. Meyerovich. Parallel layout engines: synthesis and optimization of tree traversals. PhD thesis, UC Berkeley, EECS-2013-242, 2013.
18. M. Kirisame, T. Wang, P. Panchekha. Spineless traversal for layout invalidation. arXiv:2411.10659, 2024.
19. P. Panchekha, E. Torlak. Automated reasoning for web page layout. *OOPSLA* 2016, 181–194. doi:10.1145/2983990.2984010.
20. P. Panchekha et al. Modular verification of web page layout. *OOPSLA* 2019.
21. P. Panchekha. Automated reasoning for web page layout. PhD thesis, University of Washington, 2019.
22. G. J. Badros, A. Borning, K. Marriott, P. Stuckey. Constraint cascading style sheets for the web. *UIST* 1999, 73–82.
23. G. J. Badros, A. Borning, P. J. Stuckey. The Cassowary linear arithmetic constraint solving algorithm. *ACM TOCHI* 8(4):267–306, 2001. doi:10.1145/504704.504705.
24. I. Kilpatrick. RenderingNG deep-dive: LayoutNG. developer.chrome.com.
25. Flutter. Understanding constraints; Inside Flutter. docs.flutter.dev.
26. Android. Intrinsic measurements in Compose layouts; Jetpack Compose phases. developer.android.com.
27. Apple. Compose custom layouts with SwiftUI (the `Layout` protocol). WWDC 2022.
28. D. E. Knuth, M. F. Plass. Breaking paragraphs into lines. *Software: Practice and Experience* 11:1119–1184, 1981. doi:10.1002/spe.4380111102.

Incremental computation:

29. U. A. Acar, G. E. Blelloch, R. Harper. Adaptive functional programming. *POPL* 2002; *ACM TOPLAS* 2006.
30. U. A. Acar. Self-adjusting computation. PhD thesis, Carnegie Mellon University, CMU-CS-05-129, 2005.
31. M. A. Hammer, K. Y. Phang, M. Hicks, J. S. Foster. Adapton: composable, demand-driven incremental computation. *PLDI* 2014, 156–166. doi:10.1145/2594291.2594324.
32. Salsa: incremental recomputation in Rust; "Durable incrementality" (rust-analyzer blog, 2023); "How Salsa works" (rustc dev guide).
33. A. Mokhov, N. Mitchell, S. Peyton Jones. Build systems à la carte. *ICFP* 2018; theory and practice, *JFP* 2020.
34. M. Budiu, F. McSherry, L. Ryzhyk, V. Tannen. DBSP: automatic incremental view maintenance for rich query languages. *PVLDB* 16(7):1601–1614, 2023. doi:10.14778/3587136.3587137.
35. F. McSherry, D. G. Murray, R. Isaacs, M. Isard. Differential dataflow. *CIDR* 2013.
36. A. Gupta, I. S. Mumick, V. S. Subrahmanian. Maintaining views incrementally. *SIGMOD* 1993, 157–166.
37. T. J. Green, G. Karvounarakis, V. Tannen. Provenance semirings. *PODS* 2007, 31–40. doi:10.1145/1265530.1265535.

Graph algorithms and data structures:

38. D. J. Pearce, P. H. J. Kelly. A dynamic topological sort algorithm for directed acyclic graphs. *ACM JEA* 11, article 1.7, 2006/2007.
39. B. Haeupler, T. Kavitha, R. Mathew, S. Sen, R. E. Tarjan. Incremental cycle detection, topological ordering, and strong component maintenance. *ACM TALG* 8, 2012. arXiv:1105.2397.
40. M. A. Bender, J. T. Fineman, S. Gilbert, R. E. Tarjan. A new approach to incremental cycle detection and related problems. *ACM TALG* 12(2), 2015. arXiv:1112.0784.
41. P. Dietz, D. Sleator. Two algorithms for maintaining order in a list. *STOC* 1987, 365–372.
42. M. A. Bender, R. Cole, E. D. Demaine, M. Farach-Colton, J. Zito. Two simplified algorithms for maintaining order in a list. *ESA* 2002, LNCS 2461, 152–164.
43. D. D. Sleator, R. E. Tarjan. A data structure for dynamic trees. *JCSS* 26(3):362–391, 1983.
44. S. Alstrup, J. Holm, K. de Lichtenberg, M. Thorup. Maintaining information in fully dynamic trees with top trees. *ACM TALG* 1(2):243–264, 2005. arXiv:cs/0310065.
45. R. Hinze, R. Paterson. Finger trees: a simple general-purpose data structure. *JFP* 16(2):197–217, 2006. doi:10.1017/S0956796805005769.
46. Zed Industries. Zed decoded: rope and SumTree (zed.dev blog, 2024); the `sum_tree` crate.
47. K. Tangwongsan, M. Hirzel, S. Schneider. Optimal and general out-of-order sliding-window aggregation. *PVLDB* 12(10), 2019. arXiv:1810.11308.
48. P. M. Fenwick. A new data structure for cumulative frequency tables. *Software: Practice and Experience* 24(3):327–336, 1994.

Style:

49. G. Gottlob, C. Koch. Monadic datalog and the expressive power of languages for web information extraction. *Journal of the ACM* 51(1), 2004.
50. F. Neven, T. Schwentick. Query automata over finite trees. *Theoretical Computer Science* 275, 2002.
51. M. Hague, A. W. Lin, C.-D. Hong. CSS minification via constraint solving. *ACM TOPLAS* 41(2), 2019. arXiv:1812.02989.
52. Mozilla. Inside a super fast CSS engine: Quantum CSS (aka Stylo), hacks.mozilla.org, 2017; P. Panchekha, "How Stylo matches CSS selectors"; `stylo` crate documentation (`bloom.rs`, `stylist.rs`).
53. J.-C. Filliâtre, S. Conchon. Type-safe modular hash-consing. *ACM SIGPLAN Workshop on ML* 2006, 12–19.

Fixpoints:

54. A. Tarski. A lattice-theoretical fixpoint theorem and its applications. *Pacific Journal of Mathematics* 5(2), 1955.
55. P. Cousot, R. Cousot. Abstract interpretation: a unified lattice model for static analysis of programs by construction or approximation of fixpoints. *POPL* 1977.
56. A. Møller, M. I. Schwartzbach. *Static Program Analysis* (monotone frameworks, widening). Aarhus University.

Paint and compositing:

57. Chromium. How cc works (`docs/how_cc_works.md`); Key data structures in RenderingNG (developer.chrome.com); `cc/trees/property_tree.cc`.
58. Chromium. `LayoutUnit` (`third_party/blink/renderer/platform/geometry/layout_unit.h`); Gecko app units (`nsCoord`, 60 per CSS pixel).
