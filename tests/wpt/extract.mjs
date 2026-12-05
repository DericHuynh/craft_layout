#!/usr/bin/env node
// Turn web-platform-tests' check-layout tests into cases craft can lay out
// (tests/wpt/README.md).
//
// Serves target/wpt over HTTP with tests/wpt/recorder.js in place of
// /resources/check-layout-th.js (and stubs for testharness.js), loads each
// test that uses check-layout-th.js in headless Chromium over the DevTools
// protocol, and writes the cases it records to target/wpt-cases/<path>.xml.
//
//   node tests/wpt/extract.mjs [--filter css/css-flexbox] [--chrome /usr/bin/chromium]
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, '../..');
const wpt = path.join(repo, 'target/wpt');
const out = path.join(repo, 'target/wpt-cases');
const args = process.argv.slice(2);
const option = (name, fallback) => { const at = args.indexOf(name); return at < 0 ? fallback : args.splice(at, 2)[1]; };
const filter = option('--filter', '');
const binary = option('--chrome', process.env.CHROMIUM || '/usr/bin/chromium');
const DIRS = ['css/css-flexbox', 'css/css-grid', 'css/css-sizing', 'css/css-align', 'css/css-position', 'css/CSS2/normal-flow'];

if (!fs.existsSync(path.join(wpt, 'resources/check-layout-th.js'))) {
  console.error('no web-platform-tests checkout: run tests/wpt/fetch.sh');
  process.exit(1);
}

// The tests: HTML files that load check-layout-th.js.
const tests = [];
const walk = (dir) => {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) { if (entry.name !== 'support' && entry.name !== 'reference') walk(full); continue; }
    if (!/\.html?$/.test(entry.name) || entry.name.includes('-ref.')) continue;
    if (fs.readFileSync(full, 'utf8').includes('check-layout-th.js')) tests.push(path.relative(wpt, full));
  }
};
for (const dir of DIRS) walk(path.join(wpt, dir));
const selected = tests.filter((t) => t.includes(filter)).sort();

// The server: WPT's files, with the recorder in place of the harness.
const recorder = fs.readFileSync(path.join(here, 'recorder.js'));
const TYPES = { '.html': 'text/html', '.htm': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.ttf': 'font/ttf', '.woff': 'font/woff', '.woff2': 'font/woff2', '.png': 'image/png', '.svg': 'image/svg+xml' };
const server = http.createServer((request, response) => {
  const url = decodeURIComponent(new URL(request.url, 'http://x').pathname);
  if (url === '/resources/check-layout-th.js') { response.writeHead(200, { 'content-type': TYPES['.js'] }); response.end(recorder); return; }
  if (url === '/resources/testharness.js' || url === '/resources/testharnessreport.js') { response.writeHead(200, { 'content-type': TYPES['.js'] }); response.end(''); return; }
  const file = path.join(wpt, path.normalize(url));
  if (!file.startsWith(wpt) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) { response.writeHead(404); response.end(); return; }
  response.writeHead(200, { 'content-type': TYPES[path.extname(file)] || 'application/octet-stream' });
  fs.createReadStream(file).pipe(response);
});
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
const origin = `http://127.0.0.1:${server.address().port}`;

// Chromium over the DevTools protocol (as benchmarks/chrome/chrome.mjs).
const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'craft-wpt-'));
const chrome = spawn(binary, [
  '--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`,
  '--no-first-run', '--no-default-browser-check', '--disable-extensions', '--disable-gpu',
  '--hide-scrollbars=false', '--window-size=800,600', 'about:blank',
], { stdio: ['ignore', 'ignore', 'pipe'] });
const quit = () => { try { chrome.kill(); } catch {} try { server.close(); } catch {} try { fs.rmSync(profile, { recursive: true, force: true }); } catch {} };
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
const once = (predicate, ms) => new Promise((resolve) => {
  const listener = (data) => { if (predicate(data)) { listeners.delete(listener); resolve(data); } };
  listeners.add(listener);
  setTimeout(() => { listeners.delete(listener); resolve(null); }, ms);
});

const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
await send('Page.enable', {}, sessionId);
await send('Emulation.setDeviceMetricsOverride', { width: 800, height: 600, deviceScaleFactor: 1, mobile: false }, sessionId);

fs.rmSync(out, { recursive: true, force: true });
let written = 0, cases = 0;
for (const [index, test] of selected.entries()) {
  const loaded = once((d) => d.method === 'Page.loadEventFired' && d.sessionId === sessionId, 10000);
  await send('Page.navigate', { url: `${origin}/${test}` }, sessionId);
  await loaded;
  // Fonts, then any checkLayout run from a timeout or a promise.
  const result = await send('Runtime.evaluate', {
    expression: `document.fonts.ready.then(() => new Promise((r) => setTimeout(r, 50))).then(() => JSON.stringify(window.__craftCases || []))`,
    awaitPromise: true, returnByValue: true,
  }, sessionId);
  const recorded = JSON.parse(result.result?.value || '[]');
  if (recorded.length) {
    const file = path.join(out, test.replace(/\.html?$/, '.xml'));
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, `<wpt path="${test}">\n${recorded.join('')}</wpt>\n`);
    written += 1;
    cases += recorded.length;
  }
  if ((index + 1) % 100 === 0) console.error(`${index + 1}/${selected.length}`);
}
console.log(`${selected.length} tests, ${written} with cases, ${cases} cases, in ${path.relative(repo, out)}`);
process.exit(0);
