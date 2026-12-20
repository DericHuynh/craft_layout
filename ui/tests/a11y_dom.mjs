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
  get tabIndex() { return this.hasAttribute('tabindex') ? Number(this.getAttribute('tabindex')) : ['A','BUTTON','INPUT'].includes(this.tagName) ? 0 : -1; }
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
  focus() {
    if (this.tabIndex < 0 && !this.hasAttribute('tabindex')) return;
    globalThis.document.activeElement = this;
    for (const f of this.listeners.focus || []) f({});
  }
  fire(t, fields = {}) { for (const f of this.listeners[t] || []) f({ ...fields, preventDefault() {}, stopPropagation() {} }); }
}
// DOM writes, to check that a sync that changes nothing writes nothing.
let writes = 0;
globalThis.document = { createElement: (t) => new El(t), activeElement: null };
const { applyAccessibility } = await import('../web/craft-canvas.js');

// Android TalkBack sends pointer events followed by an activation click with detail 1.
if (process.argv[2] === '--touch-activate') {
  const [path, targetId] = process.argv.slice(3);
  const layer = new El('div');
  const actions = [];
  applyAccessibility(layer, JSON.parse(readFileSync(path, 'utf8')), (...args) => actions.push(args));
  const target = layer._craft.get(Number(targetId));
  if (target?.style.pointerEvents !== 'none') throw Error('missing pointer-transparent accessibility control');
  const event = { pointerId: 1, width: 1, height: 1, pressure: 0, detail: 0, pointerType: 'mouse' };
  target.fire('pointerdown', event);
  target.fire('pointerup', event);
  if (actions.length) throw Error('the pointer events unexpectedly activated the mirror');
  target.fire('click', { ...event, detail: 1 });
  if (actions.length !== 1) throw Error('the activation click did not generate exactly one action');
  console.log(actions[0].join(' '));
  process.exit(0);
}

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
const help = find((e) => e.textContent === 'Plain words', 'visible description');
const extraHelp = find((e) => e.textContent === 'More help', 'second description');
if (!help.id || !extraHelp.id || save.attrs['aria-describedby'] !== [help.id, extraHelp.id].join(' ')
    || save.attrs['aria-description'] !== undefined) {
  fail('the Save button did not reference both visible descriptions in order');
}
const swatch = find((e) => e.attrs.role === 'img' && e.attrs['aria-label'] === 'vibrant red', 'red swatch');
if (!swatch.id || swatch.attrs['aria-labelledby'] !== [swatch.id, help.id].join(' ')) {
  fail('the swatch did not retain its own name before the referenced text');
}
const calendar = find((e) => e.attrs.role === 'application' && e.attrs['aria-label'] === 'Appointment date', 'calendar application');
const bookingName = find((e) => e.textContent === 'Booking schedule', 'booking name');
const bookingDetails = find((e) => e.attrs['aria-label'] === 'Booking guidelines', 'booking details');
if (!calendar.id || calendar.attrs['aria-labelledby'] !== [calendar.id, bookingName.id].join(' ') ||
    calendar.attrs['aria-describedby'] !== help.id || calendar.attrs['aria-details'] !== bookingDetails.id) {
  fail('the calendar lost an accessible label, description or details reference');
}
if (save.attrs['aria-details'] !== bookingDetails.id) {
  fail('multiple descriptions must not replace a structured details reference');
}
const visibleThumb = find((e) => e.attrs['aria-label'] === 'Visible minimum Visible range', 'slider with a visible label');
const visibleCaption = find((e) => e.textContent === 'Visible minimum', 'visible slider label');
const visibleRange = find((e) => e.attrs['aria-label'] === 'Visible range', 'visibly labelled slider group');
if (!visibleCaption.id || !visibleRange.id || visibleThumb.attrs['aria-labelledby'] !== [visibleCaption.id, visibleRange.id].join(' ')) {
  fail('the slider did not refer to its visible thumb label before its group');
}
const explicitThumb = find((e) => e.attrs['aria-label'] === 'Low', 'slider with an explicit label');
const explicitRange = find((e) => e.attrs['aria-label'] === 'Explicit range', 'explicitly labelled slider group');
if (!explicitThumb.id || !explicitRange.id || explicitThumb.attrs['aria-labelledby'] !== [explicitThumb.id, explicitRange.id].join(' ')) {
  fail('the slider did not refer to its own label before its group');
}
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
// The browser's default tabIndex for a div is -1, but it cannot take focus
// without the attribute. Landmarks reached by F6 stay outside tab order.
const landmarkLayer = new El('div');
const main = { id: 999, role: 'main', name: 'Content', x: 0, y: 0, w: 100, h: 60, children: [] };
document.activeElement = null;
applyAccessibility(landmarkLayer, { nodes: [{ id: 0, children: [999] }, main], removed: [], focus: null }, () => {});
const landmark = landmarkLayer._craft.get(999);
if (landmark.hasAttribute('tabindex')) fail('an unfocused landmark joined the tab order');
applyAccessibility(landmarkLayer, { nodes: [{ ...main, focused: true }], removed: [], focus: 999 }, () => {});
if (landmark.getAttribute('tabindex') !== '-1' || document.activeElement !== landmark) fail('the landmark did not take programmatic focus');
document.activeElement = null;
applyAccessibility(landmarkLayer, { nodes: [], removed: [], focus: 999 }, () => {});
if (document.activeElement !== landmark) fail('the retained landmark did not take browser focus');
document.activeElement = save;
// The tree order holds after a sync.
const order = [];
const walkOrder = (e) => { for (const c of e.children) { order.push(c); walkOrder(c); } };
walkOrder(layer);
// A nested element sits where its node is: placed relative to the element
// it is nested in, which is itself placed (the boxes are the layer's).
for (const n of nodes) {
  const el = layer._craft.get(n.id);
  if (!n.name || !el?.parentElement) continue;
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
// The states beyond the name reach their attributes: a set's places, a
// composite's active descendant (by element id), a mixed checkbox, a
// splitter's orientation, a multi-line field, a row's level.
const box = { id: 900, parent: null, role: 'listbox', name: 'Fruit', x: 0, y: 0, w: 100, h: 60, children: [901, 902], focusable: true, orientation: 'vertical', activeDescendant: 902, multiselectable: true };
const opt = (id, n, pos) => ({ id, parent: 900, role: 'option', name: n, x: 0, y: 20 * pos, w: 100, h: 20, children: [], posInSet: pos, setSize: 2 });
const mixed = { id: 903, parent: null, role: 'checkbox', name: 'All', x: 0, y: 70, w: 20, h: 20, children: [], checked: 'mixed', focusable: true };
const notes = { id: 904, parent: null, role: 'textbox', name: 'Notes', x: 0, y: 100, w: 100, h: 40, children: [], multiline: true, focusable: true };
const row = { id: 905, parent: null, role: 'row', name: 'src', x: 0, y: 150, w: 100, h: 20, children: [], level: 2 };
const menu = { id: 906, parent: null, role: 'menu', name: 'File', x: 110, y: 0, w: 100, h: 40, children: [907] };
const menuLink = { id: 907, parent: 906, role: 'menuitemradio', name: 'Examples', x: 0, y: 0, w: 100, h: 20, children: [], href: 'https://example.com/examples', checked: false, focusable: true, skipTab: true };
const tabs = { id: 908, parent: null, role: 'tablist', name: 'Workspace', x: 110, y: 50, w: 100, h: 40, children: [909] };
const tab = { id: 909, parent: 908, role: 'tab', name: 'Overview', x: 0, y: 0, w: 100, h: 20, children: [], href: 'https://example.com/overview', selected: true, focusable: true };
const root = { ...update.nodes[0], children: [...update.nodes[0].children, 900, 903, 904, 905, 906, 908] };
applyAccessibility(layer, { nodes: [root, box, opt(901, 'Apple', 1), opt(902, 'Pear', 2), mixed, notes, row, menu, menuLink, tabs, tab], removed: [], focus: saveId }, (id, a) => actions.push([id, a]));
const byLabel = (n) => { const out = []; const w = (e) => { for (const c of e.children) { out.push(c); w(c); } }; w(layer); return out.find((e) => e.attrs['aria-label'] === n || e.textContent === n) || fail(`no ${n}`); };
const list = byLabel('Fruit'), pear = byLabel('Pear');
if (pear.attrs['aria-posinset'] !== '2' || pear.attrs['aria-setsize'] !== '2') fail('an option did not say its place in the set');
if (!pear.id || list.attrs['aria-activedescendant'] !== pear.id) fail('the listbox did not point at its active option by id');
if (list.attrs['aria-orientation'] !== 'vertical') fail('orientation did not reach aria-orientation');
if (list.attrs['aria-multiselectable'] !== 'true') fail('multiple selection did not reach aria-multiselectable');
const all3 = byLabel('All');
if (all3.attrs['aria-checked'] !== 'mixed' || (all3.type === 'checkbox' && (!all3.indeterminate || all3.checked))) fail('a mixed checkbox did not read as mixed');
if (byLabel('Notes').attrs['aria-multiline'] !== 'true') fail('a multi-line field did not say so');
if (byLabel('src').attrs['aria-level'] !== '2') fail('a row did not say its level');
const merged = { id: 910, parent: row.id, role: 'rowheader', name: 'Combined stock', x: 0, y: 0, w: 100, h: 20, children: [], colIndex: 2, colSpan: 2 };
applyAccessibility(layer, { nodes: [{ ...row, children: [merged.id] }, merged], removed: [], focus: saveId }, () => {});
const stock = byLabel('Combined stock');
if (stock.attrs['aria-colindex'] !== '2' || stock.attrs['aria-colspan'] !== '2') fail('a merged grid cell lost its starting column or span');
const { colSpan, ...unmerged } = merged;
applyAccessibility(layer, { nodes: [unmerged], removed: [], focus: saveId }, () => {});
if (stock.hasAttribute('aria-colspan')) fail('a cleared column span remained in the DOM');
const linkedRow = { ...row, children: [merged.id], href: 'https://example.com/reference' };
applyAccessibility(layer, { nodes: [linkedRow], removed: [], focus: saveId }, () => {});
const rowLink = byLabel('src');
if (rowLink.tagName !== 'DIV' || rowLink.attrs.role !== 'row' || !rowLink.contains(stock) ||
    rowLink.attrs['data-href'] !== linkedRow.href) fail('a row link lost its row, cells, or address');
applyAccessibility(layer, { nodes: [{ ...row, children: [merged.id] }], removed: [], focus: saveId }, () => {});
if (rowLink.hasAttribute('data-href')) fail('a removed row link retained its address');
const examples = byLabel('Examples');
if (examples.tagName !== 'A' || examples.href !== menuLink.href || examples.attrs.role !== 'menuitemradio' || examples.attrs['aria-checked'] !== 'false') {
  fail('a menu link did not keep its destination, menu role and selection state');
}
examples.fire('click');
if (!actions.some(([id, a]) => id === menuLink.id && a === 0)) fail('a menu link click did not reach the app');
const overview = byLabel('Overview');
if (overview.tagName !== 'A' || overview.href !== tab.href || overview.attrs.role !== 'tab' || overview.attrs['aria-selected'] !== 'true') {
  fail('a linked tab did not keep its destination, tab role and selection state');
}
overview.fire('click');
if (actions.filter(([id, a]) => id === tab.id && a === 0).length !== 1) fail('a linked tab click did not reach the app once');
const canvas = new El('canvas'), textarea = new El('textarea');
const day = { ...notes, id: 911, name: 'Day', role: 'spinbutton', multiline: false };
const date = { nodes: [{ ...root, children: [...root.children, day.id] }, day], removed: [], focus: day.id };
for (const target of [canvas, textarea]) {
  document.activeElement = target;
  applyAccessibility(layer, date, () => {}, canvas, 'data-testid', target);
  if (document.activeElement !== target || canvas.attrs['aria-activedescendant'] !== byLabel('Day').id) {
    fail('a focused date segment must update the mirror while retaining the keyboard target');
  }
}
document.activeElement = canvas;
applyAccessibility(layer, { nodes: [], removed: [], focus: saveId }, () => {}, canvas);
if (canvas.hasAttribute('aria-activedescendant') || document.activeElement !== save) fail('leaving an editor must restore mirror focus');
console.log('a11y mirror ok');
