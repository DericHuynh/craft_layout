# craft_planes (wasm) against SolidJS 2.0

The js-reactivity-benchmark cases (its "kairo" set, cellx, and creation),
each written once per library with the same graph, the same writes, and an
effect on every leaf:

- craft_planes: `src/lib.rs`, built for `wasm32-unknown-unknown` with
  `simd128`, as browsers run it. Each case runs entirely inside wasm (as a
  Rust UI runs its reactivity) and times its update loop with the host's
  clock, imported.
- Solid: `solid-js` 2.0.5 (`@solidjs/signals` 2.0.5), its production
  browser build (`node --conditions=browser`; Node's default condition
  gives the server build, which does not react). `createSignal`,
  `createMemo`, `createEffect(compute, effect)`, `flush`, `createRoot`.

Both sides write and then deliver effects on every write (`set` then
`flush` in Solid, `cx.set` then `cx.flush()` in craft_planes), except
cellx, which writes its four inputs in one batch. Each sample builds a
fresh graph and is timed on its update loop alone (cellx and create: building
too). There are 10 untimed warm-ups per case so V8 has compiled Solid's
paths, then 31 samples with the libraries alternating. The table gives
medians. The driver fails unless both sides ran the same number of effects
and the effects saw the same values (a checksum).

```sh
./build.sh
cd js && node --conditions=browser bench.mjs     # SAMPLES=31 WARMUP=10
```

## Results (2026-12-08)

Node 22.23.5 (V8), Intel Xeon @ 2.10 GHz, 4 cores; rustc nightly
2026-08-29, release, LTO, one codegen unit.

| case (iterations) | craft_planes (wasm) | Solid 2.0 | Solid / craft_planes | effect runs |
|---|---|---|---|---|
| avoidable propagation (1000) | 0.235 ms | 1.644 ms | 7.0× | 0 |
| broad propagation (100) | 0.624 ms | 4.814 ms | 7.7× | 5,000 |
| deep propagation (200) | 0.484 ms | 3.310 ms | 6.8× | 200 |
| diamond (1000) | 0.334 ms | 3.133 ms | 9.4× | 1,000 |
| mux (20) | 37.6 ms | 141.4 ms | 3.8× | 3,980 |
| repeated observers (1000) | 0.300 ms | 4.051 ms | 13.5× | 1,000 |
| triangle (500) | 0.430 ms | 3.065 ms | 7.1× | 500 |
| unstable (500) | 0.175 ms | 2.356 ms | 13.5× | 500 |
| cellx 1000 layers (build + update) | 1.50 ms | 13.27 ms | 8.8× | 8,004 |
| cellx 2500 | 4.08 ms | 32.88 ms | 8.1× | 20,004 |
| cellx 5000 | 10.46 ms | 84.32 ms | 8.1× | 40,004 |
| create 10,000 signals + memos | 0.93 ms | 5.96 ms | 6.4× | — |

## Reading it

- Without warm-up (5 samples), Solid's numbers were up to 3× worse on the
  short cases (avoidable propagation 6.7 ms, unstable 4.4 ms): V8 had not
  compiled them yet. The table is the steady state.
- Flushing after every write is how a UI event handler behaves, but it is
  Solid 2.0's least favoured pattern: its writes batch by default, and
  many writes per `flush` would amortize its scheduling. craft_planes has
  the same choice (`transaction`), not used here outside cellx.
- The comparison is of the reactive core only, inside its own runtime: no
  DOM, no rendering. A JS caller driving craft_planes write by write
  through wasm exports would add a boundary call (tens of ns) per write.
- mux is the heaviest for both: every write reruns the record memo (a
  100-element array, allocated) and all 100 readers of it.

## Threads: a rayon pool of 6 Web Workers against Solid on 6 workers

`threads/` builds craft_planes with its `std` feature for wasm threads
(atomics, one shared imported memory, std rebuilt: `threads/build.sh`).
Its rayon pool's threads are Node `worker_threads` the module asks the host
for (`spawn`, through `Pool::from_rayon` and a `spawn_handler`): each
instantiates the same module on the shared memory, takes its own stack
and thread-locals, and runs its rayon thread. Writes go through
`flush_in(&pool)`: effect computes on the pool, deliveries on the main
thread in creation order.

