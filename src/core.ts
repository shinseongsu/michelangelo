/**
 * The Rust core (src-tauri/core) built as WebAssembly (`npm run build:wasm` → src/wasm). The editor calls it for the
 * same rules the app and the MCP server use, so there is one copy of them. `initCore` must finish before any call.
 */
import init from './wasm/core.js';
import * as wasm from './wasm/core.js';

let ready = false;

/** Loads the module: from its file next to the page, or from the bytes given (tests in Node). */
export async function initCore(bytes?: BufferSource): Promise<void> {
  if (ready) return;
  await init(bytes ? { module_or_path: bytes } : undefined);
  ready = true;
}

/** The loaded module; throws when `initCore` has not finished. */
export function core(): typeof wasm {
  if (!ready) throw new Error('Rust core is not loaded yet (initCore)');
  return wasm;
}

/** Runs an operation of the Rust core (src-tauri/wasm/src/ops) on JSON arguments; throws its error message. */
export function rust<T>(op: string, args: unknown): T {
  const out = JSON.parse(core().call(op, JSON.stringify(args))) as { ok?: T; error?: string };
  if (out.error !== undefined) throw new Error(out.error);
  return out.ok as T;
}
