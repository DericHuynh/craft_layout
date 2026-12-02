#!/usr/bin/env node
// Chrome's side of the comparison (`benchmarks/chrome/README.md`).
//
// Loads each generated page in headless Chromium over the DevTools
// protocol, records every box's rectangle in the three states craft is
// compared in, and replays the scenarios under tracing. Layout time is the
// duration of Blink's own `Layout` trace events (the layout phase, after
// style), and style time that of `UpdateLayoutTree`, between user-timing
// marks placed around each forced layout. Writes `<name>.chrome.json`.
//
//   node benchmarks/chrome/chrome.mjs target/chrome-bench [--filter list] [--cold 60] [--frames 400] [--chrome /usr/bin/chromium]
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const args = process.argv.slice(2);
const option = (name, fallback) => { const at = args.indexOf(name); return at < 0 ? fallback : args.splice(at, 2)[1]; };
const filter = option('--filter', '');
const coldRuns = Number(option('--cold', 60));
const frames = Number(option('--frames', 400));
const binary = option('--chrome', process.env.CHROME || 'chromium');
const dir = path.resolve(args[0] || 'target/chrome-bench');
const WARMUP = 16;

const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'craft-chrome-bench-'));
const chrome = spawn(binary, [
  '--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`,
  '--no-first-run', '--no-default-browser-check', '--disable-extensions', '--disable-gpu',
  // A page nobody looks at is otherwise throttled.
  '--disable-background-timer-throttling', '--disable-renderer-backgrounding', '--disable-backgrounding-occluded-windows',
  'about:blank',
], { stdio: ['ignore', 'ignore', 'pipe'] });
const quit = () => { try { chrome.kill(); } catch {} try { fs.rmSync(profile, { recursive: true, force: true }); } catch {} };
process.on('exit', quit);

const endpoint = await new Promise((resolve, reject) => {
  let log = '';
  chrome.stderr.on('data', chunk => {
    log += chunk;
    const found = log.match(/DevTools listening on (ws:\/\/\S+)/);
    if (found) resolve(found[1]);
  });
  chrome.on('exit', code => reject(new Error(`chromium exited (${code}): ${log.slice(-400)}`)));
  setTimeout(() => reject(new Error(`no DevTools endpoint: ${log.slice(-400)}`)), 20000);
});

const socket = new WebSocket(endpoint);
await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
let nextId = 1;
const pending = new Map();
const listeners = new Set();
socket.onmessage = message => {
  const data = JSON.parse(message.data);
  if (data.id && pending.has(data.id)) {
    const { resolve, reject } = pending.get(data.id);
    pending.delete(data.id);
    data.error ? reject(new Error(`${data.error.message}`)) : resolve(data.result);
  } else {
    for (const listener of listeners) listener(data);
  }
};
const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => {
  const id = nextId++;
  pending.set(id, { resolve, reject });
  socket.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
});
const once = predicate => new Promise(resolve => {
  const listener = data => { if (predicate(data)) { listeners.delete(listener); resolve(data); } };
  listeners.add(listener);
});

async function evaluate(session, expression) {
  const result = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true }, session);
  if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description || result.exceptionDetails.text);
  return result.result.value;
}

// Run `expression` under tracing; give back the trace's events.
async function traced(session, expression) {
  const events = [];
  const collect = data => { if (data.method === 'Tracing.dataCollected') events.push(...data.params.value); };
  listeners.add(collect);
  await send('Tracing.start', {
    transferMode: 'ReportEvents',
    traceConfig: { recordMode: 'recordAsMuchAsPossible', includedCategories: ['devtools.timeline', 'blink.user_timing'] },
  });
  await evaluate(session, expression);
  const complete = once(data => data.method === 'Tracing.tracingComplete');
  await send('Tracing.end');
  await complete;
  listeners.delete(collect);
  return events;
}

// Per iteration (between a `b` and an `e` mark on the same thread): the
// microseconds in `Layout` events and in `UpdateLayoutTree` events.
function durations(events) {
  const marks = events.filter(e => (e.name === 'b' || e.name === 'e') && String(e.cat).includes('blink.user_timing')).sort((a, b) => a.ts - b.ts);
  const windows = [];
  for (let i = 0; i + 1 < marks.length; i++) {
    if (marks[i].name === 'b' && marks[i + 1].name === 'e') windows.push([marks[i].ts, marks[i + 1].ts, marks[i].pid, marks[i].tid]);
  }
  const spans = { Layout: [], UpdateLayoutTree: [] };
  const open = new Map();
  for (const e of events.slice().sort((a, b) => a.ts - b.ts)) {
    if (!(e.name in spans)) continue;
    if (e.ph === 'X') spans[e.name].push([e.ts, e.dur || 0, e.pid, e.tid]);
    else if (e.ph === 'B') open.set(`${e.pid}:${e.tid}:${e.name}`, e.ts);
    else if (e.ph === 'E') {
      const key = `${e.pid}:${e.tid}:${e.name}`;
      if (open.has(key)) { spans[e.name].push([open.get(key), e.ts - open.get(key), e.pid, e.tid]); open.delete(key); }
    }
  }
  const within = (list, [from, to, pid, tid]) => list.filter(([ts, , p, t]) => p === pid && t === tid && ts >= from && ts <= to).reduce((sum, [, dur]) => sum + dur, 0);
  return { layout: windows.map(w => within(spans.Layout, w)), style: windows.map(w => within(spans.UpdateLayoutTree, w)) };
}

