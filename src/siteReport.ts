import { ruleHelp } from './axeKo';

/**
 * 내보낸 사이트 점검 (check_site): the report shape and the pure parts of running axe-core on the
 * exported site. The run itself (siteRun.ts) needs a browser window; this file is what the tests pin.
 */

export interface SiteNode {
  /** The layer the element was drawn from (`data-id` in the export), or the page. */
  nodeId: string;
  page: string;
  html: string;
  summary: string;
}

export interface SiteRule {
  rule: string;
  impact: string | null;
  help: string;
  helpUrl: string;
  nodes: SiteNode[];
}

export interface SiteReport {
  engine: 'axe-core';
  version: string;
  /** WCAG rule sets that ran. */
  tags: string[];
  pages: { id: string; name: string; violations: number; incomplete: number }[];
  violations: SiteRule[];
  /** Checks axe-core could not decide (for example contrast over an image): for a person to look at. */
  incomplete: { rule: string; help: string; count: number }[];
  summary: { violations: number; elements: number; incomplete: number };
}

export const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

/** Motion that starts layers hidden or moving; the check looks at the page at rest, so these are taken out. */
const MOTION_ATTRS = ['data-appear', 'data-te', 'data-loop', 'data-st', 'data-ss', 'data-pt'];

/** The exported HTML ready for checking: motion attributes removed and reduced motion on. */
export function staticSite(html: string): string {
  let out = html;
  for (const a of MOTION_ATTRS) out = out.replace(new RegExp(` ${a}="[^"]*"`, 'g'), '');
  return out.replace(/(<body[^>]*?) data-rm="[a-z]*"/, '$1 data-rm="always"');
}

interface AxeNode {
  target: unknown[];
  html: string;
  failureSummary?: string;
}

interface AxeResult {
  id: string;
  impact?: string | null;
  help: string;
  helpUrl: string;
  nodes: AxeNode[];
}

/** Adds one page's axe-core results to the report; `layerOf` finds the layer an axe target was drawn from. */
export function addPage(
  report: SiteReport,
  page: { id: string; name: string },
  result: { violations: AxeResult[]; incomplete: AxeResult[] },
  layerOf: (target: string) => string | null,
  locale?: { rules?: Record<string, { help?: string }> } | null,
) {
  for (const v of result.violations) {
    let rule = report.violations.find((r) => r.rule === v.id);
    if (!rule) {
      rule = { rule: v.id, impact: v.impact ?? null, help: ruleHelp(v.id, v.help, locale), helpUrl: v.helpUrl, nodes: [] };
      report.violations.push(rule);
    }
    for (const n of v.nodes) {
      const target = typeof n.target[0] === 'string' ? n.target[0] : '';
      rule.nodes.push({ nodeId: layerOf(target) ?? page.id, page: page.id, html: n.html.slice(0, 200), summary: (n.failureSummary ?? '').slice(0, 400) });
    }
  }
  for (const i of result.incomplete) {
    const known = report.incomplete.find((r) => r.rule === i.id);
    if (known) known.count += i.nodes.length;
    else report.incomplete.push({ rule: i.id, help: ruleHelp(i.id, i.help, locale), count: i.nodes.length });
  }
  const count = (list: AxeResult[]) => list.reduce((n, r) => n + r.nodes.length, 0);
  report.pages.push({ id: page.id, name: page.name, violations: count(result.violations), incomplete: count(result.incomplete) });
  report.summary = {
    violations: report.violations.length,
    elements: report.violations.reduce((n, r) => n + r.nodes.length, 0),
    incomplete: report.incomplete.reduce((n, r) => n + r.count, 0),
  };
}

export const emptyReport = (version: string): SiteReport => ({
  engine: 'axe-core',
  version,
  tags: WCAG_TAGS,
  pages: [],
  violations: [],
  incomplete: [],
  summary: { violations: 0, elements: 0, incomplete: 0 },
});

const IMPACT: Record<string, string> = { critical: '심각', serious: '높음', moderate: '보통', minor: '낮음' };
export const impactLabel = (impact: string | null) => (impact ? (IMPACT[impact] ?? impact) : '');
