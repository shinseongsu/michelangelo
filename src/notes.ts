import { rust } from './core';
import { canvasPages, nodesOnPage } from './doc';
import type { DesignDoc, DesignNode } from './doc';

/**
 * Review notes (메모) in the document's top-level `notes` list. The Rust core
 * (src-tauri/core/src/library/notes.rs) owns the format and the edits: the editor sends it only the
 * `notes` list (as WebAssembly), the MCP server the whole document. test/notes.test.ts pins the shape.
 */
export interface NoteReply {
  author: string;
  text: string;
  date: string;
}

export interface Note {
  id: string;
  /** Layer id (`<instance>::<layer>` inside an instance), or "" for a spot on the canvas. */
  layer: string;
  author: string;
  text: string;
  /** ISO 8601. */
  date: string;
  resolved: boolean;
  resolvedAt?: string;
  resolvedBy?: string;
  /** Canvas page and position of a note on an empty spot. */
  page?: string;
  /** Breakpoint or variant id the note is about; opening the note shows the layer there. */
  context?: string;
  x?: number;
  y?: number;
  replies?: NoteReply[];
}

type WithNotes = DesignDoc & { notes?: Note[] };

const NO_NOTES: Note[] = [];
/** The document's notes; the same empty list each time when it has none, so effects that depend on it stay put. */
export const notesOf = (doc: DesignDoc): Note[] => (doc as WithNotes).notes ?? NO_NOTES;

/** The time now as the core writes it: ISO 8601 in UTC without milliseconds. */
export const nowIso = (date = new Date()) => date.toISOString().replace(/\.\d{3}Z$/, 'Z');

const withNotes = (doc: DesignDoc, notes: Note[]): DesignDoc => ({ ...doc, notes }) as WithNotes;

/** Runs a note operation of the Rust core on the document's notes only. */
const onNotes = (doc: DesignDoc, op: string, args: object, now = nowIso()) => withNotes(doc, rust<Note[]>(op, { notes: notesOf(doc), now, ...args }));

/** Adds a note on a layer, or on a spot of a canvas page when `layer` is empty. */
export function addNote(
  doc: DesignDoc,
  input: { layer: string; text: string; author: string; page?: string; x?: number; y?: number; context?: string | null },
  now = nowIso(),
) {
  const out = rust<{ notes: Note[]; id: string }>('note_add', { notes: notesOf(doc), now, ...input, context: input.context ?? undefined });
  return { doc: withNotes(doc, out.notes), id: out.id };
}

/** Closes a note; a non-empty reply (what was changed) is kept as a reply. An already closed note stays as it is. */
export function resolveNote(doc: DesignDoc, id: string, author: string, reply = '', now = nowIso()): DesignDoc {
  if (notesOf(doc).find((n) => n.id === id)?.resolved !== false) return doc;
  return onNotes(doc, 'note_resolve', { id, author, reply }, now);
}

/** Adds a reply and leaves the note open, as the core's `reply_note` does. */
export function replyNote(doc: DesignDoc, id: string, author: string, text: string, now = nowIso()): DesignDoc {
  if (!text.trim()) return doc;
  return onNotes(doc, 'note_reply', { id, author, text }, now);
}

/** "Phone 390" for a breakpoint, "Button · Size=Large" for a variant, or null when it is gone. */
export function contextLabel(doc: DesignDoc, id: string | undefined): string | null {
  if (!id) return null;
  let found: string | null = null;
  const walk = (nodes: DesignNode[]) => {
    for (const n of nodes) {
      if (found) return;
      const bp = n.breakpoints?.find((b) => b.id === id);
      if (bp) found = `${bp.name} ${bp.width}`;
      const v = n.variants?.find((x) => x.id === id);
      if (v) {
        const values = Object.entries(v.values ?? {}).map(([k, x]) => `${k}=${x}`);
        found = `${n.name ?? n.id} · ${values.length ? values.join(', ') : (v.name ?? v.id)}`;
      }
      if (n.children) walk(n.children);
    }
  };
  walk(doc.nodes);
  return found;
}

/** Every note by id with its reply count, to tell later what is new. */
export function noteMarks(doc: DesignDoc): Map<string, { replies: number; note: Note }> {
  return new Map(notesOf(doc).map((n) => [n.id, { replies: n.replies?.length ?? 0, note: n }]));
}

/** What is new in `next` compared with `seen`: notes added and notes with more replies. */
export function newActivity(seen: Map<string, { replies: number }>, next: DesignDoc): { notes: Note[]; replies: Note[] } {
  const notes: Note[] = [];
  const replies: Note[] = [];
  for (const n of notesOf(next)) {
    const before = seen.get(n.id);
    if (!before) notes.push(n);
    else if ((n.replies?.length ?? 0) > before.replies) replies.push(n);
  }
  return { notes, replies };
}

/** Opens a closed note again. */
export const reopenNote = (doc: DesignDoc, id: string): DesignDoc => onNotes(doc, 'note_reopen', { id });

/** Removes a note. */
export const deleteNote = (doc: DesignDoc, id: string): DesignDoc => onNotes(doc, 'note_remove', { id });

/** The canvas page a note is on: its layer's page, else its own `page`, else the first page. */
export function notePage(doc: DesignDoc, note: Note, topOf: Map<string, string>): string {
  const base = note.layer.split('::')[0];
  return (base && topOf.get(base)) || note.page || canvasPages(doc)[0]?.id || '';
}

/** Every layer id with the canvas page of its top-level node, for placing notes. */
export function layerPages(doc: DesignDoc): Map<string, string> {
  const out = new Map<string, string>();
  const walk = (nodes: DesignNode[], page: string) => {
    for (const n of nodes) {
      if (!out.has(n.id)) out.set(n.id, page);
      if (n.children) walk(n.children, page);
    }
  };
  for (const p of canvasPages(doc)) walk(nodesOnPage(doc, p.id), p.id);
  return out;
}

/** "3분 전", "어제", or the date, for a note's meta line. */
export function when(iso: string, now = Date.now()): string {
  const t = Date.parse(iso);
  if (Number.isNaN(t)) return iso;
  const minutes = Math.round((now - t) / 60000);
  if (minutes < 1) return '방금';
  if (minutes < 60) return `${minutes}분 전`;
  if (minutes < 60 * 24) return `${Math.round(minutes / 60)}시간 전`;
  if (minutes < 60 * 48) return '어제';
  const d = new Date(t);
  return `${d.getMonth() + 1}월 ${d.getDate()}일`;
}
