// Check the Canvas 2D host's root pixels when the first layer enters and
// the last layer leaves. Run with Playwright and Chromium installed.
import assert from 'node:assert/strict';
import { openHeadlessPage } from './headless_fixture.mjs';
import { createRequire } from 'node:module';

const { chromium } = createRequire(import.meta.url)('playwright');
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
try {
  const page = await browser.newPage({ viewport: { width: 80, height: 80 } });
  await openHeadlessPage(page, '<canvas style="width:40px;height:40px" tabindex="0"></canvas>');
  const frames = await page.evaluate(async () => {
    const { run } = await import('./craft-canvas.js');
    const { createCanvasRenderer } = await import('./craft-headless.js');
    const canvas = document.querySelector('canvas');
    const memory = new WebAssembly.Memory({ initial: 1 });
    const words = new Uint32Array(memory.buffer);
    const layerOffset = 256;
    const noop = () => {};
    let frameLength = 0, layerLength = 0;
    const app = await run(canvas, {
      memory, craft_start: noop, craft_resize: noop, craft_repaint_all: noop,
      craft_compositing: noop, craft_cursor: () => 0,
      craft_frame: () => frameLength, craft_frame_ptr: () => 0,
      craft_layers_len: () => layerLength, craft_layers_ptr: () => 4 * layerOffset,
    }, { headless: createCanvasRenderer, manual: true, composite: true });
    const view = canvas.getContext('2d');
    const drawImage = view.drawImage.bind(view);
    let copies = 0;
    view.drawImage = (...args) => { copies++; drawImage(...args); };

    const blue = 0x0000ffff, yellow = 0xffff00ff, red = 0xff0000ff;
    const whole = [0, 0, 40, 40], right = [20, 0, 40, 40], overlay = [8, 8, 32, 32];
    const damage = (color, rect, full = false) => [1, color, Number(full), 1, ...rect, 0];
    const idle = [1, blue, 0, 0];
    const noLayers = (rect, retired = []) => [0, retired.length, ...retired, 1, ...rect];
    const alphaOne = 0x3f800000;
    const solid = [1, 7, 0, 0, 0, ...overlay, 1, alphaOne, red, ...overlay, 0, 0, 0, 0, 1, ...overlay];
    const pixel = (x, y) => [...view.getImageData(x, y, 1, 1).data];
    let now = performance.now();
    const paint = (frame, layers) => {
      words.set(frame);
      words.set(layers, layerOffset);
      frameLength = frame.length;
      layerLength = layers.length;
      app.tick(now += 16);
      return { copies, pixels: [pixel(12, 18), pixel(28, 18), pixel(36, 18)] };
    };
    return [
      paint(damage(blue, whole, true), noLayers(whole)),
      paint(damage(yellow, right), noLayers(right)),
      paint(idle, solid),
      paint(idle, noLayers(overlay, [7])),
      paint(damage(blue, right), noLayers(right)),
    ];
  });

  const blue = [0, 0, 255, 255], yellow = [255, 255, 0, 255], red = [255, 0, 0, 255];
  assert.deepEqual(frames, [
    { copies: 0, pixels: [blue, blue, blue] },
    { copies: 0, pixels: [blue, yellow, yellow] },
    { copies: 1, pixels: [red, red, yellow] },
    { copies: 2, pixels: [blue, yellow, yellow] },
    { copies: 2, pixels: [blue, blue, blue] },
  ]);
  console.log('Root-only frames avoid a copy and preserve pixels across layer transitions.');
} finally {
  await browser.close();
}