Solid's graph belongs to one thread, so its 6-thread side is 6 workers,
each holding an equal share of the effects in its own graph. Each write
is sent through a SharedArrayBuffer (`Atomics.notify`), and the main
thread waits (`Atomics.wait`) until all 6 have flushed. That is the best
case for Solid: it skips a single graph's coordination, which craft_planes
pays.

The workload: N effects over one input. Effect `i` computes WORK steps of
a 32-bit LCG from `x ^ i`. Each write is delivered before the next. Effect
runs and the sum of what they saw are checked against a reference.

Run: `./threads/build.sh && cd js && node --conditions=browser threads.mjs`
(`THREADS=n` to change the count). The results below are milliseconds per
write, medians of 15 samples. Node 22, on a **4-core** Xeon at 2.1 GHz, so
6 threads oversubscribe it on both sides.

| case | planes 1 | Solid 1 | Solid / planes | planes 6 | Solid 6 | Solid / planes | planes speedup | Solid speedup |
|---|---|---|---|---|---|---|---|---|
| 100,000 cells, 10 steps | 4.390 | 40.809 | 9.3× | 3.572 | 14.039 | 3.9× | 1.23× | 2.91× |
| 10,000 cells, 100 steps | 1.633 | 5.100 | 3.1× | 1.220 | 2.445 | 2.0× | 1.34× | 2.09× |
| 10,000 cells, 1000 steps | 13.182 | 15.533 | 1.2× | 3.944 | 7.098 | 1.8× | 3.34× | 2.19× |
| 1,000 cells, 1000 steps | 1.311 | 1.511 | 1.2× | 0.653 | 1.006 | 1.5× | 2.01× | 1.50× |
| 1,000 cells, 100 steps | 0.175 | 0.390 | 2.2× | 0.359 | 0.436 | 1.2× | 0.49× | 0.89× |

With 4 threads, one per core, the results are close. craft_planes was
3.24× faster with the pool on 10,000 × 1000 steps, where Solid was 1.92×
faster with its workers, and it leads Solid by 1.6–4.4× on all cases.

## Reading it

- On rules that do real work, craft_planes scales better than Solid's
  6 independent graphs (3.3× against 2.2×) and stays ahead on every
  threaded case.
- On cheap rules it barely scales (1.2× on 100,000 cells): the computes
  spread over the pool, but committing a level and delivering 100,000
  effects in order on the main thread stay serial. That serial floor is
  about 35 ns per effect in wasm. Natively (`examples/parallel.rs`) the
  same case stops at about 2× (25 → 12–15 ns per effect). Solid's split
  scales further there because each worker delivers its own effects,
  which is possible only because its partitions share nothing.
- At 1,000 cells × 100 steps (0.2 ms of work), waking the pool costs
  more than it saves: craft_planes is faster on one thread (0.175 ms)
  than on 6 (0.359 ms). `flush` (one thread) is the better call at that
  size. The same holds for Solid's workers.

## Chains and a dynamic multi-level DAG (6 workers, after the dataflow scheduler)

Run: `SET=chains,dag node --conditions=browser threads.mjs` (`SET=effects` for
the table above). Milliseconds per write, medians of 5 samples, same
4-core machine. Every sample's effect runs and sums are checked against a
reference on both sides.

- **chains**: N independent chains of D memos, an effect at each end.
- **dag LxW**: L layers of W memos over 8 inputs (one input written per
  write). Each cell reads a cell of the layer before (`a`), a cell of
  any earlier layer (`b`), an earlier cell of its own layer (lateral),
  and one of two cells from earlier layers chosen by `a`'s value, so its
  sources change between writes. Effects on the last layer. Solid's
  workers each hold the whole graph and deliver a slice of the sinks.

| case | planes 1 | Solid 1 | Solid / planes | planes 6 | Solid 6 | Solid / planes | planes speedup | Solid speedup |
|---|---|---|---|---|---|---|---|---|
| 100 chains of 1000, 1000 steps | 147.4 | 258.4 | 1.8× | 42.6 | 63.1 | 1.5× | 3.46× | 4.09× |
| 1000 chains of 1000, 100 steps | 195.4 | 1681.9 | 8.6× | 83.5 | 374.5 | 4.5× | 2.34× | 4.49× |
| 100,000 chains of 10, 100 steps | 228.4 | 1261.6 | 5.5× | 100.2 | 349.6 | 3.5× | 2.28× | 3.61× |
| 10,000 chains of 100, 100 steps | 190.8 | 1973.1 | 10.3× | 85.7 | 393.4 | 4.6× | 2.22× | 5.01× |
| dag 50×2000, 100 steps | 91.3 | 441.4 | 4.8× | 76.1 | 764.7 | 10.0× | 1.20× | 0.58× |
| dag 200×500, 100 steps | 91.3 | 413.0 | 4.5× | 85.0 | 774.1 | 9.1× | 1.07× | 0.53× |
| dag 1000×100, 100 steps | 83.8 | 388.7 | 4.6× | 82.5 | 762.5 | 9.2× | 1.02× | 0.51× |
| dag 20×500, 1000 steps | 16.9 | 33.3 | 2.0× | 9.2 | 71.1 | 7.8× | 1.84× | 0.47× |

