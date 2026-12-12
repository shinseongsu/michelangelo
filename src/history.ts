import { invoke } from '@tauri-apps/api/core';
import type { DesignDoc } from './doc';

/**
 * 기록: versions of the design in design/.history (the Rust side keeps one every 5 minutes while it saves, and named
 * ones), and what changed between two of them (the Rust core's `review::diff`). Only the desktop app has them; "current"
 * is the design as saved on disk, so the editor saves before it asks.
 */
export interface Version {
  id: string;
  label: string;
  /** Milliseconds since 1970, as text. */
  date: string;
  automatic: boolean;
  size: number;
}

export interface LayerChange {
  id: string;
  name: string;
  frame: string;
  kind: 'added' | 'removed' | 'changed' | 'moved';
  type?: string;
  changes?: { key: string; before: unknown; after: unknown }[];
  move?: { from: { parent: string | null; index: number }; to: { parent: string | null; index: number } };
}

export interface CompareReport {
  summary: { added: number; removed: number; changed: number; moved: number; frames: number };
  frames: { id: string; name: string; page: string; kind: 'added' | 'removed' | 'changed'; changes: number; component: boolean }[];
  layers: LayerChange[];
  document?: { what: string; id?: string; kind: string; before?: unknown; after?: unknown; changes?: { key: string; before: unknown; after: unknown }[] }[];
  truncated?: number;
}

export const historyAvailable = () => Boolean(window.__TAURI_INTERNALS__);

export const history = {
  list: () => invoke<Version[]>('design_history_list'),
  save: (label: string) => invoke<Version>('design_history_save', { label, automatic: false }),
  async read(id: string): Promise<DesignDoc> {
    const r = await invoke<{ doc?: DesignDoc; errors?: string[] }>('design_history_read', { id });
    if (!r.doc) throw new Error((r.errors ?? ['버전을 읽지 못했어요']).join('\n'));
    return r.doc;
  },
  remove: (id: string) => invoke<void>('design_history_delete', { id }),
  rename: (id: string, label: string) => invoke<void>('design_history_rename', { id, label }),
  compare: (from: string, to = 'current', nodeId?: string) => invoke<CompareReport>('design_history_compare', { from, to, nodeId }),
  /** One frame of a version with the components and design values it needs, for its picture. */
  frame: (id: string, frame: string) => invoke<DesignDoc>('design_history_frame', { id, frame }),
  /** Two pictures compared by the Rust core: before | after | changed pixels (red), and what changed. */
  imageDiff: (before: string, after: string, threshold = 0.1) =>
    invoke<{ png: string; summary: ImageDiffSummary }>('design_image_diff', new TextEncoder().encode(JSON.stringify({ before, after, threshold }))),
};

export interface ImageDiffSummary {
  changedPixels: number;
  totalPixels: number;
  changedRatio: number;
  changedBox: { x: number; y: number; width: number; height: number } | null;
  sizeBefore: [number, number];
  sizeAfter: [number, number];
}

export const versionDate = (v: Pick<Version, 'date'>) =>
  new Date(/^\d+$/.test(v.date) ? Number(v.date) : v.date).toLocaleString('ko-KR', { month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit' });

export const KIND_LABEL: Record<LayerChange['kind'], string> = { added: '추가', removed: '삭제', changed: '바뀜', moved: '이동' };

/** A value before or after a change, short enough for one line. */
export function shortValue(v: unknown): string {
  if (v === null || v === undefined) return '없음';
  const s = typeof v === 'string' ? v : JSON.stringify(v);
  return s.length > 60 ? `${s.slice(0, 60)}…` : s;
}

export const summaryLine = (r: CompareReport) =>
  r.summary.added + r.summary.removed + r.summary.changed + r.summary.moved === 0 && !r.document?.length
    ? '바뀐 것이 없어요'
    : `추가 ${r.summary.added} · 삭제 ${r.summary.removed} · 바뀜 ${r.summary.changed} · 이동 ${r.summary.moved} (프레임 ${r.summary.frames}개)`;
