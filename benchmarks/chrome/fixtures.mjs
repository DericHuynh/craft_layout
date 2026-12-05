#!/usr/bin/env node
// Chrome's side of the verified-fixture comparison (benchmarks/chrome/README.md).
//
// Loads the page benchmarks/chrome/fixtures.py writes, and for each case,
// clones its template into the page, forces a layout and records every box's
// rectangle; then times the case's first layout `--runs` times under tracing,
// a new copy of the tree each time, summing Blink's own `Layout` events (and
// `UpdateLayoutTree`, style) between user-timing marks around the forced
// layout, as chrome.mjs does for its cold scenario. Writes chrome.json.
//
//   node benchmarks/chrome/fixtures.mjs target/chrome-fixtures [--runs 15] [--chrome /usr/bin/chromium]
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const args = process.argv.slice(2);
const option = (name, fallback) => { const at = args.indexOf(name); return at < 0 ? fallback : args.splice(at, 2)[1]; };
const runs = Number(option('--runs', 15));
const binary = option('--chrome', process.env.CHROME || 'chromium');
const dir = path.resolve(args[0] || 'target/chrome-fixtures');
const CHUNK = 150;
const WARMUP = 2;

const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'craft-chrome-fixtures-'));
const chrome = spawn(binary, [
  '--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`,
  '--no-first-run', '--no-default-browser-check', '--disable-extensions', '--disable-gpu',
  '--disable-background-timer-throttling', '--disable-renderer-backgrounding', '--disable-backgrounding-occluded-windows',
  'about:blank',
], { stdio: ['ignore', 'ignore', 'pipe'] });
const quit = () => { try { chrome.kill(); } catch {} try { fs.rmSync(profile, { recursive: true, force: true }); } catch {} };
process.on('exit', quit);
const endpoint = await new Promise((resolve, reject) => {
  let log = '';
  chrome.stderr.on('data', (chunk) => { log += chunk; const found = log.match(/DevTools listening on (ws:\/\/\S+)/); if (found) resolve(found[1]); });
  chrome.on('exit', (code) => reject(new Error(`chromium exited (${code}): ${log.slice(-400)}`)));
  setTimeout(() => reject(new Error(`no DevTools endpoint: ${log.slice(-400)}`)), 20000);
});
const socket = new WebSocket(endpoint);
await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
let nextId = 1;
const pending = new Map();
const listeners = new Set();
socket.onmessage = (message) => {
  const data = JSON.parse(message.data);
  if (data.id && pending.has(data.id)) {
    const { resolve, reject } = pending.get(data.id);
    pending.delete(data.id);
    data.error ? reject(new Error(data.error.message)) : resolve(data.result);
  } else for (const listener of listeners) listener(data);
};
const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => {
  const id = nextId++;
  pending.set(id, { resolve, reject });
  socket.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
});
const once = (predicate) => new Promise((resolve) => {
  const listener = (data) => { if (predicate(data)) { listeners.delete(listener); resolve(data); } };
  listeners.add(listener);
});
async function evaluate(session, expression) {
  const result = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true }, session);
  if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description || result.exceptionDetails.text);
  return result.result.value;
}
async function traced(session, expression) {
  const events = [];
  const collect = (data) => { if (data.method === 'Tracing.dataCollected') events.push(...data.params.value); };
  listeners.add(collect);
  await send('Tracing.start', { transferMode: 'ReportEvents', traceConfig: { recordMode: 'recordAsMuchAsPossible', includedCategories: ['devtools.timeline', 'blink.user_timing'] } });
  await evaluate(session, expression);
  const complete = once((data) => data.method === 'Tracing.tracingComplete');
  await send('Tracing.end');
  await complete;
  listeners.delete(collect);
  return events;
}
// Per window between a `b` and an `e` mark: microseconds of Layout and of style.
function durations(events) {
  const marks = events.filter((e) => (e.name === 'b' || e.name === 'e') && String(e.cat).includes('blink.user_timing')).sort((a, b) => a.ts - b.ts);
  const windows = [];
  for (let i = 0; i + 1 < marks.length; i++) if (marks[i].name === 'b' && marks[i + 1].name === 'e') windows.push([marks[i].ts, marks[i + 1].ts, marks[i].pid, marks[i].tid]);
  const spans = { Layout: [], UpdateLayoutTree: [] };
  const open = new Map();
  for (const e of events.slice().sort((a, b) => a.ts - b.ts)) {
    if (!(e.name in spans)) continue;
    if (e.ph === 'X') spans[e.name].push([e.ts, e.dur || 0, e.pid, e.tid]);
    else if (e.ph === 'B') open.set(`${e.pid}:${e.tid}:${e.name}`, e.ts);
    else if (e.ph === 'E') { const key = `${e.pid}:${e.tid}:${e.name}`; if (open.has(key)) { spans[e.name].push([open.get(key), e.ts - open.get(key), e.pid, e.tid]); open.delete(key); } }
  }
  const within = (list, [from, to, pid, tid]) => list.filter(([ts, , p, t]) => p === pid && t === tid && ts >= from && ts <= to).reduce((sum, [, dur]) => sum + dur, 0);
  return { layout: windows.map((w) => within(spans.Layout, w)), style: windows.map((w) => within(spans.UpdateLayoutTree, w)) };
}
const median = (values) => { const s = values.slice().sort((a, b) => a - b); const n = s.length; return n ? (n % 2 ? s[(n - 1) / 2] : (s[n / 2 - 1] + s[n / 2]) / 2) : NaN; };

