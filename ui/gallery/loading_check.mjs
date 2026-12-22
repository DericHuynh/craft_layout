// Run with CHROMIUM_PATH=/usr/bin/chromium node loading_check.mjs.
// Exercise the actual HTML before importing even the first app module.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';

const { chromium } = createRequire(import.meta.url)('playwright');
const boundary = file => readFileSync(new URL('./www/' + file, import.meta.url), 'utf8')
  .split('<script type="module">')[0];
const html = boundary('index.html');
assert.equal(boundary('artifact.html'), html, 'Rebuild artifact.sh after changing the loading boundary.');
const light = 'rgb(243, 246, 249)', dark = 'rgb(14, 18, 25)';
const gpu = process.argv.includes('--gpu');
const browser = await chromium.launch({
  executablePath: process.env.CHROMIUM_PATH,
  args: gpu ? ['--enable-unsafe-webgpu', '--use-angle=swiftshader', '--use-vulkan=swiftshader', '--enable-features=Vulkan'] : [],
});
try {
  for (const [name, scheme, saved, expected, accent] of [
    ['dark', 'dark', null, dark],
    ['light', 'light', null, light],
    ['system', 'light', 'system|dark|1|#8B5CF6|10', light],
    ['ocean', 'dark', 'ocean|midnight|1|#8B5CF6|10', light, 'rgb(3, 105, 161)'],
    ['midnight', 'light', 'midnight|light|0|#8B5CF6|10', dark, 'rgb(129, 140, 248)'],
    ['wireframe', 'dark', 'wireframe|light|1|#8B5CF6|10', 'rgb(255, 255, 255)'],
    ['custom', 'light', 'custom|forest|1|#E11D48|5', dark, 'rgb(225, 29, 72)'],
    ['invalid', 'dark', 'light|system|0|#000000|21', dark],
    ['denied', 'dark', null, dark],
  ]) {
    const page = await browser.newPage({
      colorScheme: scheme, reducedMotion: 'reduce', locale: 'ar-SA', viewport: { width: 320, height: 480 },
    });
    await page.addInitScript(({ name, saved }) => {
      if (name === 'denied') Object.defineProperty(window, 'localStorage', {
        get() { throw new DOMException('blocked', 'SecurityError'); },
      });
      if (saved) localStorage.setItem('craft.gallery.theme.v1', saved);
    }, { name, saved });
    await page.route('**/*', route => route.fulfill({ contentType: 'text/html', body: html }));
    await page.goto('http://localhost/');
    const status = page.getByRole('status');
    assert.ok(await status.isVisible());
    assert.equal(await status.evaluate(el => getComputedStyle(el).backgroundColor), expected, name);
    if (accent) assert.equal(await status.locator('.loading-mark').evaluate(el => getComputedStyle(el).backgroundColor), accent);
    assert.equal(await status.locator('.loading-caption').evaluate(el => getComputedStyle(el).direction), 'rtl');
    assert.equal(await status.evaluate(el => el.getAnimations({ subtree: true }).length), 0);
    if (name === 'system' || name === 'ocean') {
      await page.emulateMedia({ colorScheme: scheme === 'dark' ? 'light' : 'dark' });
      assert.equal(await status.evaluate(el => getComputedStyle(el).backgroundColor), name === 'system' ? dark : light);
    }
    if (process.env.SHOTS) await page.screenshot({ path: process.env.SHOTS + '/' + name + '.png' });
    await page.close();
    console.log(name, 'passed');
  }
  if (gpu) await checkApp(browser);
} finally {
  await browser.close();
}

// With --gpu load the actual bindings and WASM, including the accessibility
// mirror. Keep the same origin and storage across the two entry points.
async function checkApp(browser) {
  const page = await browser.newPage({
    viewport: { width: 1280, height: 880 }, colorScheme: 'dark', locale: 'en-US', reducedMotion: 'reduce',
  });
  const errors = [];
  page.on('pageerror', e => errors.push(e.message));
  const files = new Map([
    ['index.html', 'text/html'], ['artifact.html', 'text/html'],
    ['craft_ui_gallery.js', 'text/javascript'], ['craft-canvas.js', 'text/javascript'],
    ['craft_ui_gallery_bg.wasm', 'application/wasm'],
  ]);
  await page.route('**/*', route => {
    const path = new URL(route.request().url()).pathname.slice(1);
    if (!files.has(path)) return route.fulfill({ status: 404 });
    return route.fulfill({ contentType: files.get(path), body: readFileSync(new URL('./www/' + path, import.meta.url)) });
  });
  const saved = () => page.evaluate(() => localStorage.getItem('craft.gallery.theme.v1'));
  const boot = async file => {
    await page.goto('http://localhost/' + file);
    await page.waitForFunction(() => window.craft?.frames() > 0 || document.querySelector('#status[role="alert"]'), null, { timeout: 75000 });
    const status = page.locator('#status');
    assert.equal(await status.isVisible(), false, await status.textContent());
    assert.equal(await page.evaluate(() => craft.renderer), 'webgpu');
  };
  const toggle = page.getByTestId('Ids::Theme').first();
  const expectDark = async value => {
    await page.waitForFunction(expected => {
      const el = document.querySelector('[data-testid="Ids::Theme"]');
      return el && String(el.getAttribute('aria-checked') ?? el.checked) === String(expected);
    }, value);
  };
  await boot('index.html');
  await expectDark(true);
  await page.emulateMedia({ colorScheme: 'light' });
  await expectDark(false);
  assert.equal(await saved(), null, 'an OS event should never write a preference');
  await toggle.dispatchEvent('click');
  await expectDark(true);
  assert.match(await saved(), /^dark\|dark\|/);
  await boot('artifact.html');
  await expectDark(true);
  await page.getByTestId('ThemeIds::UiTheme').first().dispatchEvent('click');
  await page.locator('[data-testid^="ThemeIds::System"]').first().dispatchEvent('click');
  await expectDark(false);
  assert.match(await saved(), /^system\|dark\|/, 'choosing System only changes the shell');
  assert.deepEqual(errors, []);
  console.log('WebGPU first frame, live System theme, saved override and independent scopes passed');
  await page.close();
}
