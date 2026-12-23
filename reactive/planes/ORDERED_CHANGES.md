# Ordered changes in Craft Planes

Craft keeps the demand-driven graph for deciding which results to compute.
Ordered aggregates now repair shared paths once per read. Virtual lists use
the same principle for batches of measured heights. The graph still owns
notification, equality cutoff and effect delivery.

```rust
let rows = cx.keyed::<u32, i64>();
cx.insert(rows, 1, 10);
cx.insert(rows, 2, 20);
let total = rows.incremental_iter().fold(cx, 0, |a, b| a + b);
assert_eq!(cx[total], 30);
cx.transaction(|cx| {
    cx.update_keys(rows, &[1, 2, 2], |_, value| *value += 1);
    assert_eq!(cx[total], 33);
});
```

## One walk across batch sizes

Let a complete binary segment tree have capacity N, a power of two, and
k distinct edited leaf positions, 1 ≤ k ≤ N. A node stores the left and right summaries combined
in that order. Combining must be associative. Empty subtrees have an identity
or an absent value. For a text editor a useful summary is
`(line breaks, width after the final break)`. Concatenating A then B adds
their break counts. If B contains a break, use its tail width. Otherwise
add both widths. Reversing the operands can change the answer.

1. Write the final leaf values, including absence for removals. Mark each
   parent once in a bit plane and append it to a list on the first mark.
2. Recompute that level from its children. Clear each consumed mark and
   write the next level's distinct parents into the consumed prefix of the
   same list. Stop at the root. A single remaining path needs no deduplication.
3. Return the aggregate through the normal equality cutoff. A read in the
   middle of a transaction must also make the result current.

For a fixed tree, the count of internal nodes visited at depth d from the
root is at most min(2^d, k). Summing over the height gives

```text
affected ancestors ≤ Σ min(2^d, k) = O(k log₂(1 + N/k)).
```

There are fewer than 2k nodes in the top levels combined and at most k
per level in the remaining ⌊log₂(N/k)⌋ levels. A consecutive interval of
k **slots** needs just O(k + log N) work because only the two boundaries
can be partially covered at each level. The union bound holds even for
unordered slots, with no comparison sort. Repeated writes add the cost of
reading the incoming edits. When there are no edits the cached root is O(1).

This is a worst-case bound on **repair**, assuming constant-cost summaries,
preallocated marks and enough reusable queue capacity. It is not a bound
on every UI transaction. The directory of page pointers, bit planes,
subscription lists and work vectors can still reallocate. A variable-size concatenation costs more
than a fixed summary. Fanout, downstream rules, asynchronous work and
materialized output have independent costs. A flat result with n explicit
items can require Ω(n) work even if its root summary is unchanged.

### Include key lookup in the bound

For k sorted existing keys, seek once and advance from the last fence.
When a gap is large, double the search window until it brackets the key,
then binary-search that window. A miss advances the cursor too. This takes
O(1 + log(1 + gap)) comparisons per key. The forward gaps sum to at most
the number of blocks, so concavity of log gives O(k log(1 + N/k)) for
k ≤ N, with fixed-size blocks. Adjacent keys in storage can be streamed.
Shuffled comparison keys lose this guarantee and may require O(k log N).
Both `Cx::touch` and `Cx::update_keys` switch to ordinary lookup for
the rest of the pass after a backward block jump. Dense indices still
use direct lookup. A singleton update goes straight to `get_mut`.

Key rank, immutable collection slot, display position and pixel offset are
different coordinate systems. The experiment inserted keys in increasing
order. A general `Keyed` collection can assign nearby keys distant slots.
A noncommutative fold must retain the order its API promises. For a fold in
display order, store summaries in the display-order index itself.

### What is covered

- [Direct folds](src/chain.rs) and [map folds](src/map_fold.rs) call
  `Agg::flush` before `out`. The default implementation does nothing.
  `fold`, `reduce` and `product` finish the [pending tree](src/batch_tree.rs)
  there. Scalar sums and counts keep their existing constant-time arithmetic.
  A mapped fold has its own queue of affected member slots.
  The optional `Agg::slot_writer` lets a tree overwrite the final contribution
  once. A plain `Same` stage skips cloning the old item. Other stages keep
  `Stage::visits_previous` enabled so callbacks still run on the old item
  before the new one. Removed or filtered slots clear their previous leaf.
  An already absent leaf needs no allocation or repair. Both trait hooks
  have defaults that preserve the behavior of existing implementations.
