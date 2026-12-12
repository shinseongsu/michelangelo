import type { DesignDoc, DesignNode } from './doc';
import { collectionsOf, modeLabel } from './tokens';
import type { TokenCollection } from './tokens';

/**
 * 문구 점검 (text lint). Like ESLint for copy: rules with off/warn/error severities, set for the whole
 * document and per layer, checked against the rendered canvas under stress conditions (larger fonts and
 * longer copy), the way Toss checks that copy never breaks. Stress only changes what the canvas renders.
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

export const RULES: Record<RuleId, RuleInfo> = {
  'max-lines': {
    label: '최대 줄 수',
    description: '문구가 정한 줄 수를 넘지 않아야 합니다',
    unit: '줄',
    defaultValue: 2,
    hint: '너비를 Fill로 넓히거나, 문구를 줄이거나, 글씨가 커질 때 배치를 위아래로 바꿔 보세요.',
  },
  'no-clip': {
    label: '잘림 금지',
    description: '부모 프레임이 글자를 잘라 숨기면 안 됩니다',
    hint: '부모 프레임 높이를 Hug로 바꾸거나 텍스트 높이를 Hug로 바꿔 보세요.',
  },
  'no-overflow': { label: '상자 넘침 금지', description: '문구가 텍스트 상자보다 크면 안 됩니다', hint: '텍스트의 너비나 높이를 Hug 또는 Fill로 바꿔 보세요.' },
  'no-escape': {
    label: '프레임 이탈 금지',
    description: '문구가 부모 프레임 밖으로 나가면 안 됩니다',
    hint: '부모 프레임을 Hug로 바꾸거나 오토 레이아웃으로 감싸 보세요.',
  },
  'min-font-size': {
    label: '최소 글씨 크기',
    description: '글씨가 정한 크기보다 작으면 안 됩니다',
    unit: 'px',
    defaultValue: 12,
    hint: '읽기 어려운 크기입니다. 글씨를 키워 보세요.',
    baseOnly: true,
  },
  'max-length': {
    label: '최대 글자 수',
    description: '문구가 정한 글자 수를 넘지 않아야 합니다',
    unit: '자',
    defaultValue: 40,
    hint: '문구를 더 짧게 다듬어 보세요.',
    baseOnly: true,
  },
};

export const RULE_IDS = Object.keys(RULES) as RuleId[];

export const DEFAULT_LINT: TextLintConfig = {
  rules: { 'max-lines': 'off', 'no-clip': 'error', 'no-overflow': 'error', 'no-escape': 'warn', 'min-font-size': ['warn', 12], 'max-length': 'off' },
  fontScales: [1, 1.5, 2],
  lengthScales: [1, 1.5],
};

const SEVERITIES: Severity[] = ['off', 'warn', 'error'];
const isSetting = (v: unknown): v is RuleSetting =>
  SEVERITIES.includes(v as Severity) || (Array.isArray(v) && v.length === 2 && SEVERITIES.includes(v[0]) && typeof v[1] === 'number' && v[1] >= 0);

/** Reads `textLint` from the document, falling back to defaults and listing anything it had to ignore. */
export function readLintConfig(doc: DesignDoc): { config: TextLintConfig; errors: string[] } {
  const raw = (doc as DesignDoc & { textLint?: Partial<TextLintConfig> }).textLint;
  const errors: string[] = [];
  const rules = { ...DEFAULT_LINT.rules };
  for (const [id, setting] of Object.entries(raw?.rules ?? {})) {
    if (!RULE_IDS.includes(id as RuleId)) errors.push(`알 수 없는 규칙 "${id}"은 무시했습니다`);
    else if (!isSetting(setting)) errors.push(`규칙 "${id}"의 값이 올바르지 않아 기본값을 씁니다 (예: "error" 또는 ["error", 2])`);
    else rules[id as RuleId] = setting;
  }
  const scales = (list: unknown, fallback: number[], name: string) => {
    if (list === undefined) return fallback;
    if (Array.isArray(list) && list.length && list.every((n) => typeof n === 'number' && n >= 1 && n <= 4)) return list as number[];
    errors.push(`${name}는 1~4 사이 숫자 배열이어야 해서 기본값을 씁니다`);
    return fallback;
  };
  return {
    config: {
      rules,
      fontScales: scales(raw?.fontScales, DEFAULT_LINT.fontScales, 'fontScales'),
      lengthScales: scales(raw?.lengthScales, DEFAULT_LINT.lengthScales, 'lengthScales'),
    },
    errors,
  };
}

