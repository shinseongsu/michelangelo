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

/** Strings at least this long (pictures as data URIs, Lottie JSON) stay in the page; the core gets a short stand-in. */
const LONG = 512;
const STAND_IN = '\u0000long:';

/** The value with long strings swapped for stand-ins, and the strings by stand-in number. */
function lighten(value: unknown, long: string[]): unknown {
  if (typeof value === 'string') {
    if (value.length < LONG) return value;
    long.push(value);
    return STAND_IN + (long.length - 1);
  }
  if (Array.isArray(value)) return value.map((v) => lighten(v, long));
  if (value && typeof value === 'object') {
    const out: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(value)) out[k] = lighten(v, long);
    return out;
  }
  return value;
}

/** `next` with stand-ins put back, reusing every part of `old` that is the same, so unchanged layers keep their identity. */
function restore(next: unknown, old: unknown, long: string[]): unknown {
  if (typeof next === 'string') {
    const back = next.startsWith(STAND_IN) ? long[Number(next.slice(STAND_IN.length))] : next;
    return back === old ? old : back;
  }
  if (Array.isArray(next)) {
    const before = Array.isArray(old) ? old : [];
    // Layers are matched by id when the list was reordered or changed in length.
    const byId = new Map(before.map((o) => [o && typeof o === 'object' ? (o as { id?: unknown }).id : undefined, o]));
    const out = next.map((v, i) => {
      const id = v && typeof v === 'object' ? (v as { id?: unknown }).id : undefined;
      return restore(v, id !== undefined && byId.has(id) ? byId.get(id) : before[i], long);
    });
    return out.length === before.length && out.every((v, i) => v === before[i]) ? old : out;
  }
  if (next && typeof next === 'object') {
    const before = old && typeof old === 'object' && !Array.isArray(old) ? (old as Record<string, unknown>) : {};
    const out: Record<string, unknown> = {};
    let same = Object.keys(before).length === Object.keys(next).length;
    for (const [k, v] of Object.entries(next)) {
      out[k] = restore(v, before[k], long);
      if (out[k] !== before[k]) same = false;
    }
    return same ? old : out;
  }
  return next === old ? old : next;
}

/**
 * Runs an operation of the core that edits the whole document (`{ doc, … }` → `{ doc, … }`). Pictures and other long
 * strings do not cross into the core, and what the core left as it was comes back as the same objects.
 */
export function rustEdit<D, R extends { doc: D }>(doc: D, op: string, args: object): R {
  const long: string[] = [];
  const out = rust<R>(op, { ...args, doc: lighten(doc, long) });
  return { ...out, doc: restore(out.doc, doc, long) as D };
}

/** A table the core holds (labels and the like), loaded on first use; reads like the plain object. */
export function lazy<T extends object>(load: () => T): T {
  let value: T | undefined;
  const get = () => (value ??= load());
  return new Proxy({} as T, {
    get: (_, key) => Reflect.get(get(), key),
    has: (_, key) => Reflect.has(get(), key),
    ownKeys: () => Reflect.ownKeys(get()),
    getOwnPropertyDescriptor: (_, key) => {
      const d = Reflect.getOwnPropertyDescriptor(get(), key);
      return d && { ...d, configurable: true };
    },
  });
}

interface Labels {
  kind: Record<string, string>;
  category: Record<string, string>;
  rule: Record<string, string>;
  checkStatus: Record<string, string>;
  change: Record<string, string>;
  wcagTags: string[];
}
let labels: Labels | undefined;
/** Names the panels show for check kinds, rules, statuses, and changes (src-tauri/wasm/src/ops/report.rs). */
export const reportLabels = (): Labels => (labels ??= rust<Labels>('report_labels', {}));