The effects cases on this build (1 / 6 threads, ms per write; before the
dataflow scheduler the pooled times were 3.57, 1.22, 3.94, 0.65, 0.36):
100,000 × 10 steps 5.06 / 4.21, 10,000 × 100 1.89 / 1.23, 10,000 × 1000
14.59 / 4.45, 1,000 × 1000 1.46 / 0.72, 1,000 × 100 0.18 / 0.37. Timings on
this shared machine drift by 10–20% between runs (Solid's one-thread
chains moved as much), so compare within a run.

### How a round runs now

Settling used to go level by level, with a barrier between levels. A rule
whose dynamic read landed on a cell not yet settled stopped and waited
for the next round, which on these DAGs meant about 500 rounds per write.
Now each round counts every marked cell's stale sources. Cells with none
start at once, and a settled cell releases its readers as their counts
reach zero, through per-thread stacks and stealable queues. A rule that
reads an unsettled cell pulls it inline: it runs it on the spot, or,
for a cell only marked "check", pulls that cell's sources first and runs
it only if one changed.

### Bugs found on the way

- Reader sets were a bitmap over the whole family, so telling a cell's
  few readers scanned the family. A sorted list form between the small
  and bitmap forms took the one-thread DAG from 800 ms to 70 ms
  natively.
- Two hangs in the idle protocol: threads cleared their idle flag after
  every spin, so no thread saw all of them idle; and a thread stopped
  by a panic left without setting its flag.
- Idle threads spun with `yield_now`, which does nothing on wasm. With 6
  workers on 4 cores, a spinner kept a thread holding work off its core
  for a scheduler slice: a floor of about 4.5 ms per write (1,000
  effects × 100 steps: 4.7 ms pooled against 0.18 ms on one thread).
  Idle threads now sleep after a short spin. This cut the pooled DAG
  times by a third to a half and brought the chains from 42–117 ms to
  38–97 ms.

### Limits that remain

- DAGs with cheap cells barely scale (1.0–1.2×). After each write the
  commit reconciles every dynamic source switch serially (about 49k per
  write here, about 28 ms natively), touching scattered reader sets. One
  thread pays the same cost inline, so the parallel part is a fraction of
  the write.
- Per-cell atomics (counts, fresh and changed bits) cost about 1 µs per
  cell under contention against about 0.2 µs on one thread. Heavier cells
  (the 20×500 DAG at 1000 steps) scale 1.84×.
- 100,000 cheap effects pooled are still a little slower than before the
  dataflow scheduler (4.2 against 3.6 ms); the other effects cases are
  back to their earlier times. 1,000 cells × 100 steps still runs better
  on one thread.

### Regressions fixed after the scheduler landed

The first measurements of the dataflow scheduler had pooled effects 2–7×
slower than before it (100,000 × 10: 7.2 ms; natively 40 ns per effect
against 14) and pooled derived cells about 2× slower. Causes and fixes:

- Three atomic read-modify-writes per slot (taken, fresh, changed). An
  effect keeps none: no rule reads one, so none is pulled, and each is
  handed out once. Other blocks take their slots with one `fetch_or` when
  their run starts and tell what they settled once when it ends; reads on
  the same thread see it at once. A thread about to wait for another first
  tells what it settled and gives back the slots it holds but has not
  started, so the batching cannot make two threads wait on each other.
- The round's per-slot words were allocated and zeroed on every flush;
  the round is now kept per thread, and only counted slots are zeroed.
- Counting sources woke the pool for every round of 4,096 slots or more,
  even when every slot reads only an input; those are now found in a
  serial pass and only the rest are counted.

This also sped up the pooled DAGs (50×2000: 97 to 76 ms; 1000×100: 106 to
83 ms).
