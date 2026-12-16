import { rust, rustEdit } from './core';
import type { DesignDoc, DesignNode } from './doc';
import type { TokenCollection } from './tokens';

/**
 * 문구 점검 (text lint). Like ESLint for copy: rules with off/warn/error severities, set for the whole
 * document and per layer, checked against the rendered canvas under stress conditions (larger fonts and
 * longer copy), the way Toss checks that copy never breaks. Stress only changes what the canvas renders.
 * The rules, settings, stressed copy, and messages are the Rust core's (src-tauri/wasm/src/ops/text_check.rs);
 * measuring the rendered canvas stays here.
 */

export type Severity = 'off' | 'warn' | 'error';
export type RuleId = 'max-lines' | 'no-clip' | 'no-overflow' | 'no-escape' | 'min-font-size' | 'max-length';
/** `"error"`, or `["error", 2]` for rules that take a number, as in an ESLint config. */
export type RuleSetting = Severity | [Severity, number];

export interface TextLintConfig {
  rules: Partial<Record<RuleId, RuleSetting>>;
  /** Font sizes to check at, as multiples of the design (1.5 = 150%). */
  fontScales: number[];
  /** Copy lengths to check at, as multiples of the real copy. */
  lengthScales: number[];
}

export interface RuleInfo {
  label: string;
  description: string;
  /** Unit of the rule's number, when it takes one. */
  unit?: string;
  defaultValue?: number;
  hint: string;
  /** Rules about the copy itself are checked once, on the real design, not under stress. */
  baseOnly?: boolean;
}

let rules: Record<RuleId, RuleInfo> | undefined;
/** The rules, their names, and what to do about them. */
export const textRules = (): Record<RuleId, RuleInfo> => (rules ??= rust<Record<RuleId, RuleInfo>>('text_rules', {}));
export const ruleIds = () => Object.keys(textRules()) as RuleId[];

let defaults: TextLintConfig | undefined;
export const defaultLint = (): TextLintConfig => (defaults ??= rust<TextLintConfig>('text_lint_default', {}));

/** Reads `textLint` from the document, falling back to defaults and listing anything it had to ignore. */
export const readLintConfig = (doc: DesignDoc): { config: TextLintConfig; errors: string[] } =>
  rust('text_lint_config', { textLint: (doc as DesignDoc & { textLint?: unknown }).textLint });

/** Layer-level settings (`"lint": { "max-lines": 1 }`) override the document's, like an inline ESLint comment. */
export const rulesFor = (node: DesignNode | undefined, config: TextLintConfig): Record<RuleId, { severity: Severity; value?: number }> =>
  rust('text_rules_for', { lint: (node as (DesignNode & { lint?: unknown }) | undefined)?.lint, config });

// ---------------------------------------------------------------------------------------------------
// Stressing the design

export interface StressOptions {
  fontScale: number;
  lengthScale: number;
  /** A mode of the 글자 배율 collection to render: its tokens show that mode, and font sizes written in px grow by its scale. */
  textMode?: string;
}

type ModePart = Pick<DesignDoc, 'tokenCollections' | 'tokens' | 'theme' | 'modes' | 'extended'>;
const modePart = (doc: ModePart): ModePart => ({
  tokenCollections: doc.tokenCollections,
  tokens: doc.tokens,
  theme: doc.theme,
  modes: doc.modes,
  extended: doc.extended,
});

/** The document's 글자 배율 collection (one with `fontScale`), when it has one. */
export const scaleCollection = (doc: ModePart): TokenCollection | undefined =>
  rust<TokenCollection | null>('scale_collection', { doc: modePart(doc) }) ?? undefined;

/** The stress of rendering a 글자 배율 mode: px font sizes grow by its scale over the first mode's. */
export const modeStress = (c: TokenCollection, mode: string, lengthScale = 1): StressOptions => rust('mode_stress', { collection: c, mode, lengthScale });

/** Lengthens a string by repeating its own words, so the added copy wraps like the original. */
export const lengthen = (text: string, scale: number): string => rust('lengthen', { text, scale });

/**
 * A copy of the design with fonts and copy stressed. It walks every object rather than only layers, so
 * instance, variant, and breakpoint overrides get the same treatment as the layers they change.
 */
export const stressDoc = (doc: DesignDoc, stress: StressOptions): DesignDoc => rustEdit<DesignDoc, { doc: DesignDoc }>(doc, 'stress_doc', stress).doc;

// ---------------------------------------------------------------------------------------------------
// Measuring the rendered canvas