/** Layer-level settings (`"lint": { "max-lines": 1 }`) override the document's, like an inline ESLint comment. */
export function rulesFor(node: DesignNode | undefined, config: TextLintConfig): Record<RuleId, { severity: Severity; value?: number }> {
  const own = ((node as (DesignNode & { lint?: Record<string, unknown> }) | undefined)?.lint ?? {}) as Record<string, unknown>;
  const out = {} as Record<RuleId, { severity: Severity; value?: number }>;
  for (const id of RULE_IDS) {
    const base = config.rules[id] ?? 'off';
    const local = own[id];
    let setting: RuleSetting = base;
    // A bare number on a layer means "this rule, with this number, at the document's severity (or error)".
    if (typeof local === 'number') setting = [Array.isArray(base) ? base[0] : base === 'off' ? 'error' : base, local];
    else if (isSetting(local)) setting = local;
    const [severity, value] = Array.isArray(setting) ? setting : [setting, RULES[id].defaultValue];
    out[id] = { severity, value };
  }
  return out;
}

// ---------------------------------------------------------------------------------------------------
// Stressing the design

export interface StressOptions {
  fontScale: number;
  lengthScale: number;
  /** A mode of the 글자 배율 collection to render: its tokens show that mode, and font sizes written in px grow by its scale. */
  textMode?: string;
}

/** The document's 글자 배율 collection (one with `fontScale`), when it has one. */
export function scaleCollection(doc: Pick<DesignDoc, 'tokenCollections' | 'tokens' | 'theme' | 'modes' | 'extended'>): TokenCollection | undefined {
  return collectionsOf(doc).find((c) => c.fontScale && !c.extends);
}

/** The stress of rendering a 글자 배율 mode: px font sizes grow by its scale over the first mode's. */
export function modeStress(c: TokenCollection, mode: string, lengthScale = 1): StressOptions {
  const base = c.fontScale?.[c.modes[0]] ?? 1;
  return { fontScale: Math.round(((c.fontScale?.[mode] ?? 1) / base) * 100) / 100, lengthScale, textMode: mode };
}

const DEFAULT_FONT_SIZE = 16;

/** Lengthens a string by repeating its own words, so the added copy wraps like the original. */
export function lengthen(text: string, scale: number): string {
  if (scale <= 1 || !text.trim()) return text;
  const target = Math.round(text.length * scale);
  const words = text.split(/(\s+)/);
  let out = text;
  for (let i = 0; out.length < target; i = (i + 1) % words.length) {
    // Separate each repeat from the last so the added copy wraps between words, like real copy.
    if (i === 0 && !/\s$/.test(out)) out += ' ';
    out += words[i];
  }
  return out.slice(0, target);
}

/**
 * A copy of the design with fonts and copy stressed. It walks every object rather than only layers, so
 * instance, variant, and breakpoint overrides get the same treatment as the layers they change.
 */
export function stressDoc(doc: DesignDoc, { fontScale, lengthScale, textMode }: StressOptions): DesignDoc {
  const c = textMode ? scaleCollection(doc) : undefined;
  if (c && textMode) doc = { ...doc, modes: { ...doc.modes, [c.id]: textMode } };
  if (fontScale === 1 && lengthScale === 1) return doc;
  const walk = (value: unknown, key?: string): unknown => {
    if (Array.isArray(value)) return value.map((v) => walk(v));
    if (!value || typeof value !== 'object') return value;
    const obj = value as Record<string, unknown>;
    const out: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(obj)) out[k] = walk(v, k);
    if (key !== 'style' && typeof obj.text === 'string') out.text = lengthen(obj.text, lengthScale);
    const style = out.style as Record<string, unknown> | undefined;
    if (style && typeof style.fontSize === 'number') out.style = { ...style, fontSize: Math.round(style.fontSize * fontScale * 10) / 10 };
    else if (obj.type === 'text') out.style = { ...style, fontSize: DEFAULT_FONT_SIZE * fontScale };
    return out;
  };
  return walk(doc) as DesignDoc;
}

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

