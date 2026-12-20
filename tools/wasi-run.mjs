// Run a wasm32-wasip1 binary under Node's WASI, as a cargo runner:
//   CARGO_TARGET_WASM32_WASIP1_RUNNER="node tools/wasi-run.mjs" \
//     cargo test --target wasm32-wasip1
// The host file system is preopened at `/`, so absolute paths (such as
// golden files under CARGO_MANIFEST_DIR) resolve.
import { readFile } from 'node:fs/promises';
import { WASI } from 'node:wasi';
import process from 'node:process';

const [, , wasmPath, ...args] = process.argv;
const wasi = new WASI({
  version: 'preview1',
  args: [wasmPath, ...args],
  env: process.env,
  preopens: { '/': '/' },
  returnOnExit: true,
});
const module = await WebAssembly.compile(await readFile(wasmPath));
const instance = await WebAssembly.instantiate(module, wasi.getImportObject());
process.exitCode = wasi.start(instance);
