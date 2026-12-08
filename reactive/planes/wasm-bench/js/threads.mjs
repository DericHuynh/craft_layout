// craft_planes on a rayon pool of THREADS Web Workers (wasm threads: one
// shared memory, built by ../threads/build.sh) against SolidJS 2.0 on as
// many worker_threads, and both on one thread. The workload: CELLS effects
// over one input, effect i computing WORK steps of a 32-bit LCG from
// x ^ i; each write is delivered before the next. Solid's workers each own
// an equal share of the effects (a graph apiece: Solid's graph is one
// thread's), woken per write through a SharedArrayBuffer (Atomics.wait /
// notify), the main thread waiting for all; craft_planes' main thread
// waits on its pool the same way (`flush_in`). Effect runs and the sum of
// the values seen must match. Run: node --conditions=browser threads.mjs
import { readFileSync } from 'node:fs';
import { Worker, isMainThread, parentPort, workerData } from 'node:worker_threads';

const spin = (seed, work) => { let a = seed >>> 0; for (let k = 0; k < work; k++) a = (Math.imul(a, 1664525) + 1013904223) >>> 0; return a; };

// The DAG's reads (the same as `dag_reads` in ../threads/src/lib.rs):
// inputs are ids 0..inputs, cell (l, i) is inputs + l * width + i.
const dagReads = ({ layers, width, inputs, seed }) => {
  let st = seed >>> 0;
  const next = () => { st ^= st << 13; st >>>= 0; st ^= st >>> 17; st ^= st << 5; st >>>= 0; return st; };
  const cell = (l, i) => inputs + l * width + i;
  const out = [];
  for (let l = 0; l < layers; l++) for (let i = 0; i < width; i++) {
    const a = l === 0 ? next() % inputs : cell(l - 1, next() % width);
    let b = -1; if (l > 1) { const ll = next() % (l - 1); b = cell(ll, next() % width); }
    const lat = i > 0 ? cell(l, next() % i) : -1;
    const pick = () => { if (l === 0) return next() % inputs; const ll = next() % l; return cell(ll, next() % width); };
    const c1 = pick(), c2 = pick();
    out.push({ a, b, lat, c1, c2 });
  }
  return out;
};
const rotl = (v, r) => ((v << r) | (v >>> (32 - r))) >>> 0;
// A cell's value from its reads' (`get`).
const dagCell = (id, rd, get, work) => {
  const va = get(rd.a);
  let v = (va ^ id) >>> 0;
  if (rd.b >= 0) v = (v ^ rotl(get(rd.b), 7)) >>> 0;
  if (rd.lat >= 0) v = (v ^ rotl(get(rd.lat), 13)) >>> 0;
  v = (v ^ rotl(va & 1 ? get(rd.c1) : get(rd.c2), 21)) >>> 0;
  return spin(v, work);
};
// Every cell's value, inputs at `xs`, no reactivity.
const dagEval = (shape, reads, xs) => {
  const vals = new Uint32Array(shape.inputs + reads.length);
  vals.set(xs);
  const get = (k) => vals[k];
  for (let k = 0; k < reads.length; k++) vals[shape.inputs + k] = dagCell(shape.inputs + k, reads[k], get, shape.work);
  return vals;
};

