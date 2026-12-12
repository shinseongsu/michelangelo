import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { parseDoc } from './doc';
import type { DesignDoc } from './doc';

export interface LoadResult {
  doc?: DesignDoc;
  errors: string[];
}

interface UpdatePayload {
  doc: DesignDoc;
}

interface ErrorPayload {
  errors: string[];
}

interface DesignTransport {
  load(): Promise<LoadResult>;
  save(doc: DesignDoc): Promise<{ errors: string[] }>;
  exportHtml(html: string): Promise<{ path?: string }>;
  /** Asks where to save a file (Lottie JSON, video, GIF) and writes it; no path when the person cancels. */
  exportFile(name: string, data: Uint8Array, mime: string): Promise<{ path?: string; error?: string }>;
  onUpdate(handler: (payload: UpdatePayload) => void): () => void;
  onError(handler: (payload: ErrorPayload) => void): () => void;
}

declare global {
  interface Window {
    designApi?: DesignTransport;
    __TAURI_INTERNALS__?: unknown;
  }
}

function hotListener<T>(event: string, handler: (payload: T) => void) {
  const hot = import.meta.hot;
  if (!hot) return () => {};
  hot.on(event, handler);
  return () => hot.off(event, handler);
}

/** Browser mode, backed by the Vite dev server plugin. */
const devServer: DesignTransport = {
  async load() {
    const res = await fetch('/api/doc');
    const body = await res.json();
    return { doc: body.doc, errors: body.errors ?? [] };
  },
  async save(doc) {
    const res = await fetch('/api/doc', {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(doc),
    });
    const body = await res.json();
    return { errors: body.errors ?? [] };
  },
  async exportHtml(html) {
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([html], { type: 'text/html' }));
    a.download = 'site.html';
    a.click();
    URL.revokeObjectURL(a.href);
    return { path: 'site.html' };
  },
  async exportFile(name, data, mime) {
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([data as BlobPart], { type: mime }));
    a.download = name;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
    return { path: name };
  },
  onUpdate: (handler) => hotListener('design:update', handler),
  onError: (handler) => hotListener('design:error', handler),
};

/** Subscribes to a Tauri event; the returned function unsubscribes even if called before `listen` settles. */
function tauriListener<T>(event: string, handler: (payload: T) => void) {
  const off = listen<T>(event, (e) => handler(e.payload));
  return () => void off.then((unlisten) => unlisten());
}

let worker: Worker | undefined;
let nextId = 0;
const pending = new Map<number, (result: { bytes?: Uint8Array; errors: string[] }) => void>();

/**
 * Validates and formats a save in a worker. Only the compact stringify stays on the main thread; if
 * workers are unavailable it falls back to doing everything here.
 */
function serialize(value: DesignDoc): Promise<{ bytes?: Uint8Array; errors: string[] }> {
  const compact = JSON.stringify(value);
  try {
    worker ??= new Worker(new URL('./saveWorker.ts', import.meta.url), { type: 'module' });
    worker.onmessage = (e: MessageEvent<{ id: number; bytes?: Uint8Array; errors: string[] }>) => {
      pending.get(e.data.id)?.(e.data);
      pending.delete(e.data.id);
    };
  } catch {
    const { doc, errors } = parseDoc(compact);
    return Promise.resolve(doc ? { bytes: new TextEncoder().encode(`${JSON.stringify(doc, null, 2)}\n`), errors } : { errors });
  }
  const id = nextId++;
  return new Promise((resolve) => {
    pending.set(id, resolve);
    worker!.postMessage({ id, text: compact });
  });
}

/**
 * Tauri mode. Rust reads, writes, and watches design/page.json and sends raw text; parseDoc here is
 * the single validator, for loads, saves, and external edits alike.
 */
const tauri: DesignTransport = {
  async load() {
    try {
      return parseDoc(await invoke<string>('design_load'));
    } catch (e) {
      return { errors: [String(e)] };
    }
  },
  async save(value) {
    const { bytes, errors } = await serialize(value);
    if (!bytes) return { errors };
    try {
      // The bytes go as the raw request body; a JSON argument would escape and copy the whole file again.
      await invoke('design_save', bytes);
      return { errors: [] };
    } catch (e) {
      return { errors: [String(e)] };
    }
  },
  async exportHtml(html) {
    try {
      const { path } = await invoke<{ path: string | null }>('design_export', { html });
      return path ? { path } : {};
    } catch (e) {
      return {};
    }
  },
  async exportFile(name, data) {
    try {
      // The bytes go as the raw request body, not as a JSON array of numbers.
      const { path } = await invoke<{ path: string | null }>('design_export_file', data, { headers: { 'x-file-name': encodeURIComponent(name) } });
      return path ? { path } : {};
    } catch (e) {
      return { error: String(e) };
    }
  },
  onUpdate: (handler) =>
    tauriListener<{ text: string }>('design:changed', ({ text }) => {
      const { doc } = parseDoc(text);
      if (doc) handler({ doc });
    }),
  onError(handler) {
    const offInvalid = tauriListener<{ text: string }>('design:changed', ({ text }) => {
      const { doc, errors } = parseDoc(text);
      if (!doc) handler({ errors });
    });
    const offRead = tauriListener<ErrorPayload>('design:error', handler);
    return () => {
      offInvalid();
      offRead();
    };
  },
};

/**
 * WKWebView ignores `-webkit-app-region`, so the bars that are drag regions in styles.css move the
 * window through Tauri instead (double-click zooms, as in other Mac apps).
 */
function dragByTopBars() {
  const bar = (e: MouseEvent) => {
    const target = e.target as Element | null;
    if (e.button !== 0 || !target?.closest('.topbar, .preview-bar, .launcher-top')) return false;
    return !target.closest('button, input, select, textarea, a, label, [contenteditable], .bp-chip');
  };
  document.addEventListener('mousedown', (e) => {
    if (bar(e) && e.detail === 1) void getCurrentWindow().startDragging();
  });
  document.addEventListener('dblclick', (e) => {
    if (bar(e)) void getCurrentWindow().toggleMaximize();
  });
}

// In the Tauri shell, expose the transport as `window.designApi`, so
// the app root gets its `native` class (room for the traffic lights) without other changes.
if (window.__TAURI_INTERNALS__ && !window.designApi) {
  window.designApi = tauri;
  dragByTopBars();
}

export const transport: DesignTransport = window.designApi ?? devServer;
