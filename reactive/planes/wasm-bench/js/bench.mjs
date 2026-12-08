// craft_planes (wasm, built by ./build.sh) against SolidJS 2.0 (its
// browser build: run with `node --conditions=browser bench.mjs`). The
// js-reactivity-benchmark cases, each written once per library with the
// same graph, the same writes and an effect per leaf; both sides time only
// their update loop (cellx and create: building too). Each sample is a
// fresh graph; medians over SAMPLES, the libraries alternating. Effect
// runs and the sum of the values the effects saw must match.
import { readFileSync } from 'node:fs';
import { createSignal, createMemo, createEffect, createRoot, flush } from 'solid-js';

const SAMPLES = Number(process.env.SAMPLES ?? 31);
const WARMUP = Number(process.env.WARMUP ?? 10);
const wasmPath = new URL('../target/wasm32-unknown-unknown/release/craft_planes_wasm_bench.wasm', import.meta.url);
const { instance } = await WebAssembly.instantiate(readFileSync(wasmPath), { env: { now: () => performance.now() } });
const w = instance.exports;

// ---------------------------------------------------------------- Solid
let runs = 0, sum = 0;
const reset = () => { runs = 0; sum = 0; };
const saw = (v) => { runs++; sum += v; };
const effect = (f) => createEffect(f, saw);
const write = (set, v) => { set(v); flush(); };
const timed = (f) => { const t = performance.now(); f(); return performance.now() - t; };
const busy = () => { let a = 0; for (let i = 0; i < 100; i++) a++; return a; };
const inRoot = (f) => createRoot((dispose) => { const t = f(); dispose(); return t; });

const solid = {
  avoidable_propagation: (iters) => inRoot(() => {
    const [head, setHead] = createSignal(0);
    const c1 = createMemo(() => head());
    const c2 = createMemo(() => (c1(), 0));
    const c3 = createMemo(() => busy() + c2() + 1);
    const c4 = createMemo(() => c3() + 2);
    const c5 = createMemo(() => c4() + 3);
    effect(() => c5()); flush();
    write(setHead, 1); write(setHead, 0); reset();
    return timed(() => { for (let i = 0; i < iters; i++) write(setHead, i + 1); });
  }),
  broad_propagation: (iters) => inRoot(() => {
    const [head, setHead] = createSignal(0);
    for (let i = 0; i < 50; i++) {
      const c = createMemo(() => head() + i);
      const c2 = createMemo(() => c() + 1);
      effect(() => c2());
    }
    flush(); write(setHead, 1); write(setHead, 0); reset();
    return timed(() => { for (let i = 0; i < iters; i++) write(setHead, i + 1); });
  }),
  deep_propagation: (iters) => inRoot(() => {
    const [head, setHead] = createSignal(0);
    let current = createMemo(() => head() + 1);
    for (let i = 1; i < 50; i++) { const c = current; current = createMemo(() => c() + 1); }
    const last = current;
    effect(() => last()); flush();
    write(setHead, 1); write(setHead, 0); reset();
    return timed(() => { for (let i = 0; i < iters; i++) write(setHead, i + 1); });
  }),
  diamond: (iters) => inRoot(() => {
    const [head, setHead] = createSignal(0);
    const arms = []; for (let i = 0; i < 5; i++) arms.push(createMemo(() => head() + 1));
    const total = createMemo(() => arms.reduce((s, a) => s + a(), 0));
    effect(() => total()); flush();
    write(setHead, 1); write(setHead, 0); reset();
    return timed(() => { for (let i = 0; i < iters; i++) write(setHead, i + 1); });
  }),
  mux: (iters) => inRoot(() => {
    const heads = Array.from({ length: 100 }, () => createSignal(0));
    const mux = createMemo(() => heads.map(([h]) => h()));
    for (let i = 0; i < 100; i++) {
      const split = createMemo(() => mux()[i]);
      const plus = createMemo(() => split() + 1);
      effect(() => plus());
    }
    flush(); reset();
    return timed(() => {
      for (let r = 0; r < iters; r++) {
        for (let i = 0; i < 100; i++) write(heads[i][1], r * 1000 + i + 1);
        for (let i = 0; i < 100; i++) write(heads[i][1], r * 1000 + 2 * i + 1);
      }
    });
  }),
  repeated_observers: (iters) => inRoot(() => {
    const [head, setHead] = createSignal(0);
    const current = createMemo(() => { let s = 0; for (let i = 0; i < 30; i++) s += head(); return s; });
    effect(() => current()); flush();
    write(setHead, 1); write(setHead, 0); reset();
    return timed(() => { for (let i = 0; i < iters; i++) write(setHead, i + 1); });
  }),
  triangle: (iters) => inRoot(() => {
    const [head, setHead] = createSignal(0);
    const list = [];
    let current = createMemo(() => head());
    for (let i = 0; i < 10; i++) { const c = current; list.push(c); current = createMemo(() => c() + 1); }
    const total = createMemo(() => list.reduce((s, x) => s + x(), 0));
    effect(() => total()); flush();
    write(setHead, 1); write(setHead, 0); reset();
    return timed(() => { for (let i = 0; i < iters; i++) write(setHead, i + 1); });
  }),
  unstable: (iters) => inRoot(() => {
    const [head, setHead] = createSignal(0);
    const double = createMemo(() => head() * 2);
    const inverse = createMemo(() => -head());
    const current = createMemo(() => { let s = 0; for (let i = 0; i < 20; i++) s += head() % 2 ? double() : inverse(); return s; });
    effect(() => current()); flush();
    write(setHead, 1); write(setHead, 0); reset();
    return timed(() => { for (let i = 0; i < iters; i++) write(setHead, i + 1); });
  }),
  cellx: (layers) => { reset(); return timed(() => inRoot(() => {
    const start = [createSignal(1), createSignal(2), createSignal(3), createSignal(4)];
    const make = (m) => [createMemo(() => m[1]()), createMemo(() => m[0]() - m[2]()), createMemo(() => m[1]() + m[3]()), createMemo(() => m[2]())];
    let layer = make(start.map(([g]) => g));
    for (const c of layer) effect(() => c());
    for (let i = 1; i < layers; i++) { layer = make(layer); for (const c of layer) effect(() => c()); }
    flush();
    start[0][1](4); start[1][1](3); start[2][1](2); start[3][1](1);
    flush();
    for (const c of layer) saw(c());
  })); },
  create: (n) => { reset(); return timed(() => inRoot(() => {
    let s = 0;
    for (let i = 0; i < n; i++) { const [g] = createSignal(i); const m = createMemo(() => g() * 2); s += m(); }
    saw(s);
  })); },
};

