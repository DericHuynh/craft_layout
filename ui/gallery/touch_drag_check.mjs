// Check the canvas route for WebKit's assistive touch drag passthrough.
// Run with `node touch_drag_check.mjs` (Playwright and Chromium installed).
import assert from 'node:assert/strict';
import { openHeadlessPage } from './headless_fixture.mjs';
import { createRequire } from 'node:module';

const { chromium } = createRequire(import.meta.url)('playwright');
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
try {
  const page = await browser.newPage({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  await openHeadlessPage(page, '<meta name="viewport" content="width=device-width, initial-scale=1"><canvas tabindex="0"></canvas>');
  const result = await page.evaluate(async () => {
    Object.defineProperty(navigator, 'platform', { get: () => 'iPhone' });
    Object.defineProperty(navigator, 'userAgent', { get: () => 'AppleWebKit' });
    const { run } = await import('./craft-canvas.js');
    const { createCanvasRenderer } = await import('./craft-headless.js');
    const canvas = document.querySelector('canvas');
    const input = [];
    const noop = () => {};
    await run(canvas, {
      craft_start: noop, craft_resize: noop, craft_repaint_all: noop,
      craft_frame: () => 0, craft_cursor: () => 0, craft_pointer: noop,
      craft_pref: (kind, on) => { if (kind === 8) input.push(['pref', on]); },
      craft_touch: (phase) => input.push(['touch', phase]),
      craft_assistive_touch: (phase) => input.push(['assistive', phase]),
    }, { headless: createCanvasRenderer, manual: true });
    const touch = (type, size) => {
      canvas.dispatchEvent(new PointerEvent(type, {
        pointerId: 1, pointerType: 'touch', isPrimary: true,
        clientX: 60, clientY: 48, width: size, height: size, bubbles: true,
      }));
    };
    const native = () => {
      const transfer = new DataTransfer();
      const event = new DragEvent('dragstart', { dataTransfer: transfer, cancelable: true, bubbles: true });
      canvas.dispatchEvent(event);
      return { prevented: event.defaultPrevented, data: Array.from(transfer.types) };
    };
    const browserHoldWasCanceled = () => {
      const event = new Event('touchstart', { cancelable: true, bubbles: true });
      canvas.dispatchEvent(event);
      return event.defaultPrevented;
    };

    touch('pointerdown', 12);
    const regularDraggable = canvas.draggable;
    const regularHoldCanceled = browserHoldWasCanceled();
    const regular = native();
    touch('pointerup', 12);

    touch('pointerdown', 0.33);
    const ready = canvas.draggable;
    const assistiveHoldCanceled = browserHoldWasCanceled();
    const assistive = native();
    const repeat = native();
    touch('pointerup', 0.33);
    const restored = !canvas.draggable;

    touch('pointerdown', 0.33);
    touch('pointercancel', 0.33);
    const canceled = native();
    return { input, regularDraggable, regularHoldCanceled, regular, ready, assistiveHoldCanceled, assistive, repeat, restored, canceled, afterCancel: canvas.draggable };
  });
  assert.deepEqual(result, {
    input: [
      ['pref', 1],
      ['touch', 1], ['touch', 2],
      ['assistive', 0], ['assistive', 1], ['touch', 2],
      ['assistive', 0], ['touch', 3],
    ],
    regularDraggable: false,
    regularHoldCanceled: true,
    regular: { prevented: true, data: [] },
    ready: true,
    assistiveHoldCanceled: false,
    assistive: { prevented: true, data: [] },
    repeat: { prevented: true, data: [] },
    restored: true,
    canceled: { prevented: false, data: [] },
    afterCancel: false,
  });
  console.log('WebKit-style assistive contact starts one app drag, while ordinary touch and canceled gestures keep their own paths.');
} finally {
  await browser.close();
}
