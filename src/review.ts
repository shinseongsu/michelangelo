import { rust } from './core';
import type { DesignDoc, DesignNode } from './doc';
import { collectComponents } from './resolve';

/**
 * Review marks on top-level frames (`status: "ready"`, 검토 완료) and whether a frame changed since (변경됨). The rules
 * are the Rust core's `review` module; the editor sends only the frames and the main components they may use.
 */
export const READY = 'ready';

export type ReviewState = 'ready' | 'changed';

/** The frames given plus every main component, which is all a frame hash reads. */
function hashInput(doc: DesignDoc, frames: DesignNode[]) {
  return { nodes: [...frames, ...collectComponents(doc.nodes).values()] };
}

/** FNV-1a over UTF-16 code units, as hex. */
export const fnv = (text: string) => rust<string>('fnv', { text });

export const frameHash = (doc: DesignDoc, frame: DesignNode) => rust<string>('frame_hash', { doc: hashInput(doc, [frame]), id: frame.id });

/** Every reviewed top-level frame: `ready`, or `changed` when it no longer matches its review. */
export function reviewStates(doc: DesignDoc): Map<string, ReviewState> {
  const frames = doc.nodes.filter((n) => n.type === 'frame' && n.status === READY);
  if (!frames.length) return new Map();
  return new Map(Object.entries(rust<Record<string, ReviewState>>('review_states', { doc: hashInput(doc, frames) })));
}

/** The document with a top-level frame marked reviewed now, or with the mark taken off. */
export function markReady(doc: DesignDoc, id: string, ready: boolean): DesignDoc {
  const frame = doc.nodes.find((n) => n.id === id && n.type === 'frame');
  if (!frame) return doc;
  const now = new Date().toISOString().replace(/\.\d+Z$/, 'Z');
  const marked = rust<DesignNode>('mark_ready', { doc: hashInput(doc, [frame]), id, ready, now });
  return { ...doc, nodes: doc.nodes.map((n) => (n === frame ? marked : n)) };
}
