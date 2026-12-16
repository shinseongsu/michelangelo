// Loads the Rust core (WebAssembly, built by `npm run build:wasm`) before a test uses it.
import { readFileSync } from 'node:fs';
import { initCore } from '../src/core';

await initCore(readFileSync(process.env.MICHELANGELO_WASM!));
