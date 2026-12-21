# Incremental maintenance in Craft Planes

See the [regression investigation](ORDERED_REGRESSIONS.md) for the follow-up fixes and three-way rerun.

This comparison starts with the earlier shared walks and measured AVL tree.
The new implementation keeps map subscriptions, queues affected members,
stores ranked blocks in an AVL tree and grows the fold with fixed-size pages.
The [implementation notes](ORDERED_CHANGES.md) describe the proof boundary.

## Mapped weighted sum · 100,000 rows

| Change | Before (µs) | After (µs) | Speedup |
|---|---:|---:|---:|
| One row | 481.892 | 0.397 | 1,214.00× |
| One weight (1,000 members) | 522.824 | 52.635 | 9.93× |
| Weight and 32 rows | 518.069 | 59.169 | 8.76× |
| Quarter of rows | 1,425.230 | 1,148.384 | 1.24× |
| Every row | 4,250.497 | 4,673.510 | 0.91× |

One-row edits now compare only invalidated members and update their
contributions. Changing every row still requires every member to run and
adds queue maintenance. The old implementation already walked the array
sequentially. Dynamic dependencies prevent assuming that two arbitrary map
closures have the same effect.

## Append across a fold capacity boundary

| Change | Before (µs) | After (µs) | Speedup |
|---|---:|---:|---:|
| 4,096 · append one slot | 69.42 | 0.97 | 71.79× |
| 65,536 · append one slot | 1,598.65 | 2.37 | 675.11× |
| 262,144 · append one slot | 6,652.63 | 5.46 | 1,218.77× |

The benchmark prepares the source slot, removes it, demands the initial
fold and times its reinsertion through the next root read. Source allocation
and initial construction are outside timing. The previous kernel performed
n reducer calls on these inputs. The paged version performs one, since the
only nonempty pair of subtrees on the new path meets at the new root.
Allocation cost still depends on the allocator and page directory.

## Ranked blocks

| Change | Before (ns per edit) | After (ns per edit) | Speedup |
|---|---:|---:|---:|
| 4,096 · insert | 40.23 | 42.43 | 0.95× |
| 4,096 · remove | 28.10 | 30.15 | 0.93× |
| 65,536 · insert | 60.44 | 58.30 | 1.04× |
| 65,536 · remove | 51.57 | 39.75 | 1.30× |
| 262,144 · insert | 111.57 | 65.86 | 1.69× |
| 262,144 · remove | 124.85 | 46.16 | 2.71× |

The initial set contains the even keys from 0 to 2n−2. The benchmark
inserts all odd keys in order and removes the first n keys. Measurements
are batch means, including splits, merges and rotations. Small flat arrays
can still have a locality advantage over linked blocks.

## Warm folds and height measurements · 65,536 entries

| Change | Before (µs) | After (µs) | Speedup |
|---|---:|---:|---:|
| Single key | 0.112 | 0.181 | 0.62× |
| 1,024 adjacent keys | 37.727 | 39.965 | 0.94× |
| 1,024 spaced keys | 84.068 | 98.831 | 0.85× |
| 1,024 shuffled keys | 107.968 | 135.546 | 0.80× |
| All keys ordered | 2,460.679 | 2,536.723 | 0.97× |
| All keys shuffled | 7,957.278 | 8,666.084 | 0.92× |
| One row height | 0.097 | 0.096 | 1.00× |
| 1,024 adjacent heights | 24.541 | 25.736 | 0.95× |
| All heights | 3,675.662 | 3,730.942 | 0.98× |

These are controls for the changes. They measure transaction through read
for keys and batch creation through total for heights. The height tree did
not change during this comparison. Both fold versions visit exactly the same
ancestors on these fixed-capacity inputs. The paged layout trades some
locality for stable growth.

## Reproduction and checks

- Rust 1.100.1, release optimization, one codegen unit, a pinned CPU.
  Each tree comparison uses four processes per version in alternating
  order and seven samples per process. Results are medians of 28 samples.
  Query plans run six rounds with rotating plan order and checksum checks.
  The appended slot is the only newly present key in the growth workload.
  Values below 1× indicate a slowdown. These are CPU microbenchmarks.
- `cargo run --release --example query_plans` compares the six query shapes.
  `cargo run --release --example ordered_costs` covers capacity changes and
  ranked edits. `cargo run --release --example tree_walk -- keyed` also
  checks the exact union of affected paths. Use `point` and `dense` for
  individual lookups and direct indexing.
- The core suite with the std feature passed 301 tests and ignored
  five. Doctests passed 29 and ignored one. The oracle configuration
  passed 73 including overlapping cases. The query plan equivalence test
  passed. Five UI suites passed 27 tests and ignored one cost table.
- All 22 Verus roots passed with zero verification errors under
  `--no-cheating`. Counts across roots include repeated dependencies.
  This covers the algebraic update models and selected executable kernels.
  Graph notification coverage, memory and complete AVL mutation behavior
  have differential and invariant tests.