// A graph's share, units lo..hi (effects, or chains), in Solid: what the
// effects see goes to `see`.
const build = (solid, shape, lo, hi, see) => {
  const { kind, work, depth } = shape;
  const { createSignal, createMemo, createEffect } = solid;
  if (kind === 'dag') {
    // The whole graph; effects on the last layer's lo..hi.
    const sigs = Array.from({ length: shape.inputs }, () => createSignal(0));
    const all = sigs.map(([g]) => g);
    const reads = dagReads(shape);
    reads.forEach((rd, k) => { const id = shape.inputs + k; all.push(createMemo(() => dagCell(id, rd, (j) => all[j](), work))); });
    const base = shape.inputs + (shape.layers - 1) * shape.width;
    for (let i = lo; i < hi; i++) { const d = all[base + i]; createEffect(() => d(), see); }
    return (v) => sigs[v % shape.inputs][1](v);
  }
  const [x, setX] = createSignal(0);
  for (let u = lo; u < hi; u++) {
    if (kind === 'effects') { createEffect(() => spin(x() ^ u, work), see); continue; }
    const first = u * depth;
    let prev = createMemo(() => spin(x() ^ first, work));
    for (let k = 1; k < depth; k++) { const p = prev, seed = first + k; prev = createMemo(() => spin(p() ^ seed, work)); }
    const last = prev;
    createEffect(() => last(), see);
  }
  return setX;
};
// What the effects see over `iters` writes from `from`: runs and sum.
const reference = ({ kind, units, work, depth }, from, iters) => {
  let sum = 0;
  for (let i = 0; i < iters; i++) for (let u = 0; u < units; u++) {
    const x = from + i + 1;
    if (kind === 'effects') { sum += spin(x ^ u, work); continue; }
    let v = spin(x ^ (u * depth), work);
    for (let k = 1; k < depth; k++) v = spin(v ^ (u * depth + k), work);
    sum += v;
  }
  return [units * iters, sum];
};

// Control words: [0] generation, [1] workers done, [2] value, [3] stop.
const GEN = 0, DONE = 1, VALUE = 2, STOP = 3;

