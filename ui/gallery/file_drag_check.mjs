// Check the production canvas bridge with real browser DragEvents.
// Run with `node file_drag_check.mjs` (Playwright and Chromium installed).
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';

const { chromium } = createRequire(import.meta.url)('playwright');
const source = readFileSync(new URL('../web/craft-canvas.js', import.meta.url));
const host = `data:text/javascript;base64,${source.toString('base64')}`;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
try {
  const page = await browser.newPage({ viewport: { width: 800, height: 600 } });
  await page.setContent('<style>body{margin:0} canvas{width:800px;height:600px}</style><canvas tabindex="0"></canvas>');
  const report = await page.evaluate(async (url) => {
    const { run } = await import(url);
    const canvas = document.querySelector('canvas');
    const memory = new WebAssembly.Memory({ initial: 1 });
    const received = [];
    const noop = () => {};
    let length = 0;
    await run(canvas, {
      memory,
      craft_start: noop, craft_resize: noop, craft_frame: () => 0,
      craft_repaint_all: noop, craft_cursor: () => 0,
      craft_text_buffer: (count) => { length = count; return 0; },
      craft_file_drag: (kind, x, y, allowed, modifiers) => {
        const data = kind === 2 ? null : JSON.parse(new TextDecoder().decode(new Uint8Array(memory.buffer, 0, length)));
        received.push({ kind, x, y, allowed, modifiers, data });
        return data?.types.join(',') === 'text/plain' ? 1 : 0;
      },
    }, { manual: true });
    const transfer = new DataTransfer();
    // Synthetic DragEvents do not have the OS drag session that sets the
    // operation masks or accepts the host's negotiated drop effect.
    let effect = 'none';
    Object.defineProperties(transfer, {
      effectAllowed: { get: () => 'copyMove' },
      dropEffect: { get: () => effect, set: (value) => { effect = value; } },
    });
    transfer.items.add(new File(['private file body'], 'test|report.txt', { type: 'text/plain' }));
    transfer.items.add('<strong>string format</strong>', 'text/html');
    const files = transfer.files;
    let fileReads = 0;
    Object.defineProperty(transfer, 'files', { get() { fileReads += 1; return files; } });
    const dispatch = (type, dataTransfer = transfer) => {
      const event = new DragEvent(type, { dataTransfer, clientX: 30, clientY: 40, bubbles: true, cancelable: true });
      canvas.dispatchEvent(event);
      return { prevented: event.defaultPrevented, effect: dataTransfer.dropEffect };
    };
    const entered = dispatch('dragenter');
    const moved = dispatch('dragover');
    const readsBeforeDrop = fileReads;
    const dropped = dispatch('drop');
    dispatch('dragleave');
    const textOnly = new DataTransfer();
    textOnly.items.add('unrelated text drag', 'text/plain');
    const text = dispatch('dragenter', textOnly);
    return { received, entered, moved, dropped, readsBeforeDrop, fileReads, text };
  }, host);
  assert.deepEqual(report.received, [
    { kind: 0, x: 30, y: 40, allowed: 3, modifiers: 0, data: { types: ['text/plain'] } },
    { kind: 0, x: 30, y: 40, allowed: 3, modifiers: 0, data: { types: ['text/plain'] } },
    { kind: 1, x: 30, y: 40, allowed: 3, modifiers: 0, data: { types: ['text/plain'], names: ['test|report.txt'] } },
    { kind: 2, x: 0, y: 0, allowed: 0, modifiers: 0, data: null },
  ]);
  assert.deepEqual(report.entered, { prevented: true, effect: 'move' });
  assert.deepEqual(report.moved, { prevented: true, effect: 'move' });
  assert.equal(report.dropped.prevented, true);
  assert.equal(report.readsBeforeDrop, 0);
  assert.equal(report.fileReads, 1);
  assert.equal(report.text.prevented, false);
  console.log('The native canvas drag bridge negotiated from file types before reading the file list.');
} finally {
  await browser.close();
}
