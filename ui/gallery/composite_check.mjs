// Run after gallery/build.sh. This fixture and the headless renderer stay
// outside www/. An optional first argument selects a different WASM binding.
import { createRequire } from 'node:module';
import { openHeadlessGallery } from './headless_fixture.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 820 } });
  await openHeadlessGallery(page, process.argv[2], new URL('./headless/composite-check.html', import.meta.url));
  await page.waitForFunction(() => document.querySelector('#result').textContent !== 'running', null, { timeout: 150000 });
  const result = await page.locator('#result').textContent();
  console.log(result);
  if (!result.startsWith('RESULT composited_steps=10 ') || result.split('self 0/0 ').length !== 11) process.exitCode = 1;
} finally {
  await browser.close();
}
