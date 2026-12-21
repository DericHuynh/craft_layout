# Craft Planes regression investigation

Three builds ran the same workloads on CPU 2. **Original** is the shared
walk with flat storage and map scans. **Regressed** introduced lazy pages
and sparse map notifications. **Revised** includes both fixes below.
The last column gives the change in elapsed time from the regressed build.
Negative values mean faster. The CSV uses microseconds for every timing
and reports speed ratios, where larger is better.

## Ordered tree

The height sweep exposed a growing penalty after paths crossed leaf pages.
At 65,536 keys, all three builds still call the reducer 16 times per edit.
The slow version performs separate directory lookups for two children and
their parent at each higher level. Packing every 256th logical address in
a second page directory keeps another seven levels local. A large dense
tree uses about one extra page per 256 leaf pages. Lazy allocation and the
stable addresses of existing values remain intact.

I also traced redundant leaf writes. A replacement used to clone the old
item, clear its slot, then write the replacement. A slot writer now applies
the final contribution once. Plain identity stages skip the old clone.
Stages with callbacks still observe the old value first. A removal that
never contributed skips allocation. The two new trait methods have defaults.

### Warm changes at 65,536 keys

| Workload | Original | Regressed | Revised | Time change |
|---|---:|---:|---:|---:|
| One key (ns) | 105.305 | 189.740 | 115.330 | -39.2% |
| One point lookup (ns) | 106.170 | 180.380 | 122.270 | -32.2% |
| One dense index (ns) | 106.855 | 177.305 | 105.535 | -40.5% |
| 32 adjacent keys (µs) | 1.469 | 1.552 | 1.135 | -26.9% |
| 1,024 adjacent keys (µs) | 40.633 | 39.790 | 31.111 | -21.8% |
| 1,024 spaced keys (µs) | 91.909 | 100.809 | 85.323 | -15.4% |
| 1,024 shuffled keys (µs) | 118.485 | 143.949 | 114.980 | -20.1% |
| All ordered (ms) | 2.652 | 2.724 | 1.989 | -27.0% |
| All shuffled (ms) | 8.716 | 8.732 | 7.710 | -11.7% |
| Grow past 65,536 (µs) | 1,742.414 | 2.424 | 1.592 | -34.3% |

The revised median beat the regressed median in 54 of
54 fixed-size tree cases and the original in 45.
A single keyed update still costs about 10 ns more than the original.
Some sparse point lookups also remain slower. The append workload still
needs one reducer call, compared with 65,536 originally. Timing includes
the read of the updated root.

## Mapped weighted sum

A mapped row with one fold reader previously entered the graph work list
on every edit. The direct edge now records the member immediately. The
queue reserves a bit per subscribed member and adds a word index only when
the word becomes nonempty. The notification back to the sole fold that is
already consuming the value exits before the general dispatch call.
Multiple readers keep their individual queues and normal propagation.

### Full query harness at 100,000 rows

| Change (µs) | Original | Regressed | Revised | Time change |
|---|---:|---:|---:|---:|
| One row | 483.222 | 0.621 | 0.651 | +4.8% |
| One weight | 547.739 | 58.132 | 48.997 | -15.7% |
| Mixed | 548.892 | 60.658 | 56.889 | -6.2% |
| One quarter | 1,449.485 | 1,235.848 | 1,103.220 | -10.7% |
| All rows | 4,475.028 | 4,997.606 | 4,232.032 | -15.3% |

At 100,000 rows the full update recovered the original performance.
The one-row case increased by about 30 ns compared with the regressed
build and still runs in under 1 µs. All-row updates at 1,000 and 10,000
rows improved over the regressed build but remain about 2% and 5%
above the original medians respectively.

### Separate timing probe for all 100,000 rows

| Build | Transaction (ms) | Read (ms) |
|---|---:|---:|
| Original | 1.759 | 2.392 |
| Regressed | 2.241 | 2.622 |
| Revised | 1.792 | 2.310 |

These medians use 31 warmed samples with an extra clock read. They isolate
the phases and should not be added to reproduce the full query harness.
The unchanged query plans and height tree serve as noise controls in the
CSV. Small differences on this shared machine can vary from run to run.

## Verification and reproduction

- Rust 1.100.1, release, one code generation unit for each benchmark
  harness. Four processes per build in alternating orders produced 28
  samples per tree case. Two processes per build rotated the six query
  plans for 12 samples each. The archive includes raw samples and
  `report.py`. Run it in the extracted directory to compare checksums,
  tree summaries, and join counts, then regenerate `comparison.csv`.
- `cargo test --locked --offline --features std --lib --tests` passed 306
  and ignored five. Doctests passed 29 and ignored one. The oracle subset
  passed 78 including overlaps. The release query equivalence test passed
  and all std examples checked. Five UI suites passed 27 and ignored one
  cost table. The release tree example checks exact path unions in keyed,
  point and dense modes.
- All 22 Verus roots passed with `--no-cheating`. The new lemmas cover
  packed child coordinates and the equivalence of a direct replacement to
  a clear followed by a write. Graph dispatch, callback order, and memory
  allocation rely on tests. These are kernel and model proofs.
- Apply `Craft-regressions.patch` from the repository root on top of the
  earlier incremental architecture workspace. It contains only this
  investigation’s changes.
