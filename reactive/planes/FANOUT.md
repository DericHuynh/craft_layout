# Sharing a parse across reducers

Use one reducer when the results belong to the same snapshot. The paired
result shares its input traversal and publishes both numbers together.

## Rust iterators

```rust
use craft_planes::reducers::{count, sum, FoldWith, Reducer};

let rows = ["3", "7", "-2"];
let stats = rows.into_iter()
    .map(|s| s.parse::<i64>().unwrap())
    .filter(|x| *x > 0)
    .fold_with(sum().fanout(count()));
assert_eq!(stats, (10, 2));
```

`fold_with` delegates to the iterator's own `fold`. A pair holds two
concrete reducers and feeds a shared reference to each. The pipeline
doesn't collect the parsed rows. The reducers can nest and handle
non-copyable items. The two child states evolve independently in source
order. A one-shot reducer need only implement `Reducer`. The first
version consumes the entire input and has no short-circuit protocol.

## A live Craft dashboard

Use `rows.incremental()` to maintain a result across edits. Use
`cx.iter(rows)` for a Rust iterator over the current entries.

```rust
use craft_planes::{root, reducers::{sum, count, Reducer}};

root(|cx| {
    let rows = cx.keyed::<u32, &'static str>();
    cx.insert(rows, 1, "3");
    cx.insert(rows, 2, "7");
    let stats = rows.incremental()
        .map(|_, _, s| s.parse::<i64>().unwrap())
        .filter(|_, _, x| *x > 0)
        .fold_with(cx, sum().fanout(count()));
    let mean = cx.derive(move |cx| {
        let (total, n) = cx[stats];
        (n > 0).then(|| total as f64 / n as f64)
    });
    assert_eq!(cx[stats], (10, 2));
    assert_eq!(cx[mean], Some(5.0));
    cx.transaction(|cx| {
        cx.insert(rows, 2, "8");
        cx.insert(rows, 2, "-2");
    });
    assert_eq!(cx[stats], (3, 1));
    assert_eq!(cx[mean], Some(3.0));
});
```

The chain uses one existing fold column. It remembers the first old value
of each changed slot and reads the final value when pulled. With no
intermediate read, the example parses 7 and −2 once each. Neither 3 nor
the transient 8 is parsed again. There is one derived pair and one equality
check for publication. Effects run after the transaction. An explicit
read *inside* a transaction still sees a coherent pair for writes so far.
If only one field matters, derive that field for its own equality cutoff.

For a stable transform this takes work proportional to changed slots,
plus the usual graph and collection costs. A change to an external cell
read by a chain stage can force a full rebuild. For per-row reactive
dependencies, the same reducer works on
`cx.map(rows, transform).incremental().fold_with(cx, reducer)`. That path caches
member contributions and costs extra memory per row.

## Explicit change streams

```rust
use craft_planes::reducers::{sum, count, Reducer, Retract};

let mut live = sum().fanout(count()).maintain(|s: &str| {
    s.parse::<i64>().ok().filter(|x| *x > 0)
});
live.apply([(None, Some("3")), (None, Some("7"))]);
let pair = live.apply([(Some("7"), Some("-2"))]);
assert_eq!(pair, (3, 1));
```

Only reducers that implement `Retract` can use either incremental API.
This implementation provides retractable count and i64 sum. Each
present side is transformed once. The transform must be stable and
removed rows must really be present, including changes earlier in the
same batch. The caller supplies valid edits. The adapter cannot check
membership without retaining history. It keeps a copy of the old
accumulator until the input finishes and commits the new state once.
It doesn't roll back side effects in user callbacks.

For a fixed pair, the standalone adapter takes O(k) time for k edits and
O(1) state, assuming bounded row processing. With a zero-sized transform
on x86-64, this sum/count state occupies 16 bytes. Craft additionally
stores graph subscriptions, dirty marks and pending edits.

## What is proved

The [Verus model](verus/reducers.rs) proves both projections for arbitrary
state types, pure step functions and finite sequences. The filter fusion
lemma connects a slot sequence with absent and rejected rows to the
sequence of accepted values. The dashboard theorem proves the sum and
count after any valid batch, including repeated edits to a slot. Its
postcondition can initialize the next batch.

The model assumes a fixed, pure transform, enough slots reserved for the
trace (at most 2³²−1), and accepted values in the i32 range. Under these
sufficient bounds the i64 sum and usize count fit after every removal
and insertion on 32- and 64-bit targets. Rust accepts wider values.
Callers must ensure intermediate sums and counts fit. The proof models
iterator output as a sequence. Rust's iterator implementation, the graph,
and arbitrary user code are outside the proof. No AnTT or Rattle source
is modified.

## Reproduction

From `reactive/planes` run `cargo test --features std --test reducers`,
`cargo run --release --example fanout` and
`VERUS=/path/to/verus-x86-linux sh verus/check.sh`. See the
[benchmark source](examples/fanout.rs) and [regression tests](tests/reducers.rs).

## Release measurements

Rust 1.100.1, x86-64 Linux, optimized Cargo example pinned to CPU 2.
Each median covers five processes with nine rotating rounds each. Each
sample averages multiple repetitions. Values are elapsed CPU workload
timings on shared hardware, so small differences can reflect noise.
The workload parses eight prevalidated ASCII digits of cents, subtracts
an adjustment, and keeps positive amounts. The input has 100,000 rows.

