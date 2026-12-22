// Pixel and submission checks for the Canvas2D layer decoder. No Wasm build
// is required. Run with Playwright and CHROMIUM_PATH set to Chromium.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';

const { chromium } = createRequire(import.meta.url)('playwright');
const host = readFileSync(new URL('../web/craft-headless.js', import.meta.url));
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
try {
  const page = await browser.newPage();
  const result = await page.evaluate(async (url) => {
    const { drawLayers, drawFrame } = await import(url);
    const make = () => new OffscreenCanvas(768, 64).getContext('2d');
    const view = make(), root = make();
    root.fillStyle = 'blue';
    root.fillRect(0, 0, 768, 64);
    let submits = 0, roots = 0;
    const copies = [];
    const prototype = OffscreenCanvasRenderingContext2D.prototype;
    const blit = prototype.drawImage;
    prototype.drawImage = function(source, ...args) {
      if (this !== view) copies.push([source.width, source.height]);
      blit.call(this, source, ...args);
    };
    const draw = view.drawImage.bind(view);
    view.drawImage = (...args) => {
      if (args[0] === root.canvas) roots++;
      else submits++;
      draw(...args);
    };
    const cache = new Map(), env = { width: 768, height: 64, dpr: 1 };
    const all = [0, 0, 768, 64], red = 0xff0000ff, green = 0x00ff00ff;
    const one = 0x3f800000;
    const list = (tiles) => [tiles.length, ...tiles.flatMap(x => [x, 0])];
    const pixel = (x) => [...view.getImageData(x, 8, 1, 1).data];
    function paint({ id = 1, held, evict = [], color = red, passes = [], clip = all,
                     damage = [all], shift = 0, transform = [0] }) {
      const frame = passes.length ? [1, color, 0, passes.length, ...passes.flatMap(r => [...r, 0])] : [];
      const words = [1, id, color, shift, 0, ...clip, 0, one, ...transform,
        ...list(evict), ...list(held), frame.length, ...frame, 0, damage.length, ...damage.flat()];
      submits = roots = 0;
      copies.length = 0;
      drawLayers(Uint32Array.from(words), view, root.canvas, cache, env);
      return submits;
    }
    const whole = paint({ held: [0, 1, 2], passes: [[0, 0, 768, 256]] });
    const initialCopies = copies.length;
    // A pair of passes, including one crossing a tile boundary.
    paint({ held: [0, 1, 2], color: green, passes: [[250, 0, 265, 16], [512, 0, 528, 16]] });
    const across = [249, 250, 256, 265, 513].map(pixel);
    const partialCopies = copies.length;
    // A hole in the grid must reveal the root. Retain surrounding pixels.
    paint({ held: [0, 2], evict: [1] });
    const sparse = [250, 256, 513].map(pixel);
    // In the sparse fallback, a large pass must not force later small
    // edits to snapshot that large backing store.
    paint({ held: [0, 2], passes: [[0, 0, 768, 256]] });
    paint({ held: [0, 2], color: 0, passes: [[0, 0, 16, 16], [512, 0, 528, 16]] });
    const small = copies.slice(), sparseClear = [0, 16, 512, 528].map(pixel);
    paint({ held: [0, 2], color: green, passes: [[512, 0, 528, 16]] });
    // Only one tile meets the composite damage. The other rectangle misses
    // the layer altogether. A clip alone would still submit those images.
    const clipped = paint({ held: [0, 2], clip: [64, 0, 768, 64], damage: [[0, 0, 16, 64], [520, 0, 524, 64]] });
    // Retile from a sparse row to a shifted contiguous span.
    paint({ held: [1, 2], evict: [0], passes: [[256, 0, 512, 256]], shift: -256 });
    const moved = [0, 257, 400, 600].map(pixel);
    // A transparent clear must remove old pixels without erasing neighbors.
    paint({ id: 2, held: [0], passes: [[0, 0, 256, 256]] });
    paint({ id: 2, held: [0], color: 0, passes: [[10, 0, 25, 16]] });
    const erased = [9, 10, 24, 25].map(pixel);
    // Disjoint composite damage should draw each surface once without
    // touching the gap, even if the backing changed across all three.
    const batched = paint({ id: 2, held: [0], color: 0x00ff0080, passes: [[0, 0, 256, 256]],
      damage: [[2, 0, 6, 16], [30, 0, 40, 16]] });
    const batchedRoots = roots, partial = [2, 7, 31].map(pixel);
    // A transform can bring a tile into view from outside the damage.
    const twice = 0x40000000;
    paint({ id: 3, held: [1], color: green, passes: [[256, 0, 512, 256]],
      damage: [[600, 0, 616, 32]], transform: [1, twice, 0, 0, one, 0, 0] });
    const transformed = pixel(608);

    // A settled layer paints only the opaque interior from its tiles.
    const settled = [1, 4, red, 0, 0, ...all, 2, 0, ...list([0]),
      9, 1, red, 0, 1, 0, 0, 256, 256, 0, 1, 50, 0, 60, 16, 0, 0, 1, ...all];
    drawLayers(Uint32Array.from(settled), view, root.canvas, cache, env);
    const interior = [49, 50, 59, 60].map(pixel);

    // The second pass has real operands and a tile-relative origin.
    // IMAGE bounds are logical pixels. SHIFT is in device pixels.
    const float = x => new Uint32Array(new Float32Array([x]).buffer)[0];
    const image = [11, 1, 0, 12, float(133), float(2), float(3), float(4), one, 7];
    const frame = [1, red, 0, 2, 0, 0, 256, 256, 0, 256, 0, 512, 256, image.length, ...image];
    const withImage = [1, 5, red, 0, 0, ...all, 0, one, 0, 0, ...list([0, 1]),
      frame.length, ...frame, 0, 1, ...all];
    const hd = { ...env, dpr: 2, imageSource: id => id === 7 ? root.canvas : null };
    drawLayers(Uint32Array.from(withImage), view, root.canvas, cache, hd);
    const bounds = [266, 267, 272, 273].map(pixel);
    drawFrame(Uint32Array.from(frame), view, hd);
    const flat = [266, 267, 272, 273].map(pixel);
    // Validate hidden commands, including nested groups, without
    // allocating any opacity surfaces or requesting invisible assets.
    const resources = [];
    const visibleImage = [12, 0, 0, float(4), float(16), one, 7];
    const ops = [9, 0, 11, 20, 0, 9, one, ...visibleImage, 8, 8, ...visibleImage];
    const flatPass = commands => Uint32Array.from([1, red, 0, 1, ...all, commands.length, ...commands]);
    drawFrame(flatPass(ops), view, { ...env,
      layer() { throw Error('allocated an invisible group'); },
      imageSource(id) { resources.push(id); return root.canvas; },
    });
    const shifted = [0, 19, 20, 23, 24].map(pixel);
    let malformed = false;
    try {
      drawFrame(flatPass([9, 0, 11, 20]), view, env);
    } catch (e) {
      malformed = e.message.includes('shift past its pass');
    }
    return { resources, shifted, malformed, across, sparse, moved, erased, transformed, whole, clipped, initialCopies, small,
      partialCopies, sparseClear, batched, batchedRoots, partial, interior, bounds, flat };
  }, 'data:text/javascript;base64,' + host.toString('base64'));
  const red = [255, 0, 0, 255], green = [0, 255, 0, 255], blue = [0, 0, 255, 255];
  assert.deepEqual(result.across, [red, green, green, red, green]);
  assert.deepEqual(result.sparse, [green, blue, green]);
  assert.deepEqual(result.moved, [red, green, red, blue]);
  assert.deepEqual(result.erased, [red, blue, blue, red]);
  assert.deepEqual(result.transformed, green);
  assert.equal(result.clipped, 1);
  assert.equal(result.whole, 1);
  assert.equal(result.initialCopies, 0);
  assert.equal(result.partialCopies, 0);
  assert.deepEqual(result.sparseClear, [blue, red, blue, red]);
  assert.equal(result.small.length, 2);
  assert.ok(result.small.every(([w, h]) => w <= 32 && h <= 32));
  assert.equal(result.batchedRoots, 1);
  assert.equal(result.batched, 1);
  const teal = [0, 128, 127, 255];
  assert.deepEqual(result.partial, [teal, red, teal]);
  assert.deepEqual(result.interior, [blue, red, red, blue]);
  assert.deepEqual(result.bounds, [red, blue, blue, red]);
  assert.deepEqual(result.flat, result.bounds);
  assert.deepEqual(result.resources, [7]);
  assert.deepEqual(result.shifted, [red, red, blue, blue, red]);
  assert.ok(result.malformed);
  console.log('Layer pixels and image submissions passed.');
} finally {
  await browser.close();
}