if (!isMainThread && workerData.role === 'planes') {
  const { module, memory, builder, stack, tls } = workerData;
  const { exports: w } = new WebAssembly.Instance(module, { env: { memory, now: () => performance.now(), spawn: () => { throw new Error('a worker spawned'); } } });
  w.__stack_pointer.value = stack;
  w.__wasm_init_tls(tls);
  parentPort.postMessage('ready');
  w.worker_entry(builder);
} else if (!isMainThread && workerData.role === 'solid') {
  const solid = await import('solid-js');
  const { createRoot, flush } = solid;
  const { ctl: ctlBuf, stats: statsBuf, index } = workerData;
  const ctl = new Int32Array(ctlBuf), stats = new Float64Array(statsBuf);
  parentPort.on('message', ({ shape, lo, hi, n }) => {
    createRoot((dispose) => {
      const setX = build(solid, shape, lo, hi, (v) => { stats[2 * index]++; stats[2 * index + 1] += v; });
      flush();
      let gen = Atomics.load(ctl, GEN);
      parentPort.postMessage('built');
      for (;;) {
        Atomics.wait(ctl, GEN, gen);
        gen = Atomics.load(ctl, GEN);
        if (Atomics.load(ctl, STOP)) break;
        setX(Atomics.load(ctl, VALUE)); flush();
        if (Atomics.add(ctl, DONE, 1) === n - 1) Atomics.notify(ctl, DONE);
      }
      dispose();
    });
    if (Atomics.add(ctl, DONE, 1) === n - 1) Atomics.notify(ctl, DONE);
  });
} else {
  const THREADS = Number(process.env.THREADS ?? 6);
  const SAMPLES = Number(process.env.SAMPLES ?? 15);
  const solid = await import('solid-js');
  const { createRoot, flush } = solid;
  const once = (worker, msg) => new Promise((r) => worker.once('message', (m) => m === msg && r()));

  // ------------------------------------------------ craft_planes, threaded
  const module = await WebAssembly.compile(readFileSync(new URL('../threads/target/wasm32-unknown-unknown/release/craft_planes_wasm_threads.wasm', import.meta.url)));
  const memory = new WebAssembly.Memory({ initial: 1024, maximum: 32768, shared: true });
  const ready = [], planesWorkers = [];
  let w;
  const spawn = (builder) => {
    const STACK = 2 << 20;
    const stack = w.alloc(STACK, 16) + STACK;
    const tls = w.alloc(w.__tls_size.value, w.__tls_align.value);
    const worker = new Worker(new URL(import.meta.url), { workerData: { role: 'planes', module, memory, builder, stack, tls } });
    planesWorkers.push(worker); ready.push(once(worker, 'ready'));
  };
  ({ exports: w } = new WebAssembly.Instance(module, { env: { memory, now: () => performance.now(), spawn } }));
  w.make_pool(THREADS);
  await Promise.all(ready);

  // ---------------------------------------------- Solid, THREADS workers
  const ctlBuf = new SharedArrayBuffer(16), statsBuf = new SharedArrayBuffer(16 * THREADS);
  const ctl = new Int32Array(ctlBuf), stats = new Float64Array(statsBuf);
  const solidWorkers = Array.from({ length: THREADS }, (_, index) => new Worker(new URL(import.meta.url), { workerData: { role: 'solid', ctl: ctlBuf, stats: statsBuf, index } }));
  const waitDone = () => { let d; while ((d = Atomics.load(ctl, DONE)) !== THREADS) Atomics.wait(ctl, DONE, d); };
  const solidStats = () => { let r = 0, s = 0; for (let i = 0; i < THREADS; i++) { r += stats[2 * i]; s += stats[2 * i + 1]; } return [r, s]; };
  const solidThreaded = {
    async build(shape) {
      Atomics.store(ctl, STOP, 0);
      const built = solidWorkers.map((wk) => once(wk, 'built'));
      solidWorkers.forEach((wk, i) => wk.postMessage({ shape, lo: Math.floor(shape.units * i / THREADS), hi: Math.floor(shape.units * (i + 1) / THREADS), n: THREADS }));
      await Promise.all(built);
    },
    run(from, iters) {
      stats.fill(0);
      const t = performance.now();
      for (let i = 0; i < iters; i++) {
        Atomics.store(ctl, VALUE, from + i + 1); Atomics.store(ctl, DONE, 0);
        Atomics.add(ctl, GEN, 1); Atomics.notify(ctl, GEN);
        waitDone();
      }
      return [performance.now() - t, ...solidStats()];
    },
    stop() { Atomics.store(ctl, STOP, 1); Atomics.store(ctl, DONE, 0); Atomics.add(ctl, GEN, 1); Atomics.notify(ctl, GEN); waitDone(); },
  };

  // ------------------------------------------------- Solid, one thread
  const solidOne = (shape) => {
    let runs = 0, sum = 0, setX, dispose;
    createRoot((d) => {
      dispose = d;
      setX = build(solid, shape, 0, shape.units, (v) => { runs++; sum += v; });
      flush();
    });
    return {
      run(from, iters) { runs = 0; sum = 0; const t = performance.now(); for (let i = 0; i < iters; i++) { setX(from + i + 1); flush(); } return [performance.now() - t, runs, sum]; },
      dispose,
    };
  };

  const median = (a) => { const s = [...a].sort((x, y) => x - y); return s[s.length >> 1]; };
  const effects = (units, work, iters) => ({ kind: 'effects', units, work, depth: 1, iters, name: `${units} effects, ${work} steps` });
  const dag = (layers, width, work, iters) => ({ kind: 'dag', units: width, layers, width, inputs: 8, seed: 12345, work, iters, name: `dag ${layers}x${width}, ${work} steps` });
  const chains = (units, depth, work, iters) => ({ kind: 'chains', units, depth, work, iters, name: `${units} chains of ${depth}, ${work} steps` });
  const SETS = {
    effects: [effects(100_000, 10, 10), effects(10_000, 100, 20), effects(10_000, 1_000, 4), effects(1_000, 1_000, 30), effects(1_000, 100, 200)],
    dag: [dag(50, 2_000, 100, 4), dag(200, 500, 100, 4), dag(1_000, 100, 100, 4), dag(20, 500, 1_000, 10)],
    chains: [chains(100, 1_000, 1_000, 2), chains(1_000, 1_000, 100, 2), chains(100_000, 10, 100, 2), chains(10_000, 100, 100, 2)],
  };
  const CASES = (process.env.SET ?? 'effects,chains,dag').split(',').flatMap((k) => SETS[k]);
  console.log(`${THREADS} threads, ${SAMPLES} samples; ms per write (median), Solid's time over craft_planes'`);
  console.log(`${'case'.padEnd(34)} ${'planes 1'.padStart(9)} ${'solid 1'.padStart(9)} ${'ratio'.padStart(6)}   ${('planes ' + THREADS).padStart(9)} ${('solid ' + THREADS).padStart(9)} ${'ratio'.padStart(6)}   ${'planes x'.padStart(8)} ${'solid x'.padStart(8)}`);
  for (const shape of CASES) {
    const { kind, units, depth, work, iters } = shape;
    const g = kind === 'effects' ? w.graph(units, work) : kind === 'chains' ? w.chains(units, depth, work) : w.dag(shape.layers, shape.width, shape.inputs, work, shape.seed);
    const pRun = kind === 'dag' ? w.run_dag : w.run, pDrop = kind === 'dag' ? w.drop_dag : w.drop_graph;
    // The DAG's reference: each graph's inputs (planes' two modes share one).
    const reads = kind === 'dag' ? dagReads(shape) : null;
    const states = { p: new Uint32Array(shape.inputs ?? 1), s1: new Uint32Array(shape.inputs ?? 1), sN: new Uint32Array(shape.inputs ?? 1) };
    const dagReference = (xs, from, iters) => {
      xs = xs.slice();
      const base = shape.inputs + (shape.layers - 1) * shape.width;
      let prev = dagEval(shape, reads, xs).subarray(base), runs = 0, sum = 0;
      for (let i = 0; i < iters; i++) {
        const v = from + i + 1; xs[v % shape.inputs] = v;
        const now = dagEval(shape, reads, xs).subarray(base);
        for (let j = 0; j < shape.width; j++) if (now[j] !== prev[j]) { runs++; sum += now[j]; }
        prev = now;
      }
      return [runs, sum];
    };
    const s1 = solidOne(shape);
    await solidThreaded.build(shape);
    const t = { p1: [], s1: [], pN: [], sN: [] };
    let from = 0;
    const check = (name, runs, sum, ref) => { if (runs !== ref[0] || sum !== ref[1]) throw new Error(`${name}: ${runs} runs, sum ${sum}; planes ${ref}`); };
    for (let k = 0; k < SAMPLES + 2; k++) {
      const keep = k >= 2;
      const order = k % 2 ? ['sN', 'pN', 's1', 'p1'] : ['p1', 's1', 'pN', 'sN'];
      for (const m of order) {
        let ms, runs, sum;
        const key = m[0] === 'p' ? 'p' : m;
        const ref = k === 2 ? (kind === 'dag' ? dagReference(states[key], from, iters) : reference(shape, from, iters)) : null;
        if (m === 'p1' || m === 'pN') { w.reset(); ms = pRun(g, from, iters, m === 'pN' ? 1 : 0); runs = w.runs(); sum = w.checksum(); }
        else if (m === 's1') [ms, runs, sum] = s1.run(from, iters);
        else [ms, runs, sum] = solidThreaded.run(from, iters);
        // Every sample writes the same values from a graph at the same
        // value, so each side's runs and sum must equal the reference.
        if (ref) check(m, runs, sum, ref);
        if (kind === 'dag') for (let i = 0; i < iters; i++) { const v = from + i + 1; states[key][v % shape.inputs] = v; }
        if (keep) t[m].push(ms / iters);
        from += iters;
      }
    }
    solidThreaded.stop(); s1.dispose(); pDrop(g);
    const [p1, so1, pN, sN] = [median(t.p1), median(t.s1), median(t.pN), median(t.sN)];
    console.log(`${shape.name.padEnd(34)} ${p1.toFixed(3).padStart(9)} ${so1.toFixed(3).padStart(9)} ${(so1 / p1).toFixed(1).padStart(5)}x   ${pN.toFixed(3).padStart(9)} ${sN.toFixed(3).padStart(9)} ${(sN / pN).toFixed(1).padStart(5)}x   ${(p1 / pN).toFixed(2).padStart(7)}x ${(so1 / sN).toFixed(2).padStart(7)}x`);
  }
  process.exit(0);
}
