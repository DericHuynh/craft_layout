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
  const { createSignal, createEffect, createRoot, flush } = await import('solid-js');
  const { ctl: ctlBuf, stats: statsBuf, index } = workerData;
  const ctl = new Int32Array(ctlBuf), stats = new Float64Array(statsBuf);
  parentPort.on('message', ({ lo, hi, work, n }) => {
    createRoot((dispose) => {
      const [x, setX] = createSignal(0);
      for (let i = lo; i < hi; i++) createEffect(() => spin(x() ^ i, work), (v) => { stats[2 * index]++; stats[2 * index + 1] += v; });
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
  const { createSignal, createEffect, createRoot, flush } = await import('solid-js');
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
    async build(cells, work) {
      Atomics.store(ctl, STOP, 0);
      const built = solidWorkers.map((wk) => once(wk, 'built'));
      solidWorkers.forEach((wk, i) => wk.postMessage({ lo: Math.floor(cells * i / THREADS), hi: Math.floor(cells * (i + 1) / THREADS), work, n: THREADS }));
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
  const solidOne = (cells, work) => {
    let runs = 0, sum = 0, setX, dispose;
    createRoot((d) => {
      dispose = d; const [x, s] = createSignal(0); setX = s;
      for (let i = 0; i < cells; i++) createEffect(() => spin(x() ^ i, work), (v) => { runs++; sum += v; });
      flush();
    });
    return {
      run(from, iters) { runs = 0; sum = 0; const t = performance.now(); for (let i = 0; i < iters; i++) { setX(from + i + 1); flush(); } return [performance.now() - t, runs, sum]; },
      dispose,
    };
  };

  const median = (a) => { const s = [...a].sort((x, y) => x - y); return s[s.length >> 1]; };
  const CASES = [[100_000, 10, 10], [10_000, 100, 20], [10_000, 1_000, 4], [1_000, 1_000, 30], [1_000, 100, 200]];
  console.log(`${THREADS} threads, ${SAMPLES} samples; ms per write (median), Solid's time over craft_planes'`);
  console.log(`${'case'.padEnd(26)} ${'planes 1'.padStart(9)} ${'solid 1'.padStart(9)} ${'ratio'.padStart(6)}   ${'planes ' + THREADS}`.padEnd(0) + `${''.padStart(1)}${('solid ' + THREADS).padStart(9)} ${'ratio'.padStart(6)}   ${'planes x'.padStart(8)} ${'solid x'.padStart(8)}`);
  for (const [cells, work, iters] of CASES) {
    const g = w.graph(cells, work);
    const s1 = solidOne(cells, work);
    await solidThreaded.build(cells, work);
    const t = { p1: [], s1: [], pN: [], sN: [] };
    let from = 0;
    const check = (name, runs, sum, ref) => { if (runs !== ref[0] || sum !== ref[1]) throw new Error(`${name}: ${runs} runs, sum ${sum}; planes ${ref}`); };
    for (let k = 0; k < SAMPLES + 2; k++) {
      const keep = k >= 2;
      const order = k % 2 ? ['sN', 'pN', 's1', 'p1'] : ['p1', 's1', 'pN', 'sN'];
      for (const m of order) {
        let ms, runs, sum;
        if (m === 'p1' || m === 'pN') { w.reset(); ms = w.run(g, from, iters, m === 'pN' ? 1 : 0); runs = w.runs(); sum = w.checksum(); }
        else if (m === 's1') [ms, runs, sum] = s1.run(from, iters);
        else [ms, runs, sum] = solidThreaded.run(from, iters);
        // Every sample writes the same values from a graph at the same
        // value, so each side's runs and sum must equal the reference.
        if (k === 2) check(m, runs, sum, [cells * iters, (() => { let s = 0; for (let i = 0; i < iters; i++) for (let c = 0; c < cells; c++) s += spin((from + i + 1) ^ c, work); return s; })()]);
        if (keep) t[m].push(ms / iters);
        from += iters;
      }
    }
    solidThreaded.stop(); s1.dispose(); w.drop_graph(g);
    const [p1, so1, pN, sN] = [median(t.p1), median(t.s1), median(t.pN), median(t.sN)];
    const name = `${cells} cells, ${work} steps`;
    console.log(`${name.padEnd(26)} ${p1.toFixed(3).padStart(9)} ${so1.toFixed(3).padStart(9)} ${(so1 / p1).toFixed(1).padStart(5)}x   ${pN.toFixed(3).padStart(9)} ${sN.toFixed(3).padStart(9)} ${(sN / pN).toFixed(1).padStart(5)}x   ${(p1 / pN).toFixed(2).padStart(7)}x ${(so1 / sN).toFixed(2).padStart(7)}x`);
  }
  process.exit(0);
}
