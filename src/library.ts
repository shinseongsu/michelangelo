import type { DesignDoc, DesignNode } from './doc';

/**
 * 디자인 시스템 panel: shapes of what the Rust core answers (src-tauri/core/src/library) and small
 * helpers for showing it. The core does the work when asked, so a large design costs nothing until
 * the panel asks.
 */
export interface Usage {
  nodeId: string;
  name?: string;
  page: string;
  path: string;
  /** Style property for a token; `instance` or `swap` for a component. */
  via?: string;
  /** Breakpoint or variant whose override holds it. */
  context?: string;
  inComponent?: string;
  value?: string;
  variant?: string | null;
}

export interface UsageResult {
  count: number;
  usages: Usage[];
  truncated?: number;
  byPage: { page: string; name: string | null; count: number }[];
  byVariant?: Record<string, number>;
  affected: {
    components: { id: string; name: string; instances: number }[];
    instances?: number;
    throughComponents?: number;
    tokens?: { token: string; path: string }[];
  };
}

export interface UnusedResult {
  tokens: { id: string; name: string; kind: string }[];
  components: { id: string; name: string; page: string }[];
  variants: { component: string; id: string; values?: Record<string, string>; page: string }[];
}

export interface RenameResult {
  changes: { path: string; before: unknown; after: unknown }[];
  doc: DesignDoc;
}

export interface GeneratedFrame {
  frame: DesignNode;
  replaced: boolean;
}

export interface ComponentSpec {
  id: string;
  name: string;
  description?: string | null;
  variantAxes: { name: string; values: string[]; default: string }[];
  variants: { id: string; values: Record<string, string>; default?: boolean }[];
  properties: { name: string; type: string; layerName: string; default: unknown }[];
  tokens: { id: string; uses: { layerName: string; property: string; variant?: string }[]; missing?: boolean }[];
  states: Record<string, { has: boolean; variants: string[] }>;
  checklist?: ChecklistItem[];
  usage?: { instances: number; throughComponents: number } | null;
}

/** One line of a component's checklist (contrast, pressed area, states, token use). */
export interface ChecklistItem {
  id: string;
  label: string;
  status: 'ok' | 'warn' | 'fail' | 'unknown' | 'n/a';
  detail: string;
}

export const CHECK_STATUS: Record<ChecklistItem['status'], string> = {
  ok: '통과',
  warn: '확인 필요',
  fail: '고칠 것',
  unknown: '직접 확인',
  'n/a': '해당 없음',
};

/** What `refresh_specs` did: sheets made again, and out-of-date sheets a person edited (left alone). */
export interface RefreshResult {
  doc?: DesignDoc;
  refreshed: string[];
  edited: string[];
  missing: string[];
}

/** `report_design_system`: the design system in one answer. */
export interface SystemReport {
  tokens: { total: number; byKind: Record<string, number>; used: number; unused: { id: string; name: string; kind: string }[] };
  components: {
    total: number;
    used: number;
    unused: { id: string; name: string; page: string }[];
    variants: { total: number; unused: unknown[] };
    detached: { count: number; layers: { nodeId: string; page: string; component: string }[] };
  };
  coverage: { rate: number | null; tokens: number; total: number };
  checks: Record<'design' | 'accessibility' | 'writing', { errors: number; warnings: number; info: number; byRule: Record<string, number> }>;
  notes: { open: number; resolved: number };
}

/** Where another design file uses this design's token or component. */
export interface ExternalFile {
  file: string;
  error?: string;
  defined?: boolean;
  matchedBy?: 'id' | 'name';
  sameValue?: boolean;
  sameStructure?: boolean;
  value?: unknown;
  count?: number;
  usages?: Usage[];
}

export interface ExternalResult {
  searched: number;
  filesUsingIt: number;
  files: ExternalFile[];
}

/**
 * Top-level spec sheets that may need making again: their main component (or the design values)
 * changed since `before`. Only identity is compared, so this costs nothing on a large design.
 */
export function specSourcesChanged(before: DesignDoc | null, after: DesignDoc): boolean {
  const sheets = after.nodes.filter((n) => n.generated === 'component-spec' && n.generatedHash && n.generatedFrom);
  if (!sheets.length || !before || before === after) return false;
  if (before.tokens !== after.tokens) return true;
  const index = (doc: DesignDoc) => {
    const out = new Map<string, DesignNode>();
    const walk = (nodes: DesignNode[]) => {
      for (const n of nodes) {
        if (n.component) out.set(n.id, n);
        if (n.children) walk(n.children);
      }
    };
    walk(doc.nodes);
    return out;
  };
  const a = index(before);
  const b = index(after);
  return sheets.some((s) => a.get(s.generatedFrom!) !== b.get(s.generatedFrom!));
}

/** Puts a generated frame (palette, spec sheet) in the document: in place of the one with its id, or on top. */
export function placeFrame(doc: DesignDoc, frame: DesignNode): DesignDoc {
  const i = doc.nodes.findIndex((n) => n.id === frame.id);
  const nodes = i >= 0 ? doc.nodes.map((n, j) => (j === i ? frame : n)) : [...doc.nodes, frame];
  return { ...doc, nodes };
}

/** Main components in canvas order, for the component list. */
export function mainComponents(doc: DesignDoc): DesignNode[] {
  const out: DesignNode[] = [];
  const walk = (nodes: DesignNode[]) => {
    for (const n of nodes) {
      if (n.generated) continue;
      if (n.component) out.push(n);
      if (n.children) walk(n.children);
    }
  };
  walk(doc.nodes);
  return out;
}

/** "3곳 · 홈 2, 설정 1" for a usage count with its pages. */
export function usageLine(result: UsageResult): string {
  if (!result.count) return '쓰는 곳이 없어요';
  const pages = result.byPage.map((p) => `${p.name ?? '페이지'} ${p.count}`).join(', ');
  return `${result.count}곳 · ${pages}`;
}

/** What a change reaches, in one line. */
export function impactLine(result: UsageResult): string | null {
  const parts: string[] = [];
  const comps = result.affected.components;
  if (comps.length) parts.push(`컴포넌트 ${comps.length}개(${comps.map((c) => c.name).join(', ')})`);
  const instances = result.affected.instances ?? result.affected.throughComponents ?? 0;
  if (instances) parts.push(`그 인스턴스 ${instances}개`);
  if (result.affected.tokens?.length) parts.push(`토큰 ${result.affected.tokens.map((t) => t.token).join(', ')}`);
  return parts.length ? `바꾸면 함께 바뀌어요: ${parts.join(' · ')}` : null;
}

/** Whether a token id is valid: letters, digits, `_`, and `-`. */
export const validTokenId = (id: string) => /^[A-Za-z0-9_-]+$/.test(id);

/** File name for a spec's Markdown. */
export const specFileName = (spec: Pick<ComponentSpec, 'id'>) => `${spec.id.replace(/[^A-Za-z0-9_-]+/g, '-')}-spec.md`;
