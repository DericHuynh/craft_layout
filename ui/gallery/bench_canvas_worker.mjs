// Run after gallery/build.sh. Install playwright and pngjs, then run
// node bench_canvas_worker.mjs [path/to/craft_ui_gallery.js] [output-directory].
// This is a controlled sidebar drag, not a replacement for the browser host.
// Only the worker owns WASM and the transferred canvas in the worker runs.
// We wait for each submission before sending the next input. All modes apply
// the same accessibility patches and keep readbacks out of the timed loop.
import { defaultBinding, openHeadlessPage } from './headless_fixture.mjs';
import { createRequire } from 'node:module';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const { PNG } = require('pngjs');
const gallery = process.argv[2] ?? defaultBinding;
const output = process.argv[3] ?? 'worker-results';
mkdirSync(output, { recursive: true });

// Served as a module in both environments. No per-frame pixel buffers
// cross the thread boundary, only pointer samples and semantic updates.
async function start({ canvas, hints, preferences }) {
  const { createCanvasRenderer } = await import('/craft-headless.js');
  const k = await (await import('/craft_ui_gallery.js')).default();
  const attributes = hints ? { alpha: false, desynchronized: true, willReadFrequently: false } : undefined;
  // Count cache misses separately from image draws. The dashboard can be
  // entirely vector content, so a bitmap cache might have no work to do.
  let uploads = 0;
  const renderer = createCanvasRenderer(canvas, {
    ...k,
    craft_image_ptr(id) {
      const ptr = k.craft_image_ptr(id);
      if (ptr) uploads++;
      return ptr;
    },
  }, { composite: true, attributes });
  const context = canvas.getContext('2d').getContextAttributes();
  preferences.forEach((value, code) => k.craft_pref(code, Number(value)));
  const send = (text, apply) => {
    const bytes = new TextEncoder().encode(text);
    const ptr = k.craft_text_buffer(bytes.length);
    new Uint8Array(k.memory.buffer, ptr, bytes.length).set(bytes);
    apply();
  };
  send(navigator.language, k.craft_browser_language);
  send(Intl.DateTimeFormat().resolvedOptions().timeZone, k.craft_browser_time_zone);
  k.craft_wall_time(1700000000000);
  k.craft_start(canvas.width, canvas.height);
  k.craft_pixel_scale(1);
  let reset = 1;
  function step({ now, events }) {
    const begin = performance.now();
    for (const [type, x, y] of events) k.craft_pointer(type, x, y, 0, 0);
    k.craft_wall_time(1700000000000 + now);
    const len = k.craft_frame(now);
    const frame = performance.now();
    if (len) renderer.draw(k.craft_frame_ptr(), len, 1);
    const drawn = performance.now();
    const size = len ? k.craft_a11y_patch(reset) : 0;
    const bytes = size ? new Uint8Array(k.memory.buffer, k.craft_a11y_ptr(), size).slice() : null;
    if (size) reset = 0;
    const end = performance.now();
    const count = uploads;
    uploads = 0;
    return { bytes, uploads: count, drew: !!len, wasm: frame - begin, draw: drawn - frame, service: end - begin };
  }
  return { context, step };
}

async function inWorker() {
  let step;
  self.onmessage = async ({ data }) => {
    try {
      if (data.canvas) {
        const engine = await start(data);
        step = engine.step;
        postMessage({ context: engine.context });
      } else {
        const result = step(data);
        postMessage(result, result.bytes ? [result.bytes.buffer] : []);
      }
    } catch (error) {
      postMessage({ error: error.stack || String(error) });
    }
  };
}