- [Key lookup](src/sorted.rs) resolves edits without changing index order.
  Repeated edits see previous writes. Absent keys are skipped.
- [Ranked](src/ranked.rs) uses an AVL tree of sorted blocks. Subtree
  counts guide a single descent to a rank. A split or merge repairs the
  search path and rotates locally. [Measured](src/measured.rs) stores
  compressed pieces in an AVL tree with cached counts and height sums.
  [Virtual lists](../../ui/src/rx/virtual_list.rs) update existing
  measurements as a batch before locating new rows.

### Why the aggregate stays current

Initially the root represents all leaves. After writes, the only potentially
stale internal nodes are ancestors of edited slots. The first list is
exactly the set of their immediate parents. At each iteration the children
of every listed node are current. Rejoining each pair in slot order
restores those nodes. Marking the next parents once computes the image of
the current list under integer division by two. The two levels use disjoint
node indices, so clearing consumed marks cannot clear a new mark. At most
one parent is appended per item consumed, so in-place compaction cannot
overwrite an unread item. One remaining path needs no deduplication. At
termination every node is current and all marks are clear.

### Stable growth

Leaf s stays at 2s. An internal node at height k above the first parent
level and position j has midpoint m = (2j+1) × 2^k and address 2m−1. Its
two children are 2^k entries on either side. Parent calculation clears
bit k of m and sets bit k+1. The old root becomes the left child when
capacity doubles. If one write skips multiple levels, the left spine also
needs repair. An untouched page beyond the allocated range reads as absent.
The tree stores nodes on fixed 256-entry pages. A new page is allocated
on the first nonempty write to it. A high ancestor can be far beyond the
last leaf. Empty pages between them have only a vacant directory entry.
The last logical address of each page (255, 511, …) belongs to an
upper tree. Those nodes occupy consecutive slots in a second directory,
with the same page format. At stride 128 a join reads the roots of two
leaf pages. Above that boundary both child addresses and the parent
are divided by 256, and the stride shrinks by the same factor. This
keeps another seven levels of joins within individual pages. A large
dense tree uses roughly one extra page per 256 leaf pages. Small trees
of at most 128 leaves never allocate an upper page.

Previously cached items stay in place. Growth of the pointer directory
and bit plane has amortized cost. A sparse jump can still grow these
metadata arrays in proportion to the high-water mark. A test jumps from
slot zero to slot 1,048,576 and bounds allocated data pages by the number
of nodes on two paths.

### Map subscriptions

The first pull records the membership proxy and every map member.
The proxy pulls a projection's producer and wakes the fold on inserts or
removals, including when a new member has no edge yet. On subsequent
pulls the member IDs are a stable prefix. Only new IDs are appended to the subscription list. A suspended
pull retries by rebuilding its dependencies. Disposing a scope still
removes the normal bidirectional edges.

Both possible changes (check marks) and confirmed ones queue the member
in each fold independently. Each queue keeps a bit per slot and a list
of nonempty 64-slot words. The fold reserves its bits as the subscribed
prefix grows. A notification sets the bit and queues the word only if
it was empty. A mapped member with a sole fold reader can forward the
mark directly, even when the fold itself is already dirty. Multiple
readers continue through the shared work list. Work proceeds in slot order. A pull does not
hold a queue borrow while evaluating a member. It clears consumed bits
afterwards so a member's own change notification coalesces. A new mark in
the same word stays pending. A false positive compares equal and contributes
no delta. For w occupied words the normal ordered case takes O(w + k)
queue work for k marked members. Sorting disordered word indices adds
O(w log w). Member evaluation, graph fanout, aggregate repair and cold
construction have separate costs.

### Verification boundary

Run `VERUS=/path/to/verus-x86-linux sh verus/check.sh` from this crate.
The checks use `--no-cheating`. The supplied logs used Verus
0.2026.12.20.7c69201 and Rust 1.100.1.

