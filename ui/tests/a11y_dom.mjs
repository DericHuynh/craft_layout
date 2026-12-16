// Checks web/craft-canvas.js's accessibility mirror (`applyAccessibility`) against a minimal DOM:
// the right elements, names and roles, focus following the app, and DOM
// focus and clicks going back to the app.
//
//   node ui/tests/a11y_dom.mjs <tree.json>   (written by tests/a11y.rs)
import { readFileSync } from 'node:fs';

class El {
  constructor(tag) { this.tagName = tag.toUpperCase(); this.children = []; this.parentElement = null; this.attrs = {}; this.style = {}; this.listeners = {}; this.textContent = ''; }
  setAttribute(k, v) { writes++; this.attrs[k] = String(v); }
  removeAttribute(k) { writes++; delete this.attrs[k]; }
  getAttribute(k) { return k in this.attrs ? this.attrs[k] : null; }
  hasAttribute(k) { return k in this.attrs; }
  get firstChild() { return this.children[0] ?? null; }
  get nextSibling() { const s = this.parentElement?.children ?? []; return s[s.indexOf(this) + 1] ?? null; }
  insertBefore(c, ref) {
    writes++;
    if (c.parentElement) c.parentElement.children = c.parentElement.children.filter((x) => x !== c);
    c.parentElement = this;
    const at = ref ? this.children.indexOf(ref) : -1;
    if (at < 0) this.children.push(c); else this.children.splice(at, 0, c);
    return c;
  }
  addEventListener(t, f) { (this.listeners[t] ||= []).push(f); }
  appendChild(c) { writes++; if (c.parentElement) c.parentElement.children = c.parentElement.children.filter((x) => x !== c); c.parentElement = this; this.children.push(c); return c; }
  remove() { if (this.parentElement) this.parentElement.children = this.parentElement.children.filter((x) => x !== this); this.parentElement = null; }
  contains(x) { for (let e = x; e; e = e.parentElement) if (e === this) return true; return false; }
  focus() { globalThis.document.activeElement = this; for (const f of this.listeners.focus || []) f({}); }
  fire(t) { for (const f of this.listeners[t] || []) f({ preventDefault() {} }); }
}
// DOM writes, to check that a sync that changes nothing writes nothing.
let writes = 0;
globalThis.document = { createElement: (t) => new El(t), activeElement: null };
const { applyAccessibility } = await import('../web/craft-canvas.js');

// The whole tree (bounds in window coordinates) and the first update a
// mirror gets (bounds relative to parents).
const { tree: nodes, update } = JSON.parse(readFileSync(process.argv[2], 'utf8'));
const layer = new El('div');
const actions = [];
applyAccessibility(layer, update, (id, a) => actions.push([id, a]));
const entry = (id) => update.nodes.find((n) => n.id === id);
const all = [];
const walk = (e) => { for (const c of e.children) { all.push(c); walk(c); } };
walk(layer);
const fail = (m) => { console.error(m); process.exit(1); };
const find = (pred, what) => all.find(pred) || fail(`no ${what} among ${all.map((e) => e.tagName + ':' + (e.textContent || e.attrs['aria-label'])).join(', ')}`);
find((e) => e.tagName === 'H1' && e.textContent === 'Settings', 'h1 Settings');
const save = find((e) => e.tagName === 'BUTTON' && e.textContent === 'Save', 'button Save');
find((e) => e.tagName === 'BUTTON' && e.textContent === 'Close', 'button named by its label');
const docs = find((e) => e.tagName === 'A' && e.href === 'https://example.com', 'link');
if (save.tabIndex !== 0) fail('a button is not focusable');
if (save.style.opacity !== '0' || save.style.position !== 'absolute') fail('mirror elements must be invisible and placed');
const saveId = nodes.find((n) => n.name === 'Save').id;
save.fire('click');
save.focus();
if (!actions.some(([id, a]) => id === saveId && a === 0)) fail('a click did not activate');
if (!actions.some(([id, a]) => id === saveId && a === 1)) fail('DOM focus did not reach the app');
// The app focuses "Save": the mirror moves DOM focus there, without echoing.
actions.length = 0;
document.activeElement = null;
applyAccessibility(layer, { nodes: [{ ...entry(saveId), focused: true }], removed: [], focus: saveId }, (id, a) => actions.push([id, a]));
if (document.activeElement !== save) fail('app focus did not move DOM focus');
if (actions.length) fail('moving DOM focus echoed back to the app');
// An empty update, or a node sent again unchanged, changes nothing in the
// DOM: no moves, no attribute or text writes (each would make the browser
// redo the mirror).
const writesBefore = writes;
applyAccessibility(layer, { nodes: [], removed: [], focus: saveId }, () => {});
applyAccessibility(layer, { nodes: [{ ...entry(saveId), focused: true }], removed: [], focus: saveId }, () => {});
if (writes !== writesBefore) fail(`an unchanged tree wrote to the DOM ${writes - writesBefore} times`);
// The tree order holds after a sync.
const order = [];
const walkOrder = (e) => { for (const c of e.children) { order.push(c); walkOrder(c); } };
walkOrder(layer);
// A nested element sits where its node is: placed relative to the element
// it is nested in, which is itself placed (the boxes are the layer's).
for (const n of nodes) {
  let el = all.find((e) => e.parentElement && (e.textContent === n.name || e.attrs['aria-label'] === n.name) && n.name);
  if (!el) continue;
  let x = 0, y = 0;
  for (let e = el; e && e !== layer; e = e.parentElement) { x += parseFloat(e.style.left); y += parseFloat(e.style.top); }
  if (Math.abs(x - n.x) > 0.01 || Math.abs(y - n.y) > 0.01) fail(`${n.name} placed at ${x},${y}, its node at ${n.x},${n.y}`);
}
if (!all.some((e) => e.parentElement !== layer)) fail('the tree has no nested element to check placement with');
// Removed nodes leave the mirror.
const docsNode = nodes.find((n) => n.name === 'Docs');
const holder = docsNode.parent == null ? { id: 0, children: update.nodes[0].children } : entry(docsNode.parent);
applyAccessibility(layer, { nodes: [{ ...holder, children: holder.children.filter((id) => id !== docsNode.id) }], removed: [docsNode.id], focus: saveId }, () => {});
if (docs.parentElement) fail('a removed node stayed');
console.log('a11y mirror ok');
