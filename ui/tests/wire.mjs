// Feeds frames craft_ui writes (and corrupted copies of them) to
// web/craft-headless.js's decoder, with a canvas that records nothing, and
// checks it agrees with craft_ui's verified frame grammar (`wire`): it
// accepts exactly the frames the grammar accepts, and reads each accepted
// frame command for command as the grammar parses it.
//
//   node ui/tests/wire.mjs <corpus.json>   (written by tests/repaint.rs)
import { readFileSync } from 'node:fs';
import { drawFrame } from '../web/craft-headless.js';

const corpus = JSON.parse(readFileSync(process.argv[2], 'utf8'));
// A 2D context whose every method does nothing.
const gradient = { addColorStop() {} };
const ctx = new Proxy({}, {
  get: (_, name) => (name === 'createLinearGradient' ? () => gradient : () => {}),
  set: () => true,
});
let failures = 0;
const fail = (n, why) => {
  failures += 1;
  if (failures <= 10) console.error(`frame ${n}: ${why}`);
};
let accepted = 0;
corpus.forEach(({ ok, words, commands }, n) => {
  const seen = [];
  const env = {
    width: 4096, height: 4096, dpr: 2,
    glyphPath: () => ({}), iconPath: () => ({}), path2d: () => ({}),
    layer: () => ctx,
    trace: (code, at) => seen.push([code, at]),
  };
  let error = null;
  try {
    drawFrame(Uint32Array.from(words), ctx, env);
  } catch (e) {
    error = e;
  }
  if (ok && error) return fail(n, `the grammar accepts it, the decoder throws: ${error.message}`);
  if (!ok && !error) return fail(n, 'the grammar rejects it, the decoder draws it');
  if (ok) {
    accepted += 1;
    if (JSON.stringify(seen) !== JSON.stringify(commands)) fail(n, `commands differ: ${JSON.stringify(seen).slice(0, 200)} vs ${JSON.stringify(commands).slice(0, 200)}`);
  }
});
console.log(`${corpus.length} frames (${accepted} valid): ${failures} disagreements`);
process.exit(failures ? 1 : 0);
