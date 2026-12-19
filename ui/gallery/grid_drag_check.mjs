// Browser checks complementing the gallery's GridList drag cases. The
// production canvas host runs with a recording app so native DragEvents
// can be checked independently of rendering or the Wasm build.
// Run with `node grid_drag_check.mjs` (Playwright and Chromium installed).
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';

const { chromium } = createRequire(import.meta.url)('playwright');
const source = readFileSync(new URL('../web/craft-canvas.js', import.meta.url));
const host = `data:text/javascript;base64,${source.toString('base64')}`;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
try {
  const page = await browser.newPage({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  await page.setContent('<meta name="viewport" content="width=device-width, initial-scale=1"><canvas tabindex="0"></canvas>');
  await page.evaluate(async (url) => {
    const { run } = await import(url);
    const canvas = document.querySelector('canvas');
    const noop = () => {};
    const input = [];
    await run(canvas, {
      craft_start: noop, craft_resize: noop, craft_repaint_all: noop,
      craft_frame: () => 0, craft_cursor: () => 0,
      craft_pointer: (...args) => input.push(['pointer', ...args]),
      craft_touch: (...args) => input.push(['touch', ...args]),
    }, { manual: true });
    window.nativeDrag = (sequence) => {
      const dataTransfer = new DataTransfer();
      let imageSet = false;
      dataTransfer.setDragImage = () => { imageSet = true; };
      const events = sequence.map((type) => new DragEvent(type, {
        dataTransfer, clientX: 60, clientY: 48, cancelable: true, bubbles: true,
      }));
      const before = input.length;
      for (const event of events) canvas.dispatchEvent(event);
      return { prevented: events[0].defaultPrevented, imageSet, formats: dataTransfer.types.length, forwarded: input.length - before };
    };
    window.canvasInput = input;
  }, host);

  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: 60, y: 48 }] });
  await page.waitForFunction(() => canvasInput.some(([kind, phase]) => kind === 'touch' && phase === 1));
  const duringTouch = await page.evaluate(() => nativeDrag(['dragstart']));
  assert.deepEqual(duringTouch, { prevented: true, imageSet: false, formats: 0, forwarded: 0 });
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await page.waitForFunction(() => canvasInput.some(([kind, phase]) => kind === 'touch' && phase === 2));
  console.log('Native dragstart cannot interrupt an app-owned touch press.');

  const afterTouch = await page.evaluate(() => nativeDrag(['dragstart', 'drag', 'dragend']));
  assert.deepEqual(afterTouch, { prevented: false, imageSet: false, formats: 0, forwarded: 0 });
  console.log('A native drag over canvas content does not start or end an app drag.');
} finally {
  await browser.close();
}