- [Incremental equivalence](verus/incremental.rs) proves by induction
  over edit sequences that marking written leaves covers every difference.
  A second induction over height establishes that repairing exactly
  the parent image yields the same result as folding the final leaves
  from scratch. There is no bound on sequence length or tree height in
  the mathematical model. Empty padding preserves the previous fold.
  The overwrite lemma shows that dropping an intermediate clear preserves
  both the final leaves and the dirty set for any preceding batch.
  The reducer must be a pure associative function. Operand order matters.
- [Sparse map sums](verus/map_folds.rs) build the dirty set from valid
  edits with the [production word queue](src/map_fold_pending.rs). The
  batch theorem derives coverage, preserves notifications that arrive
  during a drain, and proves both cached members and an `i64` sum agree
  with fresh evaluation. It bounds contributions to the `i32` range,
  assumes stable resolved values and requires notifications for changed
  subscribers. The dense and sparse reference identities use wider sums.
- [Midpoint addressing](src/fold_address.rs) and [rank descent](src/rank_step.rs)
  include the actual Rust computations in the verification root. Proofs
  cover the bit mapping, same-page bounds for both children at the first
  seven levels, the packed upper-tree child coordinates, rank selection in a flat concatenation, rotation order
  and local AVL height constraints.
- The full Rust graph's notification coverage, memory layout, allocation,
  and recursive mutation code are tested separately. There is no claim
  of whole-program verification. Tests compare cached nodes to the point
  kernel and exercise independent sinks, checking transitive dependencies,
  removal, reinsertion, sparse growth, and changing read sets.

## Maintenance benchmarks

See the current measurements in [the benchmark report](ORDERED_BENCHMARKS.md).
The older results below document the stages of the design.

## Earlier experiment · Shared walks before paged growth

Median microseconds from a transaction through reading its root with
65,536 entries, comparison-based keys and fixed-width text summaries.
The first column uses the previous engine. The second uses the integrated
engine with individual `get_mut` calls. The third uses `update_keys`.

| Edits | Original | Shared walk | Bulk update | Combines before → after |
|---|---:|---:|---:|---:|
| One | 0.136 | 0.104 | 0.113 | 31 → 16 |
| 32 adjacent | 3.67 | 1.41 | 1.41 | 992 → 53 |
| 1,024 adjacent | 114.08 | 40.37 | 38.01 | 31,744 → 1,035 |
| 1,024 evenly spaced | 155.16 | 91.75 | 85.55 | 31,744 → 7,167 |
| Same 1,024 shuffled | 176.00 | 115.34 | 113.36 | 31,744 → 7,167 |
| All in order | 7,418.97 | 2,664.44 | 2,585.72 | 2,031,616 → 65,535 |
| All shuffled | 15,435.60 | 7,900.46 | 8,112.93 | 2,031,616 → 65,535 |

Four runs per variant, alternating order, seven timed batches per run.
Setup and reference checks are outside timing. These are warm CPU
microbenchmarks pinned to one core using Rust 1.100.1. Growth, rendering
and the cost of arbitrary downstream effects are outside the measurement.
Run `cargo run --release --example tree_walk -- keyed`, then use `point`
and `dense` for the two controls. The example checks both the result and
the exact number of distinct affected ancestors.

## Virtual-list measurements

AVL split and join bound structural path length by O(log p) for p pieces.
A run of a million estimated heights can still occupy one node. Removing
pieces also incurs disposal and key-index costs. A singleton height edit
adds its difference along one path. A batch marks its paths up to the
first shared ancestor and recomputes the marked sums in postorder.
New measurements return in the caller's buffer for rank lookup. The
B-tree mapping measured keys to nodes still costs O(log p) per key.
The complete-tree depth count above applies to the slot tree only.

Median microseconds to create and apply a height batch to 65,536 existing
measurements and read the total. This compares the prior treap and point
edits against AVL and batched edits with the same alternating-run protocol.

| Edits | Original | Integrated | Speedup |
|---|---:|---:|---:|
| One | 0.149 | 0.095 | 1.57× |
| 64 adjacent | 8.48 | 1.71 | 4.97× |
| 1,024 adjacent | 146.05 | 25.90 | 5.64× |
| 1,024 evenly spaced | 233.27 | 48.00 | 4.86× |
| All | 10,620.66 | 3,722.24 | 2.85× |

