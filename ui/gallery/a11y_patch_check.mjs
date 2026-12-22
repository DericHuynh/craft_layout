// Run with Playwright and CHROMIUM_PATH set to Chromium. No Wasm build
// required. Compare compact geometry and legacy updates on a real DOM.
import assert from 'node:assert/strict';
import { openHeadlessPage } from './headless_fixture.mjs';
import { createRequire } from 'node:module';

const { chromium } = createRequire(import.meta.url)('playwright');
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
try {
  const exercise = async compact => {
    const page = await browser.newPage();
    await openHeadlessPage(page, '<body style="margin:0"><canvas style="display:block;width:480px;height:320px" tabindex="0"></canvas></body>');
    return page.evaluate(async compact => {
      const { run } = await import('./craft-canvas.js');
      const { createCanvasRenderer } = await import('./craft-headless.js');
      const canvas = document.querySelector('canvas');
      const memory = new WebAssembly.Memory({ initial: 1 });
      new Uint32Array(memory.buffer).set([1, 0, 0, 0]);
      const resets = [], actions = [];
      let pending;
      const read = reset => {
        if (!pending) return 0;
        resets.push(reset);
        const bytes = new TextEncoder().encode(JSON.stringify(pending));
        pending = null;
        new Uint8Array(memory.buffer, 256).set(bytes);
        return bytes.length;
      };
      const noop = () => {};
      const app = await run(canvas, {
        memory, craft_start: noop, craft_resize: noop, craft_repaint_all: noop,
        craft_frame: () => 4, craft_frame_ptr: () => 0, craft_cursor: () => 0,
        craft_a11y_ptr: () => 256, craft_a11y_action: (...args) => actions.push(args),
        craft_a11y_update: compact ? () => { throw Error('used legacy export'); } : read,
        craft_a11y_patch: compact ? read : undefined,
      }, { headless: createCanvasRenderer, manual: true });
      const layer = document.querySelector('[role="application"]');
      const observer = new MutationObserver(noop);
      observer.observe(layer, { attributes: true, childList: true, subtree: true });
      observer.observe(canvas, { attributes: true, attributeFilter: ['aria-activedescendant'] });
      const field = { id: 4, parent: 1, key: 'field', name: 'Query', role: 'textbox', focusable: true, focused: true, x: 8, y: 65, w: 150, h: 24, children: [] };
      const bar = { id: 5, parent: 1, key: 'bar', name: 'Size', role: 'separator', x: 160, y: 0, w: 4, h: 180, value: [160, 100, 300], controls: 3, children: [] };
      const panel = { id: 1, key: 'panel', name: 'Workspace', role: 'main', x: 10, y: 8, w: 400, h: 240, scroll: [0, 0], children: [2, 4, 5] };
      const button = { id: 2, parent: 1, key: 'button', name: 'Open', role: 'button', x: 15, y: 16, w: 72, h: 25, children: [3] };
      const text = { id: 3, parent: 2, key: 'text', name: 'File', role: 'text', x: 2, y: 3, w: 20, h: 8, children: [] };
      const get = key => layer.querySelector('[data-testid="' + key + '"]');
      const tick = (nodes, boxes = [], focus = 4, removed = []) => {
        const geometry = boxes.flatMap(n => [n.id, n.x, n.y, n.w, n.h]);
        pending = { nodes: compact ? nodes : [...nodes, ...boxes], removed, focus };
        if (compact && geometry.length) pending.geometry = geometry;
        app.tick(performance.now());
        return observer.takeRecords().map(r => [r.target.dataset.testid || r.target.tagName, r.attributeName || r.type]).sort();
      };
      tick([{ id: 0, children: [1] }, panel, button, text, field, bar]);
      const editor = get('field');
      const controlId = get('bar').getAttribute('aria-controls');
      const resized = { ...panel, w: 401 };
      const bounds = tick([], [resized]);
      const mixed = tick([{ ...bar, value: [161, 100, 300] }], [
        { ...button, x: 17 }, { ...field, w: 151 }, { ...resized, x: 12 },
      ]);
      const stats = app.hostWork().at(-1);
      const focused = document.activeElement === canvas && editor === get('field') &&
        canvas.getAttribute('aria-activedescendant') === editor.id;
      // A semantic child and its geometry-only parent are decoded in
      // separate groups. Place the child once, at its final origin.
      const nested = tick([{ ...text, name: 'Project', x: 4 }], [{ ...button, x: 18 }]);
      const scrolled = { ...resized, x: 12, scroll: [2, 4] };
      const scroll = tick([scrolled]);
      const unchanged = tick([scrolled], [{ ...field, w: 151 }]);
      const pos = get('text').getBoundingClientRect();
      // The reference originates on a node omitted from this patch.
      tick([{ ...text, role: 'heading', level: 2 }]);
      const referenced = !!controlId && get('text').id === controlId &&
        get('text').tagName === 'H2' && document.getElementById(controlId) === get('text');
      tick([{ ...scrolled, children: [2, 5] }], [], null, [4]);
      const cleared = !canvas.hasAttribute('aria-activedescendant') && !get('field');
      get('button').click();
      // Switch types without changing node IDs. The heading contains
      // nested elements and a scroll wrapper in addition to its own text.
      const change = nodes => tick(nodes, [], null);
      const heading = { ...scrolled, role: 'heading', level: 2 };
      const link = { ...text, role: 'link', href: '/report' };
      const row = { ...bar, role: 'row', href: '/index' };
      const plain = { ...field, focused: false };
      const secure = { ...plain, password: 'current-password', readOnly: true, disabled: true };
      change([heading, link, secure, row]);
      const title = get('panel'), wrapper = title.firstElementChild;
      const input = get('field'), anchor = get('text');
      const initialized = input.type === 'password' && input.readOnly && input.disabled &&
        anchor.getAttribute('href') === '/report' && get('bar').dataset.href === '/index';
      const repeated = change([heading, link, secure, row]);
      input.value = 'temporary';
      input.setAttribute('inputmode', 'numeric');
      const renamed = { ...heading, name: 'Projects' };
      const targetless = { ...link, href: undefined };
      const group = { ...row, role: 'group', href: undefined };
      change([renamed, targetless, plain, group]);
      const renamedInPlace = title.lastChild.textContent === 'Projects' &&
        title.firstElementChild === wrapper && wrapper.contains(input);
      const ordinary = input === get('field') && input.type === 'text' && !input.value &&
        !input.readOnly && !input.disabled && !input.hasAttribute('autocomplete') &&
        !input.hasAttribute('inputmode') && !input.hasAttribute('aria-disabled') &&
        !input.hasAttribute('aria-readonly');
      const destinations = get('text') === anchor && !anchor.hasAttribute('href') &&
        anchor.getAttribute('role') === 'link' && !get('bar').hasAttribute('data-href');
      const unwrapped = { ...renamed, scroll: undefined };
      change([unwrapped]);
      const at = anchor.getBoundingClientRect();
      const unscrolled = !wrapper.isConnected && input.parentElement === title &&
        anchor.parentElement === title && at.x === 32 && at.y === 27;
      const stable = change([unwrapped, targetless, plain, group]);
      change([{ ...plain, role: 'combobox', autocomplete: 'list', valueText: 'selected' }]);
      const editing = input.value === 'selected';
      change([{ ...plain, role: 'checkbox', checked: 'mixed' }]);
      const mixedBox = input.indeterminate && !input.hasAttribute('value');
      change([plain]);
      const resetInput = !input.indeterminate && !input.checked && !input.value &&
        !input.hasAttribute('role') && !input.hasAttribute('aria-checked');
      return { bounds, mixed, nested, scroll, unchanged, focused, position: [pos.x, pos.y],
        referenced, cleared, actions, resets, nodes: stats.nodes, geometry: stats.geometry,
        initialized, repeated, renamedInPlace, ordinary, destinations, unscrolled, stable,
        editing, mixedBox, resetInput };
    }, compact);
  };
  for (const compact of [true, false]) {
    const result = await exercise(compact);
    assert.deepEqual(result, {
      bounds: [['panel', 'style']],
      mixed: [['bar', 'aria-valuenow'], ['button', 'style'], ['field', 'style'], ['panel', 'style'], ['text', 'style']],
      nested: [['button', 'style'], ['text', 'childList'], ['text', 'style']],
      scroll: [['DIV', 'style']], unchanged: [], focused: true, position: [32, 23],
      referenced: true, cleared: true, actions: [[2, 0]], resets: [1, ...Array(15).fill(0)],
      nodes: 4, geometry: compact ? 3 : 0,
      initialized: true, repeated: [], renamedInPlace: true, ordinary: true, destinations: true,
      unscrolled: true, stable: [], editing: true, mixedBox: true, resetInput: true,
    });
  }
  console.log('Compact and legacy accessibility updates preserve focus, links and positions and touch only changed fields.');
} finally {
  await browser.close();
}
