import { reportLabels, rust } from './core';

/**
 * 내보낸 사이트 점검 (check_site): the report shape and the pure parts of running axe-core on the
 * exported site. The run itself (siteRun.ts) needs a browser window; building the report and the Korean rule names are
 * the Rust core's (src-tauri/wasm/src/ops/report.rs), which the tests pin.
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

/** WCAG rule sets that run. */
export const wcagTags = (): string[] => reportLabels().wcagTags;

/** The exported HTML ready for checking: motion attributes removed and reduced motion on. */
export const staticSite = (html: string): string => rust('static_site', { html });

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
  const layers: Record<string, string> = {};
  for (const v of result.violations) {
    for (const n of v.nodes) {
      const target = typeof n.target[0] === 'string' ? n.target[0] : '';
      const layer = layerOf(target);
      if (layer !== null) layers[target] = layer;
    }
  }
  const strip = (list: AxeResult[]) =>
    list.map((r) => ({ ...r, nodes: r.nodes.map((n) => ({ target: n.target, html: n.html, failureSummary: n.failureSummary })) }));
  const rules = locale?.rules && Object.fromEntries([...result.violations, ...result.incomplete].map((r) => [r.id, locale.rules![r.id]]).filter(([, v]) => v));
  Object.assign(
    report,
    rust<SiteReport>('add_site_page', {
      report,
      page,
      result: { violations: strip(result.violations), incomplete: strip(result.incomplete) },
      layers,
      locale: rules && { rules },
    }),
  );
}

export const emptyReport = (version: string): SiteReport => rust('empty_site_report', { version });

export const impactLabel = (impact: string | null): string => rust('impact_label', { impact });
