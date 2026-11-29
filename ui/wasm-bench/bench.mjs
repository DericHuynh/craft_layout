// Time craft_ui frames in wasm under V8. Usage:
//   node bench.mjs a.wasm[=name] b.wasm[=name] ...
// Each module is the output of `wasm-bindgen --target web` (its `_bg.wasm`);
// build one with `./build.sh` (simd128, as browsers run it).
// Builds run alternately; each kind reports its median over the rounds.
import { readFileSync } from 'node:fs';
import { instantiateModule } from '../web/craft-canvas.js';

const builds = process.argv.slice(2).map((arg) => {
  const [path, name] = arg.split('=');
  return { name: name || path, module: new WebAssembly.Module(readFileSync(path)) };
});
const median = (xs) => { const s = [...xs].sort((a, b) => a - b); return s[s.length >> 1]; };
const time = (f) => { const t = performance.now(); f(); return performance.now() - t; };

const cases = [
  { name: 'list 1000', n: 1000, paragraphs: 0, scale: 0, reps: 60 },
  { name: 'list 1000 @1x', n: 1000, paragraphs: 0, scale: 1, reps: 60 },
  { name: 'list 1000 @2x', n: 1000, paragraphs: 0, scale: 2, reps: 60 },
  { name: 'list 1000 @1.5x', n: 1000, paragraphs: 0, scale: 1.5, reps: 60 },
  { name: 'list 10000', n: 10000, paragraphs: 0, scale: 0, reps: 12 },
  { name: 'paragraphs 1000', n: 1000, paragraphs: 1, scale: 0, reps: 30 },
];
const kinds = ['mount', 'click', 'click_full', 'update', 'update_full', 'update_visible', 'update_visible_full', 'resize', 'paint', 'paint+encode'];
const words = {};
const results = {};
for (let round = 0; round < 5; round++) {
  for (const build of (round % 2 ? [...builds].reverse() : builds)) {
    const k = instantiateModule(build.module);
    for (const c of cases) {
      const key = `${c.name}\t${build.name}`;
      const r = (results[key] ??= Object.fromEntries(kinds.map((kind) => [kind, []])));
      r.mount.push(time(() => k.bench_mount(c.n, c.paragraphs, c.scale)));
      for (let i = 0; i < 3; i++) { k.bench_click(); k.bench_update(); }
      const sample = (kind, f) => { const xs = []; for (let i = 0; i < c.reps; i++) xs.push(time(f)); r[kind].push(median(xs)); };
      sample('click', () => k.bench_click());
      sample('click_full', () => k.bench_click_full());
      sample('update', () => k.bench_update());
      sample('update_full', () => k.bench_update_full());
      sample('update_visible', () => k.bench_update_visible());
      sample('update_visible_full', () => k.bench_update_visible_full());
      if (k.bench_update_full) {
        words[key] = ['click', 'click_full', 'update', 'update_full', 'update_visible', 'update_visible_full'].map((kind) => `${kind}=${k['bench_' + kind]()}`).join(' ');
      }
      let w = 0;
      sample('resize', () => k.bench_resize((w++ & 1) ? 1024 : 1000));
      sample('paint', () => k.bench_paint());
      sample('paint+encode', () => k.bench_paint_encode());
    }
  }
}
// Scrolling a list inside a scroll container.
const scrolls = {};
for (let round = 0; round < 5; round++) {
  for (const build of (round % 2 ? [...builds].reverse() : builds)) {
    const k = instantiateModule(build.module);
    for (const n of [1000, 10000]) {
      k.bench_mount_scroll(n, 1);
      for (let i = 0; i < 3; i++) k.bench_scroll();
      const xs = [];
      for (let i = 0; i < (n > 1000 ? 12 : 40); i++) xs.push(time(() => k.bench_scroll()));
      (scrolls[`scroll list ${n}\t${build.name}`] ??= []).push(median(xs));
      scrolls[`words ${n}\t${build.name}`] = [k.bench_scroll()];
    }
  }
}
console.log(['case', 'build', ...kinds.map((k) => k + '_ms')].join('\t'));
for (const [key, r] of Object.entries(results)) {
  console.log([key, ...kinds.map((kind) => median(r[kind]).toFixed(3))].join('\t'));
}
console.log('\nwords per frame (the canvas replays these):');
for (const [key, w] of Object.entries(words)) console.log(`${key}\t${w}`);
console.log('\nscroll frames (median ms; words of the last frame):');
for (const [key, xs] of Object.entries(scrolls)) console.log(`${key}\t${key.startsWith('words') ? xs[0] : median(xs).toFixed(3)}`);