const HELPERS = `
  window.boxes = () => { const root = document.getElementById('test-root'); return [root, ...root.querySelectorAll('*')]; };
  window.rects = () => boxes().map(el => { const r = el.getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; });
  window.flush = () => void document.body.offsetHeight;
`;

const workloads = JSON.parse(fs.readFileSync(path.join(dir, 'workloads.json'), 'utf8'));
const version = (await send('Browser.getVersion')).product;
console.log(`# ${version}`);
console.log(['workload', 'nodes', 'cold_layout_us', 'cold_style_us', 'resize_layout_us', 'resize_style_us', 'edit_layout_us', 'edit_style_us'].join('\t'));
const median = values => { const s = values.slice().sort((a, b) => a - b); const n = s.length; return n ? (n % 2 ? s[(n - 1) / 2] : (s[n / 2 - 1] + s[n / 2]) / 2) : NaN; };

for (const [name, workload] of Object.entries(workloads)) {
  if (filter && !name.includes(filter)) continue;
  const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
  const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
  await send('Page.enable', {}, sessionId);
  const loaded = once(data => data.method === 'Page.loadEventFired' && data.sessionId === sessionId);
  await send('Page.navigate', { url: `file://${path.join(dir, name + '.html')}` }, sessionId);
  await loaded;
  await evaluate(sessionId, HELPERS);
  const count = await evaluate(sessionId, 'boxes().length');
  if (count !== workload.nodes) throw new Error(`${name}: ${count} boxes, expected ${workload.nodes}`);

  const out = { chrome: version, nodes: count, initial: await evaluate(sessionId, 'rects()') };
  for (const [label, s] of Object.entries(workload.scenarios)) {
    const set = value => `boxes()[${s.node}].style.setProperty(${JSON.stringify(s.property)}, ${JSON.stringify(value)}); flush();`;
    out[label] = await evaluate(sessionId, `${set(s.values[1])} rects()`);
    const back = await evaluate(sessionId, `${set(s.values[0])} rects()`);
    if (JSON.stringify(back) !== JSON.stringify(out.initial)) throw new Error(`${name}: the ${label} edit does not undo`);
    if (JSON.stringify(out[label]) === JSON.stringify(out.initial)) throw new Error(`${name}: the ${label} edit moves nothing`);
  }

  out.us = {};
  // A first layout: a new copy of the tree each time, cloned and attached
  // before the marks, so the window holds its style and its layout only.
  // Each loop also returns the wall-clock time inside its windows per
  // iteration (script, style and layout), and runs once more untraced, as
  // a check on the trace's durations and on the cost of tracing.
  const coldLoop = `(() => {
    const body = document.body; let root = document.getElementById('test-root'); const template = root.cloneNode(true);
    let inside = 0;
    for (let i = 0; i < ${coldRuns + 3}; i++) {
      root.remove(); flush();
      root = template.cloneNode(true); body.appendChild(root);
      const start = performance.now();
      performance.mark('b'); flush(); performance.mark('e');
      if (i >= 3) inside += performance.now() - start;
    }
    return inside * 1000 / ${coldRuns};
  })()`;
  const untracedCold = await evaluate(sessionId, coldLoop);
  const cold = durations(await traced(sessionId, coldLoop));
  out.us.cold = { layout: cold.layout.slice(3), style: cold.style.slice(3), untraced_wall: untracedCold };
  // An edit and the layout after it, back and forth.
  for (const [label, s] of Object.entries(workload.scenarios)) {
    const loop = `(() => {
      const el = boxes()[${s.node}]; const values = ${JSON.stringify(s.values)};
      let start = 0;
      for (let i = 0; i < ${frames + WARMUP}; i++) {
        if (i === ${WARMUP}) start = performance.now();
        performance.mark('b'); el.style.setProperty(${JSON.stringify(s.property)}, values[(i + 1) % 2]); flush(); performance.mark('e');
      }
      return (performance.now() - start) * 1000 / ${frames};
    })()`;
    const untraced = await evaluate(sessionId, loop);
    const run = durations(await traced(sessionId, loop));
    out.us[label] = { layout: run.layout.slice(WARMUP), style: run.style.slice(WARMUP), untraced_wall: untraced };
  }
  for (const [label, expected] of [['cold', coldRuns], ['resize', frames], ['edit', frames]]) {
    if (out.us[label].layout.length !== expected) throw new Error(`${name}: ${out.us[label].layout.length} ${label} windows in the trace, expected ${expected}`);
    if (out.us[label].layout.some(us => us === 0)) throw new Error(`${name}: a ${label} iteration has no Layout event`);
  }
  fs.writeFileSync(path.join(dir, `${name}.chrome.json`), JSON.stringify(out));
  console.log([name, count, ...['cold', 'resize', 'edit'].flatMap(k => [median(out.us[k].layout), median(out.us[k].style)])].join('\t'));
  await send('Target.closeTarget', { targetId });
}
socket.close();
quit();
process.exit(0);
