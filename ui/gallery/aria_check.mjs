// Checks craft_ui's ARIA snapshots against Playwright's: for every gallery
// page and story, the YAML the app gives (`craftScript('aria')`, from
// craft_ui::a11y::aria) must equal the YAML Playwright gives for the web
// mirror of the same frame. Build the gallery first (`./build.sh`), then
// `node aria_check.mjs` (Playwright and Chromium installed).
import { createRequire } from 'node:module';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const { chromium } = createRequire(import.meta.url)('playwright');
const port = 8797;
const server = spawn('node', [fileURLToPath(new URL('serve.mjs', import.meta.url)), String(port)], { stdio: 'ignore' });
await new Promise((r) => setTimeout(r, 800));
const browser = await chromium.launch();
const settle = (page) => page.evaluate(() => Promise.race([craftSettled(), new Promise((r) => setTimeout(r, 2000))]));
let failed = 0;
try {
  const page = await browser.newPage({ viewport: { width: 1200, height: 800 } });
  await page.goto(`http://localhost:${port}/?renderer=2d`);
  await page.waitForFunction(() => typeof window.craftSettled === 'function' && window.craft, null, { timeout: 30000 });
  await settle(page);
  const pages = await page.$$eval('[data-testid^="Page::"], [data-testid^="Story::"]', (els) => els.map((e) => e.getAttribute('data-testid')));
  for (const id of pages) {
    // A click event, as a screen reader's activation sends: a story's
    // button may be scrolled out of the viewport.
    await page.getByTestId(id).dispatchEvent('click');
    await settle(page);
    // The application element is the mirror's root: its children are the
    // app's top-level nodes.
    const theirs = (await page.locator('[role=application]').ariaSnapshot()).split('\n').slice(1).map((l) => l.slice(2)).join('\n');
    const ours = JSON.parse(await page.evaluate(() => craftScript('aria')));
    if (ours === theirs) {
      console.log(`${id}: ${ours.split('\n').length} lines agree`);
      continue;
    }
    failed++;
    const a = ours.split('\n'), b = theirs.split('\n');
    const at = a.findIndex((line, i) => line !== b[i]);
    console.log(`${id}: differs at line ${at + 1}\n  craft_ui:   ${a[at]}\n  Playwright: ${b[at]}`);
  }
} finally {
  await browser.close();
  server.kill();
}
process.exit(failed ? 1 : 0);