export interface TextMeasurement {
  id: string;
  /** Breakpoint or variant frame the text was found in; null for the shared design. */
  context: string | null;
  lines: number;
  fontSize: number;
  /** How far the copy runs past its own box, in design pixels. */
  overflow: number;
  /** How far the copy runs past an ancestor frame, and whether that frame hides it. */
  escape: { frameId: string; amount: number; clipped: boolean } | null;
  /** Where the copy ends up, in client coordinates. */
  rect: DOMRect;
}

const TOLERANCE = 1.5;

/** Counts rendered line boxes, so wrapping is measured as the reader sees it. */
function countLines(el: HTMLElement): number {
  const range = document.createRange();
  range.selectNodeContents(el);
  const tops = new Set<number>();
  for (const r of range.getClientRects()) if (r.width > 0) tops.add(Math.round(r.top));
  return Math.max(1, tops.size);
}

export function measureTexts(world: HTMLElement, isText: (id: string) => boolean): TextMeasurement[] {
  const out: TextMeasurement[] = [];
  for (const el of world.querySelectorAll<HTMLElement>('[data-node-id]')) {
    const id = el.dataset.nodeId!;
    if (!isText(id) || !el.offsetParent || !el.textContent?.trim()) continue;
    const box = el.getBoundingClientRect();
    const scale = el.offsetWidth ? box.width / el.offsetWidth : 1;
    const rect = new DOMRect(box.left, box.top, Math.max(el.offsetWidth, el.scrollWidth) * scale, Math.max(el.offsetHeight, el.scrollHeight) * scale);
    const overflow = Math.max(el.scrollWidth - el.clientWidth, el.scrollHeight - el.clientHeight, 0);

    let escape: TextMeasurement['escape'] = null;
    for (
      let parent = el.parentElement?.closest<HTMLElement>('[data-node-id]');
      parent;
      parent = parent.parentElement?.closest<HTMLElement>('[data-node-id]') ?? null
    ) {
      const p = parent.getBoundingClientRect();
      const amount = Math.max(p.left - rect.left, p.top - rect.top, rect.right - p.right, rect.bottom - p.bottom) / scale;
      if (amount <= TOLERANCE) continue;
      escape = { frameId: parent.dataset.nodeId!, amount, clipped: getComputedStyle(parent).overflow !== 'visible' };
      break;
    }
    out.push({
      id,
      context: (el.closest('[data-bp-root]') as HTMLElement | null)?.dataset.bpRoot ?? null,
      lines: countLines(el),
      fontSize: parseFloat(getComputedStyle(el).fontSize),
      overflow: overflow > TOLERANCE ? overflow : 0,
      escape,
      rect,
    });
  }
  return out;
}

// ---------------------------------------------------------------------------------------------------
// Turning measurements into readable problems

export interface TextProblem {
  key: string;
  id: string;
  context: string | null;
  rule: RuleId;
  severity: Exclude<Severity, 'off'>;
  /** A sentence a person can act on, e.g. "'가입하기' 문구가 3줄로 넘어가요. 최대 2줄까지예요." */
  message: string;
  hint: string;
  stress: StressOptions;
  rect: DOMRect;
}

export interface LintContext {
  config: TextLintConfig;
  /** The layer as saved, for its name, real copy, and layer-level rules. */
  layer: (id: string) => DesignNode | undefined;
  frameName: (id: string) => string;
}

/** A layer's name for messages: its name, else its copy, else its id, cut at 20 characters. */
export const displayName = (node: DesignNode | undefined, id: string): string =>
  rust('display_name', { node: node && { name: node.name, text: node.text }, id });

export function lintTexts(measurements: TextMeasurement[], stress: StressOptions, ctx: LintContext): TextProblem[] {
  const items = measurements.map((m) => {
    const node = ctx.layer(m.id) as (DesignNode & { lint?: unknown }) | undefined;
    return {
      id: m.id,
      context: m.context,
      lines: m.lines,
      fontSize: m.fontSize,
      overflow: m.overflow,
      escape: m.escape && { ...m.escape, frameName: ctx.frameName(m.escape.frameId) },
      node: node && { name: node.name, text: node.text, lint: node.lint },
    };
  });
  const found = rust<(Omit<TextProblem, 'stress' | 'rect'> & { index: number })[]>('lint_texts', { items, stress, config: ctx.config });
  return found.map(({ index, ...p }) => ({ ...p, stress, rect: measurements[index].rect }));
}

export const describeStress = (stress: StressOptions): string => rust('describe_stress', { stress });
