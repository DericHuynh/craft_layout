# Deferred batch Pearce–Kelly for cold graphs, 26 November 2026

On a cold graph the batch scheduler's order repair (batch Pearce–Kelly, "PK2" in Pearce & Kelly 2010) did almost no reordering and spent its time sweeping the whole vertex space. A variant that runs only PK2's discovery, and installs the schedule straight from "identity runs plus each moved group after its destination", produced **the same order as the verified kernel on every cold graph tested** and cut the cold repair by 52–92%. It is a prototype; the production code is unchanged. [Prototype patch](prototype.patch) · [Benchmark harness](coldbench.rs) · [Batch paper](https://whileydave.com/publications/PK10_ACSC_preprint.pdf)

## What PK2 does on a cold graph

A cold rebuild orders the captured graph from the identity order (node preorder, ten slots per node). PK2 merges the affected intervals of the backward edges into regions, discovers the vertices that must move with a bounded depth-first search, and shifts every vertex of each region. The paper states the shift is linear in the size of the affected region (Section 2.3).

| Fixture | Vertices | Captured slots | Backward edges | Swept interval | Moved |
| --- | ---: | ---: | ---: | ---: | ---: |
| `browser/product_catalog` | 5,210 | 1,942 | 544 | 3,743 | 296 |
| `cad/assembly_inspector` | 2,660 | 1,064 | 243 | 2,625 | 218 |
| `synthetic/flat_4000` | 42,010 | 17,004 | 4,000 | 41,991 | 400 |
| `synthetic/nested_3x6` | 18,220 | 7,075 | 2,455 | 18,202 | 4,637 |
| `synthetic/fit_3000` | 30,010 | 12,004 | 6,000 | 30,002 | 4 |

In node preorder every child-to-parent read is backward, and each spans its parent's subtree, so the regions cover nearly every vertex. Sixty percent of the vertices are slots capture never requested and that have no edges. About 70% of the cold repair's wall time was first-touch page faults: each vertex-sized array is a fresh allocation above glibc's `mmap` threshold. Filling two identity arrays of 42,010 words took 184 µs, about 1 µs per 4 KB page.

## Variants

All variants were run through the scheduler on the six real-workload fixtures and three synthetic trees. Every variant's orders were checked edge by edge, and every variant passed the golden corpus (30,703 frames, 10,273 of them cyclic).

| Variant | Change | Outcome |
| --- | --- | --- |
| Reserve scratch up front | Vectors sized once per repair | Flat −3%, nested about +120% (large fresh allocations). Rejected. |
| Dense staging only | No sort of moved vertices | Mostly slower. Rejected. |
| Fused publish | Skip the identity fill and the publish copy | Repair −5 to −18%. |
| Pool reorder (single-edge PK) | Forward and backward search, reassign only the moved vertices' own indices, edge by edge | Searches tiny (flat: 18 µs), but the reader-to-producer index costs 53 µs and deep trees re-move vertices. Mixed. |
| Seeds | Compact slots, reverse capture queue, DFS postorder | Compact halves the swept interval; reverse capture is erratic; DFS postorder leaves nothing to repair but costs as much as the repair. |
| **Deferred shift** | Discovery only; the schedule is installed from identity runs and moved groups; the full order is built on demand | **Identical order to PK2; repair −52 to −92%.** |

## The deferred shift

PK2's result on an identity order is fully described by its discovery: the identity sequence with each discovered vertex removed and placed immediately after its destination, groups in reverse postorder (Algorithm 2's shift). The variant:

1. Runs PK2's discovery (Algorithm 3) only, with seeds taken from packing's tail-grouped backward list in reverse, sorting heads only within a group. Ties break by increasing head, as in the verified kernel.
2. Keeps the order as the sorted moved vertices and the groups by destination.
3. Installs the execution schedule by calling the verified `dirty_sweep::install` once per identity run and once per moved group. `install` appends after the existing slots and its contract composes across calls.
4. Builds the full `TopologicalOrder` only when a later structural repair or a compiled-layout export needs positions, by the same merge over every vertex, which yields exactly PK2's order.