const cases = fs.readFileSync(path.join(dir, 'cases.tsv'), 'utf8').trim().split('\n').map((line) => line.split('\t'));
const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
await send('Page.enable', {}, sessionId);
await send('Emulation.setDeviceMetricsOverride', { width: 800, height: 600, deviceScaleFactor: 1, mobile: false }, sessionId);
const loaded = once((data) => data.method === 'Page.loadEventFired' && data.sessionId === sessionId);
await send('Page.navigate', { url: `file://${path.join(dir, 'page.html')}` }, sessionId);
await loaded;
await evaluate(sessionId, `document.fonts.load('10px ahem').then(() => document.fonts.ready)`);
await evaluate(sessionId, `
  window.flush = () => void document.body.offsetHeight;
  window.attach = (i) => { const node = document.getElementById('c' + i).content.firstElementChild.cloneNode(true); document.body.appendChild(node); return node; };
  // Every box but the wrapper, in document order, relative to the wrapper.
  window.rects = (wrapper) => { const o = wrapper.getBoundingClientRect(); return [...wrapper.querySelectorAll('*')].map((e) => { const r = e.getBoundingClientRect(); return [r.x - o.x, r.y - o.y, r.width, r.height]; }); };
`);
const version = (await send('Browser.getVersion')).product;
const out = { chrome: version, runs, cases: [] };
for (let start = 0; start < cases.length; start += CHUNK) {
  const chunk = cases.slice(start, start + CHUNK);
  // The rectangles, untimed.
  const rects = await evaluate(sessionId, `(${JSON.stringify(chunk.map((c) => Number(c[0])))}).map((i) => { const w = attach(i); flush(); const r = rects(w); w.remove(); return r; })`);
  // The timed first layouts: per case, WARMUP + runs new copies.
  const loop = `(() => {
    for (const i of ${JSON.stringify(chunk.map((c) => Number(c[0])))}) {
      for (let k = 0; k < ${WARMUP + runs}; k++) {
        const w = attach(i);
        performance.mark('b'); flush(); performance.mark('e');
        w.remove();
      }
    }
  })()`;
  const timed = durations(await traced(sessionId, loop));
  const per = WARMUP + runs;
  if (timed.layout.length !== chunk.length * per) throw new Error(`${timed.layout.length} windows for ${chunk.length * per} layouts`);
  chunk.forEach((c, j) => {
    const layout = timed.layout.slice(j * per + WARMUP, (j + 1) * per);
    const style = timed.style.slice(j * per + WARMUP, (j + 1) * per);
    out.cases.push({ index: Number(c[0]), rects: rects[j], layout_us: median(layout), style_us: median(style) });
  });
  process.stderr.write(`\r${Math.min(start + CHUNK, cases.length)}/${cases.length}`);
}
process.stderr.write('\n');
fs.writeFileSync(path.join(dir, 'chrome.json'), JSON.stringify(out));
console.log(`${version}: ${out.cases.length} cases, ${runs} runs each, in ${path.join(dir, 'chrome.json')}`);
socket.close();
quit();
process.exit(0);
