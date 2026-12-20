// Exercises the web host in both platform editing modes, with a minimal
// DOM and the WASM text-input wire protocol.
import assert from 'node:assert/strict';
import { run } from '../web/craft-canvas.js';

class Element {
  listeners = new Map();
  attrs = new Map();
  style = {};
  focusModes = [];
  blurs = 0;

  addEventListener(name, call) {
    if (!this.listeners.has(name)) this.listeners.set(name, []);
    this.listeners.get(name).push(call);
  }
  send(name, event = {}) {
    for (const call of this.listeners.get(name) ?? []) call(event);
  }
  getAttribute(name) { return this.attrs.get(name) ?? null; }
  hasAttribute(name) { return this.attrs.has(name); }
  setAttribute(name, value) { this.attrs.set(name, value); }
  removeAttribute(name) { this.attrs.delete(name); }
  getContext() { return {}; }
  getBoundingClientRect() { return { left: 0, top: 0, width: 360, height: 640 }; }
  focus() {
    document.activeElement = this;
    this.focusModes.push(this.getAttribute('inputmode'));
  }
  blur() {
    if (document.activeElement === this) {
      document.activeElement = null;
      this.blurs++;
    }
  }
}

class TestEditContext extends Element {
  text = '';
  selectionStart = 0;
  selectionEnd = 0;
  updateText(start, end, text) { this.text = this.text.slice(0, start) + text + this.text.slice(end); }
  updateSelection(start, end) { this.selectionStart = start; this.selectionEnd = end; }
  updateControlBounds() {}
  updateSelectionBounds() {}
  updateCharacterBounds() {}
}

const copied = [];
Object.defineProperty(globalThis, 'navigator', { configurable: true, value: {
  platform: '', userAgent: '', language: 'fr-CA', clipboard: { async writeText(text) { copied.push(text); } },
} });
globalThis.ResizeObserver = class { observe() {} };
globalThis.DOMRect = class { constructor(x, y, width, height) { Object.assign(this, { x, y, width, height }); } };
globalThis.location = { search: '' };

for (const editContext of [false, true]) {
  globalThis.window = new Element();
  if (editContext) {
    window.EditContext = TestEditContext;
    globalThis.EditContext = TestEditContext;
  }
  globalThis.document = new Element();
  document.body = { appendChild(el) { document.area = el; } };
  document.createElement = () => new Element();
  const canvas = new Element();
  const memory = { buffer: new ArrayBuffer(256) };
  const state = new Float64Array(memory.buffer, 0, 20);
  state.set([0, 0, -1, -1, 0, 0, 100, 20, 0, 0, 1, 20, 1, 0, 0, 0, -1, -1, 0, 0]);
  new Uint32Array(memory.buffer, 240, 4).set([1, 0, 0, 0]); // Empty damage frame.
  let active = false;
  let nextField = null;
  let clipboardText = '';
  let textBytes = 0;
  const hostPrefs = [];
  const readBuffer = () => new TextDecoder().decode(new Uint8Array(memory.buffer, 200, textBytes));
  const app = await run(canvas, {
    memory,
    craft_start() {
      assert.deepEqual(hostPrefs, ['fr-CA', new Intl.DateTimeFormat().resolvedOptions().timeZone]);
    },
    craft_browser_language() { hostPrefs.push(readBuffer()); },
    craft_browser_time_zone() { hostPrefs.push(readBuffer()); },
    craft_touch(kind) {
      if (kind !== 2) return;
      active = nextField !== null;
      if (active) {
        state[14]++;
        state[15] = nextField[0];
        state[16] = nextField[1];
      }
    },
    craft_frame() { return 4; },
    craft_frame_ptr() { return 240; },
    craft_cursor() { return 0; },
    craft_ime() { return Number(active); },
    craft_ime_ptr() { return 168; },
    craft_text_input() { return active ? 0 : -1; },
    craft_char_bounds() { return 0; },
    craft_numbers_ptr() { return 0; },
    craft_replace() {},
    craft_select() {},
    craft_compose() {},
    craft_text_buffer(len) { textBytes = len; return 200; },
    craft_text_ptr() { return 200; },
    craft_clipboard_out() {
      const bytes = new TextEncoder().encode(clipboardText);
      new Uint8Array(memory.buffer, 200, bytes.length).set(bytes);
      clipboardText = '';
      return bytes.length;
    },
  }, { manual: true });
  const target = editContext ? canvas : document.area;
  const finger = { pointerType: 'touch', isPrimary: true, pointerId: 1, clientX: 40, clientY: 40, width: 12, height: 12, timeStamp: 0 };
  canvas.send('pointerdown', finger);
  app.tick(16);
  assert.equal(target.getAttribute('inputmode'), null, 'the press alone leaves the keyboard closed');
  active = true; // The framework just focused a long-press selection.
  app.tick(540);
  assert.equal(target.getAttribute('inputmode'), null, 'a held finger defers keyboard focus until release');
  nextField = [5, 3];
  canvas.send('pointerup', finger);
  assert.equal(document.activeElement, target, 'the input target is focused during pointerup');
  assert.equal(target.focusModes.at(-1), 'numeric', 'the numeric mode is set before focus');
  assert.equal(target.getAttribute('enterkeyhint'), 'next');
  nextField = [2, 6];
  canvas.send('pointerdown', finger);
  // A hold can publish the new field before pointerup. Track the mode at
  // actual focus so updating attributes in a frame cannot skip refocus.
  state[14]++;
  state[15] = nextField[0];
  state[16] = nextField[1];
  app.tick(1150);
  const blurs = target.blurs;
  canvas.send('pointerup', finger);
  assert.equal(target.focusModes.at(-1), 'email', 'switching fields updates the keyboard in the same gesture');
  assert.equal(target.blurs, blurs + 1, 'the active target refocuses when its keyboard layout changes');
  assert.equal(target.getAttribute('enterkeyhint'), 'send');
  canvas.send('pointerdown', finger);
  clipboardText = 'selected text';
  canvas.send('pointerup', finger);
  assert.equal(copied.at(-1), 'selected text', 'the touch bar copies within the gesture');
  nextField = null;
  canvas.send('pointerdown', finger);
  canvas.send('pointerup', finger);
  assert.equal(document.activeElement, canvas, 'leaving the field releases the input target');
  if (editContext) assert.equal(canvas.editContext, null);
}

console.log('Web keyboard and clipboard: touch focus, keyboard layouts, field switching, dismissal, and copy');
