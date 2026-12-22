// Browser tests select the Canvas renderer explicitly. These files exist
// only on Playwright's intercepted origin, never on the gallery server.
import { basename, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export const fixtureOrigin = 'http://localhost';
export const defaultBinding = fileURLToPath(new URL('./www/craft_ui_gallery.js', import.meta.url));

const javascript = 'text/javascript';
const source = name => ({ contentType: javascript, path: fileURLToPath(new URL('../web/' + name, import.meta.url)) });

export async function openHeadlessPage(page, html, { binding, scripts = {}, headers } = {}) {
  const pageSource = html instanceof URL ? { path: fileURLToPath(html) } : { body: html };
  const files = new Map([
    ['/', { contentType: 'text/html; charset=utf-8', ...pageSource }],
    ['/craft-canvas.js', source('craft-canvas.js')],
    ['/craft-headless.js', source('craft-headless.js')],
  ]);
  if (binding) {
    const path = resolve(binding);
    const wasm = path.replace(/\.js$/, '_bg.wasm');
    files.set('/craft_ui_gallery.js', { contentType: javascript, path });
    files.set('/' + basename(wasm), { contentType: 'application/wasm', path: wasm });
  }
  for (const [path, body] of Object.entries(scripts)) files.set(path, { contentType: javascript, body });
  // A worker's module imports belong to its browser context.
  await page.context().route(fixtureOrigin + '/**', route => {
    const file = files.get(new URL(route.request().url()).pathname);
    return route.fulfill(file ? { headers, ...file } : { status: 404 });
  });
  await page.goto(fixtureOrigin + '/');
}

const gallery = `<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, interactive-widget=resizes-content">
<style>
  html, body { margin: 0; height: 100%; overflow: hidden; }
  canvas { display: block; width: 100%; height: 100vh; height: 100dvh; outline: none; }
</style>
<canvas id="app" tabindex="0" aria-label="craft_ui pattern gallery"></canvas>
<script type="module">
  import init from './craft_ui_gallery.js';
  import { run } from './craft-canvas.js';
  import { createCanvasRenderer } from './craft-headless.js';
  window.craft = await run(document.querySelector('canvas'), await init(), { headless: createCanvasRenderer });
</script>
</html>`;

export function openHeadlessGallery(page, binding = defaultBinding, html = gallery) {
  return openHeadlessPage(page, html, { binding });
}
