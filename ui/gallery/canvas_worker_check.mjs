// Real module worker and a transferred canvas, with a small Wasm memory
// fixture. Run with Playwright and CHROMIUM_PATH set to Chromium.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';

const { chromium } = createRequire(import.meta.url)('playwright');
const host = readFileSync(new URL('../web/craft-headless.js', import.meta.url));

// This function runs entirely in the worker. The view, the retained tile
// and the temporary image uploads must all have independent lifetimes.
function exercise(canvas, createCanvasRenderer) {
  const memory = new WebAssembly.Memory({ initial: 1 });
  const words = new Uint32Array(memory.buffer);
  const layerOffset = 256;
  const pixelPtr = id => 4096 + 4 * id;
  const writeImage = (id, color) => new Uint8Array(memory.buffer, pixelPtr(id), 4).set(color);
  const versions = [0, 1, 1], reads = [], uploads = [], closed = [];
  const transfer = OffscreenCanvas.prototype.transferToImageBitmap;
  OffscreenCanvas.prototype.transferToImageBitmap = function () {
    const bitmap = transfer.call(this);
    uploads.push(bitmap);
    return bitmap;
  };
  const close = ImageBitmap.prototype.close;
  ImageBitmap.prototype.close = function () {
    closed.push(uploads.indexOf(this));
    close.call(this);
  };
  let composite = false, layerLength = 0;
  const renderer = createCanvasRenderer(canvas, {
    memory, craft_compositing: value => { composite = value; },
    craft_layers_ptr: () => 4 * layerOffset, craft_layers_len: () => layerLength,
    craft_image_size: () => (1 << 16) | 1,
    craft_image_version: id => versions[id],
    craft_image_ptr: id => { reads.push(id); return pixelPtr(id); },
  }, { composite: true });
  const view = canvas.getContext('2d');
  const whole = [0, 0, 48, 16], blue = 0x0000ffff;
  const float = value => new Uint32Array(new Float32Array([value]).buffer)[0];
  const image = id => [12, 0, 0, float(8), float(8), float(1), id];
  // At 2x scale each logical 8px image covers exactly one third of the view.
  const root = [1, blue, 1, 1, ...whole, 7, ...image(1)];
  const idle = [1, blue, 0, 0];
  const tile = [1, 0, 0, 1, 0, 0, 256, 256, 7, ...image(2)];
  const noLayers = (retired = []) => [0, retired.length, ...retired, 1, ...whole];
  const layer = (x, raster = []) => [
    1, 7, 0, x, 0, x, 0, x + 16, 16, 0, float(1), 0,
    0, 1, 0, 0, raster.length, ...raster, 0, 1, ...whole,
  ];
  const frames = [];
  function paint(frame, layers) {
    words.set(frame);
    words.set(layers, layerOffset);
    layerLength = layers.length;
    renderer.draw(0, frame.length, 2);
    const pixels = [8, 24, 40].map(x => [...view.getImageData(x, 8, 1, 1).data]);
    frames.push({ pixels, widths: uploads.map(bitmap => bitmap.width) });
  }

  writeImage(1, [255, 0, 0, 255]);
  writeImage(2, [0, 255, 0, 255]);
  paint(root, noLayers());
  paint(idle, layer(16, tile));
  // Edit the backing bytes without publishing new versions. Replaying
  // both IMAGE commands must still draw the two original bitmaps.
  writeImage(1, [255, 255, 0, 255]);
  writeImage(2, [0, 255, 255, 255]);
  paint(root, layer(16, tile));
  versions[1]++;
  paint(root, layer(32)); // Move the existing tile without repainting it.
  versions[2]++;
  paint(idle, layer(32, tile));
  paint(idle, noLayers([7]));
  return { composite, frames, reads, closed };
}

const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
try {
  const context = await browser.newContext();
  const script = `import {createCanvasRenderer} from './craft-headless.js';
    self.onmessage = e => self.postMessage((${exercise.toString()})(e.data, createCanvasRenderer));`;
  await context.route('**/*', route => {
    const path = new URL(route.request().url()).pathname;
    if (path === '/worker.js') return route.fulfill({ contentType: 'text/javascript', body: script });
    if (path === '/craft-headless.js') return route.fulfill({ contentType: 'text/javascript', body: host });
    return route.fulfill({ contentType: 'text/html', body: '<canvas width="48" height="16"></canvas>' });
  });
  const page = await context.newPage();
  await page.goto('http://localhost/');
  const result = await page.evaluate(async () => {
    const worker = new Worker('/worker.js', { type: 'module' });
    try {
      const canvas = document.querySelector('canvas').transferControlToOffscreen();
      return await new Promise((resolve, reject) => {
        worker.onerror = e => reject(Error(e.message));
        worker.onmessage = e => resolve(e.data);
        worker.postMessage(canvas, [canvas]);
      });
    } finally {
      worker.terminate();
    }
  });
  const blue = [0, 0, 255, 255], red = [255, 0, 0, 255], green = [0, 255, 0, 255];
  const yellow = [255, 255, 0, 255], cyan = [0, 255, 255, 255];
  // ImageBitmap.width falls to zero on close. Only a newer version of
  // that image should close it, never a replay, tile move or retirement.
  assert.deepEqual(result, {
    composite: true, reads: [1, 2, 1, 2], closed: [0, 1],
    frames: [
      { pixels: [red, blue, blue], widths: [1] },
      { pixels: [red, green, blue], widths: [1, 1] },
      { pixels: [red, green, blue], widths: [1, 1] },
      { pixels: [yellow, blue, green], widths: [0, 1, 1] },
      { pixels: [yellow, blue, cyan], widths: [0, 0, 1, 1] },
      { pixels: [yellow, blue, blue], widths: [0, 0, 1, 1] },
    ],
  });
  console.log('Worker canvas retained pixels and reused images until each version changed.');
} finally {
  await browser.close();
}
