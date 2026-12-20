// Checks what the platform's text input sees of a field drawn on the
// canvas (Chromium's EditContext, which craft-canvas.js mirrors the
// focused field into): the whole text and selection, character boxes on
// the drawn text (where Android puts its selection handles), a selection
// the platform makes reaching the app, and typing through the context. On
// the Code editor story, at a desktop and a phone viewport. Build the
// gallery first (`./build.sh`), then `node text_input_check.mjs`. Then
// at the phone size without EditContext (as Firefox and Safari): the app's
// own touch handles and bar of actions, and the keyboard's attributes.
// (Playwright and Chromium installed).
import { createRequire } from 'node:module';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const { chromium } = createRequire(import.meta.url)('playwright');
const port = 8798;
const server = spawn('node', [fileURLToPath(new URL('serve.mjs', import.meta.url)), String(port)], { stdio: 'ignore' });
await new Promise((r) => setTimeout(r, 800));
const browser = await chromium.launch();
const settle = (page) => page.evaluate(() => Promise.race([craftSettled(), new Promise((r) => setTimeout(r, 2000))]));
let failed = 0;
const check = (ok, what, detail = '') => {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${detail ? `: ${detail}` : ''}`);
  if (!ok) failed++;
};
const box = (r) => r && `(${r.x.toFixed(1)}, ${r.y.toFixed(1)}, ${r.width.toFixed(1)}×${r.height.toFixed(1)})`;
// A finger held at a point past a long press, through the DevTools
// protocol (Playwright's touchscreen only taps).
const longPress = async (page, cdp, x, y) => {
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
  await page.waitForTimeout(700);
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await settle(page);
};
// A finger dragged from a point by dx, dy.
const touchDrag = async (page, cdp, x, y, dx, dy) => {
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
  for (let i = 1; i <= 5; i++) {
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: x + (dx * i) / 5, y: y + (dy * i) / 5 }] });
    await page.waitForTimeout(16);
  }
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await settle(page);
};
const inside = (r, outer, slack = 1) => r.x >= outer.x - slack && r.y >= outer.y - slack && r.x + r.width <= outer.x + outer.width + slack && r.y + r.height <= outer.y + outer.height + slack;

try {
  for (const [name, viewport] of [['desktop', { width: 1280, height: 900 }], ['phone', { width: 390, height: 844 }]]) {
    console.log(`-- ${name} ${viewport.width}×${viewport.height}`);
    const page = await browser.newPage({ viewport, hasTouch: name === 'phone', isMobile: name === 'phone' });
    const errors = [];
    page.on('pageerror', (e) => errors.push(e.message));
    await page.goto(`http://localhost:${port}/?renderer=2d`);
    await page.waitForFunction(() => typeof window.craftSettled === 'function' && window.craft, null, { timeout: 30000 });
    await settle(page);
    check(await page.evaluate(() => 'EditContext' in window), 'the browser has EditContext');
    await page.getByTestId('Story::CodeEditor').dispatchEvent('click');
    await settle(page);
    // The editor, by its mirror element: its box is where it is drawn.
    // (The story's other fields are one line: the editor is the tallest.)
    const boxes = await page.getByRole('textbox').evaluateAll((els) => els.map((e) => e.getBoundingClientRect().height));
    const editor = page.getByRole('textbox').nth(boxes.indexOf(Math.max(...boxes)));
    await editor.scrollIntoViewIfNeeded().catch(() => {});
    await settle(page);
    const field = await editor.boundingBox();
    check(!!field && field.width > 50, 'the editor is on screen', box(field));
    // A press inside it puts the caret there and attaches the context.
    await page.mouse.click(field.x + field.width / 2, field.y + 12);
    await settle(page);
    const attached = await page.evaluate(() => { const c = document.querySelector('canvas'); return !!c.editContext; });
    check(attached, 'the canvas has an edit context while the editor has the caret');
    // Select a range with the keyboard: Home, then Shift+Right × 6.
    await page.keyboard.press('Home');
    for (let i = 0; i < 6; i++) await page.keyboard.press('Shift+ArrowRight');
    await settle(page);
    const state = await page.evaluate(() => { const c = document.querySelector('canvas').editContext; return { text: c.text, start: c.selectionStart, end: c.selectionEnd }; });
    const value = await editor.inputValue().catch(() => null) ?? await editor.getAttribute('aria-valuetext') ?? await editor.textContent();
    check(state.text.length > 40 && state.text.includes('\n'), 'the context holds the editor\'s whole text', `${state.text.length} units`);
    if (value) check(state.text === value, 'the context\'s text is the field\'s value');
    check(Math.abs(state.end - state.start) === 6, 'the context\'s selection is the field\'s', `${state.start}..${state.end}`);
    // The boxes the platform places its handles from: on the drawn text,
    // inside the editor, not at the canvas's corner.
    const bounds = await page.evaluate(() => {
      const c = document.querySelector('canvas').editContext;
      const r = (d) => d && { x: d.x, y: d.y, width: d.width, height: d.height };
      return { start: c.characterBoundsRangeStart, rects: c.characterBounds().map(r), from: Math.min(c.selectionStart, c.selectionEnd), to: Math.max(c.selectionStart, c.selectionEnd) };
    });
    const at = (i) => bounds.rects[i - bounds.start];
    const first = at(bounds.from), last = at(bounds.to - 1);
    check(!!first && !!last, 'character boxes cover the selection\'s ends', `range ${bounds.start}+${bounds.rects.length}`);
    if (first && last) {
      check(inside(first, field) && inside(last, field), 'the selection\'s end boxes lie inside the editor', `first ${box(first)} last ${box(last)} editor ${box(field)}`);
      check(first.x > 20 && first.y > 20, 'and nowhere near the canvas origin');
      check(last.x > first.x && Math.abs(last.y - first.y) < 1, 'left to right on one line');
    }
    // A handle dragged: the platform moves the context's selection; the
    // next frame the app's selection follows.
    await page.evaluate(() => { const c = document.querySelector('canvas').editContext; c.updateSelection(c.selectionStart, c.selectionEnd + 4); });
    await page.waitForTimeout(100);
    await settle(page);
    const copied = await page.evaluate(() => {
      // The app's selection, through its copy.
      let text = null;
      const e = new ClipboardEvent('copy', { clipboardData: new DataTransfer(), cancelable: true, bubbles: true });
      document.querySelector('canvas').dispatchEvent(e);
      text = e.clipboardData.getData('text/plain');
      const c = document.querySelector('canvas').editContext;
      return { text, expected: c.text.slice(Math.min(c.selectionStart, c.selectionEnd), Math.max(c.selectionStart, c.selectionEnd)) };
    });
    check(copied.text.length === 10 && copied.text === copied.expected, 'a selection the platform makes becomes the app\'s', JSON.stringify(copied.text));
    // The selection's boxes move with it.
    const moved = await page.evaluate(() => { const c = document.querySelector('canvas').editContext; const b = c.characterBounds()[c.selectionEnd - 1 - c.characterBoundsRangeStart]; return b && { x: b.x, y: b.y, width: b.width, height: b.height }; });
    if (moved && last) check(moved.x > last.x && inside(moved, field), 'the moved end\'s box follows', `${box(last)} -> ${box(moved)}`);
    // Typing through the context (an input method's commit): it replaces
    // the selection, and the context follows the app.
    await page.keyboard.insertText('XY');
    await settle(page);
    const typed = await page.evaluate(() => { const c = document.querySelector('canvas').editContext; return { text: c.text, start: c.selectionStart, end: c.selectionEnd }; });
    const after = await editor.inputValue().catch(() => null) ?? await editor.getAttribute('aria-valuetext') ?? await editor.textContent();
    check(typed.text.length === state.text.length - 10 + 2 && typed.text.slice(typed.start - 2, typed.start) === 'XY', 'typed text replaces the selection', `${typed.start}..${typed.end}`);
    if (after) check(after === typed.text, 'the app and the context agree after typing');
    // A delete from the keyboard's backspace (an edit, not a key): once.
    await page.keyboard.press('Backspace');
    await settle(page);
    const deleted = await page.evaluate(() => document.querySelector('canvas').editContext.text);
    check(deleted.length === typed.text.length - 1, 'Backspace deletes one character', `${typed.text.length} -> ${deleted.length}`);
    // An input method's composition, in place in the text, then committed
    // (Chromium's IME through the DevTools protocol).
    const cdp = await page.context().newCDPSession(page);
    const plain = deleted;
    await cdp.send('Input.imeSetComposition', { text: 'にほ', selectionStart: 2, selectionEnd: 2 });
    await settle(page);
    const composingText = await page.evaluate(() => document.querySelector('canvas').editContext.text);
    check(composingText.length === plain.length + 2 && composingText.includes('にほ'), 'a composition shows in place');
    await cdp.send('Input.insertText', { text: '日本' });
    await settle(page);
    const committed = await page.evaluate(() => document.querySelector('canvas').editContext.text);
    check(committed.length === plain.length + 2 && committed.includes('日本') && !committed.includes('にほ'), 'and commits in its place', JSON.stringify(committed.slice(0, 12)));
    // The app's whole text, through select all and its copy.
    await page.keyboard.press('Control+a');
    await settle(page);
    const app = await page.evaluate(() => {
      const e = new ClipboardEvent('copy', { clipboardData: new DataTransfer(), cancelable: true, bubbles: true });
      document.querySelector('canvas').dispatchEvent(e);
      return e.clipboardData.getData('text/plain');
    });
    check(app === committed, 'the app\'s text is the context\'s', `${app.length} units`);
    // The keyboard the code editor asks for: no corrections, no capitals.
    const attrs = await page.evaluate(() => { const c = document.querySelector('canvas'); return ['inputmode', 'autocapitalize', 'autocorrect', 'spellcheck'].map((a) => c.getAttribute(a)).join(' '); });
    check(attrs === 'text none off false', 'the editor\'s keyboard: no corrections or capitals', attrs);
    // The system draws its handles here: a long press draws none of ours.
    if (name === 'phone') {
      // A word of the first line (edited above).
      await longPress(page, cdp, field.x + 105, field.y + 12);
      const word = await page.evaluate(() => { const c = document.querySelector('canvas').editContext; return c.text.slice(c.selectionStart, c.selectionEnd); });
      check(/^\w+$/.test(word), 'a long press selects a word', JSON.stringify(word));
      check(await page.getByRole('img', { name: 'Selection start' }).count() === 0, 'with an edit context the app draws no handles of its own');
    }
    check(errors.length === 0, 'no page errors', errors.join('; '));
    await page.close();
  }
  // No EditContext (Firefox, Safari): the hidden textarea, and the app's
  // own touch handles and bar of actions.
  console.log('-- phone without EditContext');
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  await context.grantPermissions(['clipboard-read', 'clipboard-write'], { origin: `http://localhost:${port}` });
  const page = await context.newPage();
  await page.addInitScript(() => { delete window.EditContext; });
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto(`http://localhost:${port}/?renderer=2d`);
  await page.waitForFunction(() => typeof window.craftSettled === 'function' && window.craft, null, { timeout: 30000 });
  await settle(page);
  check(await page.evaluate(() => !('EditContext' in window)), 'EditContext is gone');
  await page.getByTestId('Story::CodeEditor').dispatchEvent('click');
  await settle(page);
  const heights = await page.getByRole('textbox').evaluateAll((els) => els.map((e) => e.getBoundingClientRect().height));
  const editor = page.getByRole('textbox').nth(heights.indexOf(Math.max(...heights)));
  await editor.scrollIntoViewIfNeeded().catch(() => {});
  await settle(page);
  const field = await editor.boundingBox();
  const cdp = await context.newCDPSession(page);
  // Press and hold on "Greets", in the first line "/// Greets each name".
  await page.touchscreen.tap(field.x + 105, field.y + 12);
  await settle(page);
  await page.waitForTimeout(600);
  await longPress(page, cdp, field.x + 105, field.y + 12);
  const start = await page.getByRole('img', { name: 'Selection start' }).boundingBox();
  const end = await page.getByRole('img', { name: 'Selection end' }).boundingBox();
  const bar = await page.getByRole('group', { name: 'Text actions' }).boundingBox();
  check(!!start && !!end, 'a long press shows the app\'s handles', `start ${box(start)} end ${box(end)}`);
  if (start && end) {
    check(inside(start, field, 30) && inside(end, field, 30) && end.x > start.x, 'at the selection\'s ends, in the editor', `editor ${box(field)}`);
    check(start.y > field.y && start.y < field.y + 40, 'below the word\'s line');
  }
  check(!!bar, 'and the bar of actions', box(bar));
  const area = await page.evaluate(() => { const a = document.querySelector('textarea'); return a && ['inputmode', 'autocapitalize', 'autocorrect', 'spellcheck'].map((n) => a.getAttribute(n)).join(' '); });
  check(area === 'text none off false', 'the textarea asks for the editor\'s keyboard', area);
  // Drag the end's handle a word further.
  if (end) {
    await touchDrag(page, cdp, end.x + end.width / 2, end.y + end.height / 2, 40, 0);
    const moved = await page.getByRole('img', { name: 'Selection end' }).boundingBox();
    check(moved && moved.x > end.x + 20, 'a handle dragged moves its end', `${box(end)} -> ${box(moved)}`);
  }
  // Copy from the bar: the clipboard has the selection.
  const copyButton = page.getByRole('button', { name: 'Copy' });
  const copyBox = await copyButton.boundingBox();
  if (copyBox) {
    await page.touchscreen.tap(copyBox.x + copyBox.width / 2, copyBox.y + copyBox.height / 2);
    await settle(page);
    const clip = await page.evaluate(() => navigator.clipboard.readText());
    check(clip.length > 3 && clip.startsWith('Greets'), 'Copy writes the selection to the clipboard', JSON.stringify(clip));
    check(await page.getByRole('group', { name: 'Text actions' }).count() === 0, 'and the bar goes');
  } else check(false, 'the bar has Copy');
  check(errors.length === 0, 'no page errors', errors.join('; '));
  await context.close();
} finally {
  await browser.close();
  server.kill();
}
console.log(failed ? `${failed} failed` : 'all passed');
process.exit(failed ? 1 : 0);
