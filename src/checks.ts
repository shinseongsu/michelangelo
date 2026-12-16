import { lazy, reportLabels, rust } from './core';
import type { DesignDoc } from './doc';
import type { TextCheckResult } from './TextCheckPanel';

/**
 * 점검 (design, accessibility, and writing checks). The rules live in the Rust core
 * (src-tauri/core/src/check) and in the project's design/check-rules.json; the editor asks the core
 * through the transport and shows the report. These are the report's shapes and small helpers for
 * showing it.
 */

export type CheckKind = 'design' | 'accessibility' | 'writing';
export type CheckSeverity = 'error' | 'warn' | 'info';

export interface CheckFix {
  pointer: string;
  set?: unknown;
  replace?: string;
  with?: string;
}

export interface CheckFinding {
  key: string;
  rule: string;
  severity: CheckSeverity;
  nodeId: string;
  /** Breakpoint or variant whose override holds the value. */
  context?: string;
  /** Canvas page id. */
  page: string;
  path: string;
  message: string;
  current?: unknown;
  suggestion?: string;
  token?: string;
  /** The fix keeps the look (or follows a rule the project wrote), so it can be applied without review. */
  fixable: boolean;
  fix?: CheckFix;
  ratio?: number;
}

export interface Coverage {
  tokens: number;
  total: number;
  rate: number | null;
}

export type CoverageByCategory = Record<'color' | 'radius' | 'spacing' | 'fontSize', Coverage>;

export interface CheckReport {
  kind: CheckKind;
  summary: { errors: number; warnings: number; info: number; fixable: number; byRule: Record<string, number> };
  findings: CheckFinding[];
  truncated?: number;
  /** Findings layers turned off with their own `lint` setting. */
  ignoredByLayer?: number;
  configErrors?: string[];
  notes?: string[];
  coverage?: { document: CoverageByCategory; pages: { id: string; name: string; coverage: CoverageByCategory }[] };
  candidates?: Partial<Record<keyof CoverageByCategory, { value: string; count: number }[]>>;
  contrast?: { checked: number; unknown: number; themes: string[]; failingPairs: { text: string; background: string; ratio: number; count: number }[] };
}

export interface AppliedFix {
  key: string;
  path: string;
  before?: unknown;
  after?: unknown;
  skipped?: string;
}

export interface FixResult {
  doc: DesignDoc;
  applied: AppliedFix[];
}

export const KIND_LABEL: Record<CheckKind, string> = lazy(() => reportLabels().kind as Record<CheckKind, string>);

export const CATEGORY_LABEL: Record<keyof CoverageByCategory, string> = lazy(() => reportLabels().category as Record<keyof CoverageByCategory, string>);

export const RULE_LABEL: Record<string, string> = lazy(() => reportLabels().rule);

/** "42%" for a coverage rate, or "—" when nothing of that kind is in the design. */
export const percent = (c: Coverage | undefined): string => rust('percent', { coverage: c });

/** The canvas page name for an id, for a finding's meta line. */
export function pageName(doc: DesignDoc, id: string): string {
  const page = (doc as DesignDoc & { pages?: { id: string; name?: string }[] }).pages?.find((p) => p.id === id);
  return page?.name ?? '';
}

/** Rules in the report, most findings first, for the filter chips. */
export const ruleCounts = (report: CheckReport): { rule: string; count: number }[] => rust('rule_counts', { report: { summary: report.summary } });

/** Short text for a value before or after a fix. */
export const showValue = (v: unknown): string => rust('show_value', { value: v });

/** Only what the summary reads of a report. */
const summaryPart = (r: CheckReport) => ({
  kind: r.kind,
  summary: r.summary,
  findings: r.findings.length ? [0] : [],
  coverage: r.coverage && { document: r.coverage.document },
});

/** The summary line: "오류 2 · 경고 5 · 참고 1", or that nothing was found. */
export const summaryText = (report: CheckReport): string => rust('summary_text', { report: summaryPart(report) });

/** The summary's color: red with errors, yellow with warnings or nothing to compare, else green. */
export const summaryTone = (report: CheckReport): 'bad' | 'warn' | 'good' => rust('summary_tone', { report: summaryPart(report) });

/** Copy that breaks at a larger font size, from 문구 점검, shown with the accessibility results. */
export interface LargeTextItem {
  key: string;
  id: string;
  context: string | null;
  severity: 'error' | 'warn';
  message: string;
  scale: number;
}

/** Copy that breaks only once fonts are larger, from the last full 문구 점검 of this design (null when it has not run). */
export function largeTextItems(full: TextCheckResult | null, doc: DesignDoc): LargeTextItem[] | null {
  if (!full || full.doc !== doc) return null;
  return full.findings
    .filter((f) => f.stress.fontScale > 1)
    .map((f) => ({ key: f.key, id: f.id, context: f.context, severity: f.severity, message: f.message, scale: f.stress.fontScale }));
}