// ---------------------------------------------------------------- run
const cases = [
  ['avoidable_propagation', 1000], ['broad_propagation', 100], ['deep_propagation', 200], ['diamond', 1000],
  ['mux', 20], ['repeated_observers', 1000], ['triangle', 500], ['unstable', 500],
  ['cellx', 1000], ['cellx', 2500], ['cellx', 5000], ['create', 10000],
];
const median = (xs) => { const s = [...xs].sort((a, b) => a - b); return s[s.length >> 1]; };
const MASK = 2 ** 52;
const norm = (x) => ((x % MASK) + MASK) % MASK;
const rows = [];
for (const [name, n] of cases) {
  const ours = [], theirs = [];
  let check = null;
  // Warm-up, untimed: V8 compiles Solid's paths (and the wasm module's).
  for (let k = 0; k < WARMUP; k++) { w.reset(); w[name](n); solid[name](n); }
  for (let k = 0; k < SAMPLES; k++) {
    const order = k % 2 ? ['solid', 'planes'] : ['planes', 'solid'];
    for (const who of order) {
      if (who === 'planes') {
        w.reset(); ours.push(w[name](n));
        const c = [w.runs(), w.checksum()];
        check = check ?? {};
        check.planes = c;
      } else {
        theirs.push(solid[name](n));
        check = check ?? {};
        check.solid = [runs, norm(sum)];
      }
    }
    if (check.planes[0] !== check.solid[0] || check.planes[1] !== check.solid[1]) {
      throw new Error(`${name}(${n}): craft_planes ${check.planes} against Solid ${check.solid} (effect runs, checksum)`);
    }
  }
  const [a, b] = [median(ours), median(theirs)];
  rows.push({ case: `${name} (${n})`, 'craft_planes (wasm) ms': a.toFixed(3), 'Solid 2.0 ms': b.toFixed(3), 'Solid / planes': (b / a).toFixed(2), 'effect runs': check.planes[0] });
}
console.table(rows);
