// Builds the Rust core as WebAssembly for the editor (src/wasm), so the editor runs the same rules as the app
// and the MCP server instead of a TypeScript copy. Needs the wasm32-unknown-unknown target and wasm-bindgen-cli
// at the version in src-tauri/Cargo.lock.
import { execFileSync } from 'node:child_process';
import path from 'node:path';

const root = path.resolve(import.meta.dirname, '..');
const release = !process.argv.includes('--debug');
const profile = release ? 'release' : 'debug';
execFileSync('cargo', ['build', '-p', 'michelangelo-wasm', '--target', 'wasm32-unknown-unknown', ...(release ? ['--release'] : [])], {
  cwd: path.join(root, 'src-tauri'),
  stdio: 'inherit',
});
const wasm = path.join(root, 'src-tauri/target/wasm32-unknown-unknown', profile, 'michelangelo_wasm.wasm');
execFileSync('wasm-bindgen', ['--target', 'web', '--out-dir', path.join(root, 'src/wasm'), '--out-name', 'core', wasm], { stdio: 'inherit' });
console.log(`michelangelo-wasm (${profile}) → src/wasm/core.js`);