### Correctness evidence

- Every cold order was compared vertex by vertex with the verified kernel's output on the same graph: 369 of 369 identical.
- Every installed schedule and rank table matched installing PK2's order: 369 of 369 identical.
- The golden corpus (30,703 frames), the library, adapter, layout, semantics, structural, edit-sequence, compiled, flow, owned API and incremental fuzz suites, and a 1,500-sequence `batch_edges` fuzz pass with the variant.

Because the output equals PK2's, the variant inherits PK2's correctness. Adopting it needs proofs that the run-based install visits exactly the shifted identity order, and that discovery alone determines it.

## Results

Medians over 41 fresh trees in microseconds. "Fresh memory" is a new allocation per tree, as on a cold start. "Reused memory" sets `MALLOC_MMAP_THRESHOLD_`, `MALLOC_TRIM_THRESHOLD_` and `MALLOC_TOP_PAD_` so glibc keeps mapped pages.

| Fixture | Repair, fresh: PK2 → deferred | Cold first frame, fresh | Repair, reused memory |
| --- | ---: | ---: | ---: |
| `browser/article_reflow` | 9.2 → 5.7 | 73.1 → 70.2 | 9.5 → 6.0 |
| `browser/product_catalog` | 63.6 → 10.1 | 242.0 → 169.9 | 26.7 → 10.1 |
| `compositor/tiled_split_resize` | 10.3 → 4.4 | 85.8 → 76.8 | 10.7 → 4.3 |
| `compositor/floating_drag_and_raise` | 8.0 → 3.6 | 67.8 → 63.4 | 8.1 → 3.6 |
| `cad/docked_viewport` | 9.7 → 5.9 | 72.1 → 69.1 | 9.8 → 6.4 |
| `cad/assembly_inspector` | 15.6 → 6.6 | 100.1 → 90.2 | 15.3 → 6.7 |
| `synthetic/flat_4000` | 439.8 → 34.2 | 2018.8 → 1606.4 | 122.4 → 22.3 |
| `synthetic/nested_3x6` | 135.7 → 91.1 | 584.9 → 558.3 | 129.0 → 87.2 |
| `synthetic/fit_3000` | 334.4 → 50.1 | 1629.8 → 1338.0 | 88.3 → 27.2 |

Later rebuilds, which pay for the full order once, were neutral: corpus rebuilds 238–239 µs → 240 µs, large-tree rebuilds 1181–1197 µs → 1161 µs.

### What remains

- On `nested_3x6`, discovery itself (4,637 moves) and one `install` call per run; install was about 10% slower there.
- The repair is now 2–5% of a cold frame. Collecting nodes, capture, packing, install and evaluation dominate, and they pay the same fresh-memory costs.

## Reproduce

Apply the patch to a copy of the tree, add the harness as a binary that depends on it, and toggle the variants with environment variables. The harness prints one row per fixture with phase times. `KERU_COLD_BATCH=1` skips the full-solver first frame. `KERU_DEFER=1` selects the deferred shift, and `KERU_SAME=1` compares it with PK2 on every graph. `KERU_POOL=1` selects the pool reorder, and `KERU_SEED=compact|revpending|dfs` selects a seed order. `KERU_CHECK=1` checks every captured edge against the produced order. The patch's probe counters and environment switches are instrumentation, not part of the design.

```sh
KERU_COLD_BATCH=1 coldbench
KERU_COLD_BATCH=1 KERU_DEFER=1 coldbench
KERU_COLD_BATCH=1 KERU_DEFER=1 KERU_SAME=1 coldbench
MALLOC_MMAP_THRESHOLD_=1073741824 MALLOC_TRIM_THRESHOLD_=1073741824 MALLOC_TOP_PAD_=268435456 \
    KERU_COLD_BATCH=1 KERU_DEFER=1 coldbench
```
