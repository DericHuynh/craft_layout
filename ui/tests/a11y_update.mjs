// Checks web/craft-canvas.js's retained accessibility mirror
// (`applyAccessibility`) against a minimal DOM: applying each update in
// turn leaves the mirror where a fresh mirror of that tree would be, every
// element at its node's place, and an empty update writes nothing.
//
//   node ui/tests/a11y_update.mjs <steps.json>   (written by tests/a11y.rs)
import { readFileSync } from 'node:fs';

let writes = 0;
class Style {
  constructor() { return new Proxy(this, { set(t, k, v) { if (t[k] !== v) writes++; t[k] = v; return true; } }); }
}
class El {
  constructor(tag) { this.tagName = tag.toUpperCase(); this.children = []; this.parentElement = null; this.attrs = {}; this.style = new Style(); this.listeners = {}; this.textContent = ''; }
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
  remove() { writes++; if (this.parentElement) this.parentElement.children = this.parentElement.children.filter((x) => x !== this); this.parentElement = null; }
  contains(x) { for (let e = x; e; e = e.parentElement) if (e === this) return true; return false; }
  focus() { globalThis.document.activeElement = this; for (const f of this.listeners.focus || []) f({}); }
}
globalThis.document = { createElement: (t) => new El(t), activeElement: null };
const { applyAccessibility } = await import('../web/craft-canvas.js');

const fail = (m) => { console.error(m); process.exit(1); };
const px = (v) => (v ? parseFloat(v) : 0);
// Where `el` is in the layer: its own and its containers' offsets.
const at = (el, layer) => {
  let x = 0, y = 0;
  for (let e = el; e && e !== layer; e = e.parentElement) {
    x += px(e.style.left); y += px(e.style.top);
    const m = /translate\((-?[\d.e+-]+)px,\s*(-?[\d.e+-]+)px\)/.exec(e.style.transform || '');
    if (m) { x += parseFloat(m[1]); y += parseFloat(m[2]); }
  }
  return [x, y];
};
// The mirror as a screen reader and a test tool see it: each element in
// document order, its depth, tag, attributes, text and place.
const snapshot = (layer) => {
  const out = [];
  const walk = (e, depth) => {
    for (const c of e.children) {
      const [x, y] = at(c, layer);
      const attrs = Object.entries(c.attrs).filter(([k]) => k !== 'id').map(([k,v]) => [k, v.replace(/^craft-a11y-\d+-/, 'craft-a11y-')]).sort();
      out.push(JSON.stringify([depth, c.tagName, attrs, c.textContent, c.value ?? null, c.tabIndex ?? null, c.style.width ?? null, c.style.height ?? null, Math.round(x * 100) / 100, Math.round(y * 100) / 100]));
      walk(c, depth + 1);
    }
  };
  walk(layer, 0);
  return out;
};

const steps = JSON.parse(readFileSync(process.argv[2], 'utf8'));
const layer = new El('div');
steps.forEach((step, i) => {
  const before = writes;
  applyAccessibility(layer, step.update, () => {});
  const empty = !step.update.nodes.length && !step.update.removed.length;
  if (empty && writes !== before) fail(`step ${i}: an empty update wrote to the DOM ${writes - before} times`);
  const fresh = new El('div');
  applyAccessibility(fresh, step.fresh, () => {});
  const a = snapshot(layer), b = snapshot(fresh);
  if (a.join('\n') !== b.join('\n')) {
    const k = a.findIndex((line, j) => line !== b[j]);
    fail(`step ${i}: the updated mirror differs from a fresh one at element ${k}:\n  updated ${a[k]}\n  fresh   ${b[k]}`);
  }
  const byId = layer._craft;
  for (const node of step.tree) {
    const el = byId.get(node.id) || fail(`step ${i}: no element for node ${node.id} ${node.name}`);
    for (const [property, attr] of [['activeDescendant','aria-activedescendant'], ['controls','aria-controls'], ['labelledBy','aria-labelledby']]) {
      const target = node[property] == null ? null : byId.get(node[property]);
      if (node[property] != null && !target?.id) fail(`step ${i}: dangling ${property} for ${node.name}`);
      if (el.getAttribute(attr) !== (target?.id ?? null)) fail(`step ${i}: wrong ${attr} for ${node.name}`);
    }
    if (node.autocomplete && (el.tagName !== 'INPUT' || el.getAttribute('role') !== 'combobox' || el.getAttribute('aria-autocomplete') !== node.autocomplete || el.value !== node.valueText)) fail(`step ${i}: editable combobox not mirrored`);
    const [x, y] = at(el, layer);
    if (Math.abs(x - node.x) > 0.01 || Math.abs(y - node.y) > 0.01) fail(`step ${i}: ${node.role} ${node.name} at ${x},${y}, its node at ${node.x},${node.y}`);
  }
  if (byId.size !== step.tree.length + 1) fail(`step ${i}: ${byId.size - 1} elements for ${step.tree.length} nodes`);
});
console.log(`${steps.length} updates applied`);
