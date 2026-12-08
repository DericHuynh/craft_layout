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
