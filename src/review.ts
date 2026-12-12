import type { DesignDoc, DesignNode } from './doc';
import { findNode } from './doc';

/**
 * Review marks on top-level frames (`status: "ready"`, 검토 완료) and whether a frame changed since (변경됨). The hash is
 * the Rust core's `review::frame_hash` (FNV-1a over UTF-16 code units of the frame's JSON without its canvas position
 * and review marks, then every main component it uses); test/review.test.ts pins the two together.
 */
export const READY = 'ready';
const NOT_CONTENT = ['x', 'y', 'page', 'status', 'readyHash', 'readyAt', 'readyBy'];

export function fnv(s: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return (h >>> 0).toString(16).padStart(8, '0');
}

function componentsUsed(value: unknown, out: string[]) {
  if (Array.isArray(value)) value.forEach((v) => componentsUsed(v, out));
  else if (value && typeof value === 'object') {
    const id = (value as { componentId?: unknown }).componentId;
    if (typeof id === 'string' && !out.includes(id)) out.push(id);
    Object.values(value).forEach((v) => componentsUsed(v, out));
  }
}

export function frameHash(doc: DesignDoc, frame: DesignNode): string {
  const own: Record<string, unknown> = { ...frame };
  for (const k of NOT_CONTENT) delete own[k];
  let text = JSON.stringify(own);
  const used: string[] = [];
  componentsUsed(own, used);
  for (let i = 0; i < used.length; i++) {
    const main = findNode(doc.nodes, used[i]);
    if (!main) continue;
    text += `\n${JSON.stringify(main)}`;
    componentsUsed(main, used);
  }
  return fnv(text);
}

export type ReviewState = 'ready' | 'changed';

/** Every reviewed top-level frame: `ready`, or `changed` when it no longer matches its review. */
export function reviewStates(doc: DesignDoc): Map<string, ReviewState> {
  const out = new Map<string, ReviewState>();
  for (const n of doc.nodes) {
    if (n.type === 'frame' && n.status === READY) out.set(n.id, n.readyHash === frameHash(doc, n) ? 'ready' : 'changed');
  }
  return out;
}

/** The document with a top-level frame marked reviewed now, or with the mark taken off. */
export function markReady(doc: DesignDoc, id: string, ready: boolean): DesignDoc {
  return {
    ...doc,
    nodes: doc.nodes.map((n) => {
      if (n.id !== id) return n;
      const { status: _s, readyHash: _h, readyAt: _a, readyBy: _b, ...rest } = n;
      return ready ? { ...rest, status: READY, readyHash: frameHash(doc, n), readyAt: new Date().toISOString().replace(/\.\d+Z$/, 'Z') } : rest;
    }),
  };
}