async function drag({ threaded, hints, frames }) {
  const { applyAccessibility } = await import('/craft-canvas.js');
  const canvas = document.querySelector('canvas');
  const layer = document.querySelector('[role=application]');
  const worker = threaded ? new Worker('/engine.js', { type: 'module' }) : null;
  const request = (message, transfer = []) => new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(Error('worker timed out')), 30000);
    worker.onerror = e => { clearTimeout(timer); reject(Error(e.message)); };
    worker.onmessage = ({ data }) => {
      clearTimeout(timer);
      if (data.error) reject(Error(data.error));
      else resolve(data);
    };
    worker.postMessage(message, transfer);
  });
  const view = worker ? canvas.transferControlToOffscreen() : canvas;
  const init = { canvas: view, hints, preferences: [false, false, false, false, false, false, true] };
  const engine = worker ? await request(init, [view]) : await (await import('/engine.js')).start(init);
  const decoder = new TextDecoder();
  const raf = () => new Promise(resolve => requestAnimationFrame(resolve));
  let now = 1000, previous = 0, allUploads = 0;
  async function tick(events, dt = 1000 / 120) {
    const input = { now: now += dt, events };
    const t = performance.now();
    const pending = worker ? request(input) : engine.step(input);
    const sent = performance.now();
    const { bytes, ...stats } = await pending;
    const received = performance.now();
    allUploads += stats.uploads;
    if (bytes) applyAccessibility(layer, JSON.parse(decoder.decode(bytes)), () => {}, canvas);
    const done = performance.now();
    const interval = t - previous;
    previous = t;
    return { ...stats, main: sent - t + (done - received), elapsed: done - t, interval };
  }
  for (let i = 0; i < 8; i++) await tick([], 100);
  function grip() {
    const item = [...layer.querySelectorAll('[role=separator]')].find(el => el.getBoundingClientRect().height > 240);
    if (!item) throw Error('Missing sidebar handle');
    return item.getBoundingClientRect();
  }
  const rect = grip();
  const x = rect.left + rect.width / 2, y = rect.top + rect.height / 2;
  const rows = [];
  await tick([[1, x, y], [0, x - 32, y]], 10);
  const move = async position => {
    await raf();
    return tick([[0, x + position, y]]);
  };
  const verify = position => {
    const box = grip();
    if (Math.abs(box.left + box.width / 2 - x - position) > 1) throw Error('Stale handle');
  };
  for (let i = 1; i <= 120 + frames; i++) {
    const pos = Math.min(i % 120, 120 - i % 120) - 32;
    const row = await move(pos);
    if (!row.drew) throw Error('No frame for drag');
    if (i > 120) rows.push(row);
    if (i % 30 === 0) verify(pos);
  }
  window.checkPosition = async pos => {
    await move(pos);
    verify(pos);
    await raf();
    await raf();
  };
  return { context: engine.context, allUploads, rows };
}

const html = `<!doctype html>
<style>
  * { margin: 0 }
  canvas { display: block }
  div[role=application] { position: absolute; left: 0; top: 0; width: 0; height: 0; user-select: none }
</style>
<canvas width="1280" height="820" tabindex="0"></canvas><div role="application"></div>`;
const scripts = { '/engine.js': 'export ' + start + '\nif(typeof document==="undefined") (' + inWorker + ')();' };
const headers = { 'Cross-Origin-Opener-Policy': 'same-origin', 'Cross-Origin-Embedder-Policy': 'require-corp' };
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const references = new Map();
try {
  const { gpu } = await (await browser.newBrowserCDPSession()).send('SystemInfo.getInfo');
  const machine = { browser: browser.version(), features: gpu.featureStatus, gpu: gpu.devices[0].deviceString };
  console.log(machine);
  const frames = Number(process.env.FRAMES || 120);
  if (!Number.isInteger(frames) || frames < 1) throw Error('FRAMES must be a positive integer');
  const modes = ['main', 'worker', 'worker-hints', 'main-hints'];
  if (process.env.REVERSE === '1') modes.reverse();
  for (const mode of modes) {
    const page = await browser.newPage({ viewport: { width: 1280, height: 820 }, deviceScaleFactor: 1 });
    await openHeadlessPage(page, html, { binding: gallery, scripts, headers });
    const result = await page.evaluate(drag, { threaded: mode.startsWith('worker'), hints: mode.endsWith('hints'), frames });
    const stats = {};
    for (const key of ['wasm', 'draw', 'service', 'main', 'elapsed', 'interval']) {
      const values = result.rows.map(r => r[key]).sort((a,b) => a - b);
      stats[key] = [.5, .95, .99].map(q => +values[Math.ceil(frames*q)-1].toFixed(3));
    }
    const pixels = [];
    for (const pos of [-25, 0, 28, -32]) {
      await page.evaluate(p => window.checkPosition(p), pos);
      const png = await page.screenshot();
      if (pos === 0) writeFileSync(join(output, mode + '.png'), png);
      const { data } = PNG.sync.read(png);
      if (!references.has(pos)) references.set(pos, data);
      const ref = references.get(pos);
      let max = 0, changes = 0;
      for (let j = 0; j < data.length; j++) {
        const diff = Math.abs(ref[j] - data[j]);
        if (diff) changes++;
        max = Math.max(max, diff);
      }
      pixels.push({ pos, max, changes });
    }
    console.log(mode, result.context, stats, pixels, { uploads: result.allUploads, reference: modes[0] });
    writeFileSync(join(output, mode + '.json'), JSON.stringify({ machine, ...result, stats, pixels, reference: modes[0] }));
    if (pixels.some(p => p.max > 1)) process.exitCode = 1;
    await page.close();
  }
} finally {
  await browser.close();
}