const px = (n: number) => `${Math.round(n)}px`;
// Korean particles depend on whether the name ends in a final consonant.
const josa = (word: string, withBatchim: string, without: string) => {
  const code = word.charCodeAt(word.length - 1) - 0xac00;
  // Not Hangul (e.g. "Sign up"): the pronunciation is unknown, so give both forms.
  if (code < 0 || code > 11171) return `${withBatchim}(${without})`;
  return code % 28 ? withBatchim : without;
};

export function displayName(node: DesignNode | undefined, id: string): string {
  const text = node?.text?.replace(/\s+/g, ' ').trim();
  const name = node?.name && !/^(text|텍스트)$/i.test(node.name) ? node.name : text || id;
  return name.length > 20 ? `${name.slice(0, 19)}…` : name;
}

export function lintTexts(measurements: TextMeasurement[], stress: StressOptions, ctx: LintContext): TextProblem[] {
  const base = stress.fontScale === 1 && stress.lengthScale === 1;
  const problems: TextProblem[] = [];
  for (const m of measurements) {
    const node = ctx.layer(m.id);
    const rules = rulesFor(node, ctx.config);
    const name = displayName(node, m.id);
    const quoted = `'${name}'`;
    const add = (rule: RuleId, message: string) => {
      const { severity } = rules[rule];
      if (severity === 'off' || (RULES[rule].baseOnly && !base)) return;
      problems.push({
        key: `${m.context ?? ''}/${m.id}/${rule}/${stress.textMode ?? ''}${stress.fontScale}/${stress.lengthScale}`,
        id: m.id,
        context: m.context,
        rule,
        severity,
        message,
        hint: RULES[rule].hint,
        stress,
        rect: m.rect,
      });
    };

    const maxLines = rules['max-lines'].value;
    if (maxLines !== undefined && m.lines > maxLines) add('max-lines', `${quoted} 문구가 ${m.lines}줄로 넘어가요. 최대 ${maxLines}줄까지 허용돼요.`);
    if (m.escape?.clipped) add('no-clip', `${quoted} 문구 끝이 '${ctx.frameName(m.escape.frameId)}' 프레임에 ${px(m.escape.amount)}만큼 잘려 보이지 않아요.`);
    else if (m.escape) add('no-escape', `${quoted} 문구가 '${ctx.frameName(m.escape.frameId)}' 프레임 밖으로 ${px(m.escape.amount)} 나가요.`);
    if (m.overflow) add('no-overflow', `${quoted} 문구가 텍스트 상자보다 ${px(m.overflow)} 커요.`);
    const minSize = rules['min-font-size'].value;
    if (minSize !== undefined && m.fontSize < minSize) add('min-font-size', `${quoted} 글씨가 ${px(m.fontSize)}로, 최소 ${px(minSize)}보다 작아요.`);
    const maxLength = rules['max-length'].value;
    const chars = [...(node?.text ?? '')].length;
    if (maxLength !== undefined && chars > maxLength) add('max-length', `${quoted}${josa(name, '은', '는')} ${chars}자로, 최대 ${maxLength}자를 넘어요.`);
  }
  return problems;
}

export const describeStress = ({ fontScale, lengthScale, textMode }: StressOptions) =>
  [textMode ? `${modeLabel(textMode)} 모드` : fontScale !== 1 && `글씨 ${Math.round(fontScale * 100)}%`, lengthScale !== 1 && `문구 ${lengthScale}배`]
    .filter(Boolean)
    .join(' · ') || '원래 디자인';
