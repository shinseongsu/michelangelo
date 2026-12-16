import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { CheckKind, CheckReport, FixResult } from './checks';
import type { DesignDoc } from './doc';

/** A code component's source as read by the app: path relative to the project when inside it. */
export interface SourceFile {
  path: string;
  text: string;
}

/** One generated code file. */
export interface CodeFile {
  path: string;
  text: string;
}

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
  /** The exported site for the preview, made by the Rust core. */
  exportHtml(doc: DesignDoc, startPage?: string, preview?: boolean): Promise<string>;
  /** Exports the site to an HTML file; no path when the person cancels. */
  exportSite(doc: DesignDoc): Promise<{ path?: string }>;
  /** Asks where to save a file (Lottie JSON, video, GIF) and writes it; no path when the person cancels. */
  exportFile(name: string, data: Uint8Array, mime: string): Promise<{ path?: string; error?: string }>;
  /** 점검: the Rust core's reports for a document, with the project's design/check-rules.json. */
  check(doc: DesignDoc, kinds: CheckKind[]): Promise<Partial<Record<CheckKind, CheckReport>>>;
  /** The document with check fixes applied: the named findings, or every fixable one without keys. */
  fix(doc: DesignDoc, kinds: CheckKind[], keys?: string[]): Promise<FixResult>;
  /** 디자인 시스템: usages, unused, token renaming, the token palette, and component specs from the Rust core (`library::run`). */
  library<T = unknown>(doc: DesignDoc, op: string, args?: Record<string, unknown>): Promise<T>;
  /** Where design files in another folder use this design's token or component (desktop app only). */
  externalUsages?(folder: string, query: { token?: string; component?: string }): Promise<unknown>;
  /** Asks for a folder; null when the person cancels (desktop app only). */
  chooseFolder?(title: string): Promise<string | null>;
  /** Asks for a code component's source file and reads it; null when the person cancels (desktop app only). */
  pickSource?(): Promise<SourceFile | null>;
  /** Reads a source file named by a code connection, relative to the project (desktop app only). */
  readSource?(path: string): Promise<SourceFile>;
  /** Asks for a folder and writes generated code files into it; null when the person cancels (desktop app only). */
  saveCodeFiles?(files: CodeFile[]): Promise<string | null>;
  /** Sends the answer to an MCP `check_site` request back to the server (desktop app only). */
  siteCheckDone?(id: string, answer: { report?: unknown; error?: string }): Promise<void>;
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
  async exportHtml(doc, startPage) {
    const res = await fetch(`/api/export${startPage ? `?start=${encodeURIComponent(startPage)}` : ''}`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(doc),
    });
    return res.text();
  },
  async exportSite(doc) {
    const html = await this.exportHtml(doc);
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
  async check(doc, kinds) {
    const res = await fetch('/api/check', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ doc, kinds }) });
    if (!res.ok) throw new Error(await res.text());
    return res.json();
  },
  async fix(doc, kinds, keys) {
    const res = await fetch('/api/fix', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ doc, kinds, keys }) });
    if (!res.ok) throw new Error(await res.text());
    return res.json();
  },
  async library(doc, op, args) {
    const res = await fetch('/api/library', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ ...args, doc, op }) });
    if (!res.ok) throw new Error(await res.text());
    return res.json();
  },
  onUpdate: (handler) => hotListener('design:update', handler),
  onError: (handler) => hotListener('design:error', handler),
};

/** Subscribes to a Tauri event; the returned function unsubscribes even if called before `listen` settles. */
function tauriListener<T>(event: string, handler: (payload: T) => void) {
  const off = listen<T>(event, (e) => handler(e.payload));
  return () => void off.then((unlisten) => unlisten());
}

/** What the Rust core sends for a design file: the checked document, or the problems. */
interface Parsed {
  doc?: DesignDoc;
  errors?: string[];
}

/**
 * Tauri mode. Rust reads, writes, and watches design/page.json; its core (`michelangelo-core`) is the
 * single validator, for loads, saves, and external edits alike, and makes the exported site.
 */
const tauri: DesignTransport = {
  async load() {
    try {
      const { doc, errors } = await invoke<Parsed>('design_load');
      return { doc, errors: errors ?? [] };
    } catch (e) {
      return { errors: [String(e)] };
    }
  },
  async save(value) {
    try {
      // The document goes as the raw request body; Rust checks it and writes it formatted, or returns the problems.
      const errors = await invoke<string[]>('design_save', new TextEncoder().encode(JSON.stringify(value)));
      return { errors };
    } catch (e) {
      return { errors: [String(e)] };
    }
  },
  // The preview keeps the token modes picked in the editor even when a mode's media query matches.
  exportHtml: (doc, startPage, preview) => invoke<string>('design_export_html', { doc, startPage, forceModes: Boolean(preview) }),
  async exportSite(doc) {
    try {
      const { path } = await invoke<{ path: string | null }>('design_export', { doc });
      return path ? { path } : {};
    } catch {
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
  // The document goes as the raw request body, as for saving; the core answers with JSON.
  check: (doc, kinds) => invoke('design_check', new TextEncoder().encode(JSON.stringify({ doc, kinds }))),
  fix: (doc, kinds, keys) => invoke('design_fix', new TextEncoder().encode(JSON.stringify({ doc, kinds, keys }))),
  library: (doc, op, args) => invoke('design_library', new TextEncoder().encode(JSON.stringify({ ...args, doc, op }))),
  externalUsages: (folder, query) => invoke('design_external_usages', { folder, token: query.token ?? null, component: query.component ?? null }),
  chooseFolder: (title) => invoke<string | null>('choose_folder', { title }),
  pickSource: () => invoke<SourceFile | null>('code_source_pick'),
  readSource: (path) => invoke<SourceFile>('code_source_read', { path }),
  saveCodeFiles: (files) => invoke<string | null>('code_files_save', { files }),
  siteCheckDone: (id, answer) => invoke('site_check_done', new TextEncoder().encode(JSON.stringify({ id, ...answer }))),
  onUpdate: (handler) =>
    tauriListener<Parsed>('design:changed', ({ doc }) => {
      if (doc) handler({ doc });
    }),
  onError(handler) {
    const offInvalid = tauriListener<Parsed>('design:changed', ({ doc, errors }) => {
      if (!doc) handler({ errors: errors ?? [] });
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