| Full scan | Time | Time per input |
|---|---:|---:|
| Handwritten | 336.63 µs | 3.37 ns |
| Paired fold | 349.85 µs | 3.50 ns |
| Separate sum and count | 648.72 µs | 6.49 ns |

The paired scan was 1.85× as fast as two scans and took 3.9% more time
than the handwritten loop. The paired and handwritten loops each had one
backward branch and zero calls. The separate scans had two backward
branches. The paired code reads the eight digits once, advances by one
12-byte row and keeps both results in registers. Neither standalone batch
kernel had any calls. No intermediate collection or heap allocation
appeared in these kernels. This is evidence for the measured Rust build.
It does not predict how another compiler will specialize a generic fold.

| Replacements | Handwritten batch | Paired batch | Craft paired | Craft separate |
|---:|---:|---:|---:|---:|
| 1 | 10.4 ns | 11.0 ns | 52.7 ns | 106.7 ns |
| 32 | 209 ns | 203 ns | 885 ns | 1,496 ns |
| 1,024 | 6.84 µs | 6.62 µs | 26.14 µs | 43.07 µs |
| 8,192 | 60.72 µs | 57.27 µs | 216.23 µs | 407.20 µs |

Each replacement supplies two signed rows. The standalone columns time
prebuilt old/new streams. Craft includes dense-key writes, transaction
handling and a read of the resulting pair. Craft separate uses two
independent sinks and a derived pair. The graph still dispatches
notifications and can allocate for tracking. The zero-call observation
is specific to the standalone kernels. The benchmark alternates two
versions of a fixed prefix, checks both against a fresh loop and excludes
setup. The 1,024-edit paired batch took 6.52 µs at 4,096 rows and 6.62 µs
at 100,000. The matching Craft times were 25.77 and 26.14 µs.

## Notification costs after batching

The standalone comparison above supplies the old and new rows
directly. The new `hand_table` control looks up the same dense keys as
`craft_keys`, replaces the stored rows, parses both versions and updates
the pair. Both plans publish once per batch. Craft also supports missing
keys, duplicate writes, subscriptions and a pull of the current result.
Use the following when the keys are already available.

```rust
cx.transaction(|cx| {
    cx.update_keys(table, &keys, |&key, row| *row = updates[key as usize]);
});
let dashboard = cx[stats];
```

A cursor and a validated column last for one call to `update_keys`. The
first present key wakes the fold. With a single direct fold, later keys
record old values directly until the call returns. Every key still
notifies its own readers. A read between calls can clean the fold even
inside a transaction, so the next call starts over. Maps and multiple
sinks take the general path. Pulling a fold clears individual dirty bits
for sparse edits and uses a contiguous clear only when the number of words
is bounded by the number of edits. Dependencies go straight onto the read
stack without a temporary vector.

### Indexed replacements on 100,000 rows

Both revisions used the updated [harness](examples/fanout.rs), Rust
1.100.1, release builds with default features and one codegen unit on an
AMD EPYC 9V74 Linux guest pinned to CPU 2. Medians cover five processes
per revision in alternating order, nine rotating rounds per process.
Each plan checks both versions against a full scan before timing and
checks the final result afterward. The baseline is `cdbbde5`.

| Edits | Handwritten table | Baseline `update_keys` | New `update_keys` | New `get_mut` loop | New separate sinks |
|---:|---:|---:|---:|---:|---:|
| 1 | 12.45 ns | 52.19 ns | 47.84 ns | 48.79 ns | 107.69 ns |
| 32 | 356 ns | 845 ns | 589 ns | 675 ns | 1,205 ns |
| 1,024 | 11.20 µs | 27.62 µs | 18.07 µs | 21.12 µs | 35.17 µs |
| 8,192 | 89.44 µs | 239.71 µs | 156.02 µs | 184.22 µs | 365.65 µs |

For 1,024 edits, the indexed batch takes 1.61× the handwritten time,
down 34.6% from the previous graph. The standalone paired reduction on
prebuilt edits takes 6.48 µs against 6.47 µs by hand. A separate probe
timed the write phase and the result pull independently. The write phase
fell from 16.02 to 8.13 ns per edit, and the pull from 7.97 to 7.38 ns.
Separate timing and code generation mean these probes do not sum to the
end-to-end benchmark.

### What remains

The first row in the original stream stays below the filter threshold
in both versions. A second probe used an adjustment of −25,000,000 for
the replacement rows, forcing the pair to change every batch. It checked
one delivery per effect per transaction. Each observer wrote the pair
and a delivery count to its own cell. The handwritten control directly
updated those cells when the pair changed.

| Observers | Craft, one edit | Direct loop, one edit | Craft, 1,024 edits | Direct loop, 1,024 edits |
|---:|---:|---:|---:|---:|
| 0 | 47 ns | 13 ns | 17.18 µs | 11.03 µs |
| 1 | 120 ns | 13 ns | 17.86 µs | 10.83 µs |
| 8 | 404 ns | 16 ns | 18.39 µs | 11.12 µs |
| 64 | 2,047 ns | 46 ns | 19.46 µs | 10.85 µs |

The direct loop always writes the same list of cells. Craft schedules
each effect, refreshes its dependencies and checks its output before
applying it.
For a single edit, 64 effects added about 2 µs, essentially unchanged
from the baseline. The next measurement should isolate scheduling,
dependency refresh and delivery for this case. These figures cover warm
in-memory updates to a dense prefix and exclude construction and rendering.
