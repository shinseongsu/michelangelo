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

export const KIND_LABEL: Record<CheckKind, string> = { design: '디자인', accessibility: '접근성', writing: '문체' };

export const CATEGORY_LABEL: Record<keyof CoverageByCategory, string> = { color: '색', radius: '모서리', spacing: '간격', fontSize: '글자 크기' };

export const RULE_LABEL: Record<string, string> = {
  'token-color': '색 토큰',
  'token-radius': '모서리 토큰',
  'token-spacing': '간격 토큰',
  'token-font-size': '글자 크기 토큰',
  'pattern-primary-action': '주요 버튼 위치',
  'component-detached': '떨어져 나온 레이어',
  contrast: '글자 대비',
  'touch-target-min': '누르는 영역 (최소)',
  'touch-target': '누르는 영역 (권장)',
  'image-alt': '이미지 대체 텍스트',
  'pressable-name': '링크·버튼 이름',
  'text-scale-fixed': '글자 배율에 안 커짐',
  'large-text-clip': '큰 글씨에서 잘림(추정)',
  'button-states': '버튼 상태',
  dictionary: '바꿀 말',
  ending: '끝맺음',
  'no-title-period': '제목 마침표',
  'no-double-space': '띄어쓰기 두 번',
};

/** "42%" for a coverage rate, or "—" when nothing of that kind is in the design. */
export const percent = (c: Coverage | undefined) => (c && c.rate !== null ? `${Math.round(c.rate * 100)}%` : '—');

/** The canvas page name for an id, for a finding's meta line. */
export function pageName(doc: DesignDoc, id: string): string {
  const page = (doc as DesignDoc & { pages?: { id: string; name?: string }[] }).pages?.find((p) => p.id === id);
  return page?.name ?? '';
}

/** Rules in the report, most findings first, for the filter chips. */
export function ruleCounts(report: CheckReport): { rule: string; count: number }[] {
  return Object.entries(report.summary.byRule)
    .map(([rule, count]) => ({ rule, count }))
    .sort((a, b) => b.count - a.count || a.rule.localeCompare(b.rule));
}

/** Short text for a value before or after a fix. */
export function showValue(v: unknown): string {
  if (v === undefined || v === null) return '(없음)';
  const text = typeof v === 'string' ? v : JSON.stringify(v);
  return text.length > 60 ? `${text.slice(0, 59)}…` : text;
}

/** A design check with nothing to compare: values are written by hand, but no token is used. */
const noTokens = (report: CheckReport) =>
  report.kind === 'design' && !report.findings.length && Object.values(report.coverage?.document ?? {}).some((c) => c.total > 0 && c.tokens === 0);

/** The summary line: "오류 2 · 경고 5 · 참고 1", or that nothing was found. */
export function summaryText(report: CheckReport): string {
  const { errors, warnings, info } = report.summary;
  const parts = [errors && `오류 ${errors}`, warnings && `경고 ${warnings}`, info && `참고 ${info}`].filter(Boolean);
  if (parts.length) return parts.join(' · ');
  return noTokens(report) ? '같은 값의 토큰이 없어 바꿀 곳을 찾지 못했어요. 아래 토큰 후보로 디자인 값을 만들어 보세요' : '찾은 문제가 없어요';
}

/** The summary's color: red with errors, yellow with warnings or nothing to compare, else green. */
export function summaryTone(report: CheckReport): 'bad' | 'warn' | 'good' {
  if (report.summary.errors) return 'bad';
  return report.summary.warnings || noTokens(report) ? 'warn' : 'good';
}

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