## Earlier experiment · Change the expression before choosing the tree

A tree helps most when the algebra requires one. The weighted sum from
[profile.rs](examples/profile.rs) admits a cheaper representation for
bounded integers. Group g is a stable function of key i.

```text
total = Σᵢ valueᵢ × weight[group(i)]
      = Σg weight[g] × subtotal[g]
subtotal[g] = Σᵢ in g valueᵢ
```

The [runnable comparison](examples/query_plans.rs) uses the current public
API. It stores one previous contribution per bounded key. It uses
`Draft::changed` to update subtotals and multiplies only 100 group totals.
For a weight edit it still visits the groups. Keeping the number of groups
fixed explains the flat timing as row count increases. This optimization
requires distributivity and stable grouping. Arbitrary Rust closures,
floating-point reassociation and observable side effects do not provide
that guarantee.

Median microseconds per transaction plus demanded result for 100,000 rows.

| Plan | One row | One weight | Weight + 32 rows | All rows |
|---|---:|---:|---:|---:|
| Full scan | 893.57 | 884.14 | 842.78 | 2,053.70 |
| Map then fold | 456.82 | 548.81 | 507.77 | 4,177.63 |
| Fused chain | 0.75 | 957.68 | 927.49 | 3,657.49 |
| Per-entry projection then sum | 1.86 | 294.17 | 295.73 | 19,571.61 |
| Subtotals | 1.87 | 0.89 | 3.90 | 5,323.15 |
| Subtotals, rebuild at 1/8 changed | 1.67 | 0.90 | 3.80 | 2,372.80 |

The last row tries the UI tally's threshold. The log still enumerates
changed keys, which explains part of the remaining cost on dense changes.
Six rounds rotate plan order. Each plan also passed 1,000 mixed batches
against a fresh sum. An implementation should pick a plan using known
operations, ordering and observed costs. Do not infer linearity from a
general closure. Run `cargo run --release --example query_plans` here.

## A smaller programming model

The common mathematical model is a **change action**. Edits compose
in order, have an empty edit, and act on values. A valid incremental
implementation of a view f obeys

```text
f(apply(x, dx)) = apply(f(x), delta_f(x, dx))
```

A full recomputation followed by replacement is always a fallback for
a pure view. Specialized implementations can use a changed field, a set
of keys, an ordered splice or an affected subtree. This contract gives a
test oracle. It also explains which primitives can share implementation.

| Concept | Surface today | Internal choice |
|---|---|---|
| Source | input, model field, keyed entry | Singleton, field path or keyed family |
| View | derive, family, map, filter, project, fold | Recompute on demand, maintain differences, or use a measured tree |
| Edit | set, update, transaction | Immediate, deferred, or validated private edits |
| Observe | effect, binding | Compute dependencies, then deliver in the right phase |

Keep scope, cancellation and publication order explicit. A stream of
events can require every delivery even when the final value is equal.
Do not merge event delivery into value equality cutoff. The graph's dirty
and check marks describe possible work. They are not algebraic differences
of the values. The graph still handles dynamic dependencies and detects
cycles. The ordered index handles the narrower problem of incremental
sequence queries.

A possible surface for a list, **illustrative only**, is
`files.order_by(rank).window(scroll, height).map(row)`. Internally,
the window descends by cached size and height, walks visible neighbors
once, and publishes only changed rows. An edit specifies the affected
keys or ranges. The runtime chooses how to traverse them. Users need no
API for tree nodes, density cutoffs or cursor management.

## Further reading

- [Craft's earlier fold algebra](../PIPELINES.md) and [design log, entry 70](../DESIGN_LOG.md)
- [Hinze and Paterson, Finger trees](https://www.staff.city.ac.uk/~ross/papers/FingerTree.html) for monoidal measures and prefix search
- [Blelloch, Ferizovic and Sun, Parallel Ordered Sets Using Join](https://arxiv.org/abs/1602.02120) for ordered batch bounds and balancing
- [Change Actions](https://arxiv.org/abs/1902.05465) for the incremental correctness law
- [Adapton](https://matthewhammer.org/adapton/) for demand-driven computation
- [DBSP](https://arxiv.org/abs/2203.16684) for incremental query evaluation
