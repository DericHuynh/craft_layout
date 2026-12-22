// Exercise the interactive gallery entry point independently of GPU hardware.
// The production page gets only the web host. Even a failed attachment must
// never create a second canvas, ask for 2D or start the application.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';

const { chromium } = createRequire(import.meta.url)('playwright');
const read = path => readFileSync(new URL(path, import.meta.url), 'utf8');
const entry = read('./www/index.html');
const host = read('../web/craft-canvas.js');
for (const script of [host, read('./www/artifact.html')]) {
  assert.doesNotMatch(script, /getContext\(\s*['"]2d['"]|function createCanvasRenderer\b|function drawLayers\b/);
}

// The fixture exposes the real wasm-bindgen interface. Simulate the cases
// where navigator.gpu is absent, the module lacks the GPU bindings, or the
// binding fails while acquiring an adapter.
const bindings = `
  const memory = new WebAssembly.Memory({ initial: 1 });
  const rects = new Int32Array(memory.buffer, 0, 21);
  rects.set([1, 2, 20, 20, 0, 0, 0, 4, 4, 45, 45, 1, 0, 0, 0, 0, 100, 100, 2, 0, 0]);
  let pending = true;
  export default async function init() {
    if (window.scenario === 'failed-init') throw Error('module failed <img>');
    return {
      memory, craft_start() { calls.start++; }, craft_cursor() { return 0; },
      craft_resize() { if (window.scenario === 'failed-resize') throw Error('resize failed <img>'); },
      craft_frame() { throw Error('unexpected wire frame'); },
      craft_updates() { if (!pending) return 0; pending = false; return 3; },
      craft_updates_ptr() { return 0; },
    };
  }
`;
const gpu = `
  export async function craft_gpu_attach(canvas) {
    calls.attach++;
    window.originalCanvas = canvas;
    if (window.rejectGPU) throw 'no WebGPU adapter <img>';
  }
  export function craft_gpu_frame(now, width, height, scale, force) {
    calls.frames++;
    calls.forced.push(!!force);
    if (window.scenario === 'failed-frame') throw Error('frame failed <img>');
    return window.present;
  }
`;

const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
try {
  const startupErrors = ['failed-import', 'missing-api', 'missing-bindings', 'failed-init', 'failed-attach'];
  const frameErrors = ['failed-frame', 'failed-resize', 'no-surface', 'lost-before-first'];
  for (const scenario of ['available', ...startupErrors, 'delayed', ...frameErrors]) {
    const page = await browser.newPage();
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.addInitScript(scenario => {
      window.calls = { attach: 0, start: 0, frames: 0, contexts: [], forced: [] };
      window.scenario = scenario;
      window.present = scenario === 'available';
      // Isolate a throw from RAF from the independently tested resize path.
      if (scenario === 'failed-frame') window.ResizeObserver = class { observe() {} disconnect() {} };
      window.rejectGPU = scenario === 'failed-attach';
      Object.defineProperty(navigator, 'gpu', { value: scenario === 'missing-api' ? undefined : {} });
      const lost = new Promise(resolve => { window.loseDevice = resolve; });
      for (const kind of [HTMLCanvasElement, OffscreenCanvas]) {
        const get = kind.prototype.getContext;
        kind.prototype.getContext = function(type, ...args) {
          calls.contexts.push(type);
          if (type === 'webgpu') return { getConfiguration: () => ({ device: { lost } }) };
          return get.call(this, type, ...args);
        };
      }
    }, scenario);
    const requests = new Set();
    await page.route('**/*', route => {
      const path = new URL(route.request().url()).pathname;
      requests.add(path);
      if (path === '/') return route.fulfill({ contentType: 'text/html', body: entry });
      if (path === '/craft-canvas.js') return route.fulfill({ contentType: 'text/javascript', body: host });
      if (scenario === 'failed-import' && path === '/craft_ui_gallery.js') return route.fulfill({ status: 404 });
      if (path === '/craft_ui_gallery.js') return route.fulfill({ contentType: 'text/javascript', body: bindings + (scenario === 'missing-bindings' ? '' : gpu) });
      return route.fulfill({ status: 404 });
    });
    await page.goto('http://localhost/?renderer=2d&headless=1&flash');
    const status = page.locator('#status');
    if (scenario === 'available') {
      await page.waitForFunction(() => window.craft && calls.frames > 0);
      assert.equal(await page.evaluate(() => craft.renderer), 'webgpu');
      assert.equal(await status.isHidden(), true);
      const stats = await page.evaluate(() => craft.flashStats());
      assert.deepEqual([stats.paint, stats.layout, stats.full, stats.drawnArea], [1, 1, 1, null]);
      assert.equal(await page.locator('canvas').count(), 1);
      await page.evaluate(() => craft.tick(performance.now() + 1000));
      assert.equal(await page.locator('body > [aria-hidden="true"]').count(), 0);
      const refused = await page.evaluate(async () => {
        const { run, createCanvasRenderer, drawFrame, drawLayers } = await import('/craft-canvas.js');
        if (createCanvasRenderer || drawFrame || drawLayers) return false;
        for (const opts of [{}, { manual: true }, { headless: true }, { gpu: {}, headless() {} }]) {
          try { await run(originalCanvas, {}, opts); return false; }
          catch (error) { if (!(error instanceof TypeError)) return false; }
        }
        return true;
      });
      assert.equal(refused, true);
      const outcome = await page.evaluate(async () => {
        const waiting = [craft.capture(), craft.settled()];
        loseDevice();
        return (await Promise.allSettled(waiting)).map(item => item.reason?.message);
      });
      assert.equal(outcome.length, 2);
      for (const message of outcome) assert.match(message, /device was lost/);
      await page.getByRole('alert').waitFor();
      assert.match(await status.innerText(), /device was lost/);
      assert.equal(await page.evaluate(() => craft.tick(performance.now())), 0);
    } else if (scenario === 'delayed') {
      await page.waitForFunction(() => window.craft && calls.frames > 0);
      await page.getByRole('status').waitFor();
      assert.equal(await status.isVisible(), true);
      const result = await page.evaluate(async () => {
        const now = performance.now() + 1000;
        const status = document.querySelector('#status');
        let settled = false, captured = false;
        craft.settled().then(() => { settled = true; });
        craft.tick(now);
        // A retry must force a repaint even without a capture request.
        const retry = calls.forced.at(-1);
        craft.capture().then(() => { captured = true; });
        craft.tick(now + 600);
        const attempts = calls.frames;
        // No further full redraw on every tick of a stalled surface.
        craft.tick(now + 601);
        craft.tick(now + 602);
        await Promise.resolve();
        const before = [status.hidden, captured, settled, craft.frames(), calls.frames - attempts];
        window.present = true;
        craft.tick(now + 1600);
        await Promise.resolve();
        const first = [status.hidden, captured, settled, craft.frames(), calls.forced.at(-1)];
        window.present = false; // idle
        craft.tick(now + 1616);
        craft.tick(now + 1632);
        await Promise.resolve();
        return { retry, before, first, idle: [settled, calls.forced.at(-1)] };
      });
      assert.equal(result.retry, true);
      assert.deepEqual(result.before, [false, false, false, 0, 0]);
      assert.deepEqual(result.first, [true, true, false, 1, true]);
      assert.deepEqual(result.idle, [true, false]);
    } else if (frameErrors.includes(scenario)) {
      if (scenario === 'lost-before-first' || scenario === 'no-surface') {
        await page.waitForFunction(() => window.craft && calls.frames > 0);
        assert.equal(await status.isVisible(), true);
        const outcome = await page.evaluate(async () => {
          const waiting = Promise.allSettled([craft.capture(), craft.settled()]);
          if (window.scenario === 'lost-before-first') loseDevice();
          else for (let i = 1; i <= 16; i++) craft.tick(performance.now() + 1000 * i);
          return (await waiting).map(item => item.reason?.message);
        });
        for (const message of outcome) assert.match(message, /device was lost|No frame could be presented/);
      }
      await page.getByRole('alert').waitFor();
      const message = await status.innerText();
      assert.match(message, /WebGPU/);
      assert.match(message, /device was lost|No frame could be presented|frame failed|resize failed/);
      assert.equal(await status.locator('img').count(), 0);
      assert.equal(await page.locator('canvas').isVisible(), false);
      assert.equal(await page.evaluate(() => { loseDevice(); return craft.tick(performance.now()); }), 0);
      assert.equal(await status.innerText(), message, 'a later device loss must preserve the original error');
    } else {
      await page.getByRole('alert').waitFor();
      assert.match(await status.innerText(), scenario === 'failed-import' ? /Could not load the gallery/ : /WebGPU/);
      assert.equal(await page.locator('canvas').isVisible(), false);
      assert.equal(await page.evaluate(() => !!window.craft), false);
      if (scenario === 'failed-attach') {
        assert.match(await status.innerText(), /hardware acceleration/);
        assert.equal(await status.locator('img').count(), 0);
      }
    }
    const calls = await page.evaluate(() => window.calls);
    const started = !startupErrors.includes(scenario);
    assert.equal(calls.attach, Number(started || scenario === 'failed-attach'));
    if (calls.attach) assert.equal(await page.evaluate(() => originalCanvas === document.querySelector('#app')), true);
    assert.equal(calls.start, Number(started));
    assert.deepEqual(calls.contexts, started ? ['webgpu'] : []);
    assert(!requests.has('/craft-headless.js'));
    assert.deepEqual(errors, []);
    await page.close();
    console.log(scenario, 'passed');
  }
} finally {
  await browser.close();
}
