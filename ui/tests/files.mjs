// Run with node tests/files.mjs. Exercise the actual JS/WASM boundary with
// an in-memory host, including JS File identity independent of the name.
import assert from 'node:assert/strict';
import { fileBridge } from '../web/craft-canvas.js';
const pending = [];
const replies = [];
let bytes = new Uint8Array(8192);
let length = 0;
const k = {
  memory: bytes,
  craft_text_ptr: () => 0,
  craft_text_buffer(len) {
    length = len;
    // The host buffer may change during allocation.
    this.memory = bytes = new Uint8Array(8192);
    return 0;
  },
  craft_file_request() {
    if (!pending.length) return 0;
    const data = new TextEncoder().encode(JSON.stringify(pending.shift()));
    bytes.set(data);
    return data.length;
  },
  craft_file_result(id, kind) {
    replies.push({ id, kind, data: bytes.slice(0, length) });
  },
};
const bridge = fileBridge(k);
const file = (contents) => new File([contents], 'د.txt', { type: 'text/plain' });
let input;
globalThis.document = {
  createElement(name) {
    assert.equal(name, 'input');
    input = new EventTarget();
    input.showPicker = () => { input.shown = true; };
    return input;
  }
};
const choose = { pick: '.txt', multiple: true };
pending.push({ ...choose, id: 12 });
bridge.drain();
assert.equal(input.type, 'file');
assert.equal(input.accept, '.txt');
assert.equal(input.multiple, true);
assert.ok(input.shown);
input.files = [file('first'), file('second')];
input.dispatchEvent(new Event('change'));
input.dispatchEvent(new Event('cancel'));
assert.equal(replies.length, 1);
const selection = replies.pop();
assert.equal(selection.id, 12);
assert.equal(selection.kind, 1);
const handles = JSON.parse(new TextDecoder().decode(selection.data));
assert.deepEqual(handles.map((file) => file.size), [5, 6]);
assert.equal(handles[0].name, 'د.txt');
assert.equal(handles[0].type, 'text/plain');
assert.notEqual(handles[0].id, handles[1].id);
const dropped = bridge.retain([file(new Uint8Array([0, 255, 128, 1]))])[0];
pending.push(
  { id: 13, read: handles[1].id, offset: 1, length: 3 },
  { id: 14, read: dropped.id, offset: 1, length: 2 }
);
bridge.drain();
await new Promise((resolve) => setImmediate(resolve));
assert.equal(new TextDecoder().decode(replies.find((reply) => reply.id === 13).data), 'eco');
assert.deepEqual([...replies.find((reply) => reply.id === 14).data], [255, 128]);
pending.push({ release: handles[1].id }, { id: 15, read: handles[1].id, offset: 0, length: 1 });
bridge.drain();
assert.equal(replies.pop().kind, 3);
pending.push({ ...choose, id: 16 });
bridge.drain();
input.dispatchEvent(new Event('cancel'));
assert.deepEqual(replies.pop(), { id: 16, kind: 0, data: new Uint8Array() });
